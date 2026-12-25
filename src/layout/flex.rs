//! Flexboxes, after CSS Flexible Box Layout 1. Everything here is seen along the main axis and across it: in `Axes` and `Sides` the main axis stands in the
//! place of inline and the cross axis in that of block, and both start where the first item and the first line do, also if they run in reverse.

use super::align::{self, Baselines, share, spread};
use super::block::Content;
use super::geometry::{Axes, Flow, Sides};
use super::position::{Edge, Waiting, edge, moved};
use super::sizes::asked;
use super::tree::{BoxId, is_away};
use super::{Frame, Inner, Layout, Placed, Space, Work, scrolls};
use crate::style::properties::{Align, AlignWord, Auto, Computed, FlexDirection, FlexWrap, Gap, Size};
use crate::style::values::{Length, snap};
use std::ops::Range;
use std::rc::Rc;

/// What the style of a flex container comes to.
struct Container<'a> {
    style: &'a Computed,
    flow: Flow,
    is_row: bool,
    is_multi: bool,
    /// Whether the main axis runs in reverse, and the lines stack in reverse.
    flipped: Axes<bool>,
    /// The size of its content where that is known before the items are.
    room: Axes<Option<f32>>,
    /// The least and the most that its size can be.
    limits: Axes<(f32, f32)>,
    /// Whether percentages of the main size are of something known.
    is_definite: bool,
    gap: Axes<f32>,
}

struct Item {
    id: BoxId,
    own: Flow,
    is_across: bool,
    /// Whether its own lines run along the main axis.
    is_along: bool,
    /// Both in its own axes.
    frame: Frame,
    space: Space,
    margin: Sides<f32>,
    auto: Sides<bool>,
    align: Align,
    /// Whether it is as long across as its line.
    is_stretched: bool,
    /// Whether percentages in it are of its main size.
    is_definite: bool,
    grow: f32,
    shrink: f32,
    /// The main size to start from, and the same within its limits.
    base: f32,
    hypothetical: f32,
    /// Whether it still takes part in sharing out the free space.
    is_open: bool,
    /// The least and the most size.
    limits: Axes<(f32, f32)>,
    size: Axes<f32>,
    layout: Rc<Layout>,
    /// From the start corner of the content of the container to that of the item.
    at: Axes<f32>,
}

struct Line {
    items: Range<usize>,
    cross: f32,
    baselines: Baselines,
}

fn clamp(size: f32, (least, most): (f32, f32)) -> f32 {
    size.min(most).max(least)
}

impl Item {
    fn outer(&self) -> Axes<f32> {
        Axes::new(self.size.inline + self.margin.inline(), self.size.block + self.margin.block())
    }

    fn is_on_baseline(&self) -> bool {
        matches!(self.align.word, AlignWord::Baseline | AlignWord::LastBaseline)
            && !self.auto.block_start
            && !self.auto.block_end
    }
}

