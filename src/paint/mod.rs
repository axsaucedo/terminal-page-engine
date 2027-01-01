//! From placed boxes to pixels. A scene is the list of all that is drawn, in its order, made once. Any part of the page is painted from it.

mod brush;
mod decor;
mod image;
mod raster;
pub mod svg;
mod words;

pub use raster::{Area, Canvas};

use crate::layout::place::{Page, Piece};
use crate::layout::transform::Rect;
use crate::layout::tree::{BoxId, BoxTree, Kind, is_away};
use crate::layout::{is_vertical, scrolls};
use crate::parse::names as n;
use crate::parse::tree::Tree;
use crate::style::Styles;
use crate::style::properties::{Auto, BackgroundBox, BlendMode, BorderCollapse, ClipMargin, Computed, Display, Float, Image, Isolation, MaskComposite, Overflow, Paint, Position, Px, Repeat, TransformStyle, Visibility};
use crate::style::values::{Color, Ink, Length};
use brush::{Brush, Map, mask_of, mixed};
use image::Picture;
use raster::{Clip, Mask, P, Path, Shape, Source, blur, faded, over};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// What a piece adds to the picture.
#[derive(Clone, Copy, Debug)]
enum What {
    /// The ground of the whole page.
    Canvas,
    Decor,
    /// The background of a row or a column, by its piece, as far as this cell shows it.
    Behind(usize),
    /// The borders that a cell shares with its neighbours.
    Edges,
    Outline,
    Text,
    Content,
}

enum Op {
    /// All up to the end is drawn apart and laid on the rest as one.
    Push { piece: usize, end: usize, clip: usize },
    Pop,
    Draw { piece: usize, what: What, clip: usize },
}

/// What cuts off a part of the page, inside of another one.
struct Cut {
    outer: usize,
    map: Map,
    path: Path,
    is_rect: Option<Rect>,
}

/// How a box and all in it take part in the order of layers: https://www.w3.org/TR/CSS2/zindex.html
#[derive(Clone, Copy, Debug, PartialEq)]
enum Depth {
    /// A stacking context of its own, with its z-index.
    Context(i32),
    /// Drawn as one, but contexts in it belong to the one around it.
    Placed,
    Float,
    Atomic,
}

struct Layer {
    id: BoxId,
    depth: Depth,
    /// The nearest stacking context around it, or itself.
    context: usize,
    pieces: Vec<usize>,
    floats: Vec<usize>,
    /// Those of a context that stand above or below it, with their z-index.
    others: Vec<(i32, usize)>,
}

pub struct Scene<'a> {
    pub tree: &'a Tree,
    pub styles: &'a Styles,
    pub boxes: &'a BoxTree,
    pub pieces: Vec<Piece>,
    /// Width and height of all that can be scrolled to.
    pub size: P,
    view: P,
    ops: Vec<Op>,
    /// Where each operation can leave a trace, in the page.
    bounds: Vec<Rect>,
    /// The first cuts nothing.
    cuts: Vec<Cut>,
    /// The box around each, as the page has them and not as they are placed.
    parents: Vec<Option<BoxId>>,
    /// The first and the last piece of each box.
    ends: Vec<(usize, usize)>,
    /// The piece whose background is that of the whole page.
    canvas: Option<usize>,
    pictures: RefCell<Pictures>,
    stamps: RefCell<words::Stamps>,
}

#[derive(Default)]
struct Pictures {
    /// By address, and for a drawing also by its size.
    known: HashMap<(Rc<str>, usize, usize), Option<Rc<Picture>>>,
    bytes: usize,
}

/// Pictures in memory beyond this many bytes are dropped and read again when they are needed.
const MOST_BYTES: usize = 96 << 20;
/// No picture has more pixels in memory than this.
const MOST_PIXELS: f64 = 8e6;
/// As good as without an end.
const FAR: f64 = 1e7;

/// The four sides in the order that CSS has: top, right, bottom and left.
fn shrunk(rect: Rect, by: [f32; 4]) -> Rect {
    rect.grown(by.map(|side| -side as f64))
}

fn is_seen(style: &Computed) -> bool {
    style.text.visibility == Visibility::Visible
}

/// The depth of a box in the order of layers. None if it is drawn with the box around it.
fn depth(style: &Computed, kind: Kind, is_item: bool, is_in_line: bool, is_root: bool) -> Option<Depth> {
    if matches!(kind, Kind::Text(_) | Kind::Generated(_) | Kind::Break | Kind::Chance) {
        return None;
    }
    let (p, l) = (&style.paint, &style.layout);
    let is_inline = kind == Kind::Inline;
    let is_placed = l.position != Position::Static;
    let z = match l.z_index {
        Auto::Is(z) if is_placed || is_item => Some(z),
        _ => None,
    };
    let has = |names: &[&str]| *p.will_change.0 != *"auto" && names.iter().any(|name| p.will_change.has(name));
    let is_context = is_root
        || z.is_some()
        || matches!(l.position, Position::Fixed | Position::Sticky)
        || p.opacity < 1.0
        || p.filter.is_some()
        || p.backdrop_filter.is_some()
        || p.clip_path.is_some()
        || p.mix_blend_mode != BlendMode::Normal
        || p.isolation == Isolation::Isolate
        || p.mask_image.iter().any(|image| *image != Image::None)
        || has(&["opacity", "transform", "filter", "backdrop-filter", "clip-path", "mix-blend-mode", "isolation", "position", "z-index", "perspective", "translate", "rotate", "scale"])
        || !is_inline
            && (crate::layout::tree::is_transformed(style)
                || p.perspective.is_some()
                || p.transform_style == TransformStyle::Preserve3d
                || ["layout", "paint", "strict", "content"].iter().any(|word| p.contain.has(word)));
    match () {
        _ if is_context => Some(Depth::Context(z.unwrap_or(0))),
        _ if is_placed => Some(Depth::Placed),
        _ if l.float != Float::None && !is_away(style) => Some(Depth::Float),
        _ if is_item || is_in_line && !is_inline => Some(Depth::Atomic),
        _ => None,
    }
}

