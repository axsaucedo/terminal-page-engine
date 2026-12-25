//! Lines: what fits on each, how high it is, and where everything on it stands.

use super::block::{Content as Flow_, Margins};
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
}

/// Something without boxes of its own on the line: text, or a box from Measured.
struct Leaf {
    node: usize,
    piece: Piece,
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
    fn inline_frame(&self, id: BoxId, space: &super::Space) -> Frame {
        let mut frame = self.frame(id, space);
        let [start, end] = self.boxes.boxes[id].is_cut;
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
        loop {
            let (left, right) = self.sides_of_line(inner, top);
            let indent = indent(style, inner.inline, is_first);
            let room = right - left;
            let line = self.next_line(&content, &measured.widths, place, indent, narrow.unwrap_or(room), false);
            place = line.next;
            let is_last = place.item >= content.items.len();
            let start = Axes::new(inner.origin.inline + left, inner.origin.block + top);
            let height = self.put_line(id, &content, &measured, &line, (indent, room), start, inner, &mut around, &mut out);
            if let Some(height) = height {
                top += height;
                count += 1;
                is_first = style.text.text_indent.is_each_line && line.is_ended;
            }
            if clamped.is_none() && style.flex.line_clamp == Some(count) && is_clamped(style) {
                clamped = Some(top);
            }
            if is_last {
                break;
            }
        }
        let open = open.unwrap_or_default();
        if count == 0 {
            return Flow_ { open, ..out };
        }
        Flow_ { block: clamped.unwrap_or(top), rise: Some(open.sum()), ..out }
    }

    /// Where a line may start and end at this height below the start of the content. PHASE 5b: floats make it shorter.
    fn sides_of_line(&self, inner: &Inner, _top: f32) -> (f32, f32) {
        (0.0, inner.inline)
    }

