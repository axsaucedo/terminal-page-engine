//! From boxes that know only their parent to places on the page: what sticks out of each box, sticky boxes, and transforms.

use super::geometry::{Axes, Flow};
use super::transform::{self, Matrix, Rect};
use super::tree::{BoxId, BoxTree, Kind, is_away};
use super::{Layout, Placed, Text, scrolls};
use crate::parse::tree::{NodeId, Tree};
use crate::style::properties::{Auto, BackgroundBox, ClipMargin, Computed, Display, Overflow, Position, TransformStyle, Visibility};
use crate::style::values::Length;
use std::collections::HashSet;

/// What an element became on the page, in pixels from the top left of the document.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The rectangle around it, after all transforms.
    pub rect: Rect,
    /// The same before them.
    pub flat: Rect,
    /// Left and top of its first piece, before transforms.
    pub start: (f64, f64),
    /// Width and height of what can be scrolled to, with what is seen of it.
    pub scroll: (f64, f64),
    /// Top, right, bottom and left, as for the next two.
    pub border: [f32; 4],
    pub padding: [f32; 4],
    pub margin: [f32; 4],
    pub is_inline: bool,
    pub is_scroller: bool,
}

/// A piece of a text on a line, before transforms.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub node: NodeId,
    pub text: Text,
    pub flat: Rect,
}

/// A box or a piece of one at its place, for painting.
pub struct Piece {
    pub id: BoxId,
    /// The box that it is placed in, by its number among the pieces. It always comes before.
    pub parent: Option<usize>,
    /// Before transforms.
    pub flat: Rect,
    /// What all transforms make of the page here.
    pub matrix: Option<Matrix>,
    pub border: [f32; 4],
    pub padding: [f32; 4],
    pub text: Option<Text>,
    /// From its top to its first baseline.
    pub ascent: f32,
}

/// All that is known once each box has its place.
pub struct Page {
    pub pieces: Vec<Piece>,
    /// Every element that has a box, by the number of its node.
    pub found: Vec<Option<Found>>,
    pub shown: Vec<Shown>,
    /// What the window can scroll to.
    pub scroll: (f64, f64),
}

/// A box on its way to its place. Every rectangle counts from its own top left corner.
struct Spot<'a> {
    placed: &'a Placed,
    style: &'a Computed,
    kind: Kind,
    flow: Flow,
    /// The box that it is placed in, by its number in the list. None is the window.
    parent: Option<usize>,
    /// Left and top in the parent, and how far position: relative moved it there.
    at: (f64, f64),
    moved: (f64, f64),
    size: (f32, f32),
    own: Option<Matrix>,
    /// The box around it whose perspective it is seen in. It is that of the parent element, also where the box is placed in another one.
    eye: Option<usize>,
    extent: Extent,
}

/// How far the boxes in a box reach.
#[derive(Clone, Copy)]
struct Extent {
    /// Inside of the borders.
    padding: Rect,
    /// All that sticks out, and the padding box itself.
    all: Rect,
    /// The margins of what is in the flow.
    flow: Option<Rect>,
    /// Whether left and right, and top and bottom, are scrolled from the far end.
    far: Axes<bool>,
}

impl Extent {
    /// The last is what runs in reverse in it, along its lines and across them.
    fn new(layout: &Layout, flow: Flow, flipped: Axes<bool>) -> Extent {
        let (width, height) = flow.size(layout.size);
        let padding = Rect::new(0.0, 0.0, width as f64, height as f64).grown(layout.border.map(|b| -b as f64));
        let far = flow.far();
        let far = Axes::new(far.inline != flipped.inline, far.block != flipped.block).turned(flow.is_vertical());
        let all = layout.lines.map_or(padding, |end| {
            let (x, y) = flow.place(end, (0.0, 0.0), (width, height));
            padding.around_both(Rect::new(x as f64, y as f64, 0.0, 0.0))
        });
        Extent { padding, all, flow: None, far }
    }