impl<'a> Scene<'a> {
    pub fn new(tree: &'a Tree, styles: &'a Styles, boxes: &'a BoxTree, page: Page, view: (u32, u32)) -> Scene<'a> {
        let count = boxes.boxes.len();
        let mut scene = Scene {
            tree,
            styles,
            boxes,
            pieces: page.pieces,
            size: page.scroll,
            view: (view.0 as f64, view.1 as f64),
            ops: Vec::new(),
            bounds: Vec::new(),
            cuts: vec![Cut { outer: 0, map: Map::NONE, path: Path::default(), is_rect: None }],
            parents: vec![None; count],
            ends: vec![(usize::MAX, 0); count],
            canvas: None,
            pictures: RefCell::default(),
            stamps: RefCell::default(),
        };
        for (i, piece) in scene.pieces.iter().enumerate() {
            let ends = &mut scene.ends[piece.id];
            *ends = (ends.0.min(i), i);
        }
        let Some(root) = boxes.root else { return scene };
        let (mut layers, of) = scene.layers(root);
        scene.canvas = scene.canvas_piece(root);
        // Which cut each piece is seen through, and which cut its children are.
        let mut cuts: Vec<(usize, usize)> = Vec::with_capacity(scene.pieces.len());
        for i in 0..scene.pieces.len() {
            let outer = scene.pieces[i].parent.map_or(0, |parent| cuts[parent].1);
            let own = scene.clip(i, outer);
            let inner = scene.overflow(i, own);
            cuts.push((own, inner));
        }
        for (i, piece) in scene.pieces.iter().enumerate() {
            let layer = of[piece.id];
            let is_first = scene.ends[piece.id].0 == i;
            if is_first && layers[layer].id == piece.id && layer > 0 {
                let (depth, context) = (layers[layer].depth, layers[layer].context);
                let around = scene.parents[piece.id].map_or(0, |parent| of[parent]);
                match depth {
                    Depth::Context(z) => {
                        let context = layers[around].context;
                        layers[context].others.push((z, layer));
                    }
                    Depth::Placed => layers[context].others.push((0, layer)),
                    Depth::Float => layers[around].floats.push(layer),
                    // It keeps its place among the letters.
                    Depth::Atomic => layers[around].pieces.push(i),
                }
            }
            layers[layer].pieces.push(i);
        }
        for i in 0..layers.len() {
            let mut others = std::mem::take(&mut layers[i].others);
            others.sort_by_key(|(z, layer)| (*z, layers[*layer].id));
            layers[i].others = others;
        }
        if let Some(canvas) = scene.canvas {
            scene.draw_op(canvas, What::Canvas, 0);
        }
        scene.emit(0, &layers, &of, &cuts);
        scene
    }

    fn style(&self, piece: usize) -> &'a Computed {
        &self.boxes.boxes[self.pieces[piece].id].style
    }

    /// The layers, the root first, and the layer of each box.
    fn layers(&mut self, root: BoxId) -> (Vec<Layer>, Vec<usize>) {
        let mut layers: Vec<Layer> = Vec::new();
        let mut of = vec![0; self.boxes.boxes.len()];
        let mut open = vec![(root, None::<BoxId>)];
        while let Some((id, parent)) = open.pop() {
            let boxed = &self.boxes.boxes[id];
            self.parents[id] = parent;
            let around = parent.map(|parent| &self.boxes.boxes[parent]);
            let is_item = around.is_some_and(|around| matches!(around.kind, Kind::Flex | Kind::Grid)) && !is_away(&boxed.style);
            let is_in_line = around.is_some_and(|around| matches!(around.kind, Kind::Lines | Kind::Inline));
            let outer = parent.map_or(0, |parent| of[parent]);
            of[id] = match depth(&boxed.style, boxed.kind, is_item, is_in_line, parent.is_none()) {
                None => outer,
                Some(depth) => {
                    let new = layers.len();
                    let context = if matches!(depth, Depth::Context(_)) { new } else { layers[outer].context };
                    layers.push(Layer { id, depth, context, pieces: Vec::new(), floats: Vec::new(), others: Vec::new() });
                    new
                }
            };
            open.extend(boxed.children.iter().chain(&boxed.marker).chain(&boxed.legend).map(|child| (*child, Some(id))));
        }
        (layers, of)
    }

    /// The page takes the background of its first element, or else that of the body.
    fn canvas_piece(&self, root: BoxId) -> Option<usize> {
        let has_ground = |piece: usize| {
            let p = &self.style(piece).paint;
            let color = p.background_color.color(self.style(piece).text.color);
            color.alpha > 0.0 || p.background_image.iter().any(|image| *image != Image::None)
        };
        let first = |id: BoxId| Some(self.ends[id].0).filter(|piece| *piece != usize::MAX);
        let root = first(root)?;
        if has_ground(root) {
            return Some(root);
        }
        let is_body = |id: &BoxId| self.boxes.boxes[*id].node.and_then(|node| self.tree.element(node)).is_some_and(|e| e.name == n::BODY);
        let body = (0..self.boxes.boxes.len()).find(is_body)?;
        first(body).filter(|body| has_ground(*body))
    }