    /// Lays out the boxes that stand in the lines, and adds up the edges of the inline boxes.
    fn measure(&mut self, content: &Content, inner: &Inner) -> Measured {
        let mut out = Measured { widths: Vec::new(), boxes: Vec::new() };
        for item in &content.items {
            let own = Flow::of(self.style(item.id));
            let is_across = own.is_across(inner.flow);
            let (mut width, mut layout) = (0.0, None);
            match item.part {
                Part::Open | Part::Close => {
                    let frame = self.inline_frame(item.id, &self.space_in(inner, is_across));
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
        let mode = style.text.writing_mode;
        let mut widths = Vec::with_capacity(content.items.len());
        for item in &content.items {
            widths.push(match item.part {
                Part::Open | Part::Close => {
                    let space = super::Space {
                        available: Axes::new(super::Available::Max, super::Available::Max),
                        forced: Axes::default(),
                        basis: Axes::default(),
                        stretch: Axes::default(),
                        parent: mode,
                        is_loose: false,
                        whole: None,
                        shift: 0.0,
                    };
                    edge(&self.inline_frame(item.id, &space), item.part)
                }
                Part::Atomic => self.outer_width(item.id, id, block, is_widest),
                _ => 0.0,
            });
        }
        let (mut place, mut most, mut is_first) = (Place::default(), 0.0f32, true);
        while place.item < content.items.len() {
            let indent = indent(style, 0.0, is_first);
            let room = if is_widest { f32::INFINITY } else { 0.0 };
            let line = self.next_line(&content, &widths, place, indent, room, true);
            most = most.max(line.width + indent);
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
                let line = self.next_line(content, widths, place, indent(style, room, count == 0), room, false);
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

    /// As much as fits into the room. If nothing fits, it is what comes before the first place where a line may end.
    #[allow(clippy::too_many_arguments)]
    fn next_line(&self, content: &Content, widths: &[f32], start: Place, indent: f32, room: f32, for_width: bool) -> Line {
        let Content { items, text, breaks, .. } = content;
        let mut line = Line { next: Place { item: items.len(), at: text.len() }, is_ended: true, ..Line::default() };
        let mut width = indent;
        // Chromium lets a line be this much too long.
        let room = room + 1.0 / 64.0;
        // After the last thing on the line, and after the last such place where the line may end.
        let (mut point, mut best): (Option<Stop>, Option<Stop>) = (None, None);
        let mut opened = 0usize;
        // The spaces at the end so far, and whether a box in the line is the last thing on it.
        let (mut tail, mut is_boxed) = (0.0, false);
        // Whether the last character lets a line end after it.
        let mut last_wraps = false;
        let mut index = start.item;
        while let Some(item) = items.get(index) {
            let boxed = &self.boxes.boxes[item.id];
            let from = item.from.max(start.at.min(item.to));
            line.pieces.push(Piece { item: index, from, to: from, width: widths[index] });
            let stop = |line: &Line, to: usize, next: Place| Stop { pieces: line.pieces.len(), to, next, is_hyphen: false };
            let whole = |line: &mut Line| line.pieces.iter_mut().last().into_iter().for_each(|piece| piece.to = item.to);
            let mut end = None;
            match item.part {
                Part::Away => {}
                Part::Open => {
                    width += widths[index];
                    opened += 1;
                }
                Part::Close => {
                    width += widths[index];
                    opened = opened.saturating_sub(1);
                    // An empty inline box stays on the line of what is before it.
                    if opened == 0 && point.is_some() {
                        let next = Place { item: index + 1, at: item.to };
                        point = Some(Stop { is_hyphen: point.is_some_and(|p| p.is_hyphen), ..stop(&line, item.to, next) });
                    }
                    // Chromium looks at the end of an inline box only right after a text.
                    let before = items[start.item..index].iter().rfind(|item| item.part != Part::Close);
                    let is_after_text = before.is_some_and(|item| {
                        item.part == Part::Text && text[item.from..item.to].iter().any(|c| !hangs(*c, self.style(item.id)))
                    });
                    if width - tail > room && widths[index] > 0.0 && is_after_text {
                        if tail > 0.0 && breaks.get(item.to) == Some(&true) {
                            line.next = after_closes(items, &mut line.pieces, index + 1, widths);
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
                        end = best;
                    }
                    whole(&mut line);
                    (opened, tail, is_boxed, last_wraps) = (0, 0.0, true, true);
                    point = Some(stop(&line, item.to, Place { item: index + 1, at: item.to }));
                }
                Part::Break if width - tail > room && (is_boxed || best.is_some()) => end = if is_boxed { point } else { best },
                Part::Break => {
                    whole(&mut line);
                    line.next = after_closes(items, &mut line.pieces, index + 1, widths);
                    break;
                }
                Part::Chance => {
                    whole(&mut line);
                    opened = 0;
                    point = Some(stop(&line, item.to, Place { item: index + 1, at: item.to }));
                }
                Part::Text => {
                    let style = &*boxed.style;
                    let is_split = may_split(style, for_width);
                    // A space that folds at the start of a line goes away, where one that was kept ended the line before.
                    let from = from + (point.is_none() && from < item.to && start.at > 0 && vanishes(text[from], style)) as usize;
                    if let Some(piece) = line.pieces.last_mut() {
                        (piece.from, piece.to) = (from, from);
                    }
                    let before = width;
                    let (mut piece, mut reached) = ((from, before), before);
                    for i in from..item.to {
                        let c = text[i];
                        // The edges of an inline box, or a box, were too much already.
                        if i == from && width > room && !for_width && style.text.text_wrap_mode == TextWrapMode::Wrap {
                            end = match best {
                                _ if is_boxed && !vanishes(c, style) => point,
                                _ if tail > 0.0 || !hangs(c, style) => None,
                                None if opened > 0 => point,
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
                                after_closes(items, &mut line.pieces, index + 1, widths)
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
                        (reached, is_boxed) = (width, false);
                        last_wraps = style.text.text_wrap_mode == TextWrapMode::Wrap;
                        let next = if i + 1 == item.to { Place { item: index + 1, at: i + 1 } } else { Place { item: index, at: i + 1 } };
                        let is_hyphen = c == '\u{AD}';
                        opened = 0;
                        // A hyphen has to fit too.
                        if !is_hyphen || width + self.hyphen(style) <= room || best.is_none() {
                            point = Some(Stop { is_hyphen, ..stop(&line, i + 1, next) });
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
        self.finished(content, line, for_width && room < f32::INFINITY)
    }

    /// Takes the spaces at the end away, and adds up what is left.
    fn finished(&self, content: &Content, mut line: Line, is_least: bool) -> Line {
        let (mut hanging, mut has_folded) = (0.0, false);
        for piece in line.pieces.iter_mut().rev() {
            let item = &content.items[piece.item];
            match item.part {
                Part::Open | Part::Close | Part::Away | Part::Chance => continue,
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
        for id in around.iter() {
            let frame = self.inline_frame(*id, &self.space_in(inner, false));
            let mut node = self.node(*id, nodes.len() - 1, 0.0, frame);
            node.moved = nodes[node.parent].moved.plus(self.moved(*id, inner));
            nodes.push(node);
        }
        let style = &*self.boxes.boxes[id].style;
        let (gap, shift) = self.aligned(style, content, line, room - indent - line.width);
        let shift = shift + indent;
        for node in &mut nodes {
            node.from = shift;
        }
        let mut current = nodes.len() - 1;
        let (mut at, mut is_there) = (shift, false);
        let (mut leaves, mut below): (Vec<Leaf>, Vec<usize>) = (Vec::new(), Vec::new());
        for piece in &line.pieces {
            let item = &content.items[piece.item];
            let boxed = &self.boxes.boxes[item.id];
            match item.part {
                Part::Open => {
                    let frame = self.inline_frame(item.id, &self.space_in(inner, false));
                    is_there |= has_edge(&frame);
                    let mut node = self.node(item.id, current, at + frame.margin.inline_start, frame);
                    node.moved = nodes[current].moved.plus(self.moved(item.id, inner));
                    nodes.push(node);
                    around.push(item.id);
                    current = nodes.len() - 1;
                }
                Part::Close => {
                    is_there |= has_edge(&nodes[current].frame);
                    nodes[current].to = at + piece.width - nodes[current].frame.margin.inline_end;
                    around.pop();
                    current = nodes[current].parent;
                }
                Part::Away => {
                    // A box that was a block stands below what is on the line.
                    let is_block = !is_inline_level(boxed.style.layout.own_display);
                    if is_block && is_there {
                        below.push(out.waiting.len());
                    }
                    let inline = start.inline + if is_block { 0.0 } else { at };
                    let offset = Axes::new(inline, start.block).plus(nodes[current].moved);
                    out.waiting.push(Waiting { id: item.id, offset, edge: Axes::default(), area: None });
                }
                Part::Chance => is_there = true,
                Part::Text | Part::Break | Part::Atomic => {
                    let mut width = piece.width;
                    let (mut height, mut drop) = (Height::NONE, 0.0);
                    if let Some((layout, frame)) = &measured.boxes[piece.item] {
                        let own = Flow::of(&boxed.style);
                        let margin = inner.flow.sides(own.edges(frame.margin));
                        height = self.height_of(item.id, layout, own, inner.flow, margin, is_middled(self.style(nodes[current].id)));
                        drop = self.shift(&boxed.style, &nodes[current], height);
                        is_there = true;
                    } else {
                        let is_break = item.part == Part::Break;
                        if piece.from == piece.to && !is_break {
                            continue;
                        }
                        is_there = true;
                        nodes[current].has_text = true;
                        if !is_break && gap > 0.0 {
                            let is_last = line.pieces.iter().rev().find(|piece| piece.from < piece.to).map(|last| last.from);
                            let end = if is_last == Some(piece.from) { gap_at_end(content, line) } else { 0 };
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
                    leaves.push(Leaf { node: current, piece: *piece, from: at, width, gap, height, shift: drop, edge: edge_of(&boxed.style) });
                    at += width;
                    continue;
                }
            }
            at += piece.width;
        }
        for node in &mut nodes {
            if node.to < node.from {
                node.to = at.max(node.from);
            }
        }
        // What is still open here reaches to the end of the line.
        for node in nodes.iter_mut().filter(|node| around.contains(&node.id)) {
            node.to = at;
        }
        let height = self.stack(&mut nodes, &leaves);
        let height = if is_there { height } else { 0.0 };
        let extents = self.extents(&nodes);
        // The next line of vertical-lr stands to the right, which is where the letters have their top.
        let is_turned = self.style(id).text.writing_mode == WritingMode::VerticalLr;
        let place = |top: f32, size: f32| start.block + if is_turned { height - top - size } else { top };
        for i in below {
            out.waiting[i].offset.block += height;
        }
        for (node, extent) in nodes.iter().zip(extents).skip(1) {
            let own = Flow::of(self.style(node.id));
            let block = if is_there { extent.sum() } else { 0.0 };
            let size = Axes::new((node.to - node.from).max(0.0), block);
            let top = if is_there { node.base - extent.above } else { node.base - nodes[0].base };
            let offset = Axes::new(start.inline + node.from, place(top, block));
            let layout = Layout { size, border: node.frame.border, padding: node.frame.padding, ..Layout::default() };
            let margin = own.edges(node.frame.margin);
            out.children.push(Placed { id: node.id, offset: offset.plus(node.moved), moved: node.moved, margin, layout: Rc::new(layout) });
        }
        for leaf in &leaves {
            let item = &content.items[leaf.piece.item];
            let node = &nodes[leaf.node];
            if let Some((layout, frame)) = &measured.boxes[leaf.piece.item] {
                let own = Flow::of(self.style(item.id));
                let margin = inner.flow.sides(own.edges(frame.margin));
                let top = match leaf.edge {
                    Some(true) => 0.0,
                    Some(false) => height - leaf.height.sum(),
                    None => node.base + leaf.shift - leaf.height.above,
                };
                let offset = Axes::new(start.inline + leaf.from + margin.inline_start, place(top, leaf.height.sum()) + margin.block_start);
                let moved = node.moved.plus(self.moved(item.id, inner));
                let offset = offset.plus(moved);
                out.waiting.extend(layout.waiting.iter().map(|w| w.lifted(own, layout.size, offset, inner.flow)));
                out.children.push(Placed { id: item.id, offset, moved, margin: own.edges(frame.margin), layout: layout.clone() });
            } else {
                let (above, below) = (node.metrics.ascent as f32, node.metrics.descent as f32);
                let offset = Axes::new(start.inline + leaf.from, place(node.base - above, above + below));
                let text = Text { lines: id, from: leaf.piece.from, to: leaf.piece.to, gap: leaf.gap };
                let size = Axes::new(leaf.width, above + below);
                let layout = Layout { size, baselines: [Some(above); 2], text: Some(text), ..Layout::default() };
                let (offset, moved) = (offset.plus(node.moved), node.moved);
                out.children.push(Placed { id: item.id, offset, moved, margin: [0.0; 4], layout: Rc::new(layout) });
            }
        }
        if !is_there {
            return None;
        }
        let base = place(nodes[0].base, 0.0);
        out.baselines = [out.baselines[0].or(Some(base)), Some(base)];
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
                    Kind::Text(_) | Kind::Generated | Kind::Break | Kind::Chance => false,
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
        Node { id, parent, from, to: f32::NEG_INFINITY, metrics, strut, reach: Height::NONE, shift: 0.0, moved: Axes::default(), base: 0.0, frame, has_text: false }
    }

    /// The line-height of a style around the baseline of a font.
    fn strut(&self, style: &Computed, metrics: &Metrics) -> Height {
        let (above, below) = (metrics.ascent as f32, metrics.descent as f32);
        let line = line_height(style, metrics);
        let above = above + ((line - above - below) / 2.0).floor();
        Height { above, below: line - above }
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
            _ if matches!(self.boxes.boxes[id].kind, Kind::Replaced(_)) => None,
            Display::InlineFlex | Display::InlineGrid | Display::InlineTable => layout.baselines[0],
            // A box that scrolls has its baseline at its bottom.
            _ if scrolls(style) => None,
            _ => layout.baselines[1],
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

    /// Puts the boxes of a line at their heights. Gives the height of the line.
    fn stack(&self, nodes: &mut [Node], leaves: &[Leaf]) -> f32 {
        // Without a doctype a box counts only if there is text in it.
        let is_old = self.tree.quirks != Quirks::No;
        for (i, node) in nodes.iter_mut().enumerate() {
            let counts = !is_old || node.has_text || i > 0 && has_edge(&node.frame);
            node.reach = if counts { node.strut } else { Height::NONE };
        }
        // What stands at the top or at the bottom of the line counts last, when the rest is known.
        let mut edges: Vec<(Option<bool>, f32)> = Vec::new();
        for leaf in leaves.iter().filter(|leaf| leaf.height != Height::NONE) {
            if leaf.edge.is_some() {
                edges.push((leaf.edge, leaf.height.sum()));
            } else {
                nodes[leaf.node].reach = nodes[leaf.node].reach.and(leaf.height.down(leaf.shift));
            }
        }
        for i in (1..nodes.len()).rev() {
            let edge = edge_of(self.style(nodes[i].id));
            if edge.is_some() {
                edges.push((edge, nodes[i].reach.sum()));
            } else {
                // All that is in it is known now, and some kinds of vertical-align go by that.
                let parent = nodes[i].parent;
                let own = if nodes[i].reach == Height::NONE { nodes[i].strut } else { nodes[i].reach };
                nodes[i].shift = self.shift(self.style(nodes[i].id), &nodes[parent], own);
                let reach = nodes[i].reach.down(nodes[i].shift);
                nodes[parent].reach = nodes[parent].reach.and(reach);
            }
        }
        let mut line = if nodes[0].reach == Height::NONE { Height::default() } else { nodes[0].reach };
        for is_top in [true, false] {
            for (_, height) in edges.iter().filter(|(edge, _)| *edge == Some(is_top)) {
                if is_top {
                    line.below = line.below.max(height - line.above);
                } else {
                    line.above = line.above.max(height - line.below);
                }
            }
        }
        nodes[0].base = line.above;
        for i in 1..nodes.len() {
            nodes[i].base = match edge_of(self.style(nodes[i].id)) {
                Some(true) if nodes[i].reach != Height::NONE => nodes[i].reach.above,
                Some(false) if nodes[i].reach != Height::NONE => line.sum() - nodes[i].reach.below,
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

/// The items that end inline boxes right after a break still stand on its line.
fn after_closes(items: &[Item], pieces: &mut Vec<Piece>, mut index: usize, widths: &[f32]) -> Place {
    while items.get(index).is_some_and(|item| item.part == Part::Close) {
        pieces.push(Piece { item: index, from: items[index].from, to: items[index].from, width: widths[index] });
        index += 1;
    }
    Place { item: index, at: items.get(index).map_or(0, |item| item.from) }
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
        LineHeight::Number(factor) => snap((factor * style.font.font_size) as f64),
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

/// A gap that is the last on the line stays as it is.
fn gap_at_end(content: &Content, line: &Line) -> usize {
    let last = line.pieces.iter().rev().find(|piece| piece.from < piece.to);
    last.map_or(0, |piece| gaps(&content.text, piece.to - 1).min(1))
}
