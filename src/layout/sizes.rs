//! How wide and how high a box is: lengths, percentages, the words for sizes by content, limits, and the preferred ratio.

use super::floats::{Row, clears};
use super::geometry::{Axes, Flow};
use super::tree::{BoxId, Kind, is_away};
use super::{Available, Frame, Inner, Space, Work, bits};
use crate::parse::names as n;
use crate::pictures::Natural;
use crate::style::properties::{BoxSizing, Computed, Float, Px, Size};
use crate::style::values::{Length, snap};

/// The preferred width for each pixel of height, in the axes of the box.
#[derive(Clone, Copy)]
struct Ratio {
    inline: f64,
    block: f64,
    of_border_box: bool,
}

impl Ratio {
    /// The border box size along one axis from that along the other.
    fn apply(self, from: f32, (from_edge, to_edge): (f32, f32), factor: f64) -> f32 {
        if self.of_border_box {
            snap(from as f64 * factor).max(to_edge)
        } else {
            snap((from - from_edge).max(0.0) as f64 * factor) + to_edge
        }
    }

    fn to_block(self, inline: f32, frame: &Frame) -> f32 {
        self.apply(inline, (frame.edge.inline(), frame.edge.block()), self.block / self.inline)
    }

    fn to_inline(self, block: f32, frame: &Frame) -> f32 {
        self.apply(block, (frame.edge.block(), frame.edge.inline()), self.inline / self.block)
    }
}

/// The size a box asks for, its least and its most.
pub fn asked(style: &Computed) -> Axes<[&Size; 3]> {
    let l = &style.layout;
    Axes::new([&l.width, &l.min_width, &l.max_width], [&l.height, &l.min_height, &l.max_height])
        .turned(Flow::of(style).is_vertical())
}

/// A length, or None if it is a word or a percentage of nothing known.
fn length(size: &Size, basis: Option<f32>) -> Option<f32> {
    match size {
        Size::Length(length @ Length::Px(_)) => Some(length.resolve(0.0)),
        Size::Length(length) => basis.map(|basis| length.resolve(basis)),
        _ => None,
    }
    .map(|length| length.max(0.0))
}

/// A least size is of nothing if it is of what is not known.
fn length_or_zero(size: &Size, basis: Option<f32>) -> Option<f32> {
    length(size, basis.or(Some(0.0)))
}

