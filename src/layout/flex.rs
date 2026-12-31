//! Flexboxes, after CSS Flexible Box Layout 1. Everything here is seen along the main axis and across it: in `Axes` and `Sides` the main axis stands in the
//! place of inline and the cross axis in that of block, and both start where the first item and the first line do, also if they run in reverse.

use super::align::{self, Baselines, along, share, spread};
use super::block::Content;
use super::geometry::{Axes, Flow, Sides};
use super::position::{Edge, Waiting, edge, moved};
use super::sizes::asked;
use super::tree::{BoxId, Kind, is_away};
use super::{Available, Frame, Inner, Layout, Placed, Space, Work, is_vertical, scrolls};
use crate::style::properties::{Align, AlignWord, Auto, Computed, FlexDirection, FlexWrap, Gap, Size};
use crate::parse::names as n;
use crate::style::values::Length;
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
    /// Whether its content is the least and the most that it can be high. As the least it holds up to the height that is given here.
    by_content: (Option<f32>, bool),
    /// Whether percentages of the size are of something known.
    is_definite: Axes<bool>,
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
    /// Which of its size across, the least and the most of it are the word that fills the line.
    fills: [bool; 3],
    /// Whether percentages in it are of its main size, and of its size across.
    is_definite: Axes<bool>,
    grow: f32,
    shrink: f32,
    /// The height that its style gives in pixels, in a column of no known height. It is no news to the item until its width changes.
    asked: Option<f32>,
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
    /// The size across that its items ask for.
    natural: f32,
    baselines: Baselines,
}

/// Whether a size is one of the words for the size of the content.
fn is_content(size: &Size) -> bool {
    matches!(size, Size::MinContent | Size::MaxContent | Size::FitContent)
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
        let (is_row, flipped) = directions(style);
        // Without an end the width is only asked for, and nothing is a part of it.
        let inline = Some(inner.inline).filter(|inline| inline.is_finite());
        let gap = |gap: &Gap, basis: Option<f32>| gap.0.as_ref().map_or(0.0, |gap| gap.resolve(basis.unwrap_or(0.0)));
        let [_, least, most] = asked(style).block;
        Container {
            style,
            by_content: (is_content(least).then_some(f32::INFINITY), is_content(most)),
            flow: inner.flow,
            is_row,
            is_multi: flex.flex_wrap != FlexWrap::Nowrap,
            flipped,
            room: Axes::new(inline, inner.block).turned(!is_row),
            limits: Axes::new((0.0, f32::INFINITY), (inner.least, inner.most.unwrap_or(f32::INFINITY))).turned(!is_row),
            is_definite: Axes::new(inline.is_some(), inner.basis.is_some()).turned(!is_row),
            gap: Axes::new(gap(&flex.column_gap, inline), gap(&flex.row_gap, inner.basis)).turned(!is_row),
        }
    }

    /// The size of its content along one axis, when its items ask for this much.
    fn settled(&self, natural: f32, is_main: bool) -> f32 {
        let (room, limits) = if is_main { (self.room.inline, self.limits.inline) } else { (self.room.block, self.limits.block) };
        let size = room.unwrap_or_else(|| clamp(natural, limits));
        if is_main == self.is_row {
            return size;
        }
        let (least, most) = self.by_content;
        let most = if most { natural.max(limits.0) } else { f32::INFINITY };
        clamp(size, (least.map_or(0.0, |held| natural.min(held)), most))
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
                // They go along the lines, or from left to right where the lines stack that way. Else they mean the start.
                let is_level = is_inline || self.flow.is_vertical();
                let far = if is_inline { self.flow.is_rtl } else { self.flow.far().block };
                Edge::Start.flipped(is_level && far != (word == AlignWord::Right)).flipped(is_flipped)
            }
            word => edge(word, self.flow, own, is_inline)?.flipped(is_flipped),
        })
    }

    fn spread(&self, align: Align, free: f32, count: usize, is_main: bool) -> Vec<f32> {
        let is_flipped = if is_main { self.flipped.inline } else { self.flipped.block };
        spread(align, free, count, is_flipped, |word| self.edge(word, self.flow, is_main))
    }
}

