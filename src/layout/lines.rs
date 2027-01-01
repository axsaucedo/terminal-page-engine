//! Lines: what fits on each, how high it is, and where everything on it stands.

use super::block::{Content as Flow_, Margins};
use super::floats::{Floats, Loose, Row, clears};
use super::geometry::{Axes, Flow, Sides};
use super::inline::{Content, Item, Part, gaps, hangs, is_tab, may_split, vanishes};
use super::position::{Waiting, moved};
use super::tree::{BoxId, Kind, is_inline_level};
use super::{Frame, Inner, Layout, Placed, Text, Work, scrolls};
use crate::parse::tree::Quirks;
use crate::style::properties::*;
use crate::style::values::{Color, Ink, snap};
use crate::text::breaks::is_joined;
use crate::text::font::Metrics;
use std::rc::Rc;

/// Above and below the baseline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Height {
    above: f32,
    below: f32,
}

impl Height {
    const NONE: Height = Height { above: f32::NEG_INFINITY, below: f32::NEG_INFINITY };

    fn sum(self) -> f32 {
        if self == Height::NONE { 0.0 } else { self.above + self.below }
    }

    fn and(self, other: Height) -> Height {
        Height { above: self.above.max(other.above), below: self.below.max(other.below) }
    }

    fn down(self, by: f32) -> Height {
        Height { above: self.above - by, below: self.below + by }
    }
}

/// Where the next line starts: the item, and the character in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    item: usize,
    at: usize,
}

/// An item or a piece of one on a line.
#[derive(Clone, Copy, Debug)]
struct Piece {
    item: usize,
    from: usize,
    to: usize,
    width: f32,
}

#[derive(Debug, Default)]
struct Line {
    pieces: Vec<Piece>,
    next: Place,
    /// It ends because of a break in the text, or because nothing is left.
    is_ended: bool,
    /// All that is on it, without the spaces at the end.
    width: f32,
    /// A soft hyphen shows at the end.
    has_hyphen: bool,
}

/// A place where the line may end, with what was on the line up to there.
#[derive(Clone, Copy)]
struct Stop {
    pieces: usize,
    /// The end of the last piece of text.
    to: usize,
    next: Place,
    is_hyphen: bool,
}

/// What a line may need of each item: how wide it is, and for a box in the line what it became.
struct Measured {
    widths: Vec<f32>,
    boxes: Vec<Option<(Rc<Layout>, Frame)>>,
    loose: Vec<Option<Loose>>,
}

/// The floats around the line that is being made.
struct Beside<'a> {
    floats: Floats,
    loose: &'a [Option<Loose>],
    inner: &'a Inner,
    top: f32,
    /// How high the line is, once that is known.
    height: f32,
    /// What the floats leave of it.
    ends: (f32, f32),
    /// The floats of these lines that have a place: the item, its left end and top, and how many floats there were before it.
    placed: Vec<(usize, (f32, f32), usize)>,
    /// Those that did not fit on the line. They come below it.
    pending: Vec<usize>,
    /// The first in placed that met the line behind something else on it.
    own: Option<usize>,
}

impl Beside<'_> {
    fn place(&mut self, work: &Work, item: usize, top: f32) {
        let Some(loose) = &self.loose[item] else { return };
        let count = self.floats.count();
        let at = work.settle(loose, &mut self.floats, top, self.inner);
        self.placed.push((item, at, count));
    }

    /// Meets a float on the line. Gives the new room if it stands beside the line.
    fn meet(&mut self, work: &Work, item: usize, is_inside: bool, fits: impl Fn(f32) -> bool) -> Option<f32> {
        let loose = self.loose[item].as_ref().filter(|_| !self.placed.iter().any(|(placed, ..)| *placed == item))?;
        // Neither does one stand beside the line that has to clear others further down, unless it comes before all else.
        let is_low = self.floats.cleared(clears(work.style(loose.id), self.inner.flow)) > self.top;
        if !self.pending.is_empty() || is_low && is_inside || !fits(loose.size.inline) {
            self.pending.push(item);
            return None;
        }
        if is_inside {
            self.own = self.own.or(Some(self.placed.len()));
        }
        self.place(work, item, self.top);
        self.ends = self.floats.sides(self.top, self.height, self.inner.ends());
        Some(self.ends.1 - self.ends.0)
    }

    /// Takes back the floats that the line does not reach after all. Those right at its end stay.
    fn end(&mut self, line: &mut Line, content: &Content) {
        while self.placed.iter().any(|(item, ..)| *item == line.next.item) {
            let item = line.next.item + 1;
            line.next = Place { item, at: content.items.get(item).map_or(content.text.len(), |item| item.from) };
        }
        self.pending.retain(|item| *item < line.next.item);
        if let Some(first) = self.placed.iter().position(|(item, ..)| *item >= line.next.item) {
            self.floats.truncate(self.placed[first].2);
            self.placed.truncate(first);
            self.own = self.own.filter(|own| *own < first);
            self.ends = self.floats.sides(self.top, self.height, self.inner.ends());
        }
    }
}

/// A piece at its place in the line, which is not that in the text where some of it runs the other way.
#[derive(Clone, Copy, Debug)]
struct Laid {
    piece: Piece,
    part: Part,
    id: BoxId,
    /// For the start and the end of an inline box, whether its edge shows here.
    has_edge: bool,
    is_back: bool,
}

/// An inline box, or the part of it that is on this line. The first one of a line is the box around all lines.
struct Node {
    id: BoxId,
    parent: usize,
    from: f32,
    to: f32,
    metrics: Metrics,
    /// Its own line-height around its own baseline.
    strut: Height,
    /// All that counts for the height of the line in it, around its own baseline.
    reach: Height,
    /// How far its baseline is below that of its parent.
    shift: f32,
    /// How far position: relative moves it, with all that is around it.
    moved: Axes<f32>,
    /// The baseline, from the top of the line.
    base: f32,
    frame: Frame,
    has_text: bool,
    /// It goes on over the line, and only the space that folds at its end is in it. Chromium leaves it on the baseline.
    is_plain: bool,
    /// Only its end is on this line, with nothing before it. Chromium has no piece of it here.
    is_gone: bool,
}

/// Something without boxes of its own on the line: text, or a box from Measured.
struct Leaf {
    /// The end of a line that has no height, on an old page.
    is_bare: bool,
    node: usize,
    laid: Laid,
    from: f32,
    width: f32,
    gap: f32,
    height: Height,
    shift: f32,
    /// It stands at the top of the line, or at the bottom.
    edge: Option<bool>,
}