    fn add_cut(&mut self, piece: usize, outer: usize, path: Path, is_rect: Option<Rect>) -> usize {
        self.cuts.push(Cut { outer, map: Map::NONE.over(self.pieces[piece].matrix), path, is_rect });
        self.cuts.len() - 1
    }

    /// The old property clip, which cuts the box itself too.
    fn clip(&mut self, piece: usize, outer: usize) -> usize {
        let style = self.style(piece);
        let Auto::Is(sides) = &style.paint.clip else { return outer };
        if !is_away(style) {
            return outer;
        }
        let flat = self.pieces[piece].flat;
        let side = |i: usize, usual: f64| match &sides[i] {
            Auto::Is(Px(px)) => *px as f64,
            Auto::Auto => usual,
        };
        let rect = Rect {
            left: flat.left + side(3, 0.0),
            top: flat.top + side(0, 0.0),
            right: flat.left + side(1, flat.width()),
            bottom: flat.top + side(2, flat.height()),
        };
        self.add_cut(piece, outer, Path::rect(rect), Some(rect))
    }

    /// What the content of a box is seen through.
    fn overflow(&mut self, piece: usize, outer: usize) -> usize {
        let style = self.style(piece);
        let Piece { flat, border, padding, id, .. } = self.pieces[piece];
        let l = &style.layout;
        // A field and a list that opens cut off the words that do not fit.
        let is_painted = self.is_control(id) || ["paint", "strict", "content"].iter().any(|word| style.paint.contain.has(word));
        let kind = self.boxes.boxes[id].kind;
        let is_visible = l.overflow_x == Overflow::Visible && l.overflow_y == Overflow::Visible && !is_painted;
        if is_visible || matches!(kind, Kind::Inline | Kind::Text(_) | Kind::Generated(_) | Kind::TablePart) {
            return outer;
        }
        let inner = shrunk(flat, border);
        let mut rect = inner;
        let ClipMargin(from, more) = l.overflow_clip_margin;
        if !scrolls(style) && (more != 0.0 || from != BackgroundBox::PaddingBox) {
            rect = match from {
                BackgroundBox::BorderBox => flat,
                BackgroundBox::PaddingBox => inner,
                BackgroundBox::ContentBox => shrunk(inner, padding),
            };
            rect = rect.grown([more as f64; 4]);
        }
        let is_free = |overflow| overflow == Overflow::Visible && !is_painted;
        if is_free(l.overflow_x) {
            (rect.left, rect.right) = (-FAR, FAR);
        }
        if is_free(l.overflow_y) {
            (rect.top, rect.bottom) = (-FAR, FAR);
        }
        let radii = decor::radii(style, flat, [false; 4]);
        if radii.iter().all(|radius| *radius == (0.0, 0.0)) || rect != inner {
            return self.add_cut(piece, outer, Path::rect(rect), Some(rect));
        }
        let path = Path::round(rect, decor::inner_radii(radii, border));
        self.add_cut(piece, outer, path, None)
    }

    fn draw_op(&mut self, piece: usize, what: What, clip: usize) {
        let bounds = self.reach(piece, what);
        self.ops.push(Op::Draw { piece, what, clip });
        self.bounds.push(bounds);
    }

    /// Where a piece can leave a trace.
    fn reach(&self, piece: usize, what: What) -> Rect {
        let style = self.style(piece);
        let Piece { flat, matrix, .. } = self.pieces[piece];
        let all = Rect { left: -FAR, top: -FAR, right: FAR, bottom: FAR };
        let mut more = 1.0;
        match what {
            What::Canvas => return all,
            What::Decor => {
                for shadow in style.border.box_shadow.iter().filter(|shadow| !shadow.is_inset) {
                    more = f64::max(more, (shadow.x.abs().max(shadow.y.abs()) + shadow.spread.max(0.0) + shadow.blur * 1.6) as f64 + 2.0);
                }
            }
            What::Outline => more = (style.border.outline_width.0 + style.border.outline_offset.0.max(0.0)) as f64 + 2.0,
            What::Text => {
                more = style.font.drawn_size() as f64 * 1.5;
                for shadow in &style.text.text_shadow {
                    more += (shadow.x.abs().max(shadow.y.abs()) + shadow.blur * 1.6) as f64;
                }
            }
            What::Edges => more = 100.0,
            // A drawing may stick out of its box.
            What::Content if style.layout.overflow_x == Overflow::Visible => more = 200.0,
            What::Content | What::Behind(_) => {}
        }
        Map::NONE.over(matrix).rect(flat.grown([more; 4]))
    }

    /// Whether the mask of a box can be cut. None if it has no mask.
    fn mask(&self, p: &Paint) -> Option<bool> {
        let is_there = |image: &Image| match image {
            Image::Gradient(_) => true,
            // A drawing in SVG has a size, but nothing of it is painted.
            Image::Url(url) => self.picture(url, (1.0, 1.0), (1.0, 1.0)).is_some(),
            _ => false,
        };
        let has_mask = p.mask_image.iter().any(|image| *image != Image::None);
        // What several of them leave of each other needs the size and the place of each, and those are not known.
        let is_plain = p.mask_image.len() < 2 || p.mask_composite.iter().all(|way| *way == MaskComposite::Add);
        has_mask.then(|| is_plain && p.mask_image.iter().any(is_there))
    }

