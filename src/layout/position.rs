//! Boxes that stand elsewhere than the flow puts them: relative ones, and absolute ones with their insets, auto margins and alignment.

use super::geometry::{Axes, Flow};
use super::tree::{BoxId, Kind};
use super::{Available, Placed, Space, Work, scrolls};
use crate::parse::tree::NodeId;
use crate::style::properties::{Align, AlignWord, Auto, Computed, Position, Size};
use crate::style::values::{Length, snap};

/// The edge or the middle of a box that is kept at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Edge {
    #[default]
    Start,
    Center,
    End,
}

impl Edge {
    /// The same edge for someone who looks from the other end, if they do.
    pub fn flipped(self, is_against: bool) -> Edge {
        match self {
            Edge::Start if is_against => Edge::End,
            Edge::End if is_against => Edge::Start,
            edge => edge,
        }
    }

    /// Where it is on a line of this length.
    pub fn along(self, length: f32) -> f32 {
        match self {
            Edge::Start => 0.0,
            Edge::Center => snap(length as f64 / 2.0),
            Edge::End => length,
        }
    }
}

/// An absolute box on its way to the box that holds it: where it would stand if it were not absolute, in the axes of the box that carries it.
/// Whoever finds it first says with which edge it keeps to that point: a block, a flex container or a grid by its own alignment.
#[derive(Clone, Copy, Debug)]
pub struct Waiting {
    pub id: BoxId,
    pub offset: Axes<f32>,
    pub edge: Axes<Edge>,
    /// Where the lines of a grid that holds it leave room for it, from the start of the box: the start and the end. None is the edge of the padding.
    pub area: Option<Axes<[Option<f32>; 2]>>,
    /// Whether it is a child of a flexbox whose items stand in a column, so that align-self says how it stands along the lines.
    pub is_in_column: bool,
}

impl Waiting {
    /// The same box seen from the parent of the box that carries it. The offset and the flow are those in the parent.
    pub fn lifted(&self, own: Flow, size: Axes<f32>, offset: Axes<f32>, flow: Flow) -> Waiting {
        let around = own.size(size);
        let inside = flow.unplace(own.place(self.offset, (0.0, 0.0), around), around);
        let against = own.against(flow);
        let edge = Axes::new(self.edge.inline.flipped(against.inline), self.edge.block.flipped(against.block));
        Waiting { id: self.id, offset: offset.plus(inside), edge: edge.turned(own.is_across(flow)), area: None, ..*self }
    }
}

/// The edge that a word of alignment asks for, in the direction of the box around. None for the words that stretch or say nothing.
pub fn edge(word: AlignWord, flow: Flow, own: Flow, is_inline: bool) -> Option<Edge> {
    use AlignWord::*;
    let against = own.against(flow).turned(own.is_across(flow));
    let is_against = if is_inline { against.inline } else { against.block };
    Some(match word {
        Start | FlowStart | Baseline => Edge::Start,
        End | FlowEnd | LastBaseline => Edge::End,
        Center => Edge::Center,
        SelfStart => Edge::Start.flipped(is_against),
        SelfEnd => Edge::End.flipped(is_against),
        Left => Edge::Start.flipped(flow.is_rtl),
        Right => Edge::End.flipped(flow.is_rtl),
        _ => return None,
    })
}

/// One axis of the room for an absolute box, in the direction of that box.
#[derive(Default)]
struct Line {
    /// The length of the box that holds it.
    around: f32,
    /// What the insets leave out at both ends.
    start: f32,
    end: f32,
    has_insets: bool,
    /// The edge that is kept where the insets do not say all.
    edge: Edge,
    /// Whether the box that holds it runs the other way.
    is_against: bool,
    /// Whether what sticks out of that box at its end can be scrolled to.
    is_scrolled: bool,
    /// Whether lines run along it in the box that holds it.
    is_inline: bool,
    /// Whether a box that has only its point keeps to the start once it is too large. Chromium takes justify-self for it along the lines of the box
    /// itself, also where the point was found along others.
    is_safe: bool,
}