impl Work<'_> {
    /// The edges of an inline box, or of a piece of it, which has none where another piece goes on.
    /// Its sides are those of the line, also where the box itself runs the other way.
    fn inline_frame(&self, id: BoxId, space: &super::Space, flow: Flow) -> Frame {
        let mut frame = self.frame(id, space);
        let own = Flow::of(self.style(id));
        (frame.margin, frame.edge) = (flow.sides(own.edges(frame.margin)), flow.sides(own.edges(frame.edge)));
        let [mut start, mut end] = self.boxes.boxes[id].is_cut;
        if own.against(flow).inline {
            (start, end) = (end, start);
        }
        if start {
            (frame.margin.inline_start, frame.edge.inline_start) = (0.0, 0.0);
        }
        if end {
            (frame.margin.inline_end, frame.edge.inline_end) = (0.0, 0.0);
        }
        frame
    }

    /// The letters of a box, measured once.
    pub fn inline(&self, id: BoxId) -> Rc<Content> {
        if let Some(known) = self.boxes.inline.borrow().get(&id) {
            return known.clone();
        }
        let new = Rc::new(Content::measured(self.tree, self.boxes, id, &self.fonts));
        self.boxes.inline.borrow_mut().insert(id, new.clone());
        new
    }

    pub fn lines(&mut self, id: BoxId, inner: &Inner, open: Option<Margins>) -> Flow_ {
        let content = self.inline(id);
        let boxes = self.boxes;
        let style = &*boxes.boxes[id].style;
        let measured = self.measure(&content, inner);
        let mut out = Flow_::default();
        let (mut place, mut top, mut is_first, mut count) = (Place::default(), 0.0f32, true, 0);
        // The inline boxes that go on from the line before.
        let mut around: Vec<BoxId> = Vec::new();
        let mut clamped = None;
        let balance = style.text.text_wrap_style == TextWrapStyle::Balance && style.text.text_wrap_mode == TextWrapMode::Wrap;
        let narrow = if balance { self.balanced(id, &content, &measured.widths, inner.inline) } else { None };
        // Where the content starts in the formatting context, which only floats have to know.
        let has_floats = self.floats.count() > 0 || measured.loose.iter().any(Option::is_some);
        let base = match open {
            Some(open) if has_floats => inner.at.top + self.guess(open, inner.at.margins),
            _ => inner.at.top,
        };
        let ends = inner.ends();
        let mut beside = Beside { floats: std::mem::take(&mut self.floats), loose: &measured.loose, inner, top: base, height: 0.0, ends, placed: Vec::new(), pending: Vec::new(), own: None };
        loop {
            let indent = indent(style, inner.inline, is_first);
            let first = beside.placed.len();
            (beside.height, beside.own) = (0.0, None);
            // The floats that keep their place when the line is laid out once more.
            let mut kept = (first, beside.floats.count());
            let (line, height) = loop {
                beside.top = base + top;
                beside.ends = beside.floats.sides(beside.top, beside.height, ends);
                let room = beside.ends.1 - beside.ends.0;
                let mut line = self.next_line(&content, &measured.widths, place, indent, narrow.unwrap_or(room).min(room), false, Some(&mut beside));
                beside.end(&mut line, &content);
                let (left, right) = beside.ends;
                let room = right - left;
                // Where not even one word fits, the line goes down to where the floats leave more room.
                // Empty inline boxes at the end do not count, but the marker of an item beside the line makes it one that is not empty.
                let counts = |piece: &Piece| {
                    let item = &content.items[piece.item];
                    match item.part {
                        // The end of a box that started on a line before counts.
                        Part::Close if !line.pieces.iter().any(|piece| content.items[piece.item].part == Part::Open && content.items[piece.item].id == item.id) => true,
                        Part::Open | Part::Close => boxes.boxes[item.id].is_cut != [false; 2],
                        Part::Float | Part::Away => false,
                        Part::Text => piece.from < piece.to,
                        _ => true,
                    }
                };
                let has_marker = beside.floats.has_marker;
                let last = if has_marker { line.pieces.len() } else { line.pieces.iter().rposition(counts).map_or(0, |last| last + 1) };
                let is_opened = |piece: &&Piece| content.items[piece.item].part == Part::Open;
                let empty: f32 = line.pieces[last..].iter().skip_while(|piece| last > 0 && !is_opened(piece)).map(|piece| piece.width).sum();
                let mut is_long = line.width - empty + indent > room + 1.0 / 64.0 && ends.0 < ends.1 && last > 0 && beside.ends != ends;
                // A line goes below the floats that were there before it, and takes its own along.
                if let Some((own, count)) = beside.own.filter(|_| is_long).map(|own| (own, beside.placed[own].2)) {
                    let before = beside.floats.first(count);
                    is_long = before.sides(beside.top, beside.height, ends) != ends;
                    if is_long {
                        beside.floats.truncate(count);
                        beside.placed.truncate(own);
                        beside.own = None;
                    }
                }
                if (is_long || beside.floats.is_lost(beside.top, beside.height, ends))
                    && let Some(below) = beside.floats.below(beside.top)
                {
                    (top, beside.height) = (below - base, 0.0);
                    beside.pending.clear();
                    // The line went down because of them, so they don't come along.
                    kept = (beside.placed.len(), beside.floats.count());
                    continue;
                }
                let start = if inner.flow.is_rtl { ends.1 - right } else { left - ends.0 };
                if count == 0 {
                    // A float of its own that is wider than the item does not push the marker.
                    out.start = if start > inner.inline && beside.placed.len() > first { 0.0 } else { start };
                }
                let start = Axes::new(inner.origin.inline + start, inner.origin.block + top);
                let before = (out.children.len(), out.waiting.len(), out.baselines, around.clone());
                let height = self.put_line(id, &content, &measured, &line, (indent, room), start, inner, &mut around, &mut out);
                // A high line may meet floats that start further down.
                if let Some(height) = height.filter(|height| *height > beside.height)
                    && beside.floats.sides(beside.top, height, ends) != beside.ends
                {
                    out.children.truncate(before.0);
                    out.waiting.truncate(before.1);
                    (out.baselines, around) = (before.2, before.3);
                    beside.placed.truncate(kept.0);
                    beside.floats.truncate(kept.1);
                    beside.pending.clear();
                    beside.own = beside.own.filter(|own| *own < kept.0);
                    beside.height = height;
                    continue;
                }
                break (line, height);
            };
            place = line.next;
            let is_last = place.item >= content.items.len();
            if let Some(height) = height {
                top += height;
                count += 1;
                beside.floats.has_marker = false;
                is_first = style.text.text_indent.is_each_line && line.is_ended;
            }
            // Chromium takes these floats as they stand on the line, which is from its end in a line from the right.
            if inner.flow.is_rtl {
                beside.pending.reverse();
            }
            for item in std::mem::take(&mut beside.pending) {
                beside.place(self, item, base + top);
            }
            // In Chromium it clears nothing if a box ends on the line behind it.
            let ended = line.pieces.last().map(|piece| content.items[piece.item]);
            if let Some(ended) = ended.filter(|item| item.part == Part::Break) {
                top = top.max(beside.floats.cleared(clears(self.style(ended.id), inner.flow)) - base);
            }
            if clamped.is_none() && style.flex.line_clamp == Some(count) && is_clamped(style) {
                clamped = Some(top);
            }
            if is_last {
                break;
            }
        }
        for (item, at, _) in std::mem::take(&mut beside.placed) {
            if let Some(loose) = measured.loose[item].clone() {
                self.hang(loose, at, base, inner, &mut out);
            }
        }
        self.floats = beside.floats;
        let open = open.unwrap_or_default();
        if count == 0 {
            return Flow_ { open, ..out };
        }
        Flow_ { block: clamped.unwrap_or(top), rise: Some(open.sum()), ..out }
    }

    /// Lays out the boxes that stand in the lines, and adds up the edges of the inline boxes.
    fn measure(&mut self, content: &Content, inner: &Inner) -> Measured {
        let mut out = Measured { widths: Vec::new(), boxes: Vec::new(), loose: Vec::new() };
        for item in &content.items {
            let own = Flow::of(self.style(item.id));
            let is_across = own.is_across(inner.flow);
            let (mut width, mut layout) = (0.0, None);
            match item.part {
                Part::Open | Part::Close => {
                    let frame = self.inline_frame(item.id, &self.space_in(inner, is_across), inner.flow);
                    width = edge(&frame, item.part);
                }
                Part::Atomic => {
                    let space = self.space_in(inner, is_across);
                    let frame = self.frame(item.id, &space);
                    let done = self.lay(item.id, &space);
                    let margin = inner.flow.sides(own.edges(frame.margin));
                    width = done.size.turned(is_across).inline + margin.inline();
                    layout = Some((done, frame));
                }
                _ => {}
            }
            out.loose.push((item.part == Part::Float).then(|| self.loose(item.id, inner)));
            out.widths.push(width);
            out.boxes.push(layout);
        }
        out
    }

    /// How wide the content wants to be: without any break if it is the widest, else with every break.
    pub fn width_of_lines(&mut self, id: BoxId, block: [Option<f32>; 2], is_widest: bool) -> f32 {
        let content = self.inline(id);
        let boxes = self.boxes;
        let style = &*boxes.boxes[id].style;
        let flow = Flow::of(style);
        let mut widths = Vec::with_capacity(content.items.len());
        for item in &content.items {
            widths.push(match item.part {
                Part::Open | Part::Close => {
                    let space = super::Space {
                        available: Axes::new(super::Available::Max, super::Available::Max),
                        forced: Axes::default(),
                        basis: Axes::default(),
                        stretch: Axes::default(),
                        parent: flow.mode,
                        is_loose: false,
                        is_by_ratio: false,
                        whole: None,
                        shift: 0.0,
                    };
                    edge(&self.inline_frame(item.id, &space, flow), item.part)
                }
                Part::Atomic | Part::Float => self.outer_width(item.id, id, block, is_widest),
                _ => 0.0,
            });
        }
        // Floats stand beside the line that they are in, and have no width there.
        let floats: Vec<f32> = content.items.iter().zip(&mut widths).map(|(item, width)| if item.part == Part::Float { std::mem::take(width) } else { 0.0 }).collect();
        let (mut place, mut most, mut is_first) = (Place::default(), 0.0f32, true);
        while place.item < content.items.len() {
            let indent = indent(style, 0.0, is_first);
            let room = if is_widest { f32::INFINITY } else { 0.0 };
            let line = self.next_line(&content, &widths, place, indent, room, true, None);
            let mut row = Row::default();
            for item in place.item..line.next.item {
                if content.items[item].part == Part::Float {
                    let own = content.items[item].id;
                    row.add(floats[item], self.is_left(own, flow), clears(self.style(own), flow));
                    most = most.max(floats[item]);
                }
            }
            most = most.max(line.width + indent + if is_widest { row.most() } else { 0.0 });
            place = line.next;
            is_first = style.text.text_indent.is_each_line && line.is_ended;
        }
        most
    }

    /// The width in which all lines are about as long, if there are few enough.
    fn balanced(&self, id: BoxId, content: &Content, widths: &[f32], room: f32) -> Option<f32> {
        const MOST_LINES: usize = 10;
        let style = self.style(id);
        let count = |room: f32| {
            let (mut place, mut count) = (Place::default(), 0);
            while place.item < content.items.len() && count <= MOST_LINES {
                let line = self.next_line(content, widths, place, indent(style, room, count == 0), room, false, None);
                // A line that is too long is no better than another line.
                count += if line.width > room + 1.0 / 64.0 { MOST_LINES + 1 } else { 1 };
                place = line.next;
            }
            count
        };
        let wanted = count(room);
        if !(2..=MOST_LINES).contains(&wanted) {
            return None;
        }
        let (mut low, mut high) = (room / wanted as f32 / 2.0, room);
        while high - low >= 1.0 {
            let middle = (low + high) / 2.0;
            if count(middle) <= wanted { high = middle } else { low = middle }
        }
        Some(snap(high as f64))
    }

    /// The items that end inline boxes right after a break still stand on its line, and so do spaces before them that fold.
    fn after_closes(&self, content: &Content, pieces: &mut Vec<Piece>, mut index: usize, widths: &[f32]) -> Place {
        let items = &content.items;
        loop {
            let folds = |item: &&Item| {
                item.part == Part::Text && content.text[item.from..item.to].iter().all(|c| *c != '\n' && vanishes(*c, self.style(item.id)))
            };
            let folded = items[index..].iter().take_while(folds).count();
            if items.get(index + folded).is_none_or(|item| item.part != Part::Close) {
                return Place { item: index, at: items.get(index).map_or(0, |item| item.from) };
            }
            index += folded;
            pieces.push(Piece { item: index, from: items[index].from, to: items[index].from, width: widths[index] });
            index += 1;
        }
    }

    /// As much as fits into the room. If nothing fits, it is what comes before the first place where a line may end.
    #[allow(clippy::too_many_arguments)]
    fn next_line(&self, content: &Content, widths: &[f32], start: Place, indent: f32, room: f32, for_width: bool, mut beside: Option<&mut Beside>) -> Line {
        let Content { items, text, breaks, .. } = content;
        let mut line = Line { next: Place { item: items.len(), at: text.len() }, is_ended: true, ..Line::default() };
        let mut width = indent;
        // Chromium lets a line be this much too long.
        let mut room = room + 1.0 / 64.0;
        // A box that shows all its edges on every line has its start here too. Chromium keeps no room for its end.
        if content.has_clone {
            let is_open = |i: &usize| {
                let Item { part, id, .. } = items[*i];
                let is_closed = || items[*i..start.item].iter().any(|item| item.part == Part::Close && item.id == id);
                part == Part::Open && self.style(id).extra.box_decoration_break == DecorationBreak::Clone && !is_closed()
            };
            width += (0..start.item).filter(is_open).map(|open| widths[open]).sum::<f32>();
        }
        // After the last thing on the line, and after the last such place where the line may end.
        let (mut point, mut best): (Option<Stop>, Option<Stop>) = (None, None);
        let mut opened = 0usize;
        // The spaces at the end so far, and whether a box in the line is the last thing on it.
        let (mut tail, mut is_boxed) = (0.0, false);
        // Whether the last character lets a line end after it.
        let mut last_wraps = false;
        // The last place in or right after a text that may be split anywhere, and how far the line went without the starts of boxes behind that.
        let (mut split, mut filled): (Option<Stop>, f32) = (None, 0.0);
        // Behind closed boxes with nothing in them, before anything else on the line. Beside floats Chromium leaves those there though they do not fit.
        let mut empty: Option<Stop> = None;
        let mut index = start.item;
        while let Some(item) = items.get(index) {
            let boxed = &self.boxes.boxes[item.id];
            let from = item.from.max(start.at.min(item.to));
            line.pieces.push(Piece { item: index, from, to: from, width: widths[index] });
            let stop = |line: &Line, to: usize, next: Place| Stop { pieces: line.pieces.len(), to, next, is_hyphen: false };
            let whole = |line: &mut Line| line.pieces.iter_mut().last().into_iter().for_each(|piece| piece.to = item.to);
            let mut end = None;
            let is_beside = beside.as_ref().is_some_and(|beside| beside.ends != beside.inner.ends());
            if matches!(item.part, Part::Text | Part::Atomic | Part::Break) && from < item.to && width > room && is_beside && opened == 0 {
                end = empty;
            }
            match item.part {
                _ if end.is_some() => {}
                Part::Away => {}
                Part::Float => {
                    // It leaves room for the ends of the boxes around it that follow right away.
                    let mut ends = 0.0;
                    for (item, width) in items[index..].iter().zip(&widths[index..]) {
                        match item.part {
                            Part::Close => ends += width,
                            Part::Float | Part::Away => {}
                            Part::Text if item.from == item.to => {}
                            _ => break,
                        }
                    }
                    let fits = |float: f32| point.is_none() && width <= indent || width - tail + ends + float <= room;
                    if let Some(new) = beside.as_deref_mut().and_then(|beside| beside.meet(self, index, width > indent, fits)) {
                        room = new + 1.0 / 64.0;
                    }
                }
                Part::Open => {
                    width += widths[index];
                    opened += 1;
                }
                // A block follows in the inline box, whose start does not fit here any more.
                Part::Close if !for_width && boxed.is_cut[1] && opened > 0 && width > room && (is_boxed || tail > 0.0) => end = point,
                Part::Close => {
                    width += widths[index];
                    opened = opened.saturating_sub(1);
                    if point.is_none() && opened == 0 && !boxed.is_cut[0] {
                        empty = Some(stop(&line, item.to, Place { item: index + 1, at: item.to }));
                    }
                    // An empty inline box stays on the line of what is before it.
                    if opened == 0 && point.is_some() {
                        let next = Place { item: index + 1, at: item.to };
                        point = Some(Stop { is_hyphen: point.is_some_and(|p| p.is_hyphen), ..stop(&line, item.to, next) });
                    }
                    // Chromium looks at the end of an inline box only right after a text or a box in the line.
                    let before = items[start.item..index].iter().rfind(|item| item.part != Part::Close);
                    let is_after_text = before.is_some_and(|item| {
                        item.part == Part::Atomic || item.part == Part::Text && text[item.from..item.to].iter().any(|c| !hangs(*c, self.style(item.id)))
                    });
                    if width - tail > room && widths[index] > 0.0 && is_after_text {
                        if tail > 0.0 && breaks.get(item.to) == Some(&true) {
                            line.next = self.after_closes(content, &mut line.pieces, index + 1, widths);
                            line.is_ended = false;
                            break;
                        }
                        end = best;
                    }
                }
                Part::Atomic => {
                    if point.is_some() && breaks[item.from] {
                        best = point;
                    }
                    width += widths[index];
                    if width > room {
                        end = best.or(empty.filter(|_| is_beside));
                    }
                    whole(&mut line);
                    (opened, tail, is_boxed, last_wraps, filled) = (0, 0.0, true, true, width);
                    point = Some(stop(&line, item.to, Place { item: index + 1, at: item.to }));
                }
                // The start of a box before the break does not fit any more.
                Part::Break if width - tail > room && opened > 0 && last_wraps && (is_boxed || tail > 0.0) => end = point,
                // A float that waits for its place takes the break along.
                Part::Break if is_boxed && opened == 0 && filled - tail > room && beside.as_ref().is_some_and(|beside| !beside.pending.is_empty()) => end = point,
                Part::Break if width - tail > room && best.is_some() => end = if is_boxed { point } else { best },
                Part::Break => {
                    whole(&mut line);
                    line.next = self.after_closes(content, &mut line.pieces, index + 1, widths);
                    break;
                }
                Part::Chance => {
                    whole(&mut line);
                    opened = 0;
                    point = Some(stop(&line, item.to, Place { item: index + 1, at: item.to }));
                    best = point;
                }
                Part::Text => {
                    let style = &*boxed.style;
                    let is_split = may_split(style, for_width);
                    // A space that folds at the start of a line goes away, where one that was kept ended the line before.
                    let from = from + (point.is_none() && from < item.to && start.at > 0 && vanishes(text[from], style)) as usize;
                    if let Some(piece) = line.pieces.last_mut() {
                        (piece.from, piece.to) = (from, from);
                    }
                    // Between two texts of which one does not wrap, what is around both says whether a line may end there if nothing else fits.
                    let is_seam = |i: usize| !text[i].is_whitespace() && !matches!(text[i - 1], ' ' | '\t' | '\u{FFFC}') && !is_joined(text[i - 1], text[i]);
                    if point.is_some() && from > 0 && from == item.from && from < item.to && is_seam(from)
                        && (!last_wraps || style.text.text_wrap_mode == TextWrapMode::Nowrap)
                        && may_split(self.style(content.shared[from]), for_width)
                    {
                        split = point;
                    }
                    let before = width;
                    let (mut piece, mut reached) = ((from, before), before);
                    for i in from..item.to {
                        let c = text[i];
                        // The edges of an inline box, or a box, were too much already.
                        if i == from && width > room && !for_width && style.text.text_wrap_mode == TextWrapMode::Wrap {
                            end = match best {
                                _ if is_boxed && if opened > 0 { !vanishes(c, style) } else { !hangs(c, style) } => point,
                                _ if tail > 0.0 || !hangs(c, style) || is_boxed && opened == 0 => None,
                                None if opened > 0 && (is_boxed || !last_wraps || filled <= room) => point,
                                best => best,
                            };
                            if end.is_some() {
                                break;
                            }
                        }
                        if c == '\n' {
                            let last = line.pieces.len() - 1;
                            line.pieces[last].to = i + 1;
                            if i == from || !is_tab(text[i - 1]) {
                                line.pieces[last].width = content.width(piece.0, i);
                            }
                            line.next = if i + 1 == item.to {
                                self.after_closes(content, &mut line.pieces, index + 1, widths)
                            } else {
                                Place { item: index, at: i + 1 }
                            };
                            return self.finished(content, line, for_width && room < f32::INFINITY);
                        }
                        if point.is_some() && breaks[i] {
                            best = point;
                        }
                        let last = line.pieces.len() - 1;
                        if is_tab(c) {
                            // A tab is a piece of its own, because its width hangs on its place.
                            if piece.0 < i {
                                line.pieces.push(Piece { item: index, from: i, to: i, width: 0.0 });
                                piece = (i, width);
                            }
                            let last = line.pieces.len() - 1;
                            line.pieces[last].width = self.tab(style, width);
                            width += line.pieces[last].width;
                        } else {
                            if line.pieces[last].from < i && is_tab(text[i - 1]) {
                                line.pieces.push(Piece { item: index, from: i, to: i, width: 0.0 });
                                piece = (i, width);
                            }
                            width = piece.1 + content.width(piece.0, i + 1);
                        }
                        if width > room && !hangs(c, style) {
                            end = best;
                            let is_start = i == 0 || !is_joined(text[i - 1], c);
                            if end.is_none() && is_split && is_start && last_wraps {
                                end = point;
                            }
                            if end.is_none() && (!is_split || !last_wraps) {
                                end = split;
                            }
                            if end.is_none() && is_beside {
                                end = empty;
                            }
                            if end.is_some() {
                                break;
                            }
                        }
                        let last = line.pieces.len() - 1;
                        line.pieces[last].to = i + 1;
                        if !is_tab(c) {
                            line.pieces[last].width = width - piece.1;
                        }
                        let had = tail;
                        tail = if hangs(c, style) { had + width - reached } else { 0.0 };
                        (reached, is_boxed, filled) = (width, false, width - tail);
                        last_wraps = style.text.text_wrap_mode == TextWrapMode::Wrap;
                        let next = if i + 1 == item.to { Place { item: index + 1, at: i + 1 } } else { Place { item: index, at: i + 1 } };
                        let is_hyphen = c == '\u{AD}';
                        opened = 0;
                        // A hyphen has to fit too.
                        if !is_hyphen || width + self.hyphen(style) <= room || best.is_none() {
                            point = Some(Stop { is_hyphen, ..stop(&line, i + 1, next) });
                            split = if is_split { point } else { split };
                        }
                    }
                }
            }
            if let Some(end) = end {
                line.pieces.truncate(end.pieces);
                if let Some(last) = line.pieces.last_mut()
                    && items[last.item].part == Part::Text
                    && last.to != end.to
                {
                    last.to = end.to;
                    last.width = content.width(last.from, last.to);
                }
                (line.next, line.is_ended, line.has_hyphen) = (end.next, false, end.is_hyphen);
                break;
            }
            index += 1;
        }
        // Chromium does not look again at the letter before the last space of a text if that space does not fit.
        let total = indent + line.pieces.iter().map(|piece| piece.width).sum::<f32>();
        let is_last = |piece: &Piece| piece.to == items[piece.item].to && piece.to > piece.from + 1 && text[piece.to - 1] == ' ';
        let is_kept = total > room && line.pieces.iter().rev().find(|piece| piece.from < piece.to).is_some_and(is_last);
        let mut line = self.finished(content, line, for_width && room < f32::INFINITY);
        if is_kept && let Some(last) = line.pieces.iter_mut().rev().find(|piece| piece.from < piece.to) {
            let pair = content.moved_pair(last.to);
            (last.width, line.width) = (last.width + pair, line.width + pair);
        }
        line
    }

    /// Takes the spaces at the end away, and adds up what is left.
    fn finished(&self, content: &Content, mut line: Line, is_least: bool) -> Line {
        let (mut hanging, mut has_folded) = (0.0, false);
        for piece in line.pieces.iter_mut().rev() {
            let item = &content.items[piece.item];
            match item.part {
                Part::Open | Part::Close | Part::Away | Part::Float | Part::Chance => continue,
                Part::Text => {}
                Part::Break if piece.width == 0.0 => continue,
                _ => break,
            }
            let style = self.style(item.id);
            let old = piece.to;
            // The newline that ended the line has no width, and what is before it is at the end of the line too.
            let end = if piece.to > piece.from && content.text[piece.to - 1] == '\n' { piece.to - 1 } else { piece.to };
            let mut to = end;
            while to > piece.from && vanishes(content.text[to - 1], style) {
                to -= 1;
            }
            if to < end {
                (piece.to, piece.width) = (to, content.width(piece.from, to));
            }
            let kept = to;
            while to > piece.from && hangs(content.text[to - 1], style) {
                to -= 1;
            }
            // At the end of a text these spaces count, and before a line that goes on or for the least width they do not.
            has_folded |= kept < end;
            if to < kept && !has_folded && style.text.text_wrap_mode == TextWrapMode::Wrap && (is_least || !line.is_ended) {
                hanging += piece.width - if is_tab(content.text[piece.from]) { 0.0 } else { content.width(piece.from, to) };
            }
            if kept > piece.from || old == piece.from && piece.width > 0.0 {
                break;
            }
        }
        if line.has_hyphen
            && let Some(piece) = line.pieces.iter_mut().rev().find(|piece| content.items[piece.item].part == Part::Text)
        {
            piece.width += self.hyphen(self.style(content.items[piece.item].id));
        }
        line.width = line.pieces.iter().map(|piece| piece.width).sum::<f32>() - hanging;
        line
    }

    fn hyphen(&self, style: &Computed) -> f32 {
        let faces = self.fonts.faces(&style.font);
        let c = if faces.first().is_some_and(|face| face.has('\u{2010}')) { '\u{2010}' } else { '-' };
        let shaped = crate::text::shape::shape(&self.fonts, &[c], style, None);
        ((shaped.widths[0] * 64.0).ceil() / 64.0) as f32
    }

    /// From a place on the line to the next stop of the tabs.
    fn tab(&self, style: &Computed, at: f32) -> f32 {
        let space = crate::text::shape::shape(&self.fonts, &[' '], style, None).widths[0] as f32;
        let step = match style.text.tab_size {
            TabSize::Spaces(count) => count * space,
            TabSize::Px(px) => px,
        };
        if step <= 0.0 {
            return 0.0;
        }
        let mut width = step - at.rem_euclid(step);
        // A stop that is too near is passed over.
        if width < space / 2.0 {
            width += step;
        }
        (width * 64.0).ceil() / 64.0
    }

    /// What is on a line, in the order in which it stands there. Inline boxes that go on from the line before or to the next one start
    /// and end here too. The list of the open ones becomes that of the next line.
    fn ordered(&self, content: &Content, line: &Line, around: &mut Vec<BoxId>, inner: &Inner) -> Vec<Laid> {
        let base = inner.flow.is_rtl as u8;
        let is_clone = |id: BoxId| self.style(id).extra.box_decoration_break == DecorationBreak::Clone;
        let space = self.space_in(inner, false);
        let nothing = Piece { item: 0, from: 0, to: 0, width: 0.0 };
        let side = |id: BoxId, part: Part, has_edge: bool| {
            let width = if has_edge { edge(&self.inline_frame(id, &space, inner.flow), part) } else { 0.0 };
            Laid { piece: Piece { width, ..nothing }, part, id, has_edge, is_back: false }
        };
        let laid = |piece: Piece| {
            let Item { part, id, .. } = content.items[piece.item];
            let is_back = content.levels.get(piece.from).is_some_and(|level| level % 2 == 1);
            Laid { piece, part, id, has_edge: true, is_back }
        };
        // The spaces at the end of a line run as the whole does, and so do tabs and breaks.
        let is_white = |c: char| matches!(c, ' ' | '\t' | '\n');
        let last = line.pieces.iter().rev().flat_map(|piece| (piece.from..piece.to).rev()).find(|i| !is_white(content.text[*i]));
        let level = |i: usize| {
            let is_free = last.is_some_and(|last| i <= last) && !matches!(content.text[i], '\t' | '\n');
            content.levels.get(i).copied().filter(|_| is_free).unwrap_or(base)
        };
        let is_mixed = !content.levels.is_empty() && line.pieces.iter().any(|piece| (piece.from..piece.to).any(|i| level(i) != base));
        if !is_mixed {
            let mut out: Vec<Laid> = around.iter().map(|id| side(*id, Part::Open, is_clone(*id))).collect();
            for piece in &line.pieces {
                let new = laid(*piece);
                out.push(new);
                match new.part {
                    Part::Open => around.push(new.id),
                    Part::Close => _ = around.pop(),
                    _ => {}
                }
            }
            out.extend(around.iter().rev().map(|id| side(*id, Part::Close, is_clone(*id))));
            return out;
        }
        // Each thing on the line with its level and with the inline boxes around it. One of None keeps the place of an empty inline box.
        type Unit = (Option<Laid>, u8, Vec<BoxId>);
        let mut units: Vec<Unit> = Vec::new();
        let mut filled = vec![false; around.len()];
        let (mut opened, mut closed) = (Vec::new(), Vec::new());
        let mut before = base;
        let isolates = |id: BoxId| !matches!(self.style(id).layout.unicode_bidi, UnicodeBidi::Normal | UnicodeBidi::Embed | UnicodeBidi::BidiOverride);
        for piece in &line.pieces {
            let new = laid(*piece);
            match new.part {
                Part::Open => {
                    if isolates(new.id) && let Some((.., level)) = content.isolated.iter().find(|(from, ..)| *from == piece.from) {
                        units.push((None, *level, around.clone()));
                    }
                    around.push(new.id);
                    filled.push(false);
                    opened.push(new.id);
                }
                Part::Close => {
                    if filled.pop() == Some(false) {
                        units.push((None, before, around.clone()));
                        filled.fill(true);
                    }
                    around.pop();
                    closed.push(new.id);
                    if isolates(new.id) && let Some((.., level)) = content.isolated.iter().find(|(_, to, _)| *to == piece.from) {
                        units.push((None, *level, around.clone()));
                    }
                }
                _ => {
                    filled.fill(true);
                    let (mut from, mut rest) = (piece.from, piece.width);
                    while from < piece.to {
                        let own = level(from);
                        let to = (from..piece.to).find(|i| level(*i) != own).unwrap_or(piece.to);
                        let width = if to == piece.to { rest } else { content.width(from, to) };
                        let cut = Laid { piece: Piece { from, to, width, ..*piece }, is_back: own % 2 == 1, ..new };
                        units.push((Some(cut), own, around.clone()));
                        (from, rest, before) = (to, rest - width, own);
                    }
                    if piece.from == piece.to {
                        units.push((Some(new), before, around.clone()));
                    }
                }
            }
        }
        if filled.contains(&false) {
            units.push((None, before, around.clone()));
        }
        // Seen from the start of the line, everything above the level of the line turns around as often as it is above it.
        for level in (base + 1..=units.iter().map(|unit| unit.1).max().unwrap_or(base)).rev() {
            for run in units.chunk_by_mut(|a, b| (a.1 >= level) == (b.1 >= level)).filter(|run| run[0].1 >= level) {
                run.reverse();
            }
        }
        let is_edge = |id: BoxId, at: usize, is_start: bool| {
            let mut own = units.iter().enumerate().filter(|(_, unit)| unit.2.contains(&id)).map(|(i, _)| i);
            let end = if is_start { own.next() } else { own.next_back() };
            let is_against = Flow::of(self.style(id)).against(inner.flow).inline;
            let shows = if is_start != is_against { &opened } else { &closed };
            is_clone(id) || end == Some(at) && shows.contains(&id)
        };
        let mut out = Vec::new();
        let mut open: Vec<BoxId> = Vec::new();
        for i in 0..=units.len() {
            let next = units.get(i).map_or(&[][..], |unit| &unit.2);
            let same = open.iter().zip(next).take_while(|(a, b)| a == b).count();
            while open.len() > same {
                let Some(id) = open.pop() else { break };
                out.push(side(id, Part::Close, is_edge(id, i - 1, false)));
            }
            for id in &next[same..] {
                out.push(side(*id, Part::Open, is_edge(*id, i, true)));
                open.push(*id);
            }
            out.extend(units.get(i).and_then(|unit| unit.0));
        }
        out
    }

    /// Places all that is on a line. None if there is nothing on it that makes it a line.
    #[allow(clippy::too_many_arguments)]
    fn put_line(
        &mut self,
        id: BoxId,
        content: &Content,
        measured: &Measured,
        line: &Line,
        (indent, room): (f32, f32),
        start: Axes<f32>,
        inner: &Inner,
        around: &mut Vec<BoxId>,
        out: &mut Flow_,
    ) -> Option<f32> {
        let mut nodes = vec![self.node(id, 0, 0.0, Frame::default())];
        let style = &*self.boxes.boxes[id].style;
        let order = self.ordered(content, line, around, inner);
        // The edges of boxes that go on over the line are not in its width.
        let more = order.iter().map(|laid| laid.piece.width).sum::<f32>() - line.pieces.iter().map(|piece| piece.width).sum::<f32>();
        let (gap, shift) = self.aligned(style, content, line, room - indent - line.width - more);
        let shift = shift + indent;
        nodes[0].from = shift;
        // The box in which a wbr stood last.
        let (mut current, mut chance) = (0, 0);
        // The marker beside an item makes a line of an empty inline box.
        let (mut at, mut is_there) = (shift, self.boxes.boxes[id].marker.is_some() && out.baselines[0].is_none() && order.iter().any(|laid| laid.part == Part::Open));
        let (mut leaves, mut below): (Vec<Leaf>, Vec<usize>) = (Vec::new(), Vec::new());
        for laid in &order {
            let Laid { piece, id: own_id, .. } = laid;
            let boxed = &self.boxes.boxes[*own_id];
            match laid.part {
                Part::Open => {
                    let frame = self.inline_frame(*own_id, &self.space_in(inner, false), inner.flow);
                    is_there |= laid.has_edge && has_edge(&frame);
                    let from = at + if laid.has_edge { frame.margin.inline_start } else { 0.0 };
                    let mut node = self.node(*own_id, current, from, frame);
                    node.moved = nodes[current].moved.plus(self.moved(*own_id, inner));
                    nodes.push(node);
                    current = nodes.len() - 1;
                }
                Part::Close => {
                    let last = nodes.len() - 1;
                    let is_alike = nodes[last].strut == nodes[current].strut && self.style(nodes[last].id).layout.vertical_align == VerticalAlign::Baseline;
                    let frame = &nodes[current].frame;
                    let is_bare = !laid.has_edge && !has_edge(frame) && chance < current && leaves.iter().all(|leaf| leaf.node < current);
                    let is_plain = is_bare && (current == last || is_alike);
                    is_there |= laid.has_edge && has_edge(frame);
                    nodes[current].to = at + piece.width - if laid.has_edge { frame.margin.inline_end } else { 0.0 };
                    nodes[current].is_plain = is_plain;
                    let is_opened = line.pieces.iter().any(|piece| content.items[piece.item].part == Part::Open && content.items[piece.item].id == *own_id);
                    nodes[current].is_gone = !is_opened && !has_edge(&nodes[current].frame) && nodes[current + 1..].iter().all(|node| node.is_gone) && leaves.iter().all(|leaf| leaf.node < current);
                    current = nodes[current].parent;
                }
                Part::Away => {
                    // A box that was a block stands below what is on the line, and floats do not move it.
                    let is_block = !is_inline_level(boxed.style.layout.own_display);
                    if is_block && is_there {
                        below.push(out.waiting.len());
                    }
                    let inline = if is_block { inner.origin.inline } else { start.inline + at };
                    let offset = Axes::new(inline, start.block).plus(nodes[current].moved);
                    out.waiting.push(Waiting { id: *own_id, offset, edge: Axes::default(), area: None, is_in_column: false });
                }
                Part::Float => {}
                Part::Chance => (is_there, chance) = (true, current),
                Part::Text | Part::Break | Part::Atomic => {
                    let mut width = piece.width;
                    let (mut height, mut drop, mut is_bare) = (Height::NONE, 0.0, false);
                    if let Some((layout, frame)) = &measured.boxes[piece.item] {
                        let own = Flow::of(&boxed.style);
                        let margin = inner.flow.sides(own.edges(frame.margin));
                        height = self.height_of(*own_id, layout, own, inner.flow, margin, is_middled(self.style(nodes[current].id)));
                        drop = self.shift(&boxed.style, &nodes[current], height);
                        is_there = true;
                    } else {
                        let is_break = laid.part == Part::Break;
                        if piece.from == piece.to && !is_break {
                            continue;
                        }
                        is_there = true;
                        // Without a doctype the end of a line is no text, if something else stands before it. A list item has a line in any case.
                        is_bare = is_break
                            && self.tree.quirks != Quirks::No
                            && !nodes[current].has_text
                            && !leaves.is_empty()
                            && !super::counters::is_list_item(self.style(nodes[current].id).layout.display);
                        nodes[current].has_text |= !is_bare;
                        if !is_break && gap > 0.0 {
                            let is_last = line.pieces.iter().rev().find(|piece| piece.from < piece.to).map(|last| last.to);
                            let end = if is_last == Some(piece.to) { gap_at_end(content, line) } else { 0 };
                            let count = gaps_in(content, piece) - end;
                            width += snap((gap * count as f32) as f64);
                        }
                        // Letters of another font make a line of normal height higher.
                        if boxed.style.font.line_height == LineHeight::Normal {
                            let first = content.others.partition_point(|other| other.1 <= piece.from);
                            for other in content.others[first..].iter().take_while(|other| other.0 < piece.to) {
                                let more = self.strut(&boxed.style, &middled(&boxed.style, other.2));
                                nodes[current].strut = nodes[current].strut.and(more);
                            }
                        }
                    }
                    leaves.push(Leaf { is_bare, node: current, laid: *laid, from: at, width, gap, height, shift: drop, edge: edge_of(&boxed.style) });
                    at += width;
                    if measured.boxes[piece.item].is_some() {
                        // With its margin, which can be scrolled to.
                        out.wide = out.wide.max(start.inline + at);
                    }
                    continue;
                }
            }
            at += piece.width;
        }
        nodes[0].to = at;
        let height = self.stack(&mut nodes, &leaves);
        let height = if is_there { height } else { 0.0 };
        if leaves.iter().any(|leaf| leaf.laid.part != Part::Break) {
            out.deep = out.deep.max(start.block + height);
        }
        let extents = self.extents(&nodes);
        // The next line of vertical-lr stands to the right, which is where the letters have their top.
        let is_turned = self.style(id).text.writing_mode == WritingMode::VerticalLr;
        let place = |top: f32, size: f32| start.block + if is_turned { height - top - size } else { top };
        for i in below {
            out.waiting[i].offset.block += height;
        }
        for (node, extent) in nodes.iter().zip(extents).skip(1).filter(|(node, _)| !node.is_gone) {
            let block = if is_there { extent.sum() } else { 0.0 };
            let size = Axes::new((node.to - node.from).max(0.0), block);
            let top = if is_there { node.base - extent.above } else { node.base - nodes[0].base };
            let offset = Axes::new(start.inline + node.from, place(top, block));
            let layout = Layout { size, border: node.frame.border, padding: node.frame.padding, ..Layout::default() };
            let margin = inner.flow.edges(node.frame.margin);
            out.children.push(Placed { id: node.id, offset: offset.plus(node.moved), moved: node.moved, margin, layout: Rc::new(layout) });
        }
        // In the order of the text, whatever stands before what.
        leaves.sort_by_key(|leaf| leaf.laid.piece.from);
        for leaf in &leaves {
            let Laid { piece, id: own_id, is_back, .. } = leaf.laid;
            let node = &nodes[leaf.node];
            if let Some((layout, frame)) = &measured.boxes[piece.item] {
                let own = Flow::of(self.style(own_id));
                let margin = inner.flow.sides(own.edges(frame.margin));
                let top = match leaf.edge {
                    Some(is_top) => self.at_edge(&nodes, leaf.node, is_top, leaf.height.sum()),
                    None => node.base + leaf.shift - leaf.height.above,
                };
                let offset = Axes::new(start.inline + leaf.from + margin.inline_start, place(top, leaf.height.sum()) + margin.block_start);
                let moved = node.moved.plus(self.moved(own_id, inner));
                let offset = offset.plus(moved);
                out.waiting.extend(layout.waiting.iter().map(|w| w.lifted(own, layout.size, offset, inner.flow)));
                out.children.push(Placed { id: own_id, offset, moved, margin: own.edges(frame.margin), layout: layout.clone() });
            } else {
                let (above, below) = if leaf.is_bare { (0.0, 0.0) } else { (node.metrics.ascent as f32, node.metrics.descent as f32) };
                let offset = Axes::new(start.inline + leaf.from, place(node.base - above, above + below));
                let style = self.style(own_id);
                let is_hanging = Some(piece.to) == line.pieces.iter().map(|piece| piece.to).max() && style.text.text_wrap_mode == TextWrapMode::Wrap;
                let count = content.text[piece.from..piece.to].iter().rev().take_while(|c| is_hanging && hangs(**c, style)).count();
                let hanging = if count > 0 { leaf.width - content.width(piece.from, piece.to - count) } else { 0.0 };
                let text = Text { lines: id, from: piece.from, to: piece.to, gap: leaf.gap, is_back, hanging };
                let size = Axes::new(leaf.width, above + below);
                let layout = Layout { size, baselines: [Some(above); 3], text: Some(text), ..Layout::default() };
                let (offset, moved) = (offset.plus(node.moved), node.moved);
                out.children.push(Placed { id: own_id, offset, moved, margin: [0.0; 4], layout: Rc::new(layout) });
            }
        }
        if !is_there {
            return None;
        }
        let base = place(nodes[0].base, 0.0);
        out.baselines = [out.baselines[0].or(Some(base)), Some(base), Some(base)];
        Some(height)
    }

    fn moved(&self, id: BoxId, inner: &Inner) -> Axes<f32> {
        moved(self.style(id), inner.flow, Axes::new(Some(inner.inline), inner.basis))
    }

    /// How far each inline box reaches above and below its baseline, with its edges. As in Chromium, one that differs in nothing from what
    /// is around it has no box of its own, and reaches as far as its text and the boxes in it.
    fn extents(&self, nodes: &[Node]) -> Vec<Height> {
        let mut out: Vec<Height> = nodes.iter().map(|node| {
            let edge = &node.frame.edge;
            let is_turned = self.style(nodes[0].id).text.writing_mode == WritingMode::VerticalLr;
            let (over, under) = if is_turned { (edge.block_end, edge.block_start) } else { (edge.block_start, edge.block_end) };
            Height { above: node.metrics.ascent as f32 + over, below: node.metrics.descent as f32 + under }
        }).collect();
        // Whether an inline box stands as its parent does.
        let is_plain = |style: &Computed, around: &Computed| {
            style.layout.vertical_align == VerticalAlign::Baseline && {
                let (own, other) = (self.fonts.metrics(&style.font), self.fonts.metrics(&around.font));
                (own.ascent, own.descent, own.leading) == (other.ascent, other.descent, other.leading)
            }
        };
        for i in (1..nodes.len()).rev() {
            let (node, style) = (&nodes[i], self.style(nodes[i].id));
            let mut inside = nodes.iter().enumerate().filter(|(_, inner)| inner.parent == i).peekable();
            let children = &self.boxes.boxes[node.id].children;
            if inside.peek().is_none()
                || node.frame != Frame::default()
                || style.layout.position != Position::Static
                || style.paint.background_color != Ink::Fixed(Color::TRANSPARENT)
                || style.paint.background_image.iter().any(|image| *image != Image::None)
                || children.iter().any(|child| match self.boxes.boxes[*child].kind {
                    Kind::Text(_) | Kind::Generated(_) | Kind::Break | Kind::Chance => false,
                    Kind::Inline => !is_plain(self.style(*child), style),
                    _ => true,
                })
            {
                continue;
            }
            let own = if node.has_text { out[i] } else { Height::NONE };
            out[i] = inside.fold(own, |sum, (at, _)| sum.and(out[at]));
        }
        out
    }

    fn node(&self, id: BoxId, parent: usize, from: f32, frame: Frame) -> Node {
        let style = self.style(id);
        let metrics = middled(style, self.fonts.metrics(&style.font));
        let strut = self.strut(style, &metrics);
        Node { id, parent, from, to: f32::NEG_INFINITY, metrics, strut, reach: Height::NONE, shift: 0.0, moved: Axes::default(), base: 0.0, frame, has_text: false, is_plain: false, is_gone: false }
    }

    /// The line-height of a style around the baseline of a font.
    fn strut(&self, style: &Computed, metrics: &Metrics) -> Height {
        let (above, below) = (metrics.ascent as f32, metrics.descent as f32);
        let line = line_height(style, metrics);
        let above = above + ((line - above - below) / 2.0).floor();
        Height { above, below: line - above }
    }

    fn edge_of(&self, node: &Node) -> Option<bool> {
        if node.is_plain { None } else { edge_of(self.style(node.id)) }
    }

    /// How far a box is moved down from the baseline of its parent.
    fn shift(&self, style: &Computed, parent: &Node, own: Height) -> f32 {
        let size = self.style(parent.id).font.font_size;
        let x_height = parent.metrics.x_height as f32;
        let shift = match &style.layout.vertical_align {
            VerticalAlign::Baseline | VerticalAlign::Top | VerticalAlign::Bottom => return 0.0,
            VerticalAlign::Sub => size / 5.0 + 1.0,
            VerticalAlign::Super => -(size / 3.0 + 1.0),
            VerticalAlign::TextTop => own.above - parent.metrics.ascent as f32,
            VerticalAlign::TextBottom => parent.metrics.descent as f32 - own.below,
            VerticalAlign::Middle => (own.above - own.below) / 2.0 - (x_height * 32.0).round() / 64.0,
            VerticalAlign::BaselineMiddle => (own.above - own.below) / 2.0,
            VerticalAlign::Length(length) => {
                let metrics = self.fonts.metrics(&style.font);
                -length.resolve(line_height(style, &metrics))
            }
        };
        snap(shift as f64)
    }

    /// The margin box of a box in the line, around the baseline it has.
    fn height_of(&self, id: BoxId, layout: &Layout, own: Flow, flow: Flow, margin: Sides<f32>, in_middle: bool) -> Height {
        let style = self.style(id);
        let block = layout.size.turned(own.is_across(flow)).block;
        let baseline = match style.layout.display {
            _ if own.is_across(flow) => None,
            Display::InlineFlex | Display::InlineGrid | Display::InlineTable => layout.baselines[0],
            // A box that scrolls has its baseline at its bottom.
            _ if scrolls(style) => None,
            _ => layout.baselines[2],
        };
        if in_middle && baseline.is_none() {
            let sum = block + margin.block();
            return Height { above: sum - snap(sum as f64 / 2.0), below: snap(sum as f64 / 2.0) };
        }
        let is_turned = flow.mode == WritingMode::VerticalLr;
        let (over, under) = if is_turned { (margin.block_end, margin.block_start) } else { (margin.block_start, margin.block_end) };
        let baseline = baseline.map(|baseline| if is_turned { block - baseline } else { baseline });
        let above = baseline.unwrap_or(block + under) + over;
        Height { above, below: block + margin.block() - above }
    }

    /// What the word top or bottom goes by in this box: the nearest one around that stands at an edge itself, or the line.
    fn owner(&self, nodes: &[Node], mut at: usize) -> usize {
        while at > 0 && self.edge_of(&nodes[at]).is_none() {
            at = nodes[at].parent;
        }
        at
    }

    /// The top of something of this height that stands at an edge, in a box of the line. Chromium moves it with the raised and lowered boxes
    /// around it, though the line does not grow for that.
    fn at_edge(&self, nodes: &[Node], parent: usize, is_top: bool, height: f32) -> f32 {
        let owner = self.owner(nodes, parent);
        let raised: f32 = std::iter::successors(Some(parent), |at| Some(nodes[*at].parent)).take_while(|at| *at != owner).map(|at| nodes[at].shift).sum();
        let around = &nodes[owner];
        around.base + raised + if is_top { -around.reach.above } else { around.reach.below - height }
    }

    /// Puts the boxes of a line at their heights. Gives the height of the line.
    fn stack(&self, nodes: &mut [Node], leaves: &[Leaf]) -> f32 {
        // Without a doctype a box counts only if there is text in it.
        let is_old = self.tree.quirks != Quirks::No;
        for (i, node) in nodes.iter_mut().enumerate() {
            let counts = !is_old || node.has_text || i > 0 && has_edge(&node.frame);
            node.reach = if counts { node.strut } else { Height::NONE };
        }
        // What stands at the top or at the bottom of the line counts last, when the rest is known. In a box that stands there itself it goes by that box.
        let mut edges: Vec<(usize, bool, f32)> = Vec::new();
        let owners: Vec<usize> = (0..nodes.len()).map(|i| self.owner(nodes, i)).collect();
        let grown = |edges: &[(usize, bool, f32)], owner: usize, reach: Height| {
            let mut line = if reach == Height::NONE { Height::default() } else { reach };
            for is_top in [true, false] {
                for (_, _, height) in edges.iter().filter(|(of, edge, _)| *of == owner && *edge == is_top) {
                    if is_top {
                        line.below = line.below.max(height - line.above);
                    } else {
                        line.above = line.above.max(height - line.below);
                    }
                }
            }
            line
        };
        for leaf in leaves.iter().filter(|leaf| leaf.height != Height::NONE) {
            if let Some(edge) = leaf.edge {
                edges.push((owners[leaf.node], edge, leaf.height.sum()));
            } else {
                nodes[leaf.node].reach = nodes[leaf.node].reach.and(leaf.height.down(leaf.shift));
            }
        }
        for i in (1..nodes.len()).rev() {
            let parent = nodes[i].parent;
            if let Some(edge) = self.edge_of(&nodes[i]) {
                if nodes[i].reach != Height::NONE || edges.iter().any(|edge| edge.0 == i) {
                    nodes[i].reach = grown(&edges, i, nodes[i].reach);
                }
                edges.push((owners[parent], edge, nodes[i].reach.sum()));
            } else {
                // All that is in it is known now, and some kinds of vertical-align go by that.
                let own = if nodes[i].reach == Height::NONE { nodes[i].strut } else { nodes[i].reach };
                nodes[i].shift = if nodes[i].is_plain { 0.0 } else { self.shift(self.style(nodes[i].id), &nodes[parent], own) };
                let reach = nodes[i].reach.down(nodes[i].shift);
                nodes[parent].reach = nodes[parent].reach.and(reach);
            }
        }
        let line = grown(&edges, 0, nodes[0].reach);
        (nodes[0].reach, nodes[0].base) = (line, line.above);
        for i in 1..nodes.len() {
            nodes[i].base = match self.edge_of(&nodes[i]) {
                // Chromium moves such a box with the raised or lowered ones around it, though the line does not grow for that.
                Some(is_top) if nodes[i].reach != Height::NONE => {
                    self.at_edge(nodes, nodes[i].parent, is_top, nodes[i].reach.sum()) + nodes[i].reach.above
                }
                _ => nodes[nodes[i].parent].base + nodes[i].shift,
            };
        }
        line.sum()
    }

    /// The room between two words of a justified line, and how far the line is moved from its start.
    fn aligned(&self, style: &Computed, content: &Content, line: &Line, free: f32) -> (f32, f32) {
        use TextAlign::*;
        let text = &style.text;
        let align = match text.text_align_last {
            _ if !line.is_ended => text.text_align,
            TextAlignLast::Auto if text.text_align == Justify => Start,
            TextAlignLast::Auto => text.text_align,
            TextAlignLast::Start => Start,
            TextAlignLast::End => End,
            TextAlignLast::Left => Left,
            TextAlignLast::Right => Right,
            TextAlignLast::Center => Center,
            TextAlignLast::Justify => Justify,
        };
        if free <= 0.0 || !free.is_finite() {
            return (0.0, 0.0);
        }
        let is_rtl = text.direction == Direction::Rtl;
        match align {
            Center | WebkitCenter | ThCenter => (0.0, snap(free as f64 / 2.0)),
            End => (0.0, free),
            Left | WebkitLeft if is_rtl => (0.0, free),
            Right | WebkitRight if !is_rtl => (0.0, free),
            Justify => {
                let count = line.pieces.iter().map(|piece| gaps_in(content, piece)).sum::<usize>() - gap_at_end(content, line);
                (if count > 0 { free / count as f32 } else { 0.0 }, 0.0)
            }
            _ => (0.0, 0.0),
        }
    }
}