    /// The content of a box that scrolls ends with its padding. Items reach as far as they stand, on either side.
    fn close(&mut self, layout: &Layout, flow: Flow, kind: Kind) {
        let size = flow.size(layout.size);
        let reach = flow.place(Axes::new(0.0, layout.reach), (0.0, 0.0), size);
        let start = Rect::new(0.0, 0.0, size.0 as f64, size.1 as f64)
            .grown(std::array::from_fn(|i| -(layout.border[i] + layout.padding[i]) as f64));
        // In a grid the tracks count, and not the margins of the items.
        let in_flow = self.flow.filter(|_| kind != Kind::Grid);
        let mut inside = in_flow.map_or(start, |flow| flow.around_both(start));
        let (x, y) = (reach.0 as f64, reach.1 as f64);
        if kind == Kind::Grid {
            let edge = flow.sides(std::array::from_fn(|i| layout.border[i] + layout.padding[i]));
            let tracks = flow.size(Axes::new(layout.tracks.inline.max(0.0), layout.tracks.block.max(0.0)));
            let (left, top) = flow.place(Axes::new(edge.inline_start, edge.block_start), tracks, size);
            inside = inside.around_both(Rect::new(left as f64, top as f64, tracks.0 as f64, tracks.1 as f64));
        }
        if matches!(kind, Kind::Flex | Kind::Grid) {
        } else if flow.is_vertical() {
            (inside.left, inside.right) =
                if flow.far().block { (x.min(inside.left), start.right) } else { (start.left, x.max(inside.right)) };
        } else {
            (inside.top, inside.bottom) = (start.top, y.max(inside.bottom));
        }
        // In a box without any area nothing can be scrolled.
        let region = self.all.around_both(inside.grown(layout.padding.map(|side| side as f64)));
        let region = region.within(self.reachable());
        if region.width() > 0.0 && region.height() > 0.0 {
            self.all = region;
        }
    }

    /// All that lies behind the start of a box that scrolls.
    fn reachable(&self) -> Rect {
        let far = self.far;
        let Rect { left, top, right, bottom } = self.padding;
        const ALL: f64 = f64::INFINITY;
        let (left, right) = if far.inline { (-ALL, right) } else { (left, ALL) };
        let (top, bottom) = if far.block { (-ALL, bottom) } else { (top, ALL) };
        Rect { left, top, right, bottom }
    }

    /// Only what lies behind the start of the box can be scrolled to. A box that does not scroll starts at its top, whatever its lines do.
    fn scroll(&self, flow: Flow, is_scroller: bool) -> (f64, f64) {
        let mut far = self.far;
        if !is_scroller {
            far = Axes::new(flow.far().turned(flow.is_vertical()).inline, false);
        }
        let (seen, all) = (self.padding, self.all);
        (
            if far.inline { seen.right - all.left.min(seen.left) } else { all.right.max(seen.right) - seen.left },
            if far.block { seen.bottom - all.top.min(seen.top) } else { all.bottom.max(seen.bottom) - seen.top },
        )
    }
}

/// A box from its own corner, without the spaces that hang over the end of a line.
fn whole(spot: &Spot) -> Rect {
    let mut whole = Rect::new(0.0, 0.0, spot.size.0 as f64, spot.size.1 as f64);
    let Some(text) = spot.placed.layout.text.filter(|text| text.hanging > 0.0) else { return whole };
    let hanging = text.hanging as f64;
    match (spot.flow.is_vertical(), spot.flow.far().inline) {
        (false, false) => whole.right -= hanging,
        (false, true) => whole.left += hanging,
        (true, false) => whole.bottom -= hanging,
        (true, true) => whole.top += hanging,
    }
    whole
}

/// What a line is made of. It has the style of the element around it, which moves and turns only once, as a whole.
fn is_part(kind: Kind) -> bool {
    matches!(kind, Kind::Text(_) | Kind::Generated(_) | Kind::Break | Kind::Chance)
}

/// What the parent of a box sees of it.
fn seen(spot: &Spot) -> Rect {
    let whole = whole(spot);
    let contain = &spot.style.paint.contain;
    // Layout containment makes ink of what sticks out: it is seen, and nobody can scroll to it.
    let is_kept = *contain.0 != *"none" && ["layout", "content", "strict"].into_iter().any(|word| contain.has(word));
    // Nothing sticks out of a row that is gone.
    let is_gone = spot.style.layout.display == Display::TableRow && spot.style.text.visibility == Visibility::Collapse;
    if spot.kind == Kind::Inline || spot.placed.layout.text.is_some() || is_kept || is_gone {
        return whole;
    }
    let l = &spot.style.layout;
    let Extent { padding, all, .. } = spot.extent;
    let is_painted = contain.has("paint");
    let ClipMargin(from, more) = l.overflow_clip_margin;
    let edge = match from {
        BackgroundBox::BorderBox => whole,
        BackgroundBox::PaddingBox => padding,
        BackgroundBox::ContentBox => padding.grown(spot.placed.layout.padding.map(|side| -side as f64)),
    };
    // The distance counts only where both axes are cut.
    let is_cut = is_painted || (l.overflow_x, l.overflow_y) == (Overflow::Clip, Overflow::Clip);
    let edge = if is_cut { edge.grown([more as f64; 4]) } else { padding };
    let mut out = whole.around_both(all);
    match l.overflow_x {
        Overflow::Visible if !is_painted => {}
        Overflow::Visible | Overflow::Clip => {
            (out.left, out.right) = (out.left.max(edge.left).min(0.0), out.right.min(edge.right).max(whole.right))
        }
        _ => (out.left, out.right) = (whole.left, whole.right),
    }
    match l.overflow_y {
        Overflow::Visible if !is_painted => {}
        Overflow::Visible | Overflow::Clip => {
            (out.top, out.bottom) = (out.top.max(edge.top).min(0.0), out.bottom.min(edge.bottom).max(whole.bottom))
        }
        _ => (out.top, out.bottom) = (whole.top, whole.bottom),
    }
    out
}