impl Work<'_> {
    fn ratio(&self, id: BoxId) -> Option<Ratio> {
        let boxed = &self.boxes.boxes[id];
        let layout = &boxed.style.layout;
        let is_free = self.contained(id) == Axes::default();
        let natural = if let Kind::Replaced(natural) = boxed.kind { natural.ratio.filter(|_| is_free) } else { None };
        let (asked, has_auto) = (&layout.aspect_ratio.ratio, layout.aspect_ratio.has_auto);
        let (width, height) = natural.filter(|_| has_auto).or(*asked)?;
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return None;
        }
        let size = Axes::new(width as f64, height as f64).turned(Flow::of(&boxed.style).is_vertical());
        let of_border_box = !has_auto && layout.box_sizing == BoxSizing::BorderBox;
        Some(Ratio { inline: size.inline, block: size.block, of_border_box })
    }

    pub fn natural(&self, id: BoxId) -> Option<Axes<f32>> {
        let boxed = &self.boxes.boxes[id];
        let Kind::Replaced(natural) = boxed.kind else { return None };
        // With only a ratio it fills the room, and asks for none.
        let usual = if natural.ratio.is_some() { (0.0, 0.0) } else { (300.0, 150.0) };
        let (width, height) = natural.size(usual);
        Some(Axes::new(width, height).turned(Flow::of(&boxed.style).is_vertical()))
    }

    /// The size that stands for the content where the content itself counts nothing, in each axis.
    pub fn contained(&self, id: BoxId) -> Axes<Option<f32>> {
        let style = self.style(id);
        let (contain, layout) = (&style.paint.contain, &style.layout);
        let is_all = contain.has("size") || contain.has("strict") || layout.container_type.has("size");
        let is_inline = is_all || contain.has("inline-size") || layout.container_type.has("inline-size");
        let size = Axes::new(layout.contain_intrinsic_width, layout.contain_intrinsic_height)
            .turned(Flow::of(style).is_vertical());
        let known = |size: Option<Px>| snap(size.map_or(0.0, |Px(px)| px) as f64);
        Axes::new(is_inline.then(|| known(size.inline)), is_all.then(|| known(size.block)))
    }

    /// Something from outside that has a ratio and no size.
    pub fn fills(&self, id: BoxId) -> bool {
        matches!(self.boxes.boxes[id].kind, Kind::Replaced(Natural { width: None, height: None, ratio: Some(_) }))
    }

    /// In Chromium a control does so only by its width, and one that is a button or a box to tick never.
    pub fn can_shrink(&self, id: BoxId) -> bool {
        let is_share = !matches!(self.style(id).layout.width, Size::Length(Length::Px(_)) | Size::Auto);
        match self.boxes.boxes[id].kind {
            _ if self.is_page_part(id, n::INPUT) => is_share && super::controls::is_wide(self.tree, self.boxes.boxes[id].node),
            _ if [n::SELECT, n::TEXTAREA, n::METER, n::PROGRESS].into_iter().any(|name| self.is_page_part(id, name)) => is_share,
            kind => matches!(kind, Kind::Replaced(_)),
        }
    }

    pub fn has_ratio(&self, id: BoxId) -> bool {
        self.ratio(id).is_some()
    }

    /// The width of the border box.
    pub fn inline_size(&mut self, id: BoxId, space: &Space, frame: &Frame) -> f32 {
        let boxes = self.boxes;
        let style = &boxes.boxes[id].style;
        let [size, least, most] = asked(style).inline;
        let edge = frame.edge.inline();
        let is_border = style.layout.box_sizing == BoxSizing::BorderBox;
        let outer = |length: f32| if is_border { length.max(edge) } else { length + edge };
        let room = match space.available.inline {
            Available::Length(room) => Some((room - frame.margin.inline()).max(edge)),
            _ => None,
        };
        let block = self.block_size(id, space, frame, None, None);
        let ratio = self.ratio(id);
        let fit = |work: &mut Self| match (space.available.inline, room) {
            (Available::Min, _) => work.content_size(id, space, frame, false),
            (_, Some(room)) => {
                let most = match boxes.boxes[id].kind {
                    // Where there is room, a table is so wide that the percentages of its columns are right.
                    Kind::Table => work.width_of_table(id, true, true) + edge,
                    _ => work.content_size(id, space, frame, true),
                };
                // The narrow width is asked for only if it can count.
                if most <= room { most } else { room.max(work.content_size(id, space, frame, false)) }
            }
            _ => work.content_size(id, space, frame, true),
        };
        let by_ratio = ratio.zip(block).map(|(ratio, block)| ratio.to_inline(block, frame));
        let is_word = |size: &Size| {
            matches!(size, Size::Auto | Size::Content | Size::MinContent | Size::MaxContent | Size::FitContent)
        };
        // Limits of the height hold for the width too.
        let limits = ratio.filter(|_| block.is_none()).map(|ratio| {
            let [_, least, most] = asked(style).block;
            let edge = frame.edge.block();
            let limit = |size: &Size, basis| match (size, space.available.block) {
                (Size::Stretch, Available::Length(room)) => Some((room - frame.margin.block()).max(edge)),
                _ => length(size, basis).map(|length| if is_border { length.max(edge) } else { length + edge }),
            };
            let least = limit(least, space.basis.block.or(Some(0.0))).unwrap_or(0.0).max(edge);
            let most = limit(most, space.basis.block).map_or(f32::INFINITY, |most| ratio.to_inline(most, frame));
            (ratio.to_inline(least, frame), most)
        });
        let limited = |width: f32| limits.map_or(width, |(least, most)| width.min(most).max(least));
        let word = |work: &mut Self, size: &Size| match size {
            Size::MinContent | Size::MaxContent | Size::FitContent if by_ratio.is_some() => by_ratio,
            Size::MinContent => Some(limited(work.content_size(id, space, frame, false))),
            Size::MaxContent => Some(limited(work.content_size(id, space, frame, true))),
            Size::FitContent => Some(limited(fit(work))),
            Size::Stretch => room,
            size => length(size, space.basis.inline).map(outer),
        };
        // Two sides that are told to fill the room do so, whatever the ratio says.
        let fills = space.stretch == Axes::new(true, true) && *size == Size::Auto;
        let wanted = word(self, if fills { &Size::Stretch } else { size }).or(by_ratio);
        let is_loose = is_word(size) || length(size, space.basis.inline).is_none();
        let wanted = match wanted {
            Some(wanted) => wanted,
            None if (space.stretch.inline || self.fills(id)) && room.is_some() => limited(room.unwrap_or(0.0)),
            None => word(self, &Size::FitContent).unwrap_or(0.0),
        };
        let mut least_size = length_or_zero(least, space.basis.inline).map(outer).or_else(|| word(self, least));
        let most_size = word(self, most);
        let scrolls = boxes.boxes[id].scrolled;
        let is_replaced = matches!(boxes.boxes[id].kind, Kind::Replaced(_));
        // Chromium asks this of an absolute box also if its width is given.
        let is_loose = is_loose || super::tree::is_away(style);
        // Where the height that it fills makes the width, the content does not count.
        let is_filled = space.is_by_ratio && space.stretch.block && *asked(style).block[0] == Size::Auto;
        if *least == Size::Auto && by_ratio.is_some() && is_loose && !is_filled && !scrolls.inline && !is_replaced {
            // The content still counts, unless it can be scrolled to.
            least_size = Some(self.content_size(id, space, frame, false).min(most_size.unwrap_or(f32::INFINITY)));
        }
        if boxes.boxes[id].kind == Kind::Table {
            least_size = Some(least_size.unwrap_or(0.0).max(self.content_size(id, space, frame, false)));
        }
        wanted.min(most_size.unwrap_or(f32::INFINITY)).max(least_size.unwrap_or(0.0)).max(edge)
    }

    /// The height of the border box. Without a width and the height of the content it is what can be said before: None if it hangs on them.
    pub fn block_size(
        &self,
        id: BoxId,
        space: &Space,
        frame: &Frame,
        inline: Option<f32>,
        content: Option<f32>,
    ) -> Option<f32> {
        if space.forced.block.is_some() {
            return space.forced.block;
        }
        let style = self.style(id);
        let [size, least, most] = asked(style).block;
        let size = match size {
            _ if space.basis.block.is_none() && self.short.contains(&id) => &Size::Length(Length::Px(0.0)),
            _ if space.is_loose => &Size::Auto,
            Size::Auto if space.stretch.block && !(space.is_by_ratio && inline.is_some()) => &Size::Stretch,
            size => size,
        };
        let edge = frame.edge.block();
        let outer = |length: f32| {
            if style.layout.box_sizing == BoxSizing::BorderBox { length.max(edge) } else { length + edge }
        };
        let contained = self.contained(id).block.map(|size| size + edge);
        let content = content.map(|content| contained.unwrap_or(content));
        let natural = self.natural(id).filter(|_| contained.is_none() && !self.fills(id)).map(|natural| natural.block + edge);
        let by_ratio = self.ratio(id).zip(inline).map(|(ratio, inline)| ratio.to_block(inline, frame));
        let word = |size: &Size| match size {
            Size::MinContent | Size::MaxContent | Size::FitContent => by_ratio.or(natural).or(content),
            Size::Stretch => match space.available.block {
                Available::Length(room) => Some((room - frame.margin.block()).max(edge)),
                _ => None,
            },
            size => length(size, space.basis.block).map(outer),
        };
        let is_word = matches!(size, Size::Auto | Size::MinContent | Size::MaxContent | Size::FitContent);
        let scrolls = self.boxes.boxes[id].scrolled;
        let wanted = word(size).or(by_ratio).or(content.map(|content| natural.unwrap_or(content)))?;
        let most = word(most).unwrap_or(f32::INFINITY);
        let mut least_size = length_or_zero(least, space.basis.block).map(outer).or_else(|| word(least)).unwrap_or(0.0);
        if *least == Size::Auto && by_ratio.is_some() && is_word && !scrolls.block && natural.is_none() {
            // The content still counts, unless it can be scrolled to.
            least_size = content.unwrap_or(0.0).min(most);
        }
        Some(wanted.min(most).max(least_size).max(edge))
    }

    /// The height that the content asks for, with border and padding. What comes from outside has its own, or goes by its ratio.
    pub fn asked_block(&self, id: BoxId, inline: f32, content: f32, frame: &Frame) -> f32 {
        let edge = frame.edge.block();
        if let Some(natural) = self.natural(id).filter(|_| self.contained(id).block.is_none()) {
            return self.ratio(id).map_or(natural.block + edge, |ratio| ratio.to_block(inline, frame));
        }
        self.contained(id).block.unwrap_or(content) + edge
    }

    /// The border box size along one axis that a length or a word of the style comes to, for a parent that sets the size itself. None for auto,
    /// and for a percentage of nothing known.
    pub fn resolved(&mut self, id: BoxId, space: &Space, frame: &Frame, size: &Size, is_inline: bool) -> Option<f32> {
        let (edge, margin, basis, room) = if is_inline {
            (frame.edge.inline(), frame.margin.inline(), space.basis.inline, space.available.inline)
        } else {
            (frame.edge.block(), frame.margin.block(), space.basis.block, space.available.block)
        };
        let room = if let Available::Length(room) = room { Some((room - margin).max(edge)) } else { None };
        match size {
            Size::Auto | Size::None | Size::Content => None,
            Size::Length(_) => {
                let is_border = self.style(id).layout.box_sizing == BoxSizing::BorderBox;
                length(size, basis).map(|length| if is_border { length.max(edge) } else { length + edge })
            }
            Size::Stretch => room,
            _ if !is_inline => Some(self.natural_block(id, space, frame)),
            // A height that is known makes the width with a ratio, whatever the word is.
            _ if let Some(ratio) = self.ratio(id)
                && let Some(block) = self.block_size(id, space, frame, None, None) =>
            {
                Some(ratio.to_inline(block, frame))
            }
            Size::MinContent => Some(self.content_size(id, space, frame, false)),
            Size::MaxContent => Some(self.content_size(id, space, frame, true)),
            Size::FitContent => {
                let most = self.content_size(id, space, frame, true);
                Some(room.map_or(most, |room| most.min(room.max(self.content_size(id, space, frame, false)))))
            }
        }
    }

    /// The height of the content in this space, or the one that goes with the width if the box has a ratio.
    pub fn natural_block(&mut self, id: BoxId, space: &Space, frame: &Frame) -> f32 {
        if let Some(ratio) = self.ratio(id) {
            let inline = space.forced.inline.unwrap_or_else(|| self.inline_size(id, space, frame));
            return ratio.to_block(inline, frame);
        }
        self.content_block(id, space)
    }

    /// The same whatever the box says of its height, so percentages in it are of nothing known.
    pub fn content_block(&mut self, id: BoxId, space: &Space) -> f32 {
        self.lay(id, &Space { forced: Axes::new(space.forced.inline, None), is_loose: true, ..*space }).natural
    }

    /// The size along one axis that goes with that along the other, if the box has a ratio.
    pub fn by_ratio(&self, id: BoxId, frame: &Frame, from: f32, is_to_inline: bool) -> Option<f32> {
        self.ratio(id).map(|ratio| if is_to_inline { ratio.to_inline(from, frame) } else { ratio.to_block(from, frame) })
    }

    /// The most that the border box can be high, if that is said in lengths.
    pub fn most_block(&self, id: BoxId, space: &Space, frame: &Frame) -> Option<f32> {
        let style = self.style(id);
        let most = asked(style).block[2];
        if let (Size::Stretch, Available::Length(room)) = (most, space.available.block) {
            return Some((room - frame.margin.block()).max(frame.edge.block()));
        }
        let most = length(most, space.basis.block)?;
        let is_border = style.layout.box_sizing == BoxSizing::BorderBox;
        Some(if is_border { most } else { most + frame.edge.block() })
    }

    /// Without a doctype a percentage looks further out for a height, past boxes that have none.
    pub fn passed_basis(&self, id: BoxId, space: &Space) -> Option<f32> {
        let is_passed = self.quirks
            && !matches!(self.boxes.boxes[id].kind, Kind::Flex | Kind::Grid)
            && !is_away(self.style(id))
            && self.has_auto_height(id);
        space.basis.block.filter(|_| is_passed)
    }

    fn has_auto_height(&self, id: BoxId) -> bool {
        matches!(asked(self.style(id)).block[0], Size::Auto | Size::Length(Length::Percent(_) | Length::Calc(_)))
    }

    /// Without a doctype the elements html and body are at least as high as the window. This is the room that they and their margins fill.
    pub fn filling(&self, id: BoxId, space: &Space) -> Option<f32> {
        self.page_room(id, space).filter(|_| *asked(self.style(id)).block[0] == Size::Auto)
    }

    /// The same room, also if the height of such an element is that of its content. Percentages in it are of this room then.
    pub fn page_room(&self, id: BoxId, space: &Space) -> Option<f32> {
        let is_page = self.quirks
            && (self.is_page_part(id, n::HTML) || self.is_page_part(id, n::BODY))
            && !is_away(self.style(id));
        let [size, least, _] = asked(self.style(id)).block;
        let is_word = |size: &Size| matches!(size, Size::MinContent | Size::MaxContent | Size::FitContent);
        let is_open = is_page && (*size == Size::Auto || is_word(size) || is_word(least));
        match space.available.block {
            Available::Length(room) if is_open => Some(room),
            _ => None,
        }
    }

    /// The width of the border box that the content asks for: without any break if it is the widest, else with every break.
    pub fn content_size(&mut self, id: BoxId, space: &Space, frame: &Frame, is_widest: bool) -> f32 {
        let edge = frame.edge.inline();
        if let Some(size) = self.contained(id).inline {
            return size + edge;
        }
        if let Some(natural) = self.natural(id) {
            return natural.inline + edge;
        }
        let block = self.block_size(id, space, frame, None, None);
        let block = block.map(|block| (block - frame.edge.block()).max(0.0));
        let basis = block.filter(|_| !space.is_loose).or_else(|| self.passed_basis(id, space));
        let most = self.most_block(id, space, frame).map(|most| (most - frame.edge.block()).max(0.0));
        // How often the columns of a grid repeat hangs on the least and the most of its width.
        let mut widths = (None, 0.0);
        if self.boxes.boxes[id].kind == Kind::Grid {
            let is_border = self.style(id).layout.box_sizing == BoxSizing::BorderBox;
            let [_, least, most] = asked(self.style(id)).inline.map(|size| match (size, space.available.inline) {
                (Size::Stretch, Available::Length(room)) => Some((room - frame.margin.inline() - edge).max(0.0)),
                _ => length(size, space.basis.inline).map(|size| if is_border { (size - edge).max(0.0) } else { size }),
            });
            // A least height makes a least width with a ratio, unless the box fills the height of its area.
            let by_ratio = self.ratio(id).filter(|_| !space.is_by_ratio).zip(length(asked(self.style(id)).block[1], space.basis.block)).map(|(ratio, height)| {
                let height = if is_border { height } else { height + frame.edge.block() };
                (ratio.to_inline(height, frame) - edge).max(0.0)
            });
            let least = least.unwrap_or(0.0).max(by_ratio.unwrap_or(0.0));
            widths = (most.map(|most| most.max(least)), least);
        }
        let key = (id, is_widest, [bits(block), bits(basis), bits(most), bits(widths.0), widths.1.to_bits()]);
        if let Some(known) = self.widths.get(&key) {
            return known + edge;
        }
        self.calls += 1;
        let widest = match self.boxes.boxes[id].kind {
            Kind::Lines => self.width_of_lines(id, [block, basis], is_widest),
            Kind::Flex | Kind::Grid => {
                let mut inner = Inner {
                    flow: Flow::of(self.style(id)),
                    origin: Axes::default(),
                    inline: f32::INFINITY,
                    block,
                    basis,
                    most,
                    least: 0.0,
                    grows: false,
                    joins: (false, false),
                    at: super::At::default(),
                };
                if self.boxes.boxes[id].kind == Kind::Flex {
                    self.width_of_flex(id, &inner, is_widest)
                } else {
                    let is_border = self.style(id).layout.box_sizing == BoxSizing::BorderBox;
                    let within = |size: f32, edge: f32| if is_border { (size - edge).max(0.0) } else { size };
                    // Items can go by the least height, if they have a ratio.
                    let height = length(asked(self.style(id)).block[1], space.basis.block);
                    inner.least = height.map_or(0.0, |height| within(height, frame.edge.block()));
                    self.width_of_grid(id, &inner, widths, is_widest)
                }
            }
            Kind::Table => self.width_of_table(id, is_widest, self.wide.contains(&id)),
            _ => self.width_of_blocks(id, [block, basis], is_widest),
        };
        // Chromium gives a list that opens whole pixels.
        let is_menu = self.is_page_part(id, n::SELECT) && self.boxes.boxes[id].children.first().is_some_and(|child| self.boxes.boxes[*child].node.is_none());
        let widest = if is_menu { widest.ceil() } else { widest };
        self.widths.insert(key, widest);
        widest + edge
    }

    /// The widest of the blocks in a box.
    fn width_of_blocks(&mut self, id: BoxId, block: [Option<f32>; 2], is_widest: bool) -> f32 {
        let boxes = self.boxes;
        let mut widest = 0.0f32;
        let flow = Flow::of(self.style(id));
        let around = &*boxes.boxes[id].style;
        let mut row = Row::default();
        for &child in &boxes.boxes[id].children {
            if is_away(self.style(child)) || self.is_over() {
                continue;
            }
            let width = self.outer_width(child, id, block, is_widest);
            let clears = clears(self.style(child), flow);
            if boxes.boxes[child].style.layout.float != Float::None {
                row.add(width, self.is_left(child, flow), clears);
                widest = widest.max(width);
            } else {
                row.clear(clears);
                // Only a box that starts a formatting context stands beside the floats before it.
                let (left, right) = if self.starts_context(child, Some(around)) { row.ends() } else { (0.0, 0.0) };
                widest = widest.max(width + if is_widest { left + right } else { 0.0 });
                row.clear([true, true]);
            }
        }
        // Chromium counts the marker of a list item that has no lines itself.
        let marker = boxes.boxes[id].marker.map_or(0.0, |marker| self.width_of_lines(marker, block, true));
        let legend = boxes.boxes[id].legend.map_or(0.0, |legend| self.outer_width(legend, id, block, is_widest));
        widest.max(marker).max(legend).max(if is_widest { row.most() } else { 0.0 })
    }

    /// What a child adds to the width of its parent: its margin box. The two heights are that of the parent and what percentages are of.
    pub fn outer_width(
        &mut self,
        child: BoxId,
        parent: BoxId,
        [block, basis]: [Option<f32>; 2],
        is_widest: bool,
    ) -> f32 {
        let (flow, own) = (Flow::of(self.style(parent)), Flow::of(self.style(child)));
        let is_across = own.is_across(flow);
        let around = is_across.then(|| self.view_across(flow));
        let space = Space {
            available: Axes::new(
                if is_widest { Available::Max } else { Available::Min },
                block.filter(|_| basis.is_some()).or(around).map_or(Available::Max, Available::Length),
            ),
            forced: Axes::default(),
            stretch: Axes::default(),
            is_loose: false,
            is_by_ratio: false,
            whole: None,
            shift: 0.0,
            // A percentage squeezes a picture or a control down to nothing: https://drafts.csswg.org/css-sizing/#replaced-percentage-min-contribution
            basis: Axes::new((!is_widest && self.can_shrink(child)).then_some(0.0), basis.or(around)),
            parent: flow.mode,
        }
        .turned(is_across);
        let frame = self.frame(child, &space);
        if is_across {
            self.lay(child, &space).size.block + frame.margin.block()
        } else {
            self.inline_size(child, &space, &frame) + frame.margin.inline()
        }
    }

    /// The window along the height of a box, which is all that is known for lines that run across it. The box itself has no height yet.
    pub fn view_across(&self, flow: Flow) -> f32 {
        let is_turned = self.boxes.root.is_some_and(|root| Flow::of(self.style(root)).is_across(flow));
        if is_turned { self.view.inline } else { self.view.block }
    }
}
