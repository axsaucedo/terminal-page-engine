//! From styles to boxes. A box that starts its own formatting context is laid out by one function, Work::lay, whatever is in it.
//! Every length is a whole number of 1/64 pixels, and every size is that of the border box.

mod align;
mod block;
pub mod controls;
pub mod counters;
mod flex;
mod floats;
pub mod geometry;
mod grid;
pub mod inline;
mod lines;
pub mod place;
mod position;
mod sizes;
mod table;
pub mod transform;
pub mod tree;

use crate::parse::names as n;
use crate::parse::tree::{Quirks, Tree};
use crate::style::Styles;
use crate::style::font::Fonts;
use crate::style::properties::{Auto, Computed, Display, Overflow, Px, WritingMode};
use crate::style::values::Length;
use geometry::{Axes, Flow, Sides};
use position::Waiting;
use std::collections::{HashMap, HashSet};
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
    /// Whether a size of auto fills the room, as far as the least and the most size let it. Else it is as large as the content.
    pub stretch: Axes<bool>,
    /// The height that it fills only makes the width through the ratio, and then the ratio makes the height from that.
    pub is_by_ratio: bool,
    /// What percentages are of. None if that is not known, or hangs on the box itself.
    pub basis: Axes<Option<f32>>,
    /// The settled height came from the content after all, so percentages in the box are of nothing known. Without a settled height it is asked what
    /// the content makes of it, whatever the style says.
    pub is_loose: bool,
    /// What percentages in the box are of, where that is not the settled height.
    pub whole: Option<f32>,
    /// How far the content of a cell is moved down, so that its first line stands on that of its row.
    pub shift: f32,
    pub parent: WritingMode,
}

/// A box that is laid out, in its own axes. It does not know where it stands.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub size: Axes<f32>,
    /// From the start of the box to its first and its last baseline, and to the last for a line that it stands in as a block.
    pub baselines: [Option<f32>; 3],
    /// From its start to the end of what flows in it, with the last margin. What else sticks out is found once all boxes are placed.
    pub reach: f32,
    /// From its content to the end of the tracks in it, if it is a grid.
    pub tracks: Axes<f32>,
    /// How far the lines reach, also out of the box itself. None if there are none.
    pub lines: Option<Axes<f32>>,
    /// Whether something in it is a part of its height, so that it is not the same once that height is settled.
    pub hangs: bool,
    /// Whether lines in it run across its own, in blocks however deep. They go by the height around them.
    pub has_across: bool,
    /// The height that the content asks for, with border and padding, whatever the style and the parent say.
    pub natural: f32,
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
    /// It runs against the usual way of its line, from right to left.
    pub is_back: bool,
    /// How long the spaces at its end are that hang over the end of the line. Nobody scrolls to them.
    pub hanging: f32,
}

#[derive(Clone, Debug)]
pub struct Placed {
    pub id: BoxId,
    /// From the start corner of the parent to that of the child, in the axes of the parent.
    pub offset: Axes<f32>,
    /// The part of it by which a relative box is moved.
    pub moved: Axes<f32>,
    /// Top, right, bottom and left, with auto worked out.
    pub margin: [f32; 4],
    pub layout: Rc<Layout>,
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
    /// The most height that the content can have, if that is known, and the least.
    pub most: Option<f32>,
    pub least: f32,
    /// Whether more content makes the box higher, also if its height is known.
    pub grows: bool,
    /// Whether the margins of the first and the last child touch those of the box itself.
    pub joins: (bool, bool),
    pub at: At,
}

/// Where the content of a box starts in its formatting context.
#[derive(Clone, Copy, Debug, Default)]
pub struct At {
    /// The left end of its lines.
    pub left: f32,
    /// The height that its open margins count from, or else the start of the content.
    pub top: f32,
    /// What those margins come to, if that is known before all of them are.
    pub margins: Option<f32>,
}

impl Inner {
    /// The left and the right end of its lines in the formatting context.
    pub fn ends(&self) -> (f32, f32) {
        (self.at.left, self.at.left + self.inline)
    }
}

/// More calls than this for each box are too much work for one page, but a small page may have the least number. It is a count and no time, so a
/// busy machine changes nothing.
const CALLS_FOR_EACH: usize = 200;
const LEAST_CALLS: usize = 1_000_000;

pub struct Work<'a> {
    pub tree: &'a Tree,
    pub boxes: &'a BoxTree,
    pub view: Axes<f32>,
    pub quirks: bool,
    pub fonts: &'a Fonts,
    pub calls: usize,
    /// Those of the formatting context that is being laid out.
    floats: floats::Floats,
    most_calls: usize,
    kept: HashMap<(BoxId, [u32; 10]), Rc<Layout>>,
    /// The widths of contents, by box, min or max, the height that is known, what percentages of heights are of, the most height, and for a grid the
    /// most and the least width.
    widths: HashMap<(BoxId, bool, [u32; 5]), f32>,
    grids: HashMap<BoxId, Rc<table::Grid>>,
    tracks: HashMap<BoxId, Rc<Vec<table::Track>>>,
    /// Of table::standing.
    wide: HashSet<BoxId>,
    short: HashSet<BoxId>,
    /// The borders of tables and cells that share them.
    borders: HashMap<BoxId, [f32; 4]>,
}

