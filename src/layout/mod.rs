//! From styles to boxes. A box that starts its own formatting context is laid out by one function, Work::lay, whatever is in it.
//! Every length is a whole number of 1/64 pixels, and every size is that of the border box.

mod block;
pub mod geometry;
pub mod inline;
mod lines;
mod sizes;
pub mod tree;

use crate::parse::names as n;
use crate::parse::tree::{NodeId, Quirks, Tree};
use crate::style::Styles;
use crate::style::font::Fonts;
use crate::style::properties::{Auto, Computed, Overflow, Px, WritingMode};
use crate::style::values::Length;
use geometry::{Axes, Flow, Sides};
use std::collections::HashMap;
use std::rc::Rc;
use tree::{BoxId, BoxTree, Kind};

/// The room for a box along one axis. A height that nobody knows yet is Max.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Available {
    Length(f32),
    Min,
    Max,
}

/// Everything that a box takes from its parent. All but the last is in the axes of the box itself.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub available: Axes<Available>,
    /// A size that the parent has settled.
    pub forced: Axes<Option<f32>>,
    /// What percentages are of. None if that is not known, or hangs on the box itself.
    pub basis: Axes<Option<f32>>,
    pub parent: WritingMode,
}

/// A box that is laid out, in its own axes. It does not know where it stands.
#[derive(Debug, Default)]
pub struct Layout {
    pub size: Axes<f32>,
    /// From the start of the box to its first and its last baseline.
    pub baselines: [Option<f32>; 2],
    /// How far its contents reach from its own start corner.
    #[allow(dead_code)] // Phase 4b makes scroll sizes of it.
    pub overflow: Axes<f32>,
    pub children: Vec<Placed>,
    /// The absolute boxes in it that have not met the box that holds them.
    pub waiting: Vec<Waiting>,
    /// Top, right, bottom and left.
    pub border: [f32; 4],
    pub padding: [f32; 4],
    /// Only for a piece of text on a line.
    pub text: Option<Text>,
}

/// Which characters of a box of lines stand here, and how much wider each space is because the line is justified.
#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub lines: BoxId,
    pub from: usize,
    pub to: usize,
    pub gap: f32,
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub id: BoxId,
    /// From the start corner of the parent to that of the child, in the axes of the parent.
    pub offset: Axes<f32>,
    /// Top, right, bottom and left, with auto worked out.
    pub margin: [f32; 4],
    pub layout: Rc<Layout>,
}

/// Where an absolute box would stand if it were not absolute, in the axes of the box that carries it.
#[derive(Clone, Debug)]
pub struct Waiting {
    pub id: BoxId,
    pub offset: Axes<f32>,
}

/// The lines around the content of a box, in its own axes. Margins that are auto count nothing here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub margin: Sides<f32>,
    pub border: [f32; 4],
    pub padding: [f32; 4],
    /// Border and padding together.
    pub edge: Sides<f32>,
}

/// The room inside a box, for what lays out its content.
#[derive(Clone, Copy, Debug)]
pub struct Inner {
    pub flow: Flow,
    /// From the corner of the box to its content.
    pub origin: Axes<f32>,
    pub inline: f32,
    /// The height of the content if it is settled before the content is known.
    pub block: Option<f32>,
    /// What the heights of the children are a percentage of. It is the height, but without a doctype it can come from further out.
    pub basis: Option<f32>,
    /// The most height that the content can have, if that is known.
    pub most: Option<f32>,
    /// Whether the margins of the first and the last child touch those of the box itself.
    pub joins: (bool, bool),
}

/// More calls than this are too much work for one page. It is a count and no time, so a busy machine changes nothing.
const MOST_CALLS: usize = 20_000_000;

pub struct Work<'a> {
    pub tree: &'a Tree,
    pub boxes: &'a BoxTree,
    pub view: Axes<f32>,
    pub quirks: bool,
    pub fonts: Fonts,
    pub calls: usize,
    kept: HashMap<(BoxId, [u32; 7]), Rc<Layout>>,
    /// The widths of contents, by box, min or max, the height that is known, and what percentages of heights are of.
    widths: HashMap<(BoxId, bool, u32, u32), f32>,
}

/// The layout of the window, with the root element in it. The view is its width and height.
pub fn layout(tree: &Tree, styles: &Styles, view: (f32, f32)) -> Result<(BoxTree, Flow, Layout), String> {
    let boxes = tree::build(tree, styles);
    if boxes.boxes.len() > tree::MOST_BOXES {
        return Err(format!("too much work: more than {} boxes", tree::MOST_BOXES));
    }
    let Some(root) = boxes.root else { return Ok((boxes, Flow::ROOT, Layout::default())) };
    let flow = Flow::of(&boxes.boxes[root].style);
    let view = Axes::new(view.0, view.1).turned(flow.is_vertical());
    let mut work = Work {
        tree,
        boxes: &boxes,
        view,
        quirks: tree.quirks == Quirks::Yes,
        fonts: Fonts::default(),
        calls: 0,
        kept: HashMap::new(),
        widths: HashMap::new(),
    };
    let window = work.window(root, flow);
    if work.calls > MOST_CALLS {
        return Err(format!("too much work: more than {MOST_CALLS} boxes laid out"));
    }
    Ok((boxes, flow, window))
}