impl<'a> Container<'a> {
    fn of(style: &'a Computed, inner: &Inner) -> Container<'a> {
        let flex = &style.flex;
        let is_row = matches!(flex.flex_direction, FlexDirection::Row | FlexDirection::RowReverse);
        let is_reverse = matches!(flex.flex_direction, FlexDirection::RowReverse | FlexDirection::ColumnReverse);
        // Without an end the width is only asked for, and nothing is a part of it.
        let inline = Some(inner.inline).filter(|inline| inline.is_finite());
        let gap = |gap: &Gap, basis: Option<f32>| gap.0.as_ref().map_or(0.0, |gap| gap.resolve(basis.unwrap_or(0.0)));
        Container {
            style,
            flow: inner.flow,
            is_row,
            is_multi: flex.flex_wrap != FlexWrap::Nowrap,
            flipped: Axes::new(is_reverse, flex.flex_wrap == FlexWrap::WrapReverse),
            room: Axes::new(inline, inner.block).turned(!is_row),
            limits: Axes::new((0.0, f32::INFINITY), (inner.least, inner.most.unwrap_or(f32::INFINITY))).turned(!is_row),
            is_definite: if is_row { inline.is_some() } else { inner.basis.is_some() },
            gap: Axes::new(gap(&flex.column_gap, inline), gap(&flex.row_gap, inner.basis)).turned(!is_row),
        }
    }

    /// Between the axes of the box and main and cross with their own starts. It is the same way there and back.
    fn sides<T>(&self, sides: Sides<T>) -> Sides<T> {
        if self.is_row { sides.flipped(self.flipped) } else { sides.turned().flipped(self.flipped) }
    }

    fn sides_back<T>(&self, sides: Sides<T>) -> Sides<T> {
        let sides = sides.flipped(self.flipped);
        if self.is_row { sides } else { sides.turned() }
    }

    /// The edge that a word of alignment means, from the start of the main or the cross axis.
    fn edge(&self, word: AlignWord, own: Flow, is_main: bool) -> Option<Edge> {
        let is_flipped = if is_main { self.flipped.inline } else { self.flipped.block };
        let is_inline = is_main == self.is_row;
        Some(match word {
            AlignWord::FlowStart => Edge::Start,
            AlignWord::FlowEnd => Edge::End,
            AlignWord::Left | AlignWord::Right => {
                // They mean the start of an axis that runs up and down.
                let is_level = is_inline != self.flow.is_vertical();
                let far = if is_inline { self.flow.far().inline } else { self.flow.far().block };
                Edge::Start.flipped(is_level && far != (word == AlignWord::Right)).flipped(is_flipped)
            }
            word => edge(word, self.flow, own, is_inline)?.flipped(is_flipped),
        })
    }

    fn spread(&self, align: Align, free: f32, count: usize, is_main: bool) -> Vec<f32> {
        spread(align, free, count, |word| self.edge(word, self.flow, is_main))
    }
}

impl Work<'_> {
    pub fn flex(&mut self, id: BoxId, inner: &Inner) -> Content {
        let boxes = self.boxes;
        let c = Container::of(&boxes.boxes[id].style, inner);
        let (mut items, mut lines) = self.flex_lines(id, &c, inner);
        let widest = lines.iter().map(|line| c.length(&items[line.items.clone()])).fold(0.0, f32::max);
        let main = c.room.inline.unwrap_or_else(|| clamp(widest, c.limits.inline));
        let gaps = c.gap.block * lines.len().saturating_sub(1) as f32;
        let natural = lines.iter().map(|line| line.cross).sum::<f32>() + gaps;
        let cross = c.room.block.unwrap_or_else(|| clamp(natural, c.limits.block));
        let content = c.style.flex.align_content;
        let free = cross - natural;
        if c.is_multi && free > 0.0 && matches!(content.word, AlignWord::Normal | AlignWord::Stretch) {
            let count = lines.len();
            for (i, line) in lines.iter_mut().enumerate() {
                line.cross += share(free, i + 1, count) - share(free, i, count);
            }
        }
        let free = cross - gaps - lines.iter().map(|line| line.cross).sum::<f32>();
        let offsets = if c.is_multi { c.spread(content, free, lines.len(), false) } else { vec![0.0; lines.len()] };
        let mut start = 0.0;
        for (line, offset) in lines.iter().zip(offsets) {
            self.place_line(&c, &mut items[line.items.clone()], line, main, start + offset);
            start += line.cross + c.gap.block;
        }
        let size = Axes::new(main, cross);
        let mut out = Content { block: if c.is_row { natural } else { widest }, rise: Some(0.0), ..Content::default() };
        for item in &mut items {
            // From the corner of the content where the box itself starts.
            if c.flipped.inline {
                item.at.inline = main - item.at.inline - item.size.inline;
            }
            if c.flipped.block {
                item.at.block = cross - item.at.block - item.size.block;
            }
            item.at = item.at.turned(!c.is_row).plus(inner.origin);
        }
        out.baselines = self.flex_baselines(&c, &items, &lines);
        for item in items {
            let moved = moved(self.style(item.id), c.flow, Axes::new(Some(inner.inline), inner.basis));
            let (offset, layout) = (item.at.plus(moved), item.layout);
            out.waiting.extend(layout.waiting.iter().map(|w| w.lifted(item.own, layout.size, offset, c.flow)));
            let margin = c.flow.edges(c.sides_back(item.margin));
            out.children.push(Placed { id: item.id, offset, moved, margin, layout });
        }
        for &id in boxes.boxes[id].children.iter().filter(|id| is_away(self.style(**id))) {
            // It stands as if it were the only item.
            let own = Flow::of(self.style(id));
            let justify = match c.style.flex.justify_content.word {
                AlignWord::SpaceAround | AlignWord::SpaceEvenly => Edge::Center,
                word => c.edge(word, c.flow, true).unwrap_or_default(),
            };
            let align = c.edge(self.aligned(id, &c).word, own, false).unwrap_or_default();
            let edge = Axes::new(justify.flipped(c.flipped.inline), align.flipped(c.flipped.block));
            let at = Axes::new(edge.inline.along(size.inline), edge.block.along(size.block)).turned(!c.is_row);
            out.waiting.push(Waiting { id, offset: at.plus(inner.origin), edge: edge.turned(!c.is_row) });
        }
        out
    }