/// Which margins are auto: top, right, bottom and left.
fn autos(style: &Computed) -> [bool; 4] {
    let l = &style.layout;
    [&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|margin| *margin == Auto::Auto)
}

fn wide((x, y): (f32, f32)) -> (f64, f64) {
    (x as f64, y as f64)
}

/// How far a sticky box is moved, along one axis: its start and end, those of the room it keeps to, and those of the box that it cannot leave.
fn stuck(insets: [Option<f64>; 2], own: [f64; 2], room: [f64; 2], around: [f64; 2]) -> f64 {
    let mut by = 0.0;
    if let Some(end) = insets[1] {
        by = (room[1] - end - own[1]).min(0.0).max((around[0] - own[0]).min(0.0));
    }
    if let Some(start) = insets[0] {
        let wanted = room[0] + start - own[0] - by;
        by += wanted.max(0.0).min((around[1] - own[1] - by).max(0.0));
    }
    by
}

pub fn found(tree: &Tree, boxes: &BoxTree, flow: Flow, window: &Layout) -> Page {
    // In the order of the page, because the first piece of an inline element is the one that has its place.
    let mut spots: Vec<Spot> = Vec::with_capacity(boxes.boxes.len());
    let mut open: Vec<_> = window.children.iter().rev().map(|child| (child, None, flow, window)).collect();
    while let Some((placed, parent, flow, around)) = open.pop() {
        let boxed = &boxes.boxes[placed.id];
        let own = Flow::of(&boxed.style);
        let (size, around) = (own.size(placed.layout.size), flow.size(around.size));
        let at = flow.place(placed.offset, size, around);
        let still = Axes::new(placed.offset.inline - placed.moved.inline, placed.offset.block - placed.moved.block);
        let still = flow.place(still, size, around);
        open.extend(placed.layout.children.iter().rev().map(|child| (child, Some(spots.len()), own, &*placed.layout)));
        spots.push(Spot {
            placed,
            style: &boxed.style,
            kind: boxed.kind,
            flow: own,
            parent,
            at: wide(at),
            moved: wide((at.0 - still.0, at.1 - still.1)),
            size,
            own: if boxed.kind == Kind::Inline || is_part(boxed.kind) { None } else { transform::of(&boxed.style, size) },
            eye: None,
            extent: Extent::new(&placed.layout, own, super::flex::reversed(&boxed.style, boxed.kind)),
        });
    }
    let has_box: HashSet<NodeId> = boxes.boxes.iter().filter_map(|boxed| boxed.node).collect();
    for i in 0..spots.len() {
        let node = boxes.boxes[spots[i].placed.id].node.filter(|_| spots[i].own.is_some());
        let above = |node: NodeId| std::iter::successors(tree[node].parent, |node| tree[*node].parent);
        // An element with display: contents has no box, and its children are seen as those of its parent.
        if let Some(parent) = node.and_then(|node| above(node).find(|node| has_box.contains(node))) {
            let around = std::iter::successors(spots[i].parent, |i| spots[*i].parent);
            let eye = around.into_iter().find(|i| boxes.boxes[spots[*i].placed.id].node == Some(parent));
            spots[i].eye = eye.filter(|i| spots[*i].style.paint.perspective.is_some());
        }
    }
    // From the inside out: how far each box reaches.
    let mut page = Extent::new(window, flow, Axes::default());
    for i in (0..spots.len()).rev() {
        if scrolls(spots[i].style) {
            let (layout, flow, kind) = (&spots[i].placed.layout, spots[i].flow, spots[i].kind);
            spots[i].extent.close(layout, flow, kind);
        }
        let spot = &spots[i];
        let mut rect = seen(spot);
        let depth = spot.eye.and_then(|eye| transform::depth(spots[eye].style, spots[eye].size));
        if let Some(own) = spot.own {
            // Chromium takes the eye of the parent here as if the box stood at the start of the parent. The rectangles are right.
            rect = depth.map_or(own, |depth| depth.after(own)).rect(rect).moved(spot.at.0, spot.at.1).snapped();
        } else {
            rect = rect.moved(spot.at.0, spot.at.1);
        }
        let mut in_flow = None;
        if !is_away(spot.style) && spot.kind != Kind::Inline {
            let (x, y) = (spot.at.0 - spot.moved.0, spot.at.1 - spot.moved.1);
            let whole = whole(spot).moved(x, y);
            // An auto margin takes nothing away, and no margin more than the box itself. Those of a box without a height have collapsed.
            let is_vertical = spot.parent.map_or(flow, |parent| spots[parent].flow).is_vertical();
            let height = if is_vertical { whole.width() } else { whole.height() };
            let is_whole = scrolls(spot.style);
            let is_auto = autos(spot.style);
            let least = [-whole.height(), -whole.width(), -whole.height(), -whole.width()];
            in_flow = Some(whole.grown(std::array::from_fn(|side| {
                let is_across = (side % 2 == 0) != is_vertical;
                let margin = if is_across && height == 0.0 && !is_whole { 0.0 } else { spot.placed.margin[side] as f64 };
                margin.max(if is_auto[side] { 0.0 } else { least[side] })
            })));
        }
        // The window itself does not scroll what is fixed to it.
        let is_fixed = spot.parent.is_none() && spot.style.layout.position == Position::Fixed;
        // Of a box that scrolls only one side can be reached, and what lies on the other counts nothing.
        let is_scrolled = spot.parent.is_none_or(|parent| scrolls(spots[parent].style));
        let extent = spot.parent.map_or(&mut page, |parent| &mut spots[parent].extent);
        if is_scrolled {
            rect = rect.within(extent.reachable());
        }
        if !is_fixed {
            extent.all = extent.all.with(rect);
        }
        if let Some(in_flow) = in_flow {
            extent.flow = Some(extent.flow.map_or(in_flow, |flow| flow.around_both(in_flow)));
        }
    }
    page.close(window, flow, Kind::Block);
    // From the outside in: the place of each box on the page.
    let mut out: Vec<Option<Found>> = vec![None; tree.len()];
    let mut join = |node: NodeId, new: Found| match &mut out[node.index()] {
        Some(old) => {
            let is_empty = |rect: Rect| rect.width() == 0.0 || rect.height() == 0.0;
            // As in Chromium, a piece without any area counts only if there is nothing else, and then the last one does. For offsetWidth all count.
            old.rect = match (is_empty(old.rect), is_empty(new.rect)) {
                (true, _) => new.rect,
                (false, true) => old.rect,
                _ => old.rect.around_both(new.rect),
            };
            old.flat = old.flat.around_both(new.flat);
        }
        empty => *empty = Some(new),
    };
    let mut shown = Vec::new();
    let mut pieces = Vec::with_capacity(spots.len());
    let mut places: Vec<Place> = Vec::with_capacity(spots.len());
    for spot in &spots {
        let mut place = Place { x: spot.at.0, y: spot.at.1, all: None, inside: None, scroller: None };
        if let Some(parent) = spot.parent {
            let (around, is_scroller) = (&places[parent], scrolls(spots[parent].style));
            (place.x, place.y) = (place.x + around.x, place.y + around.y);
            place.all = around.inside;
            place.scroller = if is_scroller { Some(parent) } else { around.scroller };
        }
        if spot.style.layout.position == Position::Sticky && !is_part(spot.kind) {
            let (x, y) = stick(spot, &place, &spots, &places, page.all.within(page.reachable()), page.padding);
            (place.x, place.y) = (place.x + x, place.y + y);
        }
        if let Some(own) = spot.own {
            let mut own = Matrix::shift(place.x, place.y, 0.0).after(own).after(Matrix::shift(-place.x, -place.y, 0.0));
            if let Some(eye) = spot.eye
                && let Some(depth) = transform::depth(spots[eye].style, spots[eye].size)
            {
                own = depth.around(places[eye].x, places[eye].y, 0.0).after(own);
            }
            place.all = Some(place.all.map_or(own, |all| all.after(own)));
        }
        place.inside = place.all.map(|all| if keeps_depth(spot.style) { all } else { all.flat() });
        let Layout { border, padding, .. } = *spot.placed.layout;
        let is_inline = matches!(spot.kind, Kind::Inline | Kind::Break);
        let flat = Rect::new(place.x, place.y, spot.size.0 as f64, spot.size.1 as f64);
        pieces.push(Piece {
            id: spot.placed.id,
            parent: spot.parent,
            flat,
            matrix: place.all,
            border,
            padding,
            text: spot.placed.layout.text,
            ascent: spot.placed.layout.baselines[0].unwrap_or(0.0),
        });
        if let (Kind::Text(node), Some(text)) = (spot.kind, spot.placed.layout.text) {
            shown.push(Shown { node, text, flat });
        }
        let seen = |flat: Rect| place.all.map_or(flat, |all| all.rect(flat));
        let is_thin = matches!(spot.style.layout.display, Display::TableColumn | Display::TableColumnGroup) && flat.width() == 0.0;
        let found = Found {
            // A column without a width is as high as the table all the same, but Chromium says that its rectangle is empty.
            rect: if is_thin { Rect::new(flat.left, flat.top, 0.0, 0.0) } else { seen(flat) },
            flat,
            start: (flat.left, flat.top),
            scroll: spot.extent.scroll(spot.flow, scrolls(spot.style)),
            border,
            padding,
            margin: spot.placed.margin,
            is_inline,
            is_scroller: scrolls(spot.style),
        };
        for inside in &boxes.boxes[spot.placed.id].inside {
            // An inline element reaches from side to side where a block breaks it.
            let mut piece = Found { is_inline: true, ..found.clone() };
            if let Some(parent) = spot.parent {
                let (parent, around) = (&spots[parent], &places[parent]);
                let Layout { border, padding, .. } = *parent.placed.layout;
                let (width, height) = wide(parent.size);
                let edge = Rect::new(around.x, around.y, width, height)
                    .grown(std::array::from_fn(|i| -(border[i] + padding[i]) as f64));
                if parent.flow.is_vertical() {
                    (piece.flat.top, piece.flat.bottom) = (edge.top, edge.bottom);
                } else {
                    (piece.flat.left, piece.flat.right) = (edge.left, edge.right);
                }
            }
            piece.rect = seen(piece.flat);
            piece.start = (piece.flat.left, piece.flat.top);
            if let Some(node) = boxes.boxes[*inside].node {
                join(node, piece);
            }
        }
        if let Some(node) = boxes.boxes[spot.placed.id].node {
            join(node, found);
        }
        places.push(place);
    }
    Page { pieces, found: out, shown, scroll: page.scroll(flow, true) }
}