impl Work<'_> {
    fn window(&mut self, root: BoxId, flow: Flow) -> Layout {
        let inner = Inner {
            flow,
            origin: Axes::default(),
            inline: self.view.inline,
            block: Some(self.view.block),
            basis: Some(self.view.block),
            most: None,
            joins: (false, false),
        };
        let content = self.blocks(&[root], None, &inner, None);
        let mut children = content.children;
        self.place_waiting(&content.waiting, flow, &mut children);
        Layout { size: self.view, overflow: self.view, children, ..Layout::default() }
    }

    /// STAND-IN for phase 4b: absolute boxes stand where they would without being absolute, as wide as their content.
    fn place_waiting(&mut self, waiting: &[Waiting], flow: Flow, children: &mut Vec<Placed>) {
        let mut waiting = waiting.to_vec();
        while let Some(Waiting { id, offset }) = waiting.pop() {
            let own = Flow::of(self.style(id));
            let space = Space {
                available: Axes::new(Available::Length(self.view.inline), Available::Length(self.view.block)),
                forced: Axes::default(),
                basis: Axes::new(Some(self.view.inline), Some(self.view.block)),
                parent: flow.mode,
            }
            .turned(own.is_across(flow));
            let layout = self.lay(id, &space);
            let margin = own.edges(self.frame(id, &space).margin);
            waiting.extend(lifted(&layout, own, offset, flow));
            children.push(Placed { id, offset, margin, layout });
        }
    }

    /// Lays out a box that starts its own formatting context. The same question is answered only once.
    pub fn lay(&mut self, id: BoxId, space: &Space) -> Rc<Layout> {
        let key = (id, space.key());
        if let Some(kept) = self.kept.get(&key) {
            return kept.clone();
        }
        let frame = self.frame(id, space);
        let inline = space.forced.inline.unwrap_or_else(|| self.inline_size(id, space, &frame, sizes::Auto::Fit));
        let layout = self.boxed(id, space, &frame, inline, None).layout;
        self.kept.insert(key, layout.clone());
        layout
    }

    /// The one place where the kind of a box decides how its content is laid out.
    fn content(&mut self, id: BoxId, inner: &Inner, open: Option<block::Margins>) -> block::Content {
        let boxed = &self.boxes.boxes[id];
        match boxed.kind {
            Kind::Lines => self.lines(id, inner, open),
            Kind::Replaced(_) => block::Content::default(),
            // STAND-IN for the phases 6a, 6b and 7a: flexbox, tables and grids are blocks below each other.
            Kind::Flex | Kind::Grid | Kind::Table => self.blocks(&boxed.children, Some(id), inner, open),
            _ => self.blocks(&boxed.children, Some(id), inner, open),
        }
    }

    pub fn style(&self, id: BoxId) -> &Computed {
        &self.boxes.boxes[id].style
    }

    /// No more is laid out once this is true.
    fn is_over(&self) -> bool {
        self.calls > MOST_CALLS
    }

    pub fn frame(&self, id: BoxId, space: &Space) -> Frame {
        let style = self.style(id);
        let flow = Flow::of(style);
        // Percentages on all four sides are of the width of the box around, and count nothing while that is not known.
        let basis =
            if is_vertical(space.parent) == flow.is_vertical() { space.basis.inline } else { space.basis.block };
        let resolve = |length: &Length| length.resolve(basis.unwrap_or(0.0));
        let (l, b) = (&style.layout, &style.border);
        let margin = [&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|margin| match margin {
            Auto::Is(length) => resolve(length),
            Auto::Auto => 0.0,
        });
        let padding = [&l.padding_top, &l.padding_right, &l.padding_bottom, &l.padding_left].map(resolve);
        let border = [b.border_top_width, b.border_right_width, b.border_bottom_width, b.border_left_width]
            .map(|Px(width)| width);
        let edge = flow.sides(std::array::from_fn(|i| border[i] + padding[i]));
        Frame { margin: flow.sides(margin), border, padding, edge }
    }

    /// Whether this is the element html or body of a page.
    fn is_page_part(&self, id: BoxId, name: n::Name) -> bool {
        let node = self.boxes.boxes[id].node;
        node.and_then(|node| self.tree.element(node)).is_some_and(|e| e.name == name)
    }
}

impl Space {
    /// The same space seen from a box that runs across the one it was made for.
    pub fn turned(self, is_across: bool) -> Space {
        Space {
            available: self.available.turned(is_across),
            forced: self.forced.turned(is_across),
            basis: self.basis.turned(is_across),
            parent: self.parent,
        }
    }