/// The layout of the window, with the root element in it. The view is its width and height.
pub fn layout(tree: &Tree, styles: &Styles, view: (f32, f32)) -> Result<(BoxTree, Flow, Layout), String> {
    let mut boxes = tree::build(tree, styles);
    if boxes.boxes.len() > tree::MOST_BOXES {
        return Err(format!("too much work: more than {} boxes", tree::MOST_BOXES));
    }
    let (grids, borders) = table::grids(tree, &mut boxes);
    let [wide, short] = table::standing(&boxes);
    let Some(root) = boxes.root else { return Ok((boxes, Flow::ROOT, Layout::default())) };
    let flow = Flow::of(&boxes.boxes[root].style);
    let view = Axes::new(view.0, view.1).turned(flow.is_vertical());
    let mut work = Work {
        tree,
        boxes: &boxes,
        view,
        quirks: tree.quirks == Quirks::Yes,
        fonts: &styles.fonts,
        calls: 0,
        floats: Default::default(),
        most_calls: LEAST_CALLS.max(CALLS_FOR_EACH * boxes.boxes.len()),
        kept: HashMap::new(),
        widths: HashMap::new(),
        grids,
        wide,
        short,
        tracks: HashMap::new(),
        borders,
    };
    let window = work.window(root, flow);
    if work.is_over() {
        return Err(format!("too much work: more than {} boxes laid out", work.most_calls));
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
            least: 0.0,
            grows: false,
            joins: (false, false),
            at: At::default(),
        };
        let content = self.blocks(&[root], None, &inner, None);
        let mut children = content.children;
        self.place_waiting(None, flow, (Axes::default(), self.view), content.waiting, &mut children);
        Layout { size: self.view, reach: content.block + content.open.sum(), children, ..Layout::default() }
    }

    /// Lays out a box that starts its own formatting context. The same question is answered only once.
    pub fn lay(&mut self, id: BoxId, space: &Space) -> Rc<Layout> {
        let key = (id, space.key());
        if let Some(kept) = self.kept.get(&key) {
            return kept.clone();
        }
        let frame = self.frame(id, space);
        let inline = space.forced.inline.unwrap_or_else(|| self.inline_size(id, space, &frame));
        // No float reaches into another formatting context.
        let outer = std::mem::take(&mut self.floats);
        let layout = match self.boxes.boxes[id].kind {
            Kind::Table => {
                // No table is narrower than its columns.
                let least = self.content_size(id, space, &frame, false);
                self.table(id, space, &frame, inline.max(least))
            }
            _ => self.boxed(id, space, &frame, inline, None).layout,
        };
        self.floats = outer;
        self.kept.insert(key, layout.clone());
        layout
    }

    /// The one place where the kind of a box decides how its content is laid out.
    fn content(&mut self, id: BoxId, inner: &Inner, open: Option<block::Margins>) -> block::Content {
        let boxed = &self.boxes.boxes[id];
        match boxed.kind {
            Kind::Lines => self.lines(id, inner, open),
            Kind::Replaced(_) => block::Content::default(),
            Kind::Flex => self.flex(id, inner),
            Kind::Grid => self.lay_grid(id, inner),
            _ => self.blocks(&boxed.children, Some(id), inner, open),
        }
    }

    pub fn style(&self, id: BoxId) -> &Computed {
        &self.boxes.boxes[id].style
    }

    /// No more is laid out once this is true.
    fn is_over(&self) -> bool {
        self.calls > self.most_calls
    }

    pub fn frame(&self, id: BoxId, space: &Space) -> Frame {
        let style = self.style(id);
        let flow = Flow::of(style);
        // Percentages on all four sides are of the width of the box around, and count nothing while that is not known.
        let basis =
            if is_vertical(space.parent) == flow.is_vertical() { space.basis.inline } else { space.basis.block };
        let resolve = |length: &Length| length.resolve(basis.unwrap_or(0.0));
        let shared = self.borders.get(&id);
        let is_cell = style.layout.display == Display::TableCell && !matches!(self.boxes.boxes[id].kind, Kind::Replaced(_));
        let (l, b) = (&style.layout, &style.border);
        let margin = [&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|margin| match margin {
            Auto::Is(length) if !is_cell => resolve(length),
            _ => 0.0,
        });
        let padding = [&l.padding_top, &l.padding_right, &l.padding_bottom, &l.padding_left].map(resolve);
        let border = [b.border_top_width, b.border_right_width, b.border_bottom_width, b.border_left_width]
            .map(|Px(width)| width);
        let border = shared.copied().unwrap_or(border);
        // A table whose borders are those of its cells has no room between them.
        let is_tight = shared.is_some() && !is_cell;
        let edge = flow.sides(std::array::from_fn(|i| border[i] + if is_tight { 0.0 } else { padding[i] }));
        Frame { margin: flow.sides(margin), border, padding, edge }
    }

    /// Whether this is the element html or body of a page.
    fn is_page_part(&self, id: BoxId, name: n::Name) -> bool {
        let node = self.boxes.boxes[id].node;
        node.and_then(|node| self.tree.element(node)).is_some_and(|e| e.name == name)
    }
}

impl Space {
    /// Nothing is known around the box.
    pub fn unknown(parent: WritingMode) -> Space {
        Space {
            available: Axes::new(Available::Max, Available::Max),
            forced: Axes::default(),
            stretch: Axes::default(),
            basis: Axes::default(),
            is_loose: false,
            is_by_ratio: false,
            whole: None,
            shift: 0.0,
            parent,
        }
    }

    /// The same space seen from a box that runs across the one it was made for.
    pub fn turned(self, is_across: bool) -> Space {
        Space {
            available: self.available.turned(is_across),
            forced: self.forced.turned(is_across),
            stretch: self.stretch.turned(is_across),
            basis: self.basis.turned(is_across),
            ..self
        }
    }

    fn key(&self) -> [u32; 10] {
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
            bits(self.whole),
            self.shift.to_bits(),
            self.parent as u32,
            self.is_by_ratio as u32 * 8 + self.is_loose as u32 * 4 + self.stretch.inline as u32 * 2 + self.stretch.block as u32,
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