/// The margin, border and padding at one end of an inline box.
fn edge(frame: &Frame, part: Part) -> f32 {
    if part == Part::Open {
        frame.margin.inline_start + frame.edge.inline_start
    } else {
        frame.margin.inline_end + frame.edge.inline_end
    }
}

fn has_edge(frame: &Frame) -> bool {
    let (margin, edge) = (&frame.margin, &frame.edge);
    [margin.inline_start, margin.inline_end, edge.inline_start, edge.inline_end].iter().any(|side| *side != 0.0)
}

/// Whether a box stands at the top of its line, or at the bottom.
fn edge_of(style: &Computed) -> Option<bool> {
    match style.layout.vertical_align {
        VerticalAlign::Top => Some(true),
        VerticalAlign::Bottom => Some(false),
        _ => None,
    }
}

fn indent(style: &Computed, room: f32, is_first: bool) -> f32 {
    let indent = &style.text.text_indent;
    if is_first != indent.is_hanging { indent.length.resolve(room) } else { 0.0 }
}

pub fn line_height(style: &Computed, metrics: &Metrics) -> f32 {
    match style.font.line_height {
        LineHeight::Normal => metrics.line(),
        // Chromium takes the nearest 1/64 of the size first.
        LineHeight::Number(factor) => snap((factor * ((style.font.font_size * 64.0).round() / 64.0)) as f64),
        LineHeight::Px(px) => (px * 64.0).round() / 64.0,
    }
}