    /// Whether anything stands in this box that somebody could miss.
    fn holds_something(&self, id: BoxId) -> bool {
        let own = &self.boxes.boxes[id];
        matches!(own.kind, Kind::Text(_) | Kind::Generated(_) | Kind::Replaced(_)) || own.children.iter().any(|child| self.holds_something(*child))
    }

    /// All of a layer, in the order that CSS 2 gives in its appendix E.
    fn emit(&mut self, layer: usize, layers: &[Layer], of: &[usize], cuts: &[(usize, usize)]) {
        let own = &layers[layer];
        let Some(first) = own.pieces.iter().copied().find(|piece| self.pieces[*piece].id == own.id) else { return };
        let style = self.style(first);
        let p = &style.paint;
        // A mask that cannot be cut is left out, and a box that only it gives a shape goes with it, so that nothing covers the page.
        let is_masked = self.mask(p);
        if p.opacity == 0.0 || is_masked == Some(false) && !self.holds_something(own.id) {
            return;
        }
        let is_apart = p.opacity < 1.0
            || p.filter.is_some()
            || p.clip_path.is_some()
            || p.mix_blend_mode != BlendMode::Normal
            || is_masked == Some(true)
            || p.isolation == Isolation::Isolate && self.has_blend(layer, layers);
        let start = self.ops.len();
        if is_apart {
            self.ops.push(Op::Push { piece: first, end: 0, clip: cuts[first].0 });
            self.bounds.push(Rect::default());
        }
        let is_flat = |scene: &Self, piece: usize| matches!(scene.boxes.boxes[scene.pieces[piece].id].kind, Kind::Inline | Kind::Text(_) | Kind::Generated(_) | Kind::Break | Kind::Chance);
        // The tables that are still being drawn, each with its cells whose borders are shared.
        let mut edges: Vec<(usize, Vec<usize>)> = Vec::new();
        let decor = |scene: &mut Self, piece: usize, edges: &mut Vec<(usize, Vec<usize>)>| {
            let id = scene.pieces[piece].id;
            let kind = scene.boxes.boxes[id].kind;
            let style = scene.style(piece);
            if kind == Kind::TablePart {
                return;
            }
            if style.layout.display == Display::TableCell {
                scene.behind(piece, cuts);
                if scene.boxes.edges.contains_key(&id) {
                    let table = scene.table_of(piece);
                    match edges.last_mut() {
                        Some((last, cells)) if *last == table => cells.push(piece),
                        _ => edges.push((table, vec![piece])),
                    }
                }
            }
            if is_seen(style) && decor::has_any(style) {
                scene.draw_op(piece, What::Decor, cuts[piece].0);
            }
        };
        let is_own = |scene: &Self, piece: usize| scene.pieces[piece].id == own.id;
        let firsts: Vec<usize> = own.pieces.iter().copied().filter(|piece| is_own(self, *piece) && !is_flat(self, *piece)).collect();
        for piece in firsts {
            decor(self, piece, &mut edges);
        }
        let below = own.others.iter().take_while(|(z, _)| *z < 0).count();
        for (_, other) in &own.others[..below] {
            self.emit(*other, layers, of, cuts);
        }
        for piece in own.pieces.iter().copied() {
            if !is_own(self, piece) && of[self.pieces[piece].id] == layer && !is_flat(self, piece) {
                self.end_tables(&mut edges, Some(piece), cuts);
                decor(self, piece, &mut edges);
            }
        }
        self.end_tables(&mut edges, None, cuts);
        for float in &own.floats {
            self.emit(*float, layers, of, cuts);
        }
        let mut outlines = Vec::new();
        for piece in own.pieces.iter().copied() {
            let (id, style) = (self.pieces[piece].id, self.style(piece));
            if of[id] != layer {
                self.emit(of[id], layers, of, cuts);
                continue;
            }
            if !is_seen(style) {
                continue;
            }
            let kind = self.boxes.boxes[id].kind;
            match kind {
                Kind::Inline if decor::has_any(style) => self.draw_op(piece, What::Decor, cuts[piece].0),
                Kind::Text(_) | Kind::Generated(_) if self.pieces[piece].text.is_some() => self.draw_op(piece, What::Text, cuts[piece].0),
                Kind::Replaced(_) => self.draw_op(piece, What::Content, cuts[piece].0),
                Kind::Block if self.is_control(id) => self.draw_op(piece, What::Content, cuts[piece].0),
                _ => {}
            }
            if decor::has_outline(style) && !matches!(kind, Kind::Text(_) | Kind::Generated(_)) {
                outlines.push(piece);
            }
        }
        for piece in outlines {
            self.draw_op(piece, What::Outline, cuts[piece].0);
        }
        for (_, other) in &own.others[below..] {
            self.emit(*other, layers, of, cuts);
        }
        if is_apart {
            self.ops.push(Op::Pop);
            self.bounds.push(Rect::default());
            let last = self.ops.len() - 1;
            if let Op::Push { end, .. } = &mut self.ops[start] {
                *end = last;
            }
            let mut depth = 0;
            let mut all: Option<Rect> = None;
            for i in start + 1..last {
                match self.ops[i] {
                    Op::Push { .. } => depth += 1,
                    Op::Pop => depth -= 1,
                    Op::Draw { .. } => {}
                }
                if depth <= 1 && !matches!(self.ops[i], Op::Pop) {
                    all = Some(all.map_or(self.bounds[i], |all| all.around_both(self.bounds[i])));
                }
            }
            let more = p.filter.as_ref().map_or(0.0, |filters| carried(filters));
            self.bounds[start] = all.unwrap_or_default().grown([more; 4]);
        }
    }