    /// What align-self says of an item, or align-items of the container.
    fn aligned(&self, id: BoxId, c: &Container) -> Align {
        let own = self.style(id).flex.align_self;
        if own.word == AlignWord::Auto { c.style.flex.align_items } else { own }
    }

    /// The items in their lines, with their main sizes and the size of each line across.
    fn flex_lines(&mut self, id: BoxId, c: &Container, inner: &Inner) -> (Vec<Item>, Vec<Line>) {
        let boxes = self.boxes;
        let mut children = boxes.boxes[id].children.clone();
        children.retain(|id| !is_away(self.style(*id)));
        children.sort_by_key(|id| self.style(*id).flex.order);
        let mut items: Vec<Item> = Vec::with_capacity(children.len());
        for id in children {
            if self.is_over() {
                break;
            }
            items.push(self.flex_item(id, c, inner));
        }
        let room = c.room.inline.unwrap_or(c.limits.inline.1);
        let mut lines: Vec<Line> = Vec::new();
        let (mut first, mut length) = (0, 0.0);
        for (i, item) in items.iter().enumerate() {
            let own = item.hypothetical + item.margin.inline();
            if c.is_multi && i > first && length + c.gap.inline + own > room {
                lines.push(Line { items: first..i, cross: 0.0, baselines: Baselines::default() });
                (first, length) = (i, own);
            } else {
                length += own + if i > first { c.gap.inline } else { 0.0 };
            }
        }
        if !items.is_empty() {
            lines.push(Line { items: first..items.len(), cross: 0.0, baselines: Baselines::default() });
        }
        let widest = lines.iter().map(|line| c.length(&items[line.items.clone()])).fold(0.0, f32::max);
        let main = c.room.inline.unwrap_or_else(|| clamp(widest, c.limits.inline));
        for line in &mut lines {
            let items = &mut items[line.items.clone()];
            flex_out(items, main - c.gap.inline * (items.len() - 1) as f32);
            for item in items.iter_mut() {
                let known = if item.is_along { item.space.forced.block } else { item.space.forced.inline };
                item.layout = self.lay_item(item, known);
                item.size.block = item.layout.size.turned(!item.is_along).block;
                line.cross = line.cross.max(item.outer().block);
                if item.is_on_baseline() {
                    let (is_at_end, before) = c.baseline(item);
                    line.baselines.add(is_at_end, before, item.outer().block - before);
                }
            }
            line.cross = line.cross.max(line.baselines.size());
            if !c.is_multi {
                line.cross = c.room.block.unwrap_or_else(|| clamp(line.cross, c.limits.block));
            }
        }
        (items, lines)
    }