/// A box with its place on the page, before transforms.
struct Place {
    x: f64,
    y: f64,
    /// What all transforms make of the page here, for the box and for what is in it.
    all: Option<Matrix>,
    inside: Option<Matrix>,
    /// The nearest box around it that scrolls. None is the window.
    scroller: Option<usize>,
}

/// Whether the boxes in this one keep their own depth.
fn keeps_depth(style: &Computed) -> bool {
    let p = &style.paint;
    let is_flat = p.filter.is_some() || p.opacity < 1.0 || scrolls(style) || style.layout.overflow_x == Overflow::Clip;
    p.transform_style == TransformStyle::Preserve3d && !is_flat
}

fn stick(spot: &Spot, place: &Place, spots: &[Spot], places: &[Place], page: Rect, window: Rect) -> (f64, f64) {
    // The padding of the box that scrolls is no room for it.
    let room = place.scroller.map_or(window, |i| {
        let padding = spots[i].placed.layout.padding.map(|side| -side as f64);
        spots[i].extent.padding.grown(padding).moved(places[i].x, places[i].y)
    });
    let around = spot.parent.map_or(page, |i| {
        let Spot { extent, style, placed, .. } = &spots[i];
        let of = if scrolls(style) { extent.all.within(extent.reachable()) } else { extent.padding };
        of.grown(placed.layout.padding.map(|side| -side as f64)).moved(places[i].x, places[i].y)
    });
    let l = &spot.style.layout;
    let inset = |inset: &Auto<Length>, of: f64| match inset {
        Auto::Auto => None,
        Auto::Is(length) => Some(length.resolve(of as f32) as f64),
    };
    let own = Rect::new(place.x, place.y, spot.size.0 as f64, spot.size.1 as f64);
    // An auto margin keeps no distance.
    let (margin, is_auto) = (spot.placed.margin, autos(spot.style));
    let [top, right, bottom, left] = std::array::from_fn(|i| if is_auto[i] { 0.0 } else { margin[i] as f64 });
    let x = [inset(&l.left, room.width()), inset(&l.right, room.width())];
    let y = [inset(&l.top, room.height()), inset(&l.bottom, room.height())];
    (
        stuck(x, [own.left, own.right], [room.left, room.right], [around.left + left, around.right - right]),
        stuck(y, [own.top, own.bottom], [room.top, room.bottom], [around.top + top, around.bottom - bottom]),
    )
}