    fn table_of(&self, cell: usize) -> usize {
        let mut at = cell;
        while let Some(parent) = self.pieces[at].parent.filter(|_| self.boxes.boxes[self.pieces[at].id].kind != Kind::Table) {
            at = parent;
        }
        at
    }

    /// Draws the shared borders of the tables that this piece is not in: above all blocks in the table and below those after it.
    fn end_tables(&mut self, edges: &mut Vec<(usize, Vec<usize>)>, next: Option<usize>, cuts: &[(usize, usize)]) {
        let is_in = |scene: &Self, table: usize| std::iter::successors(next, |at| scene.pieces[*at].parent).any(|at| at == table);
        while let Some((table, cells)) = edges.pop_if(|(table, _)| !is_in(self, *table)) {
            // They belong to the table, whatever its cells say.
            if is_seen(self.style(table)) {
                cells.into_iter().for_each(|cell| self.draw_op(cell, What::Edges, cuts[cell].0));
            }
        }
    }

    fn has_blend(&self, layer: usize, layers: &[Layer]) -> bool {
        layers[layer].others.iter().any(|(_, other)| self.boxes.boxes[layers[*other].id].style.paint.mix_blend_mode != BlendMode::Normal)
    }

    fn is_control(&self, id: BoxId) -> bool {
        let node = self.boxes.boxes[id].node;
        node.and_then(|node| self.tree.element(node)).is_some_and(|e| matches!(e.name, n::SELECT | n::INPUT))
    }

    /// The columns and rows that a cell belongs to, from the outermost on.
    fn behind(&mut self, cell: usize, cuts: &[(usize, usize)]) {
        let mut around = Vec::new();
        let mut at = self.pieces[cell].parent;
        while let Some(piece) = at.filter(|piece| self.boxes.boxes[self.pieces[*piece].id].kind == Kind::TablePart) {
            around.push(piece);
            at = self.pieces[piece].parent;
        }
        around.reverse();
        let mut parts = Vec::new();
        if let Some(table) = at {
            let flat = self.pieces[cell].flat;
            let is_down = is_vertical(self.style(table).text.writing_mode);
            let is_over = |column: Rect| {
                let (own, start, end) = if is_down { (flat.top, column.top, column.bottom) } else { (flat.left, column.left, column.right) };
                own + 0.02 >= start && own + 0.02 < end
            };
            for display in [Display::TableColumnGroup, Display::TableColumn] {
                for id in &self.boxes.boxes[self.pieces[table].id].children {
                    let inner = &self.boxes.boxes[*id].children;
                    for id in std::iter::once(id).chain(inner) {
                        let piece = self.ends[*id].0;
                        if self.boxes.boxes[*id].style.layout.display == display && piece != usize::MAX && is_over(self.pieces[piece].flat) {
                            parts.push(piece);
                        }
                    }
                }
            }
        }
        parts.extend(around);
        for part in parts {
            if is_seen(self.style(cell)) && decor::has_ground(self.style(part)) {
                self.draw_op(cell, What::Behind(part), cuts[cell].0);
            }
        }
    }

    /// Paints a part of the page, in pixels of the screen, of which so many stand in a pixel of the page.
    pub fn paint(&self, area: Area, scale: f64) -> Canvas {
        let is_dark = self.boxes.root.is_some_and(|root| {
            let scheme = &self.boxes.boxes[root].style.text.color_scheme;
            scheme.words.iter().any(|word| **word == *"dark") && !scheme.words.iter().any(|word| **word == *"light")
        });
        let ground = if is_dark { [18, 18, 18, 255] } else { [255; 4] };
        let mut canvases = vec![Canvas::new(area, ground)];
        let base = Map::scale(scale, scale);
        let mut clips: HashMap<usize, Rc<Clip>> = HashMap::new();
        let mut groups: Vec<(usize, usize)> = Vec::new();
        let mut at = 0;
        while at < self.ops.len() {
            // In a group only what reaches the group counts.
            let around = canvases[canvases.len() - 1].area;
            let near = Area::around(base.rect(self.bounds[at])).within(around);
            match self.ops[at] {
                Op::Push { end, .. } if near.is_empty() => at = end,
                Op::Push { piece, clip, .. } => {
                    let clip_area = self.seen(clip, base, area, &mut clips).area;
                    // What a filter needs may lie outside of what is seen.
                    let more = self.style(piece).paint.filter.as_ref().map_or(0.0, |filters| carried(filters));
                    let own = if more > 0.0 {
                        let more = (more * base.over(self.pieces[piece].matrix).size()).ceil() as i32;
                        Area::around(base.rect(self.bounds[at])).within(around.grown(more))
                    } else {
                        near.within(clip_area)
                    };
                    canvases.push(Canvas::new(if own.is_empty() { Area::default() } else { own }, [0; 4]));
                    groups.push((piece, clip));
                }
                Op::Pop => {
                    if let (Some(top), Some((piece, clip))) = (canvases.pop(), groups.pop()) {
                        let clip = self.seen(clip, base, area, &mut clips);
                        let below = canvases.len() - 1;
                        self.lay(top, piece, &clip, base, &mut canvases[below]);
                    }
                }
                Op::Draw { .. } if near.is_empty() => {}
                Op::Draw { piece, what, clip } => {
                    let last = canvases.len() - 1;
                    let clip = if around == around.within(area) { self.seen(clip, base, area, &mut clips) } else { Rc::new(self.cut(clip, base, around, &mut HashMap::new())) };
                    if !clip.area.within(around).is_empty() {
                        let map = base.over(self.pieces[piece].matrix);
                        let mut brush = Brush { canvas: &mut canvases[last], clip: &clip, map };
                        self.draw(&mut brush, piece, what, scale);
                    }
                }
            }
            at += 1;
        }
        canvases.swap_remove(0)
    }