impl Line {
    /// Leaves out the insets. Without any, what counts is a point, seen from the start of the box that holds it, and the edge that is kept there.
    fn cut(mut self, insets: [Option<f32>; 2], point: f32, edge: Edge) -> Line {
        let (point, edge) = (if self.is_against { self.around - point } else { point }, edge.flipped(self.is_against));
        (self.start, self.end, self.edge) = match (insets, edge) {
            ([Some(start), Some(end)], _) => (start, end, Edge::Start.flipped(self.is_against)),
            ([Some(start), None], _) => (start, 0.0, Edge::Start),
            ([None, Some(end)], _) => (0.0, end, Edge::End),
            (_, Edge::Start) => (point, 0.0, edge),
            (_, Edge::End) => (0.0, self.around - point, edge),
            (_, Edge::Center) => {
                let half = point.min(self.around - point).max(0.0);
                (point - half, self.around - point - half, edge)
            }
        };
        self.has_insets = insets.iter().all(Option::is_some);
        self.is_safe &= insets.iter().all(Option::is_none);
        // Insets that leave less than nothing: the one that counts less gives way.
        if self.start + self.end > self.around {
            if self.edge == Edge::End {
                self.start = self.around - self.end
            } else {
                self.end = self.around - self.start
            }
        }
        self
    }

    fn room(&self) -> f32 {
        self.around - self.start - self.end
    }

    /// Where the border box starts, and its margins with auto worked out.
    fn settle(
        &self,
        size: f32,
        margins: [f32; 2],
        auto: [bool; 2],
        word: Option<(Edge, Option<bool>)>,
    ) -> (f32, [f32; 2]) {
        let [mut before, mut after] = margins;
        let free = self.room() - size - before - after;
        if self.has_insets && auto != [false; 2] {
            match auto {
                [true, true] if free < 0.0 && self.is_inline => {
                    *(if self.is_against { &mut before } else { &mut after }) = free
                }
                [true, true] => {
                    before = snap(free as f64 / 2.0);
                    after = free - before;
                }
                [true, false] => before = free,
                _ => after = free,
            }
            return (self.start + before, [before, after]);
        }
        let at = |edge: Edge| self.start + before + edge.along(free);
        let first = Edge::Start.flipped(self.is_against);
        let Some((edge, is_safe)) = word.filter(|_| self.has_insets) else {
            return (at(if self.is_safe && free < 0.0 { first } else { self.edge }), margins);
        };
        let place = if free < 0.0 && is_safe != Some(false) {
            // The box is kept inside of what holds it and of its room, as far as it fits. The open tests of css-align ask that of a safe box too,
            // where Chromium leaves it at the start.
            let wanted = at(if is_safe.is_some() { first } else { edge });
            let (mut least, mut most) = (self.start.min(0.0), self.around - self.end.min(0.0));
            if self.is_scrolled {
                *(if self.is_against { &mut least } else { &mut most }) =
                    f32::INFINITY * if self.is_against { -1.0 } else { 1.0 };
            }
            let (least, most) = (least + before, most - after - size);
            if self.is_against { wanted.max(least).min(most) } else { wanted.min(most).max(least) }
        } else {
            at(edge)
        };
        (place, margins)
    }
}

/// An inset, unless it is auto or a share of what is not known.
fn inset(inset: &Auto<Length>, basis: Option<f32>) -> Option<f32> {
    match inset {
        Auto::Auto => None,
        Auto::Is(Length::Px(px)) => Some(snap(*px as f64)),
        Auto::Is(length) => basis.map(|basis| length.resolve(basis)),
    }
}

/// How far a relative box is moved from its place, in the axes of the box around it. The basis is the size of that box.
pub fn moved(style: &Computed, flow: Flow, basis: Axes<Option<f32>>) -> Axes<f32> {
    if style.layout.position != Position::Relative {
        return Axes::default();
    }
    let l = &style.layout;
    let sides = flow.sides([&l.top, &l.right, &l.bottom, &l.left]);
    let by = |start, end, basis| inset(start, basis).or_else(|| inset(end, basis).map(|end| -end)).unwrap_or(0.0);
    Axes::new(
        by(sides.inline_start, sides.inline_end, basis.inline),
        by(sides.block_start, sides.block_end, basis.block),
    )
}