    fn flex_item(&mut self, id: BoxId, c: &Container, inner: &Inner) -> Item {
        let boxes = self.boxes;
        let style = &*boxes.boxes[id].style;
        let own = Flow::of(style);
        let is_across = own.is_across(c.flow);
        let is_along = is_across != c.is_row;
        let mut space = self.space_in(inner, is_across);
        if !inner.inline.is_finite() {
            *(if is_across { &mut space.basis.block } else { &mut space.basis.inline }) = None;
        }
        let frame = self.frame(id, &space);
        let l = &style.layout;
        let is_auto = [&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|m| *m == Auto::Auto);
        let auto = c.sides(c.flow.sides(is_auto));
        let margin = c.sides(c.flow.sides(own.edges(frame.margin)));
        let align = self.aligned(id, c);
        let sizes = asked(style).turned(!is_along);
        let [main_size, main_least, main_most] = sizes.inline;
        let [cross_size, cross_least, cross_most] = sizes.block;
        let is_stretched = matches!(align.word, AlignWord::Normal | AlignWord::Stretch | AlignWord::Auto)
            && *cross_size == Size::Auto
            && !auto.block_start
            && !auto.block_end;
        let edges = Axes::new(frame.edge.inline(), frame.edge.block()).turned(!is_along);
        // Across first, because a ratio can make the main size from it.
        let least = self.resolved(id, &space, &frame, cross_least, !is_along).unwrap_or(0.0).max(edges.block);
        let most = self.resolved(id, &space, &frame, cross_most, !is_along).unwrap_or(f32::INFINITY);
        let cross_limits = (least, most);
        let known = match cross_size {
            Size::Auto => c.room.block.filter(|_| is_stretched && !c.is_multi).map(|room| room - margin.block()),
            Size::Length(_) | Size::Stretch => self.resolved(id, &space, &frame, cross_size, !is_along),
            _ => None,
        }
        .map(|size| clamp(size, cross_limits));
        if is_stretched {
            *(if is_along { &mut space.forced.block } else { &mut space.forced.inline }) = known;
        }
        let basis = if style.flex.flex_basis == Size::Auto { main_size } else { &style.flex.flex_basis };
        let is_length = matches!(basis, Size::Length(_));
        let base = self.resolved(id, &space, &frame, basis, is_along);
        let is_definite = c.is_definite || is_length && base.is_some();
        let base = match (base, known) {
            (Some(base), _) => base,
            (None, Some(known)) if self.has_ratio(id) => self.by_ratio(id, &frame, known, is_along).unwrap_or(known),
            _ if is_along => self.content_size(id, &space, &frame, true),
            _ => self.natural_block(id, &space, &frame),
        }
        .max(edges.inline);
        let most = self.resolved(id, &space, &frame, main_most, is_along).unwrap_or(f32::INFINITY);
        let least = match main_least {
            Size::Auto if scrolls(style) => 0.0,
            Size::Auto => {
                let content = self.least_content(id, &space, &frame, is_along);
                let given = if matches!(main_size, Size::Length(_)) {
                    self.resolved(id, &space, &frame, main_size, is_along)
                } else {
                    None
                };
                given.map_or(content, |given| given.min(content)).min(most)
            }
            least => self.resolved(id, &space, &frame, least, is_along).unwrap_or(0.0),
        }
        .max(edges.inline);
        let limits = Axes::new((least, most), cross_limits);
        let hypothetical = clamp(base, limits.inline);
        Item {
            id,
            own,
            is_across,
            is_along,
            frame,
            space,
            margin,
            auto,
            align,
            is_stretched,
            is_definite,
            grow: style.flex.flex_grow,
            shrink: style.flex.flex_shrink,
            base,
            hypothetical,
            is_open: false,
            limits,
            size: Axes::new(hypothetical, 0.0),
            layout: Rc::default(),
            at: Axes::default(),
        }
    }

    /// The least main size that the content of an item can have.
    fn least_content(&mut self, id: BoxId, space: &Space, frame: &Frame, is_along: bool) -> f32 {
        if is_along {
            return self.content_size(id, space, frame, false);
        }
        self.lay(id, &Space { forced: Axes::new(space.forced.inline, None), ..*space }).natural
    }

    /// Lays an item out with its main size, and with this size across if it is settled.
    fn lay_item(&mut self, item: &Item, cross: Option<f32>) -> Rc<Layout> {
        let forced = Axes::new(Some(item.size.inline), cross).turned(!item.is_along);
        let is_loose = !item.is_along && !item.is_definite;
        self.lay(item.id, &Space { forced, is_loose, ..item.space })
    }