/// Whether letters may stand upright in a vertical line. Then all share the middle of the line and not its bottom.
pub fn is_middled(style: &Computed) -> bool {
    let text = &style.text;
    matches!(text.writing_mode, WritingMode::VerticalRl | WritingMode::VerticalLr) && text.text_orientation != TextOrientation::Sideways
}

/// The measures of a font around the line that the letters share.
fn middled(style: &Computed, mut metrics: Metrics) -> Metrics {
    if is_middled(style) {
        let sum = metrics.ascent + metrics.descent;
        (metrics.ascent, metrics.descent) = (sum - (sum / 2.0).floor(), (sum / 2.0).floor());
    }
    metrics
}

fn is_clamped(style: &Computed) -> bool {
    matches!(style.layout.display, Display::WebkitBox | Display::WebkitInlineBox | Display::FlowRoot)
        && style.flex.box_orient == BoxOrient::Vertical
}

/// How many places in a piece of text a justified line makes wider.
fn gaps_in(content: &Content, piece: &Piece) -> usize {
    (piece.from..piece.to).map(|i| gaps(&content.text, i)).sum()
}

/// A gap that is the last on the line stays as it is, and so do all spaces at its end.
fn gap_at_end(content: &Content, line: &Line) -> usize {
    let last = line.pieces.iter().rev().find(|piece| piece.from < piece.to);
    last.map_or(0, |piece| {
        let spaces = content.text[piece.from..piece.to].iter().rev().take_while(|c| **c == ' ').count();
        if spaces > 0 { spaces } else { gaps(&content.text, piece.to - 1) }
    })
}