impl Work<'_> {
    pub fn flex(&mut self, id: BoxId, inner: &Inner) -> Content {
        let boxes = self.boxes;
        let mut c = Container::of(&boxes.boxes[id].style, inner);
        if self.has_ratio(id) {
            // The height goes by the ratio, but gives way to the content where that is its least.
            c.by_content = (inner.grows.then_some(inner.most.unwrap_or(f32::INFINITY)), false);
        }
        let (mut items, mut lines) = self.flex_lines(id, &c, inner);
        let widest = lines.iter().map(|line| c.length(&items[line.items.clone()])).fold(0.0, f32::max);
        let main = c.settled(widest, true);
        let gaps = c.gap.block * lines.len().saturating_sub(1) as f32;
        let natural = lines.iter().map(|line| line.cross).sum::<f32>() + gaps;
        let cross = c.settled(natural, false);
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
        let asked = gaps + lines.iter().map(|line| line.natural).sum::<f32>();
        let mut out = Content { block: if c.is_row { asked } else { widest }, rise: Some(0.0), ..Content::default() };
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
            let align = c.edge(self.item_align(id, &c).word, own, false).unwrap_or_default();
            let edge = Axes::new(justify.flipped(c.flipped.inline), align.flipped(c.flipped.block));
            let at = Axes::new(edge.inline.along(size.inline), edge.block.along(size.block)).turned(!c.is_row);
            out.waiting.push(Waiting { id, offset: at.plus(inner.origin), edge: edge.turned(!c.is_row), area: None, is_in_column: !c.is_row });
        }
        out
    }

    /// What align-self says of an item, or align-items of the container.
    fn item_align(&self, id: BoxId, c: &Container) -> Align {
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
        // In a container whose size is known only a size that could have changed beside other items is still taken as it was asked.
        if c.is_definite.inline {
            let is_alone = items.len() == 1 && *asked(c.style).block[0] != Size::Auto;
            items.iter_mut().filter(|item| is_alone || item.grow == 0.0 && item.shrink == 0.0).for_each(|item| item.asked = None);
        }
        // Columns break in the height that was given, also if the content then holds the box higher.
        let given = inner.basis.filter(|_| !c.is_row).unwrap_or(f32::INFINITY);
        let room = c.room.inline.map_or(c.limits.inline.1, |room| room.min(given));
        let mut lines: Vec<Line> = Vec::new();
        let (mut first, mut length) = (0, 0.0);
        for (i, item) in items.iter().enumerate() {
            let own = item.hypothetical + item.margin.inline();
            if c.is_multi && i > first && length + c.gap.inline + own > room {
                lines.push(Line { items: first..i, cross: 0.0, natural: 0.0, baselines: Baselines::default() });
                (first, length) = (i, own);
            } else {
                length += own + if i > first { c.gap.inline } else { 0.0 };
            }
        }
        if !items.is_empty() {
            lines.push(Line { items: first..items.len(), cross: 0.0, natural: 0.0, baselines: Baselines::default() });
        }
        let widest = lines.iter().map(|line| c.length(&items[line.items.clone()])).fold(0.0, f32::max);
        let main = c.settled(widest, true);
        for line in &mut lines {
            let items = &mut items[line.items.clone()];
            flex_out(items, main - c.gap.inline * (items.len() - 1) as f32);
            for item in items.iter_mut() {
                let known = item.space.forced.turned(!item.is_along).block;
                item.layout = self.lay_item(item, known);
                item.size.block = item.layout.size.turned(!item.is_along).block;
                line.cross = line.cross.max(item.outer().block);
                if item.is_on_baseline() {
                    let (is_at_end, before) = c.baseline(item);
                    line.baselines.add(is_at_end, before, item.outer().block - before);
                }
            }
            line.cross = line.cross.max(line.baselines.size());
            line.natural = line.cross;
            if !c.is_multi {
                line.cross = c.settled(line.cross, false);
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
            let (room, basis) = (&mut space.available, &mut space.basis);
            *(if is_across { &mut room.block } else { &mut room.inline }) = Available::Max;
            *(if is_across { &mut basis.block } else { &mut basis.inline }) = None;
        }
        let frame = self.frame(id, &space);
        let l = &style.layout;
        let is_auto = [&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|m| *m == Auto::Auto);
        let auto = c.sides(c.flow.sides(is_auto));
        let margin = c.sides(c.flow.sides(own.edges(frame.margin)));
        let align = self.item_align(id, c);
        let sizes = asked(style).turned(!is_along);
        let [main_size, main_least, main_most] = sizes.inline;
        let [cross_size, cross_least, cross_most] = sizes.block;
        let fills = sizes.block.map(|size| *size == Size::Stretch);
        let is_stretched = fills[0]
            || matches!(align.word, AlignWord::Normal | AlignWord::Stretch | AlignWord::Auto)
                && *cross_size == Size::Auto
                && !auto.block_start
                && !auto.block_end;
        let edges = Axes::new(frame.edge.inline(), frame.edge.block()).turned(!is_along);
        // Across first, because a ratio can make the main size from it.
        let has_ratio = self.has_ratio(id);
        // With a ratio a size by content follows from the main size, so it is no limit before that is known.
        let limit = |work: &mut Self, size: &Size| {
            let is_open = has_ratio && is_along && is_content(size);
            let space = Space { is_loose: has_ratio && !is_along && !is_across, ..space };
            if is_open { None } else { work.resolved(id, &space, &frame, size, !is_along) }
        };
        let least = limit(self, cross_least).unwrap_or(0.0).max(edges.block);
        let most = limit(self, cross_most).unwrap_or(f32::INFINITY);
        let cross_limits = (least, most);
        let known = match cross_size {
            Size::Auto => c
                .room
                .block
                .filter(|_| is_stretched && !c.is_multi && c.is_definite.block)
                .map(|room| room - margin.block()),
            Size::Length(_) | Size::Stretch => self.resolved(id, &space, &frame, cross_size, !is_along),
            _ => None,
        }
        .map(|size| clamp(size, cross_limits));
        if is_stretched {
            *(if is_along { &mut space.forced.block } else { &mut space.forced.inline }) = known;
        }
        let basis = if style.flex.flex_basis == Size::Auto { main_size } else { &style.flex.flex_basis };
        // What the content asks for down a column does not hang on the height that the item has by its style.
        let along = Space { is_loose: !is_along && !is_across, ..space };
        let is_length = |size: &Size| matches!(size, Size::Length(_));
        // A length that is given to a table does not count its captions, but the item does.
        let captions = if is_along { 0.0 } else { self.caption_height(id, &along) };
        let main_length = |work: &mut Self, size: &Size| {
            let length = work.resolved(id, &along, &frame, size, is_along);
            length.map(|length| if is_length(size) { length + captions } else { length })
        };
        let base = main_length(self, basis);
        // With a ratio the size across, or its limits, count for the content too.
        let known_ratio = known.and_then(|known| self.by_ratio(id, &frame, known, is_along));
        let ratio_limits = (
            self.by_ratio(id, &frame, least, is_along).unwrap_or(0.0),
            self.by_ratio(id, &frame, most, is_along).unwrap_or(f32::INFINITY),
        );
        let is_definite =
            c.is_definite.inline || is_length(basis) && base.is_some() || known_ratio.is_some() || !is_along && has_ratio;
        let base = match base.or(known_ratio) {
            Some(base) if is_length(basis) || *basis == Size::Stretch => base,
            Some(base) => clamp(base, ratio_limits),
            // With only a ratio it asks for all of the room.
            _ if is_along && self.fills(id) && let Available::Length(room) = space.available.inline => room - frame.margin.inline(),
            _ if is_along => clamp(self.content_size(id, &space, &frame, true), ratio_limits),
            _ => self.natural_block(id, &along, &frame),
        }
        .max(edges.inline);
        // Lines that run across are asked with the height that the item has.
        let most = if is_content(main_most) && !is_along && is_across && !has_ratio {
            Some(self.least_content(id, &space, &frame, false))
        } else {
            main_length(self, main_most)
        };
        let most = most.map(|most| if is_content(main_most) { clamp(most, ratio_limits) } else { most }).unwrap_or(f32::INFINITY);
        let least = match main_least {
            // Only an axis that scrolls makes the least size nothing. One that is clipped beside it does not.
            Size::Auto if scrolls(style) && boxes.boxes[id].scrolled.turned(!is_along).inline => 0.0,
            Size::Auto => {
                let content = self.least_content(id, &space, &frame, is_along);
                let content = match known_ratio {
                    // What comes from outside has no other content than its ratio makes.
                    Some(by_ratio) if self.natural(id).is_some() => by_ratio,
                    Some(by_ratio) if is_along => by_ratio.max(content),
                    Some(by_ratio) => by_ratio.max(content).min(ratio_limits.1),
                    None if !is_along && has_ratio => {
                        clamp(content, ratio_limits).max(self.natural_block(id, &along, &frame))
                    }
                    None => clamp(content, ratio_limits),
                };
                let mut given = main_length(self, main_size);
                if given.is_none() && (is_length(main_size) || *main_size == Size::Stretch) && !is_along && has_ratio {
                    given = Some(self.natural_block(id, &along, &frame));
                }
                let given = given.map(|given| if is_length(main_size) { given } else { clamp(given, ratio_limits) });
                given.map_or(content, |given| given.min(content)).min(most)
            }
            least => main_length(self, least).unwrap_or(0.0),
        }
        .max(edges.inline);
        // No table is smaller than its content, whatever its style says.
        let is_table = boxes.boxes[id].kind == Kind::Table;
        let least = if is_table { least.max(self.least_content(id, &space, &frame, is_along)) } else { least };
        let limits = Axes::new((least, most), cross_limits);
        let hypothetical = clamp(base, limits.inline);
        let is_asked = !is_across && matches!(main_size, Size::Length(Length::Px(_)));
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
            fills,
            is_definite: Axes::new(is_definite, is_stretched || known.is_some()),
            grow: style.flex.flex_grow,
            shrink: style.flex.flex_shrink,
            asked: if is_asked { main_length(self, main_size) } else { None },
            base,
            hypothetical,
            is_open: false,
            limits,
            size: Axes::new(hypothetical, 0.0),
            layout: Rc::default(),
            at: Axes::default(),
        }
    }

    /// Whether it is a flexbox whose items stand one below the other.
    pub fn is_column(&self, id: BoxId) -> bool {
        self.boxes.boxes[id].kind == Kind::Flex && !directions(self.style(id)).0
    }

    /// The least main size that the content of an item can have.
    fn least_content(&mut self, id: BoxId, space: &Space, frame: &Frame, is_along: bool) -> f32 {
        if is_along {
            let is_open = [n::IFRAME, n::EMBED, n::OBJECT, n::VIDEO, n::CANVAS].into_iter().any(|name| self.is_page_part(id, name));
            if !is_open && self.can_shrink(id) {
                // Its percentages are of nothing here.
                let boxes = self.boxes;
                let space = Space { basis: Axes::new(Some(0.0), space.basis.block), ..*space };
                let [size, _, most] = asked(&boxes.boxes[id].style).inline;
                let is_share = !matches!(size, Size::Length(Length::Px(_)));
                let size = self.resolved(id, &space, frame, size, true).filter(|_| is_share);
                let most = self.resolved(id, &space, frame, most, true).unwrap_or(f32::INFINITY);
                return size.unwrap_or_else(|| self.content_size(id, &space, frame, false)).min(most);
            }
            return self.content_size(id, space, frame, false);
        }
        if Flow::of(self.style(id)).is_vertical() != is_vertical(space.parent) {
            let layout = self.lay(id, &Space { forced: Axes::new(space.forced.inline, None), ..*space });
            // The only line of a flexbox is as high as the box, so it asks for all of it.
            let style = self.style(id);
            let is_line = self.boxes.boxes[id].kind == Kind::Flex
                && !self.is_column(id)
                && style.flex.flex_wrap == FlexWrap::Nowrap;
            return if is_line { layout.size.block } else { layout.natural };
        }
        self.content_block(id, space)
    }

    /// Lays an item out with its main size, and with this size across if it is settled.
    fn lay_item(&mut self, item: &Item, cross: Option<f32>) -> Rc<Layout> {
        let mut forced = Axes::new(Some(item.size.inline), cross).turned(!item.is_along);
        let is_across = Flow::of(self.style(item.id)).is_vertical() != is_vertical(item.space.parent);
        if is_across && !item.is_along && forced.inline.is_none() && *asked(self.style(item.id)).block[0] == Size::Auto && self.has_filled_rows(item.id) {
            // Its lines are as long as they are with rows that nothing fills yet.
            let space = Space { forced: Axes::default(), stretch: Axes::default(), ..item.space };
            let frame = self.frame(item.id, &space);
            forced.inline = Some(self.inline_size(item.id, &space, &frame));
        }
        let mut is_loose = !item.is_definite.turned(!item.is_along).block && forced.block.is_some();
        if !item.is_along {
            // What was measured stays as it is, unless the size changes or something in the item hangs on it.
            let measured = Space { forced: Axes::new(forced.inline, None), is_loose: true, ..item.space };
            let measured = self.lay(item.id, &measured);
            let main = Some(item.size.inline);
            let has_part = || measured.children.iter().any(|child| self.is_part(item.id, child));
            // Of lines that run across those of a child count here, if they are no part of the height, and without a height of its own all.
            let flow = Flow::of(self.style(item.id));
            let goes_across = |child: &Placed| Flow::of(self.style(child.id)).is_across(flow) && !self.is_part(item.id, child);
            let is_open = *asked(self.style(item.id)).block[0] == Size::Auto;
            let has_deep = is_open && measured.children.iter().any(|child| child.layout.has_across);
            let hangs = !is_loose && (measured.hangs || self.has_filled_rows(item.id)) || measured.children.iter().any(goes_across)
                || has_deep;
            let has_own = is_loose && !is_open;
            if !hangs && !has_own && main == Some(measured.size.block) && !self.has_ratio(item.id) {
                return measured;
            }
            if main == Some(measured.size.block) && (!measured.hangs || is_loose) && self.is_column(item.id) && !self.has_ratio(item.id) {
                // Its columns were measured before anything was known of its height.
                forced.inline = Some(measured.size.inline);
            }
            let has_least = self.has_ratio(item.id) && *asked(self.style(item.id)).block[1] != Size::Auto;
            is_loose |= !hangs && !has_least && (main == Some(measured.size.block) || main == item.asked && !has_part());
        }
        self.lay(item.id, &Space { forced, is_loose, ..item.space })
    }

    /// Gives the items of one line their last size across and their places.
    fn place_line(&mut self, c: &Container, items: &mut [Item], line: &Line, main: f32, start: f32) {
        let free = main - c.length_of(items, |item| item.size.inline);
        let autos = items.iter().map(|item| item.auto.inline_start as usize + item.auto.inline_end as usize).sum();
        let mut offsets = vec![0.0; items.len()];
        if autos == 0 || free <= 0.0 {
            offsets = c.spread(c.style.flex.justify_content, free, items.len(), true);
        } else {
            let mut seen = 0;
            for item in items.iter_mut() {
                for (is_auto, margin) in [
                    (item.auto.inline_start, &mut item.margin.inline_start),
                    (item.auto.inline_end, &mut item.margin.inline_end),
                ] {
                    if is_auto {
                        let part = if c.flipped.inline { autos - 1 - seen } else { seen };
                        *margin = share(free, part + 1, autos) - share(free, part, autos);
                        seen += 1;
                    }
                }
            }
        }
        let mut at = 0.0;
        for (item, offset) in items.iter_mut().zip(offsets) {
            if item.is_stretched || item.fills != [false; 3] {
                let room = line.cross - item.margin.block();
                let edge = Axes::new(item.frame.edge.inline(), item.frame.edge.block()).turned(!item.is_along).block;
                let (least, most) = item.limits.block;
                let limits =
                    (if item.fills[1] { room.max(edge) } else { least }, if item.fills[2] { room.max(edge) } else { most });
                let [_, least, most] = asked(self.style(item.id)).turned(!item.is_along).block;
                let by_ratio = self.by_ratio(item.id, &item.frame, item.size.inline, !item.is_along);
                let can_hold = item.is_stretched && (item.is_along || by_ratio.is_some());
                let by_content = [least, most].map(|size| can_hold && is_content(size));
                let limits = (
                    if by_content[0] { by_ratio.unwrap_or(0.0) } else { limits.0 },
                    if by_content[1] { by_ratio.unwrap_or(f32::INFINITY) } else { limits.1 },
                );
                let size = clamp(if item.is_stretched { room } else { item.size.block }, limits);
                // Chromium lays an item out again only if its size changes, or if something in it is a part of its height.
                let hangs = item.is_along
                    && (item.layout.hangs || item.layout.has_across || self.is_column(item.id) || self.has_filled_rows(item.id))
                    && !self.has_ratio(item.id);
                if size != item.size.block || hangs {
                    if size != item.size.block {
                        item.asked = None;
                    }
                    item.size.block = size;
                    item.layout = self.lay_item(item, Some(size));
                    let natural = item.layout.natural;
                    let held = clamp(
                        size,
                        (
                            if by_content[0] { natural.max(limits.0) } else { limits.0 },
                            if by_content[1] { natural } else { f32::INFINITY },
                        ),
                    );
                    if by_ratio.is_none() && held != size {
                        // What is in it has seen the whole line, and still is a limit to its height.
                        item.size.block = held;
                        let forced = Axes::new(item.size.inline, held).turned(!item.is_along);
                        let forced = Axes::new(Some(forced.inline), Some(forced.block));
                        item.layout = self.lay(item.id, &Space { forced, whole: Some(size), ..item.space });
                    }
                }
            }
            item.at.inline = at + offset + item.margin.inline_start;
            at += item.outer().inline + c.gap.inline;
            let free = line.cross - item.outer().block;
            item.at.block = start + c.across(item, line, free);
        }
    }

    /// The first and the last baseline of the container, from its own start.
    fn flex_baselines(&self, c: &Container, items: &[Item], lines: &[Line]) -> [Option<f32>; 3] {
        let mut order: Vec<&Line> = lines.iter().collect();
        if c.flipped.block && c.is_row {
            order.reverse();
        }
        std::array::from_fn(|n| {
            let is_last = n > 0;
            let line = if is_last { order.last() } else { order.first() }?;
            let items = &items[line.items.clone()];
            let on_line = |item: &&Item| c.is_row && item.is_on_baseline() && item.is_along;
            // Where the items run in reverse the last one stands first.
            let is_first = is_last == c.flipped.inline;
            let item = items.iter().find(on_line).or(if is_first { items.first() } else { items.last() })?;
            let lines = item.layout.baselines[is_last as usize].filter(|_| !item.is_across);
            let height = item.layout.size.turned(item.is_across).block;
            Some(item.at.block + lines.unwrap_or(align::edge_line(c.style, c.flow.mode, height)))
        })
    }

    /// The width of the content that a flex container asks for.
    pub fn width_of_flex(&mut self, id: BoxId, inner: &Inner, is_widest: bool) -> f32 {
        let boxes = self.boxes;
        let c = Container::of(&boxes.boxes[id].style, inner);
        if !c.is_row && c.is_multi && is_widest {
            // The lines break as they will, but an item is as wide as its content asks for, whatever a ratio makes of its height.
            let (items, lines) = self.flex_lines(id, &c, inner);
            let mut sum = c.gap.block * lines.len().saturating_sub(1) as f32;
            for line in lines {
                let widths = items[line.items.clone()].iter().map(|item| self.flex_width(item.id, id, &c, inner, true));
                let widest = widths.fold(0.0, f32::max);
                // The baselines were measured with the widths that ratios made.
                let laid = items[line.items].iter().map(|item| item.outer().block).fold(0.0, f32::max);
                sum += widest.max(line.baselines.size() - (laid - widest));
            }
            return sum;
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
            let sum = sum + c.gap.inline * (count as f32 - 1.0).max(0.0);
            // Negative margins make it no narrower than it is with every item on a line of its own.
            if c.is_multi { sum.max(self.width_of_flex(id, inner, false)) } else { sum }
        } else {
            most
        }
    }

    /// What an item adds to that width. Its basis is the most it adds if it cannot grow, and the least if it cannot shrink.
    fn flex_width(&mut self, id: BoxId, around: BoxId, c: &Container, inner: &Inner, is_widest: bool) -> f32 {
        if !c.is_row {
            return self.outer_width(id, around, [inner.block, inner.basis], is_widest);
        }
        let item = self.flex_item(id, c, inner);
        let mut own = if item.is_along {
            // A height that it takes from the container makes a width through a ratio.
            // A least width of fit-content is min-content here, which only shows if the width is not that of the content.
            let [size, least, _] = asked(self.style(id)).inline;
            let is_least = *least == Size::FitContent && matches!(size, Size::Length(Length::Px(_)) | Size::MinContent);
            let room = if is_widest && !is_least { Available::Max } else { Available::Min };
            let space = Space { available: Axes::new(room, item.space.available.block), ..item.space };
            self.inline_size(id, &space, &item.frame)
        } else if item.is_stretched && !c.is_multi {
            // Its lines are as long as the room, and a ratio can make a width from them.
            self.lay(id, &Space { stretch: Axes::new(true, false), ..item.space }).size.block
        } else {
            self.outer_width(id, around, [inner.block, inner.basis], is_widest) - item.margin.inline()
        };
        // Items on lines of their own do not count their basis.
        let is_alone = c.is_multi && !is_widest;
        if is_alone || !matches!(self.style(id).flex.flex_basis, Size::Length(Length::Px(_))) {
            return own + item.margin.inline();
        }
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
        let (is_at_end, before) = align::baseline(&item.layout, item.own, self.style, !self.is_row, is_last);
        // Where the lines stack in reverse the other edge of the item faces that end.
        let before = if self.flipped.block { item.size.block - before } else { before };
        (is_at_end, before + if is_at_end { item.margin.block_end } else { item.margin.block_start })
    }

    /// Where an item starts in its line, seen across. This much is free in the line.
    fn across(&self, item: &mut Item, line: &Line, free: f32) -> f32 {
        let margin = &mut item.margin;
        match (item.auto.block_start, item.auto.block_end) {
            (false, false) => {}
            // What does not fit sticks out at the end, and the margins stay 0.
            _ if free < 0.0 => {}
            (true, true) => {
                margin.block_start = along(Edge::Center, free, self.flipped.block);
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
            along(self.edge(word, item.own, false).unwrap_or_default(), free, self.flipped.block)
        };
        item.margin.block_start + shift
    }
}

/// Whether the lines and the blocks of a flexbox run in reverse, along its own axes.
pub fn reversed(style: &Computed, kind: Kind) -> Axes<bool> {
    if kind != Kind::Flex {
        return Axes::default();
    }
    let (is_row, flipped) = directions(style);
    flipped.turned(!is_row)
}

/// Whether the main axis runs along the lines, and what runs in reverse along the main axis and across.
fn directions(style: &Computed) -> (bool, Axes<bool>) {
    let (direction, wrap) = (style.flex.flex_direction, style.flex.flex_wrap);
    let is_reverse = matches!(direction, FlexDirection::RowReverse | FlexDirection::ColumnReverse);
    (
        matches!(direction, FlexDirection::Row | FlexDirection::RowReverse),
        Axes::new(is_reverse, wrap == FlexWrap::WrapReverse),
    )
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
            left = (first * factors * 64.0).trunc() / 64.0;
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