    /// Gives the items of one line their last size across and their places.
    fn place_line(&mut self, c: &Container, items: &mut [Item], line: &Line, main: f32, start: f32) {
        let free = main - c.length_of(items, |item| item.size.inline);
        let autos = items.iter().map(|item| item.auto.inline_start as usize + item.auto.inline_end as usize).sum();
        let mut offsets = vec![0.0; items.len()];
        if autos == 0 {
            offsets = c.spread(c.style.flex.justify_content, free, items.len(), true);
        } else if free > 0.0 {
            let mut seen = 0;
            for item in items.iter_mut() {
                for (is_auto, margin) in [
                    (item.auto.inline_start, &mut item.margin.inline_start),
                    (item.auto.inline_end, &mut item.margin.inline_end),
                ] {
                    if is_auto {
                        *margin = share(free, seen + 1, autos) - share(free, seen, autos);
                        seen += 1;
                    }
                }
            }
        }
        let mut at = 0.0;
        for (item, offset) in items.iter_mut().zip(offsets) {
            if item.is_stretched {
                item.size.block = clamp(line.cross - item.margin.block(), item.limits.block);
                item.layout = self.lay_item(item, Some(item.size.block));
            }
            item.at.inline = at + offset + item.margin.inline_start;
            at += item.outer().inline + c.gap.inline;
            let free = line.cross - item.outer().block;
            item.at.block = start + c.across(item, line, free);
        }
    }

    /// The first and the last baseline of the container, from its own start.
    fn flex_baselines(&self, c: &Container, items: &[Item], lines: &[Line]) -> [Option<f32>; 2] {
        let mut order: Vec<&Line> = lines.iter().collect();
        if c.flipped.block && c.is_row {
            order.reverse();
        }
        std::array::from_fn(|n| {
            let is_last = n == 1;
            let line = if is_last { order.last() } else { order.first() }?;
            let items = &items[line.items.clone()];
            let on_line = |item: &&Item| c.is_row && item.is_on_baseline() && item.is_along;
            let item = items.iter().find(on_line).or(if is_last { items.last() } else { items.first() })?;
            let lines = item.layout.baselines[n].filter(|_| !item.is_across);
            let height = item.layout.size.turned(item.is_across).block;
            Some(item.at.block + lines.unwrap_or(align::edge_line(c.flow.mode, height)))
        })
    }

    /// The width of the content that a flex container asks for.
    pub fn width_of_flex(&mut self, id: BoxId, inner: &Inner, is_widest: bool) -> f32 {
        let boxes = self.boxes;
        let c = Container::of(&boxes.boxes[id].style, inner);
        if !c.is_row && c.is_multi && is_widest {
            let (_, lines) = self.flex_lines(id, &c, inner);
            let gaps = c.gap.block * lines.len().saturating_sub(1) as f32;
            return lines.iter().map(|line| line.cross).sum::<f32>() + gaps;
        }
        let (mut sum, mut most, mut count) = (0.0f32, 0.0f32, 0);
        for &child in &boxes.boxes[id].children {
            if is_away(self.style(child)) || self.is_over() {
                continue;
            }
            let width = self.flex_width(child, id, &c, inner, is_widest);
            (sum, most, count) = (sum + width, most.max(width), count + 1);
        }
        if c.is_row && (is_widest || !c.is_multi) {
            sum + c.gap.inline * (count as f32 - 1.0).max(0.0)
        } else {
            most
        }
    }

    /// What an item adds to that width. Its basis is the most it adds if it cannot grow, and the least if it cannot shrink.
    fn flex_width(&mut self, id: BoxId, around: BoxId, c: &Container, inner: &Inner, is_widest: bool) -> f32 {
        let width = self.outer_width(id, around, [inner.block, inner.basis], is_widest);
        if !c.is_row || !matches!(self.style(id).flex.flex_basis, Size::Length(Length::Px(_))) {
            return width;
        }
        let item = self.flex_item(id, c, inner);
        let mut own = width - item.margin.inline();
        if item.grow == 0.0 {
            own = own.min(item.base);
        }
        if item.shrink == 0.0 {
            own = own.max(item.base);
        }
        clamp(own, item.limits.inline) + item.margin.inline()
    }
}

