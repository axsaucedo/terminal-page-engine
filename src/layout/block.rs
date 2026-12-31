//! Blocks below each other, and the margins that collapse between them.

use super::geometry::{Axes, Flow};
use super::floats::clears;
use super::position::{Edge, Waiting, edge, moved};
use super::sizes::asked;
use super::tree::{BoxId, Kind, is_away, is_inline_level, is_out_of_flow};
use super::{At, Available, Frame, Inner, Layout, Placed, Space, Work, scrolls};
use crate::parse::names as n;
use crate::style::properties::{
    self, Align, AlignWord, Computed, Direction, Display, Size, TextAlign, VerticalAlign,
};
use crate::style::values::{Length, snap};
use std::rc::Rc;

/// Margins that touch: the largest and the most negative one count.
#[derive(Clone, Copy, Debug, Default)]
pub struct Margins {
    most: f32,
    least: f32,
    /// The largest that comes from the browser. Without a doctype it counts nothing at the start and the end of the page.
    usual: f32,
    is_page_edge: bool,
    /// They run through a box that was moved below floats, so they stay inside the box around it: https://www.w3.org/TR/CSS2/visuren.html#clearance
    is_held: bool,
}

impl Margins {
    fn and(self, margin: f32) -> Margins {
        Margins { most: self.most.max(margin), least: self.least.min(margin), ..self }
    }

    fn and_usual(self, margin: f32) -> Margins {
        Margins { usual: self.usual.max(margin), ..self }
    }

    fn and_either(self, margin: f32, is_usual: bool) -> Margins {
        if is_usual { self.and_usual(margin) } else { self.and(margin) }
    }

    pub fn sum(self) -> f32 {
        self.most.max(if self.is_page_edge { 0.0 } else { self.usual }) + self.least
    }
}

/// What is in a box, before the box knows its height.
#[derive(Default)]
pub struct Content {
    /// Down to the end of the last child, without its margin.
    pub block: f32,
    /// How far the margins push the box down, once something in it holds them. None while they are still open at its start.
    pub rise: Option<f32>,
    /// The margins that are open at the end.
    pub open: Margins,
    pub children: Vec<Placed>,
    pub waiting: Vec<Waiting>,
    /// Along the lines and down to the end of the tracks of a grid.
    pub tracks: Axes<f32>,
    pub baselines: [Option<f32>; 3],
    /// How far its boxes in lines reach along them.
    pub wide: f32,
    /// Where the last line with something in it ends.
    pub deep: f32,
    /// How far floats move its first line.
    pub start: f32,
    /// The least height of the box around, whatever it asks for.
    pub least: f32,
}

/// A block and what its margins do to its neighbours.
pub struct Flowed {
    pub layout: Rc<Layout>,
    /// From the end of the block before it to its own start.
    rise: f32,
    /// Its margins run through it and touch each other.
    is_through: bool,
    open: Margins,
}