    /// What is drawn, from the lowest to the topmost: each piece, and the cut that it is seen through. The pane finds links and words by it.
    pub fn drawn(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.ops.iter().filter_map(|op| match op {
            Op::Draw { piece, what: What::Text | What::Content | What::Decor, clip } => Some((*piece, *clip)),
            _ => None,
        })
    }

    /// Where a rectangle in a piece is seen on the page, after its transforms and through its cuts.
    pub fn seen_part(&self, piece: usize, mut cut: usize, rect: Rect) -> Rect {
        let mut out = Map::NONE.over(self.pieces[piece].matrix).rect(rect);
        while cut != 0 {
            // What is not a rectangle has round corners, and those cut off too little to count here.
            let Cut { outer, map, is_rect, .. } = &self.cuts[cut];
            out = is_rect.map_or(out, |rect| out.within(map.rect(rect)));
            cut = *outer;
        }
        out
    }

    fn seen(&self, cut: usize, base: Map, area: Area, known: &mut HashMap<usize, Rc<Clip>>) -> Rc<Clip> {
        if let Some(clip) = known.get(&cut) {
            return clip.clone();
        }
        let clip = Rc::new(self.cut(cut, base, area, known));
        known.insert(cut, clip.clone());
        clip
    }

    fn cut(&self, cut: usize, base: Map, area: Area, known: &mut HashMap<usize, Rc<Clip>>) -> Clip {
        if cut == 0 {
            return Clip { area, masks: Vec::new() };
        }
        let Cut { outer, map, path, is_rect } = &self.cuts[cut];
        let mut clip = (*self.seen(*outer, base, area, known)).clone();
        let map = base.after(*map);
        if let Some(rect) = is_rect.filter(|_| map.is_straight()) {
            clip.area = clip.area.within(Area::around(map.rect(map.snapped(rect, 1.0)).snapped()));
        } else {
            let mask = mask_of(path, false, &map, clip.area);
            clip.area = clip.area.within(mask.area);
            clip.masks.push(Rc::new(mask));
        }
        clip
    }

    fn draw(&self, brush: &mut Brush, piece: usize, what: What, scale: f64) {
        match what {
            What::Canvas => self.ground(brush, piece, scale),
            What::Decor => self.decor(brush, piece, scale),
            What::Behind(part) => self.part(brush, piece, part, scale),
            What::Edges => self.edges(brush, piece, scale),
            What::Outline => self.outline(brush, piece, scale),
            What::Text => self.text(brush, piece, scale),
            What::Content => self.content(brush, piece, scale),
        }
    }

    /// Lays a group on what is below it, with its filters, its shape and its opacity.
    fn lay(&self, mut top: Canvas, piece: usize, clip: &Clip, base: Map, below: &mut Canvas) {
        let (style, own) = (self.style(piece), &self.pieces[piece]);
        let p = &style.paint;
        let map = base.over(own.matrix);
        if let Some(filters) = &p.filter {
            for (name, args) in functions(filters) {
                filter(&mut top, &name, &args, map.size());
            }
        }
        let mut clip = clip.clone();
        if let Some(text) = &p.clip_path
            && let Some((path, is_even_odd)) = self.clip_path(text, own)
        {
            let mask = mask_of(&path, is_even_odd, &map, top.area.within(clip.area));
            clip.area = clip.area.within(mask.area);
            clip.masks.push(Rc::new(mask));
        }
        let mut alpha = None;
        if self.mask(p) == Some(true) {
            let mut mask = Canvas::new(top.area, [0; 4]);
            let whole = Clip { area: top.area, masks: Vec::new() };
            let mut brush = Brush { canvas: &mut mask, clip: &whole, map };
            for image in &p.mask_image {
                // Its own size and place are not known here, so it stands as it is.
                let usual = crate::style::properties::BackgroundSize::Sizes(None, None);
                let ground = decor::Ground { size: &usual, x: &Length::ZERO, y: &Length::ZERO, repeat: (Repeat::Repeat, Repeat::Repeat), area: own.flat };
                self.image(&mut brush, image, &ground, (own.flat, [(0.0, 0.0); 4]), style.text.color);
            }
            alpha = Some(mask);
        }
        let opacity = (p.opacity * 255.0).round() as u8;
        let pick = |x: i32, y: i32| {
            let pixel = faded(top.at(x, y), opacity);
            alpha.as_ref().map_or(pixel, |mask| faded(pixel, mask.at(x, y)[3]))
        };
        let mode = p.mix_blend_mode;
        below.fill(&Shape::Rect(top.area), &clip, &Source::Each(&pick), &|top, below| image::mixed(mode, top, below));
    }