impl Work<'_> {
    /// Lays out the absolute boxes that this box holds and adds them to its children. None is the window. Gives back those that wait on.
    /// The room is the padding box: where it starts and its size.
    pub fn place_waiting(
        &mut self,
        holder: Option<BoxId>,
        flow: Flow,
        room: (Axes<f32>, Axes<f32>),
        mut waiting: Vec<Waiting>,
        children: &mut Vec<Placed>,
    ) -> Vec<Waiting> {
        let mut rest = Vec::new();
        while let Some(mut next) = waiting.pop() {
            let found = self.boxes.boxes[next.id].holder;
            if found.map(|found| found.block) != holder || self.is_over() {
                rest.push(next);
                continue;
            }
            let inline = found.and_then(|found| found.inline);
            let (mut start, mut size) = inline.and_then(|node| self.inline_room(node, flow, children)).unwrap_or(room);
            if let Some(area) = next.area {
                let cut = |start: f32, size: f32, area: [Option<f32>; 2]| {
                    let from = area[0].unwrap_or(start);
                    (from, (area[1].unwrap_or(start + size) - from).max(0.0))
                };
                let (inline, block) = (cut(start.inline, size.inline, area.inline), cut(start.block, size.block, area.block));
                (start, size) = (Axes::new(inline.0, block.0), Axes::new(inline.1, block.1));
                // Without insets a child stands in its area.
                if holder.is_some_and(|holder| self.boxes.boxes[holder].children.contains(&next.id)) {
                    let edge = next.edge;
                    next.offset = start.plus(Axes::new(edge.inline.along(size.inline), edge.block.along(size.block)));
                }
            }
            let offset = Axes::new(next.offset.inline - start.inline, next.offset.block - start.block);
            let mut placed = self.absolute(&Waiting { offset, ..next }, flow, size);
            placed.offset = placed.offset.plus(start);
            let own = Flow::of(self.style(next.id));
            let inner = placed.layout.waiting.iter();
            waiting.extend(inner.map(|inner| inner.lifted(own, placed.layout.size, placed.offset, flow)));
            children.push(placed);
        }
        rest
    }

    /// The room in an inline element: from the start of its first piece to the end of its last one, without the borders.
    fn inline_room(&self, node: NodeId, flow: Flow, children: &[Placed]) -> Option<(Axes<f32>, Axes<f32>)> {
        let is_piece = |placed: &Placed| {
            let boxed = &self.boxes.boxes[placed.id];
            boxed.kind == Kind::Inline && boxed.node == Some(node)
        };
        let mut ends: Option<(Axes<f32>, Axes<f32>)> = None;
        let mut add = |piece: &Placed, start: Axes<f32>| {
            let (border, start) = (flow.sides(piece.layout.border), start.plus(piece.offset));
            let first = start.plus(Axes::new(border.inline_start, border.block_start));
            let size = piece.layout.size;
            let last = start.plus(Axes::new(size.inline - border.inline_end, size.block - border.block_end));
            ends = Some((ends.map_or(first, |(first, _)| first), last));
        };
        for child in children {
            if is_piece(child) {
                add(child, Axes::default());
            } else if self.boxes.boxes[child.id].node.is_none() {
                child.layout.children.iter().filter(|piece| is_piece(piece)).for_each(|piece| add(piece, child.offset));
            }
        }
        let (first, last) = ends?;
        Some((first, Axes::new((last.inline - first.inline).max(0.0), (last.block - first.block).max(0.0))))
    }

    /// Lays out an absolute box in a room of this size, and places it from the start corner of that room.
    fn absolute(&mut self, waiting: &Waiting, flow: Flow, around: Axes<f32>) -> Placed {
        let (boxes, id) = (self.boxes, waiting.id);
        let style = &boxes.boxes[id].style;
        let l = &style.layout;
        let own = Flow::of(style);
        let is_across = own.is_across(flow);
        // Everything from here on is in the axes of the box itself.
        let (around, against) = (around.turned(is_across), own.against(flow));
        let (point, edges) = (waiting.offset.turned(is_across), waiting.edge.turned(is_across));
        let insets = own.sides([&l.top, &l.right, &l.bottom, &l.left]);
        let words = Axes::new(style.flex.justify_self, style.flex.align_self).turned(is_across);
        let is_scrolled = boxes.boxes[id].holder.is_some_and(|holder| scrolls(self.style(holder.block)));
        let line = |around, is_against, is_inline, align: Align| Line {
            around,
            is_against,
            is_scrolled,
            is_inline,
            is_safe: align.is_safe == Some(true),
            ..Line::default()
        };
        let insets_of = |start, end, around| [inset(start, Some(around)), inset(end, Some(around))];
        let (mut along, mut across) = (style.flex.justify_self, style.flex.align_self);
        if waiting.is_in_column {
            std::mem::swap(&mut along, &mut across);
        }
        let inline = line(around.inline, against.inline, !is_across, along).cut(
            insets_of(insets.inline_start, insets.inline_end, around.inline),
            point.inline,
            edges.inline,
        );
        let block = line(around.block, against.block, is_across, across).cut(
            insets_of(insets.block_start, insets.block_end, around.block),
            point.block,
            edges.block,
        );
        let sizes = Axes::new(&l.width, &l.height).turned(own.is_vertical());
        let is_firm = self.shrinks(id);
        let stretches = |line: &Line, align: Align| {
            line.has_insets
                && (align.word == AlignWord::Stretch
                    || !is_firm && matches!(align.word, AlignWord::Normal | AlignWord::Auto))
        };
        let mut stretch = Axes::new(stretches(&inline, words.inline), stretches(&block, words.block));
        let is_by_ratio = self.has_ratio(id) && words.block.word != AlignWord::Stretch;
        // With a ratio one stretched side settles the other, unless that is told to stretch as well.
        if self.has_ratio(id) {
            let is_told = words.block.word == AlignWord::Stretch;
            // A word for the content says nothing here, because the content goes by the ratio as well.
            let is_known = match sizes.inline {
                Size::Auto => stretch.inline,
                size => !matches!(size, Size::MinContent | Size::MaxContent | Size::FitContent),
            };
            if stretch.block && is_told && *sizes.inline == Size::Auto && words.inline.word != AlignWord::Stretch {
                stretch.inline = false;
            } else if stretch.block && !is_told && is_known {
                stretch.block = false;
            }
        }
        let space = Space {
            available: Axes::new(Available::Length(inline.room()), Available::Length(block.room())),
            forced: Axes::default(),
            is_loose: false,
            is_by_ratio,
            whole: None,
            shift: 0.0,
            basis: Axes::new(Some(around.inline), Some(around.block)),
            stretch: Axes::new(stretch.inline, stretch.block),
            parent: flow.mode,
        };
        let layout = self.lay(id, &space);
        let mut margin = self.frame(id, &space).margin;
        let auto =
            own.sides([&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|m| *m == Auto::Auto));
        let word = |align: Align, is_inline: bool, is_against: bool| {
            let edge = edge(align.word, flow, own, is_inline != is_across)?;
            Some((edge.flipped(is_against), align.is_safe))
        };
        let (at_inline, inline_margins) = inline.settle(
            layout.size.inline,
            [margin.inline_start, margin.inline_end],
            [auto.inline_start, auto.inline_end],
            word(words.inline, true, against.inline),
        );
        let (at_block, block_margins) = block.settle(
            layout.size.block,
            [margin.block_start, margin.block_end],
            [auto.block_start, auto.block_end],
            word(words.block, false, against.block),
        );
        [margin.inline_start, margin.inline_end] = inline_margins;
        [margin.block_start, margin.block_end] = block_margins;
        let turned = |at: f32, size: f32, line: &Line| if line.is_against { line.around - at - size } else { at };
        let offset =
            Axes::new(turned(at_inline, layout.size.inline, &inline), turned(at_block, layout.size.block, &block));
        Placed { id, offset: offset.turned(is_across), moved: Axes::default(), margin: own.edges(margin), layout }
    }
}
