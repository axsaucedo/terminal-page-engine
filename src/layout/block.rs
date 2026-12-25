//! Blocks below each other, and the margins that collapse between them.

use super::geometry::{Axes, Flow};
use super::sizes::Auto;
use super::tree::{BoxId, Kind, is_away, is_out_of_flow};
use super::{Available, Frame, Inner, Layout, Placed, Space, Waiting, Work, lifted, scrolls};
use crate::parse::names as n;
use crate::style::properties::{self, AlignWord, Computed, Direction, Display, TextAlign};
use crate::style::values::snap;
use std::rc::Rc;

/// Margins that touch: the largest and the most negative one count.
#[derive(Clone, Copy, Debug, Default)]
pub struct Margins {
    most: f32,
    least: f32,
    /// The largest that comes from the browser. Without a doctype it counts nothing at the start of the page.
    usual: f32,
    is_page_start: bool,
}

impl Margins {
    fn and(self, margin: f32) -> Margins {
        Margins { most: self.most.max(margin), least: self.least.min(margin), ..self }
    }

    fn and_usual(self, margin: f32) -> Margins {
        Margins { usual: self.usual.max(margin), ..self }
    }

    pub fn sum(self) -> f32 {
        self.most.max(if self.is_page_start { 0.0 } else { self.usual }) + self.least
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
    pub baselines: [Option<f32>; 2],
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
    pub fn boxed(&mut self, id: BoxId, space: &Space, frame: &Frame, inline: f32, open: Option<Margins>) -> Flowed {
        self.calls += 1;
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
            basis: block.or_else(|| self.passed_basis(id, space)),
            most: self.most_block(id, space, frame).map(within),
            joins: (false, false),
        };
        let (starts_open, ends_open) =
            (open.is_some() && edge.block_start == 0.0, open.is_some() && edge.block_end == 0.0);
        inner.joins = (starts_open, ends_open);
        let mut content = if self.is_over() {
            Content::default()
        } else {
            self.content(id, &inner, if starts_open { open } else { None })
        };
        if !starts_open && content.rise.is_none() {
            content.rise = Some(0.0);
        }
        let mut reach = content.block;
        if !ends_open && content.rise.is_some() {
            reach += content.open.sum();
        }
        let end = frame.margin.block_end;
        let given = open.unwrap_or_default();
        let mut natural = self.contained(id).block.unwrap_or(reach.max(0.0)) + edge.block();
        if let Some(room) = filling {
            let rise = if starts_open { content.rise.unwrap_or(content.open.sum()) } else { given.sum() };
            let margins = if open.is_none() {
                frame.margin.block()
            } else {
                let is_last_open = ends_open && content.rise.is_some();
                rise + if is_last_open { content.open.and(end).sum() } else { end }
            };
            natural = natural.max(room - margins);
        }
        let block = self.block_size(id, space, frame, Some(inline), Some(natural)).unwrap_or(0.0);
        let size = Axes::new(inline, block);
        let is_through = content.rise.is_none() && ends_open && block == 0.0;
        let (rise, open) = match content.rise {
            _ if is_through => (content.open.sum(), content.open.and(end)),
            None if filling.is_some() => (content.open.sum(), content.open.and(end)),
            None => (content.open.sum(), Margins::default().and(end)),
            Some(rise) => {
                // The margin of the last child sticks out only of a box that ends where the child does.
                let sticks_out = ends_open && settled.is_none() && block == natural;
                let open = if sticks_out { content.open } else { Margins::default() };
                (if starts_open { rise } else { given.sum() }, open.and(end))
            }
        };
        let layout = Layout {
            size,
            baselines: content.baselines,
            overflow: Axes::new(inline, block.max(edge.block_start + reach)),
            children: content.children,
            waiting: content.waiting,
            border: frame.border,
            padding: frame.padding,
        };
        Flowed { layout: Rc::new(layout), rise, is_through, open }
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
        let is_page_start = self.quirks && around.is_some_and(|id| self.drops_usual(id));
        let mut out = Content {
            rise: if open.is_some() { None } else { Some(0.0) },
            open: Margins {
                is_page_start: is_page_start || open.is_some_and(|open| open.is_page_start),
                ..open.unwrap_or_default()
            },
            ..Content::default()
        };
        for &id in children {
            if self.is_over() {
                break;
            }
            let start = inner.origin.block + out.block;
            if is_away(self.style(id)) {
                let gap = if out.rise.is_some() { out.open.sum() } else { 0.0 };
                out.waiting.push(Waiting { id, offset: Axes::new(inner.origin.inline, start + gap) });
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
            let flowed = if self.starts_context(id, around_style) {
                if !is_across {
                    let auto = if self.shrinks(id) { Auto::Fit } else { Auto::Stretch };
                    space.forced.inline = Some(self.inline_size(id, &space, &frame, auto));
                }
                Flowed {
                    layout: self.lay(id, &space),
                    rise: open.sum(),
                    is_through: false,
                    open: Margins::default().and(margin.block_end),
                }
            } else {
                let inline = self.inline_size(id, &space, &frame, Auto::Stretch);
                self.boxed(id, &space, &frame, inline, Some(open))
            };
            let size = flowed.layout.size.turned(is_across);
            let (inline, margin) = self.across(id, around_style, inner, size.inline, margin);
            let top = if out.rise.is_none() { 0.0 } else { flowed.rise };
            let offset = Axes::new(inline, start + top);
            if !flowed.is_through {
                out.rise.get_or_insert(flowed.rise);
                out.block += top + size.block;
            }
            out.open = flowed.open;
            if !is_across {
                let [first, last] = flowed.layout.baselines.map(|line| line.map(|line| offset.block + line));
                out.baselines = [out.baselines[0].or(first), last.or(out.baselines[1])];
            }
            let away = lifted(&flowed.layout, own, offset, inner.flow);
            out.waiting.extend(away);
            out.children.push(Placed { id, offset, margin: inner.flow.edges(margin), layout: flowed.layout });
        }
        out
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
                inner.block.or(around).map_or(Available::Max, Available::Length),
            ),
            forced: Axes::default(),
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
    fn shrinks(&self, id: BoxId) -> bool {
        let boxed = &self.boxes.boxes[id];
        matches!(boxed.kind, Kind::Table | Kind::Replaced(_))
            || self.is_page_part(id, n::BUTTON)
            // STAND-IN for phase 5b: a float is a block as wide as its content.
            || is_out_of_flow(&boxed.style)
    }

    /// Whether a block keeps the margins and floats in it to itself.
    fn starts_context(&self, id: BoxId, around: Option<&Computed>) -> bool {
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