    /// The shape that clip-path names, and whether it is filled by turns.
    fn clip_path(&self, text: &str, own: &Piece) -> Option<(Path, bool)> {
        let (name, args) = functions(text).into_iter().next()?;
        let padding = shrunk(own.flat, own.border);
        let room = match text.rsplit(' ').next() {
            Some("padding-box") => padding,
            Some("content-box") => shrunk(padding, own.padding),
            _ => own.flat,
        };
        let (w, h) = (room.width(), room.height());
        let words: Vec<&str> = split(&args, ' ');
        let at = words.iter().position(|word| *word == "at");
        let center = at.map_or((w / 2.0, h / 2.0), |at| {
            let get = |i: usize, basis: f64| words.get(at + i).and_then(|word| length(word, basis)).unwrap_or(basis / 2.0);
            (get(1, w), get(2, h))
        });
        let radius = |word: Option<&&str>, basis: f64, near: f64, far: f64| match word {
            None | Some(&"closest-side" | &"at") => near,
            Some(&"farthest-side") => far,
            Some(word) => length(word, basis).unwrap_or(near),
        };
        let (cx, cy) = center;
        let (near_x, far_x) = (cx.min(w - cx), cx.max(w - cx));
        let (near_y, far_y) = (cy.min(h - cy), cy.max(h - cy));
        let middle = (room.left + cx, room.top + cy);
        let four = |words: &[&str]| -> Option<[String; 4]> {
            let get = |i: usize| words.get(i).map(|word| word.to_string());
            let first = get(0)?;
            let second = get(1).unwrap_or(first.clone());
            Some([first.clone(), second.clone(), get(2).unwrap_or(first), get(3).unwrap_or(second)])
        };
        match name.as_str() {
            "circle" => {
                let r = radius(words.first(), w.hypot(h) / 2f64.sqrt(), near_x.min(near_y), far_x.max(far_y));
                Some((Path::ellipse(middle, (r, r)), false))
            }
            "ellipse" => {
                let (rx, ry) = (radius(words.first(), w, near_x, far_x), radius(words.get(1), h, near_y, far_y));
                Some((Path::ellipse(middle, (rx, ry)), false))
            }
            "polygon" => {
                let mut is_even_odd = false;
                let mut points = Vec::new();
                for part in split(&args, ',') {
                    let part = part.trim();
                    match split(part, ' ')[..] {
                        ["evenodd"] => is_even_odd = true,
                        ["nonzero"] => {}
                        [x, y] => points.push((room.left + length(x, w)?, room.top + length(y, h)?)),
                        _ => return None,
                    }
                }
                Some((Path::polygon(&points), is_even_odd))
            }
            "inset" | "rect" | "xywh" => {
                let cut = words.iter().position(|word| *word == "round").unwrap_or(words.len());
                let sides = four(&words[..cut])?;
                let get = |i: usize| length(&sides[i], if i.is_multiple_of(2) { h } else { w }).unwrap_or(0.0);
                let rect = match name.as_str() {
                    "inset" => Rect { left: room.left + get(3), top: room.top + get(0), right: room.right - get(1), bottom: room.bottom - get(2) },
                    "xywh" => Rect::new(room.left + length(&sides[0], w)?, room.top + length(&sides[1], h)?, length(&sides[2], w)?, length(&sides[3], h)?),
                    _ => Rect {
                        left: room.left + get(3),
                        top: room.top + get(0),
                        right: room.left + length(&sides[1], w).unwrap_or(w),
                        bottom: room.top + length(&sides[2], h).unwrap_or(h),
                    },
                };
                let radii = words.get(cut + 1..).and_then(|words| {
                    let slash = words.iter().position(|word| *word == "/");
                    let across = four(&words[..slash.unwrap_or(words.len())])?;
                    let down = slash.map_or(Some(across.clone()), |slash| four(&words[slash + 1..]))?;
                    Some(std::array::from_fn(|i| (length(&across[i], w).unwrap_or(0.0), length(&down[i], h).unwrap_or(0.0))))
                });
                let radii = decor::fitted(radii.unwrap_or([(0.0, 0.0); 4]), rect);
                Some((Path::round(rect, radii), false))
            }
            "path" => {
                let d = args.rsplit_once('"')?.0.split_once('"')?.1;
                Some((svg::path(d).moved(room.left, room.top), args.starts_with("evenodd")))
            }
            "url" => svg::clip_shape(self.tree, args.trim_matches('"').rsplit_once('#')?.1, room).map(|path| (path, false)),
            _ => None,
        }
    }

    /// The picture at an address, for a place of this many pixels.
    pub fn picture(&self, url: &Rc<str>, (wide, high): P, natural: P) -> Option<Rc<Picture>> {
        let bytes = self.styles.pictures.bytes(url)?;
        let is_drawing = crate::load::signature(&bytes).is_none();
        let size = if is_drawing { (wide.ceil().clamp(1.0, 4096.0) as usize, high.ceil().clamp(1.0, 4096.0) as usize) } else { (0, 0) };
        let shrink = if is_drawing || wide <= 0.0 || high <= 0.0 { 1.0 } else { (natural.0 / wide).min(natural.1 / high) };
        let key = (url.clone(), size.0, size.1);
        let mut pictures = self.pictures.borrow_mut();
        let has_levels = |picture: &Rc<Picture>| shrink < (1 << picture.levels.len()) as f64 || picture.levels.last().is_some_and(|last| last.wide * last.high == 1);
        if let Some(known) = pictures.known.get(&key)
            && known.as_ref().is_none_or(has_levels)
        {
            return known.clone();
        }
        let made = if is_drawing {
            svg::picture(&bytes, size, natural)
        } else {
            crate::mac::picture(&bytes, MOST_PIXELS).and_then(|(wide, high, pixels)| Picture::new(wide, high, pixels))
        };
        let made = made.map(|mut picture| {
            picture.prepare(shrink);
            Rc::new(picture)
        });
        let bytes = made.as_ref().map_or(0, |picture| picture.bytes());
        if pictures.bytes + bytes > MOST_BYTES {
            *pictures = Pictures::default();
        }
        pictures.bytes += bytes;
        pictures.known.insert(key, made.clone());
        made
    }

    fn color(&self, ink: Ink, style: &Computed) -> Color {
        ink.color(style.text.color)
    }