impl Container<'_> {
    /// How long a line of these items is before they flex.
    fn length(&self, items: &[Item]) -> f32 {
        self.length_of(items, |item| item.hypothetical)
    }

    fn length_of(&self, items: &[Item], size: impl Fn(&Item) -> f32) -> f32 {
        let gaps = self.gap.inline * items.len().saturating_sub(1) as f32;
        items.iter().map(|item| size(item) + item.margin.inline()).sum::<f32>() + gaps
    }

    /// Whether the baseline of an item is measured from the end of its line, and how far it is from there with the margin.
    fn baseline(&self, item: &Item) -> (bool, f32) {
        let is_last = item.align.word == AlignWord::LastBaseline;
        let (is_at_end, before) = align::baseline(&item.layout, item.own, self.flow, !self.is_row, is_last);
        let is_at_end = is_at_end != self.flipped.block;
        (is_at_end, before + if is_at_end { item.margin.block_end } else { item.margin.block_start })
    }

    /// Where an item starts in its line, seen across. This much is free in the line.
    fn across(&self, item: &mut Item, line: &Line, free: f32) -> f32 {
        let margin = &mut item.margin;
        match (item.auto.block_start, item.auto.block_end) {
            (false, false) => {}
            // What does not fit sticks out at the end of the box, also if the lines stack in reverse.
            _ if free < 0.0 => {
                if item.auto.block_start && self.flipped.block {
                    margin.block_start = free;
                } else if item.auto.block_end && !self.flipped.block {
                    margin.block_end = free;
                }
            }
            (true, true) => {
                margin.block_start = snap(free as f64 / 2.0);
                margin.block_end = free - margin.block_start;
            }
            (true, false) => margin.block_start = free,
            (false, true) => margin.block_end = free,
        }
        if item.auto.block_start || item.auto.block_end {
            return item.margin.block_start;
        }
        let shift = if item.is_on_baseline() {
            let (is_at_end, before) = self.baseline(item);
            let from_edge = line.baselines.before(is_at_end) - before;
            if is_at_end { free - from_edge } else { from_edge }
        } else {
            let is_safe = free < 0.0 && item.align.is_safe == Some(true);
            let word = if is_safe { AlignWord::Start } else { item.align.word };
            self.edge(word, item.own, false).unwrap_or_default().along(free)
        };
        item.margin.block_start + shift
    }
}

/// Lets the items of one line grow or shrink into the room.
fn flex_out(items: &mut [Item], room: f32) {
    let margins: f32 = items.iter().map(|item| item.margin.inline()).sum();
    let room = room - margins;
    let grows = items.iter().map(|item| item.hypothetical).sum::<f32>() < room;
    let factor = |item: &Item| if grows { item.grow } else { item.shrink } as f64;
    let weight = |item: &Item| {
        let edge = if item.is_along { item.frame.edge.inline() } else { item.frame.edge.block() };
        if grows { factor(item) } else { factor(item) * (item.base - edge).max(0.0) as f64 }
    };
    for item in items.iter_mut() {
        let is_settled = if grows { item.base > item.hypothetical } else { item.base < item.hypothetical };
        item.size.inline = item.hypothetical;
        item.is_open = factor(item) != 0.0 && !is_settled;
    }
    let free = |items: &[Item]| {
        room - items.iter().map(|item| if item.is_open { item.base } else { item.size.inline }).sum::<f32>()
    };
    let first = free(items) as f64;
    while items.iter().any(|item| item.is_open) {
        let mut left = free(items) as f64;
        let sum = |of: &dyn Fn(&Item) -> f64| items.iter().filter(|item| item.is_open).map(of).sum::<f64>();
        let (factors, mut weights) = (sum(&factor), sum(&weight));
        if factors < 1.0 && (first * factors).abs() < left.abs() {
            left = first * factors;
        }
        if grows != (left > 0.0) {
            left = 0.0;
        }
        // From the last to the first, each takes its part of what is left, in whole 1/64 pixels. That is how Chromium rounds.
        let mut over = vec![0.0; items.len()];
        for (item, over) in items.iter_mut().zip(&mut over).rev().filter(|(item, _)| item.is_open) {
            let own = weight(item);
            let part = if weights > 0.0 { (left * own / weights * 64.0).round() / 64.0 } else { 0.0 };
            (left, weights) = (left - part, weights - own);
            let wanted = item.base + part as f32;
            item.size.inline = clamp(wanted, item.limits.inline);
            *over = item.size.inline - wanted;
        }
        // Those that a limit holds on the side that counts more keep their size, and the others share again.
        let total: f32 = over.iter().sum();
        for (item, over) in items.iter_mut().zip(over) {
            item.is_open &= total != 0.0 && over * total <= 0.0;
        }
    }
}