    fn key(&self) -> [u32; 7] {
        // Bit patterns of numbers that no length is.
        let available = |available| match available {
            Available::Length(length) => f32::to_bits(length),
            Available::Min => u32::MAX,
            Available::Max => u32::MAX - 1,
        };
        [
            available(self.available.inline),
            available(self.available.block),
            bits(self.forced.inline),
            bits(self.forced.block),
            bits(self.basis.inline),
            bits(self.basis.block),
            self.parent as u32,
        ]
    }
}

fn bits(length: Option<f32>) -> u32 {
    length.map_or(u32::MAX, f32::to_bits)
}

pub fn is_vertical(mode: WritingMode) -> bool {
    mode != WritingMode::HorizontalTb
}

pub fn scrolls(style: &Computed) -> bool {
    !matches!(style.layout.overflow_x, Overflow::Visible | Overflow::Clip)
        || !matches!(style.layout.overflow_y, Overflow::Visible | Overflow::Clip)
}

/// The waiting boxes of a child, seen from its parent.
fn lifted(child: &Layout, own: Flow, offset: Axes<f32>, flow: Flow) -> Vec<Waiting> {
    let lift = |waiting: &Waiting| {
        let (width, height) = own.size(child.size);
        let place = own.place(waiting.offset, (0.0, 0.0), (width, height));
        let inside = flow.unplace(place, (width, height));
        Waiting { id: waiting.id, offset: Axes::new(offset.inline + inside.inline, offset.block + inside.block) }
    };
    child.waiting.iter().map(lift).collect()
}

/// What an element became on the page, in pixels from the top left of the document.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Left and top of its first piece.
    pub start: (f32, f32),
    /// Top, right, bottom and left, as for the next two.
    pub border: [f32; 4],
    pub padding: [f32; 4],
    pub margin: [f32; 4],
    pub is_inline: bool,
}

/// A piece of a text on a line.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub node: NodeId,
    pub text: Text,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The rectangle of every element that has a box, by the number of its node, and every piece of text.
pub fn found(tree: &Tree, boxes: &BoxTree, flow: Flow, window: &Layout) -> (Vec<Option<Found>>, Vec<Shown>) {
    let mut shown = Vec::new();
    let mut out: Vec<Option<Found>> = vec![None; tree.len()];
    let mut join = |node: NodeId, new: Found| match &mut out[node.index()] {
        // As in Chromium, a piece without any area counts only if there is nothing else.
        Some(_) if new.width == 0.0 || new.height == 0.0 => {}
        Some(old) if old.width == 0.0 || old.height == 0.0 => {
            let start = old.start;
            *old = Found { start, ..new };
        }
        Some(old) => {
            let right = (old.x + old.width).max(new.x + new.width);
            let bottom = (old.y + old.height).max(new.y + new.height);
            (old.x, old.y) = (old.x.min(new.x), old.y.min(new.y));
            (old.width, old.height) = (right - old.x, bottom - old.y);
        }
        empty => *empty = Some(new),
    };
    // In the order of the page, because the first piece of an inline element is the one that has its place.
    let mut open: Vec<_> = window.children.iter().rev().map(|child| (child, window, flow, (0.0, 0.0))).collect();
    while let Some((child, parent, flow, (left, top))) = open.pop() {
        let boxed = &boxes.boxes[child.id];
        let own = Flow::of(&boxed.style);
        let (size, around) = (own.size(child.layout.size), flow.size(parent.size));
        let (x, y) = flow.place(child.offset, size, around);
        let start = (left + x, top + y);
        if let (Kind::Text(node), Some(text)) = (boxed.kind, child.layout.text) {
            shown.push(Shown { node, text, x: start.0, y: start.1, width: size.0, height: size.1 });
            continue;
        }
        let Layout { border, padding, .. } = *child.layout;
        let is_inline = boxed.kind == Kind::Inline;
        let found = Found {
            x: start.0,
            y: start.1,
            width: size.0,
            height: size.1,
            start,
            border,
            padding,
            margin: child.margin,
            is_inline,
        };
        for node in &boxed.inside {
            // An inline element reaches from side to side where a block breaks it.
            let edge = |side: usize| parent.border[side] + parent.padding[side];
            let mut piece = Found { is_inline: true, ..found.clone() };
            if flow.is_vertical() {
                (piece.y, piece.height) = (top + edge(0), around.1 - edge(0) - edge(2));
            } else {
                (piece.x, piece.width) = (left + edge(3), around.0 - edge(1) - edge(3));
            }
            piece.start = (piece.x, piece.y);
            join(*node, piece);
        }
        if let Some(node) = boxed.node {
            join(node, found);
        }
        open.extend(child.layout.children.iter().rev().map(|inner| (inner, &*child.layout, own, start)));
    }
    (out, shown)
}