    /// Whether the borders of a box are those of a table that shares them with its cells.
    fn is_collapsed(&self, piece: usize) -> bool {
        let id = self.pieces[piece].id;
        self.boxes.edges.contains_key(&id) || self.boxes.boxes[id].kind == Kind::Table && self.style(piece).list.border_collapse == BorderCollapse::Collapse
    }
}

impl Rect {
    /// Its sides at the nearest whole numbers.
    fn whole(self) -> Rect {
        let near = |side: f64| (side + 0.5).floor();
        Rect { left: near(self.left), top: near(self.top), right: near(self.right), bottom: near(self.bottom) }
    }
}

/// The names of functions one after another, each with what stands in its brackets.
fn functions(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().rsplit(' ').next().unwrap_or("").to_string();
        let mut depth = 0;
        let end = rest[open..].char_indices().find(|(_, c)| {
            depth += (*c == '(') as i32 - (*c == ')') as i32;
            depth == 0
        });
        let end = end.map_or(rest.len(), |(i, _)| open + i);
        out.push((name, rest[open + 1..end].to_string()));
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out
}

/// The parts between a sign, but not where it stands in brackets.
fn split(text: &str, sign: char) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (Vec::new(), 0, 0);
    for (i, c) in text.char_indices() {
        depth += (c == '(') as i32 - (c == ')') as i32;
        if c == sign && depth == 0 {
            out.push(&text[from..i]);
            from = i + c.len_utf8();
        }
    }
    out.push(&text[from..]);
    out.retain(|part| !part.trim().is_empty());
    out
}

/// A computed length: pixels, a percentage, or a sum of both.
fn length(text: &str, basis: f64) -> Option<f64> {
    let text = text.trim();
    if let Some(sum) = text.strip_prefix("calc(").and_then(|rest| rest.strip_suffix(')')) {
        let mut out = 0.0;
        let mut sign = 1.0;
        for word in sum.split(' ') {
            match word {
                "+" => sign = 1.0,
                "-" => sign = -1.0,
                word => out += sign * length(word, basis)?,
            }
        }
        return Some(out);
    }
    match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok().map(|percent| percent * basis / 100.0),
        None => text.strip_suffix("px").unwrap_or(text).parse().ok(),
    }
}

/// How far filters carry colour out of a box. Those that only change colours carry none.
fn carried(filters: &str) -> f64 {
    let of = |(name, args): (String, String)| {
        let lengths: Vec<f64> = split(&args, ' ').iter().filter_map(|word| length(word, 0.0)).map(f64::abs).collect();
        match (name.as_str(), &lengths[..]) {
            ("blur", [soft]) => soft * 3.0 + 1.0,
            ("drop-shadow", [.., x, y, soft]) => x.max(*y) + soft * 3.0 + 1.0,
            _ => 0.0,
        }
    };
    functions(filters).into_iter().map(of).sum()
}

/// Changes all pixels of a group by one of the functions of filter.
fn filter(canvas: &mut Canvas, name: &str, args: &str, scale: f64) {
    let area = canvas.area;
    match name {
        "blur" => {
            let deviation = length(args, 0.0).unwrap_or(0.0) * scale;
            for part in 0..4 {
                let mut mask = Mask { area, cover: canvas.pixels.iter().map(|pixel| pixel[part]).collect() };
                blur(&mut mask, deviation);
                canvas.pixels.iter_mut().zip(mask.cover).for_each(|(pixel, value)| pixel[part] = value);
            }
        }
        "drop-shadow" => {
            // The colour first, then x, y and how soft it is.
            let words = split(args, ' ');
            let Some((color, lengths)) = words.len().checked_sub(3).map(|at| (words[..at].join(" "), &words[at..])) else { return };
            let [x, y, soft] = std::array::from_fn(|i| length(lengths[i], 0.0).unwrap_or(0.0) * scale);
            let mut mask = Mask { area, cover: canvas.pixels.iter().map(|pixel| pixel[3]).collect() };
            blur(&mut mask, soft);
            let color = mixed(printed_color(&color));
            let (x, y) = (x.round() as i32, y.round() as i32);
            let shadow = Canvas { area, pixels: mask.cover.into_iter().map(|cover| faded(color, cover)).collect() };
            let top = std::mem::replace(canvas, Canvas::new(area, [0; 4]));
            for at_y in area.y0..area.y1 {
                for at_x in area.x0..area.x1 {
                    let i = (at_y - area.y0) as usize * area.wide() + (at_x - area.x0) as usize;
                    canvas.pixels[i] = over(top.pixels[i], shadow.at(at_x - x, at_y - y));
                }
            }
        }
        _ => {
            let by = args.trim_end_matches("deg").parse::<f32>().unwrap_or(1.0);
            canvas.pixels.iter_mut().for_each(|below| *below = image::filtered(*below, name, by));
        }
    }
}

/// A colour as it is printed: rgb(1, 2, 3) or rgba(1, 2, 3, 0.5).
fn printed_color(text: &str) -> [f32; 4] {
    let inside = text.split_once('(').map_or("", |(_, rest)| rest.trim_end_matches(')'));
    let parts: Vec<f32> = inside.split([',', ' ', '/']).filter_map(|part| part.trim().parse().ok()).collect();
    match parts[..] {
        [r, g, b] => [r / 255.0, g / 255.0, b / 255.0, 1.0],
        [r, g, b, alpha] => [r / 255.0, g / 255.0, b / 255.0, alpha],
        _ => [0.0, 0.0, 0.0, 1.0],
    }
}