impl Work<'_> {
    /// Lays out one box of a known width. With open margins it is a block in the flow of its parent, else it keeps its margins to itself.
    pub fn boxed(&mut self, id: BoxId, space: &Space, frame: &Frame, inline: f32, chain: Option<(Margins, At)>) -> Flowed {
        self.calls += 1;
        let open = chain.map(|(open, _)| open);
        let edge = &frame.edge;
        let settled = self.block_size(id, space, frame, Some(inline), None);
        let filling = self.filling(id, space);
        let within = |block: f32| (block - edge.block()).max(0.0);
        let block = match self.page_room(id, space).map(|room| room - frame.margin.block()) {
            // A page as high as its content is not settled, whatever else it says.
            Some(room) if filling.is_none() => Some(room),
            room => settled.or(room),
        }
        .map(within);
        let mut inner = Inner {
            flow: Flow::of(self.style(id)),
            origin: Axes::new(edge.inline_start, edge.block_start),
            inline: (inline - edge.inline()).max(0.0),
            block,
            basis: space.whole.map(within).or(block.filter(|_| !space.is_loose)).or_else(|| self.passed_basis(id, space)),
            most: self.most_block(id, space, frame).map(within),
            // What the box would be without any content.
            least: within(self.block_size(id, space, frame, Some(inline), Some(edge.block())).unwrap_or(0.0)),
            grows: settled < self.block_size(id, space, frame, Some(inline), Some(f32::INFINITY)),
            joins: (false, false),
            at: At::default(),
        };
        let legend = self.boxes.boxes[id].legend.map(|legend| self.on_border(legend, &inner, inner.flow.sides(frame.border).block_start));
        // What the legend takes of the height, more than the border does.
        let taken = legend.as_ref().map_or(0.0, |(_, taken)| *taken);
        inner.origin.block += taken;
        inner.block = inner.block.map(|block| (block - taken).max(0.0));
        inner.basis = inner.basis.map(|block| (block - taken).max(0.0));
        inner.most = inner.most.map(|block| (block - taken).max(0.0));
        inner.least = (inner.least - taken).max(0.0);
        let (starts_open, ends_open) =
            (open.is_some() && edge.block_start == 0.0, open.is_some() && edge.block_end == 0.0);
        inner.joins = (starts_open, ends_open);
        if let Some((open, at)) = chain {
            inner.at.left = at.left + if inner.flow.is_rtl { edge.inline_end } else { edge.inline_start };
            if starts_open {
                (inner.at.top, inner.at.margins) = (at.top, at.margins);
            } else {
                inner.at.top = at.top + self.guess(open, at.margins) + edge.block_start;
            }
        }
        let mut content = if self.is_over() {
            Content::default()
        } else {
            let has_marker = self.floats.has_marker;
            self.floats.has_marker |= self.boxes.boxes[id].marker.is_some();
            let content = self.content(id, &inner, if starts_open { open } else { None });
            self.floats.has_marker &= has_marker;
            match self.boxes.boxes[id].marker {
                Some(marker) => self.with_marker(id, marker, &inner, content),
                None => content,
            }
        };
        if !starts_open && content.rise.is_none() {
            content.rise = Some(0.0);
        }
        let ends_open = ends_open && !(content.open.is_held && content.rise.is_some());
        let mut reach = content.block;
        if !ends_open && content.rise.is_some() {
            reach += Margins { is_page_edge: self.quirks && self.drops_usual(id), ..content.open }.sum();
        }
        let flowing = reach;
        if chain.is_none() {
            // A box that starts a formatting context holds its floats. Their margins below them cannot be scrolled to.
            reach = reach.max(self.floats.end());
        }
        let end = frame.margin.block_end;
        let is_usual = self.quirks && Flow::of(self.style(id)).sides(self.usual_margins(id)).block_end;
        let given = open.unwrap_or_default();
        // What the content asks for is no less than the marker beside it, and the legend counts too.
        let asked = (self.asked_block(id, inline, reach.max(0.0), frame) + taken).max(content.least);
        let mut natural = asked;
        if let Some(room) = filling {
            let rise = if starts_open { content.rise.unwrap_or(content.open.sum()) } else { given.sum() };
            let margins = if open.is_none() {
                frame.margin.block()
            } else {
                let is_last_open = ends_open && content.rise.is_some();
                rise + if is_last_open { content.open.and_either(end, is_usual).sum() } else { end }
            };
            natural = natural.max(room - margins);
        }
        let least = if legend.is_some() { edge.block() + taken } else { content.least };
        let block = self.block_size(id, space, frame, Some(inline), Some(natural)).unwrap_or(0.0).max(least);
        let size = Axes::new(inline, block);
        let is_through = content.rise.is_none() && ends_open && block == 0.0;
        let (rise, open) = match content.rise {
            _ if is_through => (content.open.sum(), content.open.and_either(end, is_usual)),
            None if filling.is_some() || content.least > 0.0 => (content.open.sum(), content.open.and_either(end, is_usual)),
            None => (content.open.sum(), Margins::default().and_either(end, is_usual)),
            Some(rise) => {
                // The margin of the last child sticks out only of a box that ends where the child does.
                let sticks_out = ends_open && settled.is_none() && block == natural;
                let open = if sticks_out { content.open } else { Margins::default() };
                (if starts_open { rise } else { given.sum() }, open.and_either(end, is_usual))
            }
        };
        let has_items = matches!(self.boxes.boxes[id].kind, Kind::Flex | Kind::Grid);
        let shift = if has_items { 0.0 } else { self.content_shift(id, space, block - edge.block() - taken - reach.max(0.0)) };
        if shift != 0.0 {
            content.children.iter_mut().for_each(|child| child.offset.block += shift);
            content.waiting.iter_mut().for_each(|waiting| waiting.offset.block += shift);
            content.baselines = content.baselines.map(|line| line.map(|line| line + shift));
        }
        if content.baselines[2].is_none() && let Some(above) = super::controls::baseline(self.tree, self.boxes.boxes[id].node, self.style(id), edge.block_end) {
            content.baselines = content.baselines.map(|line| line.or(Some(block - above)));
        }
        content.children.extend(legend.map(|(legend, _)| legend));
        let gap = &self.style(id).flex.row_gap.0;
        let hangs = has_items && !matches!(gap, None | Some(Length::Px(_)))
            || content.children.iter().any(|child| self.hangs(id, child));
        let has_across = content.children.iter().any(|child| child.layout.has_across || Flow::of(self.style(child.id)).is_across(inner.flow));
        let border = inner.flow.sides(frame.border);
        let room = (
            Axes::new(border.inline_start, border.block_start),
            Axes::new(inline - border.inline(), block - border.block()),
        );
        let waiting = self.place_waiting(Some(id), inner.flow, room, content.waiting, &mut content.children);
        let layout = Layout {
            size,
            baselines: content.baselines,
            tracks: content.tracks,
            // How far items reach is seen from where they stand, because they can run in reverse.
            reach: edge.block_start + if has_items { 0.0 } else { taken + shift + flowing },
            lines: (self.boxes.boxes[id].kind == Kind::Lines).then(|| Axes::new(content.wide, content.deep + shift)),
            hangs,
            has_across,
            natural: asked,
            children: content.children,
            waiting,
            border: frame.border,
            padding: frame.padding,
            text: None,
        };
        Flowed { layout: Rc::new(layout), rise, is_through, open }
    }

    /// Puts the legend of a fieldset in the middle of its upper border, and says how much lower the content starts because of it.
    fn on_border(&mut self, id: BoxId, inner: &Inner, border: f32) -> (Placed, f32) {
        let space = Space {
            available: Axes::new(Available::Length(inner.inline), Available::Max),
            forced: Axes::default(),
            stretch: Axes::default(),
            is_loose: false,
            is_by_ratio: false,
            whole: None,
            shift: 0.0,
            basis: Axes::new(Some(inner.inline), None),
            parent: inner.flow.mode,
        };
        let layout = self.lay(id, &space.turned(Flow::of(self.style(id)).is_across(inner.flow)));
        let margin = inner.flow.sides(Flow::of(self.style(id)).edges(self.frame(id, &space).margin));
        let size = layout.size.turned(Flow::of(self.style(id)).is_across(inner.flow));
        let (mut inline, margin) = self.across(id, None, inner, size.inline, margin, Align::NORMAL);
        let l = &self.style(id).layout;
        if ![&l.margin_left, &l.margin_right].into_iter().any(|margin| *margin == properties::Auto::Auto) {
            // It takes the place that its own text-align says.
            let free = (inner.inline - size.inline - margin.inline()).max(0.0);
            inline += match self.style(id).text.text_align {
                TextAlign::Center => snap(free as f64 / 2.0),
                TextAlign::Left if inner.flow.is_rtl => free,
                TextAlign::Right if !inner.flow.is_rtl => free,
                TextAlign::End => free,
                _ => 0.0,
            };
        }
        let top = snap((border - size.block).max(0.0) as f64 / 2.0);
        let taken = (top + size.block + margin.block_end - border).max(0.0);
        (Placed { id, offset: Axes::new(inline, top), moved: Axes::default(), margin: [0.0; 4], layout }, taken)
    }

    /// Puts the marker of a list item beside its first line. If the marker reaches higher up, what holds the line goes down.
    fn with_marker(&mut self, id: BoxId, marker: BoxId, inner: &Inner, mut content: Content) -> Content {
        let space = Space {
            available: Axes::new(Available::Max, Available::Max),
            forced: Axes::default(),
            stretch: Axes::default(),
            is_loose: false,
            is_by_ratio: false,
            whole: None,
            shift: 0.0,
            basis: Axes::default(),
            parent: inner.flow.mode,
        };
        let layout = self.lay(marker, &space);
        let gap = self.frame(marker, &space).margin.inline_end;
        let own = layout.baselines[0].unwrap_or(0.0);
        let baselines = content.children.iter().enumerate().map(|(i, child)| {
            let is_flowing = !is_out_of_flow(self.style(child.id)) ;
            let is_across = Flow::of(self.style(child.id)).is_across(inner.flow);
            (i, child.offset.block - child.moved.block + child.layout.baselines[0].filter(|_| is_flowing && !is_across).unwrap_or(f32::NAN))
        });
        // In a box of lines the lines have the baseline, and else the first child that has one.
        let (first, line) = match self.boxes.boxes[id].kind {
            Kind::Lines => (None, content.baselines[0]),
            _ => baselines.into_iter().find(|(_, line)| !line.is_nan()).map_or((None, None), |(i, line)| (Some(i), Some(line))),
        };
        let top;
        if let Some(line) = line {
            // What counts is how far down the line is in the child, wherever that stands. A child that scrolls has none further down than its own edge.
            let child = first.map(|first| &content.children[first]);
            let own_line = child.and_then(|child| child.layout.baselines[0]).unwrap_or(line - inner.origin.block);
            let inside = child.filter(|child| scrolls(self.style(child.id))).map_or(own_line, |child| own_line.min(child.layout.size.turned(inner.flow.is_vertical()).block));
            let shift = (own - inside).max(0.0);
            top = line - inner.origin.block - own_line + inside + shift - own;
            if shift > 0.0 {
                content.children[first.unwrap_or(0)..].iter_mut().for_each(|child| child.offset.block += shift);
                content.waiting.iter_mut().for_each(|waiting| waiting.offset.block += shift);
                content.baselines = content.baselines.map(|line| line.map(|line| line + shift));
                content.block += shift;
                content.deep += shift;
            }
        } else {
            // Chromium lets no height go below that of the marker here, which stands at the very top.
            content.least = layout.size.block;
            top = -inner.origin.block;
        }
        // It keeps away from the border of the item and not from its padding, and from floats before its line.
        // Floats from the other end that leave no room do not push it out.
        let offset = Axes::new(content.start.max(0.0) - gap - layout.size.inline, inner.origin.block + top);
        content.children.push(Placed { id: marker, offset, moved: Axes::default(), margin: [0.0; 4], layout });
        content
    }

    /// Whether a box has to be laid out again once its height is settled, because this child takes a size from that height.
    fn hangs(&self, around: BoxId, child: &Placed) -> bool {
        let style = self.style(around);
        let is_flex = matches!(self.boxes.boxes[around].kind, Kind::Flex | Kind::Grid);
        let is_across = Flow::of(self.style(child.id)).is_across(Flow::of(style));
        // A relative box can be moved by a part of that height.
        let moved_in = |height: f32| moved(self.style(child.id), Flow::of(style), Axes::new(None, Some(height))).block;
        let is_moved = moved_in(0.0) != moved_in(100.0);
        is_moved
            || (is_flex || !is_across) && self.is_part(around, child)
            // Chromium sees only that such a child is a part of something along its own height.
            || !is_flex && is_across && asked(self.style(child.id)).block.into_iter().any(is_percentage)
            || is_flex && (child.layout.hangs || self.has_ratio(child.id) || self.is_full(Flow::of(style), child))
    }

    /// Whether the style of a child asks for all of the height of its parent.
    fn is_full(&self, around: Flow, child: &Placed) -> bool {
        let style = self.style(child.id);
        asked(style).turned(Flow::of(style).is_across(around)).block.contains(&&Size::Stretch)
    }

    /// Whether the style of a child asks for a part of the height of its parent.
    pub fn is_part(&self, around: BoxId, child: &Placed) -> bool {
        let style = self.style(child.id);
        let flow = Flow::of(self.style(around));
        self.is_column(around) && is_percentage(&style.flex.flex_basis)
            || asked(style).turned(Flow::of(style).is_across(flow)).block.into_iter().any(is_percentage)
    }

    /// How far align-content moves the whole content down, if this much is free below it.
    fn content_shift(&self, id: BoxId, space: &Space, free: f32) -> f32 {
        use AlignWord::*;
        let align = self.style(id).flex.align_content;
        if self.style(id).layout.display == Display::TableCell && align.word == Normal {
            return match self.style(id).layout.vertical_align {
                _ if space.forced.block.is_none() => 0.0,
                VerticalAlign::Top => 0.0,
                VerticalAlign::Middle => Edge::Center.along(free.max(0.0)),
                VerticalAlign::Bottom => free.max(0.0),
                _ => space.shift,
            };
        }
        let edge = match align.word {
            Center | SpaceAround | SpaceEvenly => Edge::Center,
            End | FlowEnd => Edge::End,
            _ => return 0.0,
        };
        if free < 0.0 && align.is_safe != Some(false) { 0.0 } else { edge.along(free) }
    }

    /// What justify-self says of a block, or justify-items of the box around it.
    fn justified(&self, id: BoxId, around: Option<&Computed>) -> Align {
        let own = self.style(id).flex.justify_self;
        let align =
            if own.word == AlignWord::Auto { around.map_or(Align::NORMAL, |around| around.flex.justify_items) } else { own };
        // Blocks share no baseline along their lines, so Chromium leaves them at the start.
        if align.word == AlignWord::LastBaseline { Align { word: AlignWord::Baseline, ..align } } else { align }
    }

    /// Where an absolute box would stand among the blocks, from the start of the lines. The room is what floats leave of a line there: its start and
    /// its length.
    fn static_place(&self, id: BoxId, around: Option<&Computed>, inner: &Inner, room: (f32, f32)) -> (f32, Axes<Edge>) {
        let style = self.style(id);
        let own = Flow::of(style);
        if !is_inline_level(style.layout.own_display) {
            let across = edge(style.flex.align_self.word, inner.flow, own, false).unwrap_or_default();
            let along = edge(self.justified(id, around).word, inner.flow, own, true).unwrap_or_default();
            return (along.along(inner.inline), Axes::new(along, across));
        }
        // What was inline before it became absolute stands where a line would start.
        let edge = match around.map_or(TextAlign::Start, |around| around.text.text_align) {
            TextAlign::Center | TextAlign::WebkitCenter => Edge::Center,
            TextAlign::End => Edge::End,
            TextAlign::Left | TextAlign::WebkitLeft => Edge::Start.flipped(inner.flow.is_rtl),
            TextAlign::Right | TextAlign::WebkitRight => Edge::End.flipped(inner.flow.is_rtl),
            _ => Edge::Start,
        };
        (room.0 + edge.along(room.1), Axes::default())
    }

    /// Blocks one below the other. The box around them is None for the window.
    pub fn blocks(
        &mut self,
        children: &[BoxId],
        around: Option<BoxId>,
        inner: &Inner,
        open: Option<Margins>,
    ) -> Content {
        let boxes = self.boxes;
        let around_style = around.map(|id| &*boxes.boxes[id].style);
        let is_page_edge = self.quirks && around.is_some_and(|id| self.drops_usual(id));
        let mut out = Content {
            rise: if open.is_some() { None } else { Some(0.0) },
            open: Margins {
                is_page_edge: is_page_edge || open.is_some_and(|open| open.is_page_edge),
                ..open.unwrap_or_default()
            },
            ..Content::default()
        };
        // Where the content starts in the formatting context, once no open margin can move it.
        let content_top = |out: &Content| match out.rise {
            Some(rise) if open.is_some() => inner.at.top + inner.at.margins.unwrap_or(rise),
            _ => inner.at.top,
        };
        for &id in children {
            if self.is_over() {
                break;
            }
            let start = inner.origin.block + out.block;
            if self.style(id).layout.float != properties::Float::None && !is_away(self.style(id)) {
                let loose = self.loose(id, inner);
                let content = content_top(&out) + if out.rise.is_none() { self.guess(out.open, inner.at.margins) } else { 0.0 };
                let gap = if out.rise.is_some() { out.open.sum() } else { 0.0 };
                let mut floats = std::mem::take(&mut self.floats);
                let place = self.settle(&loose, &mut floats, content + out.block + gap, inner);
                self.floats = floats;
                self.hang(loose, place, content, inner, &mut out);
                continue;
            }
            if is_away(self.style(id)) {
                let gap = if out.rise.is_some() { out.open.sum() } else { 0.0 };
                let mut room = (0.0, inner.inline);
                if self.floats.count() > 0 && is_inline_level(self.style(id).layout.own_display) {
                    let content = content_top(&out) + if out.rise.is_none() { self.guess(out.open, inner.at.margins) } else { 0.0 };
                    let (first, last) = inner.ends();
                    let (left, right) = self.floats.sides(content + out.block + gap, 0.0, (first, last));
                    room = (if inner.flow.is_rtl { last - right } else { left - first }, right - left);
                }
                let (at, edge) = self.static_place(id, around_style, inner, room);
                let offset = Axes::new(inner.origin.inline + at, start + gap);
                out.waiting.push(Waiting { id, offset, edge, area: None, is_in_column: false });
                continue;
            }
            let own = Flow::of(self.style(id));
            let is_across = own.is_across(inner.flow);
            let mut space = self.space_in(inner, is_across);
            let frame = self.frame(id, &space);
            let margin = inner.flow.sides(own.edges(frame.margin));
            // A height of stretch passes over the margins that could stick out of the parent.
            let height = if is_across { &mut space.available.inline } else { &mut space.available.block };
            if let Available::Length(room) = height {
                *room += if inner.joins.0 { margin.block_start } else { 0.0 };
                *room += if inner.joins.1 { margin.block_end } else { 0.0 };
            }
            let usual = if self.quirks { inner.flow.sides(self.usual_margins(id)) } else { Default::default() };
            let open = match () {
                _ if usual.block_start => out.open.and_usual(margin.block_start),
                _ => out.open.and(margin.block_start),
            };
            let justified = self.justified(id, around_style);
            let is_told = justified.word == AlignWord::Stretch && !is_out_of_flow(self.style(id));
            let fills = matches!(justified.word, AlignWord::Normal | AlignWord::Auto) && !self.shrinks(id);
            // Only the word stretches a box whose lines run across.
            space.stretch = Axes::new(!is_across && (is_told || fills), is_across && is_told);
            // The word also counts more than a ratio and the height that is given.
            space.stretch.block |= is_told && *asked(self.style(id)).block[0] != Size::Auto;
            let is_context = self.starts_context(id, around_style);
            let clears = clears(self.style(id), inner.flow);
            // Where the box starts in the formatting context, if floats have a say in it, and what they leave of the lines around it.
            let (mut top, mut room, mut done) = (None, *inner, None);
            if self.floats.count() > 0 && (is_context || clears != [false; 2]) {
                let wanted = match out.rise {
                    None => inner.at.top + inner.at.margins.unwrap_or(open.sum()),
                    Some(_) => content_top(&out) + out.block + open.sum(),
                };
                let cleared = self.floats.cleared(clears);
                // Floats that would move down together with this box by its margin are not passed that way, so that margin does not count.
                let tied = self.floats.guessed.map(|(least, _)| inner.at.top + least);
                let tied = tied.filter(|tied| out.rise.is_none() && inner.at.margins.is_none() && self.floats.cleared_since(clears) >= *tied);
                let mut wanted = tied.map_or(wanted, |tied| wanted.min(tied));
                // Neither does its margin count if the box does not fit beside such floats, and goes below them.
                let moving = self.floats.moving().filter(|_| is_context && tied.is_none() && out.rise.is_none() && inner.at.margins.is_none());
                let is_apart = moving.is_some_and(|margins| {
                    let start = inner.at.top + margins;
                    open.sum() != out.open.sum() && self.floats.first(self.floats.first).end() <= start && self.beside(id, inner, &space, margin, start).0 > start
                });
                if is_apart {
                    wanted = inner.at.top + out.open.sum();
                }
                let least = wanted.max(cleared);
                if is_context && (is_apart || self.floats.end() > least) {
                    let (at, layout);
                    (at, room, layout) = self.beside(id, inner, &space, margin, least);
                    (top, done) = (Some(at).filter(|at| is_apart || *at > wanted), Some(layout));
                } else if cleared > wanted || tied.is_some() {
                    top = Some(cleared);
                }
            }
            let cleared = self.floats.cleared(clears);
            if cleared.is_finite() && !is_context && out.rise.is_some() {
                // The margins of what is in it have a say in where it would stand, and only its layout tells.
                let (count, has_marker) = (self.floats.count(), self.floats.has_marker);
                let width = self.inline_size(id, &space, &frame);
                let at = At { left: inner.at.left, top: content_top(&out) + out.block, margins: None };
                let rise = self.flowed(id, &space, &frame, width, open, at, true).rise;
                self.floats.truncate(count);
                self.floats.has_marker = has_marker;
                top = (at.top + rise <= cleared).then_some(cleared);
            }
            if let Some(least) = self.floats.cleared.filter(|_| !is_context && top.is_none()) {
                let above = if out.rise.is_none() { inner.at.top } else { content_top(&out) + out.block };
                // What starts right at the edge stands where it does, whatever its margins.
                let margins = inner.at.margins.filter(|_| out.rise.is_none() && above <= least);
                top = (above + margins.unwrap_or(open.sum()) < least).then_some(least);
            }
            if top.is_some() {
                // The margins above it end here.
                out.rise.get_or_insert(out.open.sum());
            } else if self.floats.count() > 0 && (is_context || clears != [false; 2]) && out.rise.is_none() {
                self.guess(open, inner.at.margins);
            }
            let content = content_top(&out);
            let own_margin = Margins { is_page_edge: open.is_page_edge, ..Margins::default() };
            let own_margin = if usual.block_start { own_margin.and_usual(margin.block_start) } else { own_margin.and(margin.block_start) };
            let flowed;
            let (inline, margin) = if is_context {
                let layout = done.unwrap_or_else(|| self.lay(id, &space));
                let place = self.across(id, around_style, &room, layout.size.turned(is_across).inline, margin, justified);
                flowed = Flowed { layout, rise: open.sum(), is_through: false, open: Margins::default().and(margin.block_end) };
                place
            } else {
                let width = self.inline_size(id, &space, &frame);
                let (inline, margin) = self.across(id, around_style, inner, width, margin, justified);
                let (first, last) = inner.ends();
                let way = inline - inner.origin.inline;
                let left = if inner.flow.is_rtl { last - way - width } else { first + way };
                let (open, at) = match (top, out.rise) {
                    (Some(top), _) => (own_margin, At { left, top, margins: Some(0.0) }),
                    (_, None) => (open, At { left, ..inner.at }),
                    _ => (open, At { left, top: content + out.block, margins: None }),
                };
                let before = self.floats.cleared;
                self.floats.cleared = before.into_iter().chain(cleared.is_finite().then_some(cleared)).reduce(f32::max);
                flowed = self.flowed(id, &space, &frame, width, open, at, out.rise.is_some());
                self.floats.cleared = before;
                (inline, margin)
            };
            let size = flowed.layout.size.turned(is_across);
            let mut moved = moved(self.style(id), inner.flow, Axes::new(Some(inner.inline), inner.basis));
            for &around in &boxes.boxes[id].inside {
                let basis = Axes::new(Some(inner.inline), inner.basis);
                moved = moved.plus(super::position::moved(self.style(around), inner.flow, basis));
            }
            // How far down it starts in the content.
            let down = match top {
                Some(top) => top - content,
                None if out.rise.is_none() => out.block,
                None => out.block + flowed.rise,
            };
            let place = Axes::new(inline, inner.origin.block + down);
            let offset = place.plus(moved);
            if !flowed.is_through {
                out.rise.get_or_insert(flowed.rise);
                out.block = down + size.block;
            } else if top.is_some() {
                // What comes next still collapses with its margins, which start above it.
                out.block = down - flowed.open.sum();
            }
            out.open = Margins { is_held: flowed.open.is_held || flowed.is_through && top.is_some(), ..flowed.open };
            if !is_across {
                let lowest = if scrolls(self.style(id)) { size.block } else { f32::INFINITY };
                let [first, last, mut of_block] = flowed.layout.baselines.map(|line| line.map(|line| place.block + line.min(lowest)));
                if boxes.boxes[id].kind == Kind::Table {
                    // In a line the lines in a table are none of the box around.
                    of_block = None;
                }
                if scrolls(self.style(id)) {
                    // In a line what scrolls stands on its lower edge.
                    of_block = Some(place.block + size.block + margin.block_end);
                }
                out.baselines = [out.baselines[0].or(first), last.or(out.baselines[1]), of_block.or(out.baselines[2])];
            }
            let layout = flowed.layout;
            out.waiting.extend(layout.waiting.iter().map(|w| w.lifted(own, layout.size, offset, inner.flow)));
            out.children.push(Placed { id, offset, moved, margin: inner.flow.edges(margin), layout });
        }
        out
    }

    /// What the open margins come to. If that is not known yet, whoever knows it later has to compare it with this.
    pub fn guess(&mut self, open: Margins, known: Option<f32>) -> f32 {
        known.unwrap_or_else(|| {
            self.floats.guess(open.sum());
            open.sum()
        })
    }

    /// A block in the flow of its parent. The place of a float in it hangs on margins that may come after it. Where a new row of open margins
    /// starts, all is known at the end, and if a float was placed by a wrong guess the block is laid out once more.
    #[allow(clippy::too_many_arguments)]
    fn flowed(&mut self, id: BoxId, space: &Space, frame: &Frame, width: f32, open: Margins, at: At, is_first: bool) -> Flowed {
        let (before, first, count) = (self.floats.guessed, self.floats.first, self.floats.count());
        if is_first {
            (self.floats.guessed, self.floats.first) = (None, count);
        }
        let has_marker = self.floats.has_marker;
        let mut flowed = self.boxed(id, space, frame, width, Some((open, at)));
        if is_first {
            let right = (flowed.rise, flowed.rise);
            if at.margins.is_none() && self.floats.guessed.is_some_and(|guessed| guessed != right) {
                self.floats.truncate(count);
                self.floats.has_marker = has_marker;
                flowed = self.boxed(id, space, frame, width, Some((open, At { margins: Some(flowed.rise), ..at })));
            }
            (self.floats.guessed, self.floats.first) = (before, first);
        }
        flowed
    }

    /// Lays out a box that starts a formatting context in the first room between floats that it fits in, from this height on. The margins may
    /// lie below the floats. Gives the height, and the box around as if it had only that room.
    fn beside(&mut self, id: BoxId, inner: &Inner, space: &Space, margin: super::geometry::Sides<f32>, top: f32) -> (f32, Inner, Rc<Layout>) {
        let is_across = Flow::of(self.style(id)).is_across(inner.flow);
        let ends = inner.ends();
        let (before, after) =
            if inner.flow.is_rtl { (margin.inline_end, margin.inline_start) } else { (margin.inline_start, margin.inline_end) };
        let (mut top, mut height) = (top, 0.0);
        loop {
            let (left, right) = self.floats.sides(top, height, ends);
            let is_free = (left, right) == ends;
            // Beside a float a negative margin makes nothing wider.
            let first = if is_free { left } else { left.max(ends.0 + before.max(0.0)) - before };
            let last = if is_free { right } else { right.min(ends.1 - after.max(0.0)) + after };
            let room = Inner { inline: last - first, at: At { left: first, ..inner.at }, ..*inner };
            let mut own = *space;
            *(if is_across { &mut own.available.block } else { &mut own.available.inline }) = Available::Length(room.inline);
            let layout = self.lay(id, &own);
            let size = layout.size.turned(is_across);
            // The margin behind it may reach under a float.
            let inside = if inner.flow.is_rtl { last - after - left } else { right - first - before };
            if !is_free && (size.inline > inside || inside < 0.0 || self.floats.is_lost(top, 0.0, ends))
                && let Some(below) = self.floats.below(top)
            {
                (top, height) = (below, 0.0);
                continue;
            }
            // A higher box may meet floats further down.
            if size.block > height && self.floats.sides(top, size.block, ends) != (left, right) {
                height = size.block;
                continue;
            }
            let shift = if inner.flow.is_rtl { ends.1 - last } else { first - ends.0 };
            let origin = Axes::new(inner.origin.inline + shift, inner.origin.block);
            return (top, Inner { origin, ..room }, layout);
        }
    }

    /// Which margins of an element the browser gives and a page start can do without.
    fn usual_margins(&self, id: BoxId) -> [bool; 4] {
        let is_firm = [n::HR, n::FIGURE, n::BODY].into_iter().any(|name| self.is_page_part(id, name));
        if is_firm { [false; 4] } else { self.style(id).layout.usual_margins }
    }

    fn drops_usual(&self, id: BoxId) -> bool {
        [n::BODY, n::TD, n::TH].into_iter().any(|name| self.is_page_part(id, name))
    }

    /// The space for a child of a box, in the axes of the child.
    pub fn space_in(&self, inner: &Inner, is_across: bool) -> Space {
        // Lines that run across have the most height there can be.
        let around = is_across.then(|| {
            let view = self.view_across(inner.flow);
            inner.most.map_or(view, |most| most.min(view))
        });
        Space {
            available: Axes::new(
                Available::Length(inner.inline),
                inner.block.and(inner.basis).or(around).map_or(Available::Max, Available::Length),
            ),
            forced: Axes::default(),
            stretch: Axes::default(),
            is_loose: false,
            is_by_ratio: false,
            whole: None,
            shift: 0.0,
            basis: Axes::new(Some(inner.inline), inner.basis.or(around)),
            parent: inner.flow.mode,
        }
        .turned(is_across)
    }

    /// Where a block stands between the two sides, and its margins with auto worked out.
    fn across(
        &self,
        id: BoxId,
        around: Option<&Computed>,
        inner: &Inner,
        width: f32,
        mut margin: super::geometry::Sides<f32>,
        justified: Align,
    ) -> (f32, super::geometry::Sides<f32>) {
        let l = &self.style(id).layout;
        let is_auto = |margin: &properties::Auto<_>| *margin == properties::Auto::Auto;
        let auto = inner.flow.sides([&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(is_auto));
        let free = inner.inline - width - margin.inline();
        let mut shift = 0.0;
        match (auto.inline_start, auto.inline_end) {
            (true, true) => {
                margin.inline_start = snap(free.max(0.0) as f64 / 2.0);
                margin.inline_end = free - margin.inline_start;
            }
            (true, false) => margin.inline_start = free.max(0.0),
            (false, true) => margin.inline_end = free,
            (false, false) if let Some(edge) = edge(justified.word, inner.flow, Flow::of(self.style(id)), true) => {
                shift = if free < 0.0 && justified.is_safe == Some(true) { 0.0 } else { edge.along(free) };
            }
            // The old attributes place the boxes too.
            (false, false) => {
                let free = free.max(0.0);
                let is_rtl = around.is_some_and(|style| style.text.direction == Direction::Rtl);
                shift = match around.map(|style| style.text.text_align) {
                    Some(TextAlign::WebkitCenter) => snap(free as f64 / 2.0),
                    Some(TextAlign::WebkitLeft) if is_rtl => free,
                    Some(TextAlign::WebkitRight) if !is_rtl => free,
                    _ => 0.0,
                }
            }
        }
        (inner.origin.inline + margin.inline_start + shift, margin)
    }

    /// Without a width of their own these are as wide as what is in them, not as what is around them.
    pub fn shrinks(&self, id: BoxId) -> bool {
        let boxed = &self.boxes.boxes[id];
        matches!(boxed.kind, Kind::Table | Kind::Replaced(_))
            || [n::BUTTON, n::INPUT, n::SELECT, n::TEXTAREA].into_iter().any(|name| self.is_page_part(id, name))
            || boxed.style.layout.float != properties::Float::None
    }

    /// Whether a block keeps the margins and floats in it to itself.
    pub fn starts_context(&self, id: BoxId, around: Option<&Computed>) -> bool {
        use Display::*;
        let boxed = &self.boxes.boxes[id];
        let style = &*boxed.style;
        let contains = |word| style.paint.contain.has(word);
        around.is_none()
            || !matches!(boxed.kind, Kind::Block | Kind::Lines)
            || !matches!(style.layout.display, Block | ListItem | BlockRuby | BlockMath)
            || is_out_of_flow(style)
            || style.layout.is_item
            || scrolls(style)
            || around.is_some_and(|around| around.text.writing_mode != style.text.writing_mode)
            || ["layout", "paint", "content", "strict"].into_iter().any(contains)
            || *style.layout.container_type.0 != *"normal"
            || style.flex.align_content.word != AlignWord::Normal
            || style.flex.column_count != properties::Auto::Auto
            || style.flex.column_width != properties::Auto::Auto
            || self.is_page_part(id, n::FIELDSET)
            || self.is_page_part(id, n::BUTTON)
    }
}

fn is_percentage(size: &Size) -> bool {
    matches!(size, Size::Length(Length::Percent(_) | Length::Calc(_)))
}
