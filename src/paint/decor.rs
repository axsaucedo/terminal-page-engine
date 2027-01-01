//! What a box shows of itself: shadows, backgrounds, borders and outlines, bullets, pictures and the controls of forms.

use super::brush::{Brush, Map, mask_of, pixel};
use super::image::{Picture, Tiles, fitted as fit, gradient, through};
use super::raster::{Cap, Clip, Join, MOST_SOFT, P, Path, Pixel, Shape, Source, blur, dashed};
use super::{Scene, is_seen, shrunk};
use crate::text::instead;
use crate::layout::geometry::Flow;
use crate::layout::transform::Rect;
use crate::layout::tree::{Drawn, Kind};
use crate::parse::names as n;
use crate::parse::tree::{NodeId, Ns};
use crate::pictures::{Natural, pick};
use crate::style::properties::{Attachment, BackgroundBox, BackgroundClip, BackgroundSize, Computed, Display, EmptyCells, Image, Line, OutlineLine, Overflow, Pair, Point, Repeat, Shadow};
use crate::style::values::{Color, Ink, Length};
use std::rc::Rc;

type Radii = [P; 4];
const SHARP: Radii = [(0.0, 0.0); 4];

/// The radii of the corners from the top left one on clockwise, but none where the box is cut, by top, right, bottom and left.
pub fn radii(style: &Computed, rect: Rect, [top, right, bottom, left]: [bool; 4]) -> Radii {
    let b = &style.border;
    let of = |Pair(x, y): &Pair<Length>, is_cut: bool| {
        if is_cut { (0.0, 0.0) } else { (x.exact(rect.width() as f32).max(0.0), y.exact(rect.height() as f32).max(0.0)) }
    };
    fitted(
        [
            of(&b.border_top_left_radius, top || left),
            of(&b.border_top_right_radius, top || right),
            of(&b.border_bottom_right_radius, bottom || right),
            of(&b.border_bottom_left_radius, bottom || left),
        ],
        rect,
    )
}

/// All of them smaller by the same share, if two do not fit on one side.
pub fn fitted(r: Radii, rect: Rect) -> Radii {
    let [a, b, c, d] = r;
    let (wide, high) = (rect.width(), rect.height());
    let share = |room: f64, sum: f64| if sum > room { room.max(0.0) / sum } else { 1.0 };
    let by = share(wide, a.0 + b.0).min(share(wide, c.0 + d.0)).min(share(high, a.1 + d.1)).min(share(high, b.1 + c.1));
    r.map(|(x, y)| if x * by <= 0.0 || y * by <= 0.0 { (0.0, 0.0) } else { (x * by, y * by) })
}

pub fn inner_radii([a, b, c, d]: Radii, border: [f32; 4]) -> Radii {
    let [top, right, bottom, left] = border.map(f64::from);
    let less = |(x, y): P, across: f64, down: f64| if x > across && y > down { (x - across, y - down) } else { (0.0, 0.0) };
    [less(a, left, top), less(b, right, top), less(c, right, bottom), less(d, left, bottom)]
}

pub fn has_ground(style: &Computed) -> bool {
    let p = &style.paint;
    p.background_color.color(style.text.color).alpha > 0.0 || p.background_image.iter().any(|image| *image != Image::None)
}

pub fn has_any(style: &Computed) -> bool {
    let b = &style.border;
    let lines = [b.border_top_style, b.border_right_style, b.border_bottom_style, b.border_left_style];
    has_ground(style) || !b.box_shadow.is_empty() || lines.iter().any(|line| !matches!(line, Line::None | Line::Hidden))
}

pub fn has_outline(style: &Computed) -> bool {
    style.border.outline_style != OutlineLine::None && style.border.outline_width.0 > 0.0
}

/// One layer of a background: how large its picture is, where, and in which area.
pub struct Ground<'a> {
    pub size: &'a BackgroundSize,
    pub x: &'a Length,
    pub y: &'a Length,
    pub repeat: (Repeat, Repeat),
    pub area: Rect,
}

impl<'a> Ground<'a> {
    /// Lists that are shorter than that of the pictures start again.
    pub fn of(p: &'a crate::style::properties::Paint, i: usize, area: Rect) -> Ground<'a> {
        Ground {
            size: &p.background_size[i % p.background_size.len()],
            x: &p.background_position_x[i % p.background_position_x.len()],
            y: &p.background_position_y[i % p.background_position_y.len()],
            repeat: p.background_repeat[i % p.background_repeat.len()],
            area,
        }
    }
}

/// A rectangle with its corners, filled.
fn round(brush: &mut Brush, rect: Rect, radii: Radii, source: &Source) {
    if radii == SHARP { brush.rect(rect, source) } else { brush.path(&Path::round(rect, radii), false, source) }
}

/// The two sides of a border that looks raised or sunk: the one in the shadow and the lit one. Measured in Chromium with 60 colours.
fn shades(color: Color) -> [Color; 2] {
    const STEP: i32 = 84;
    let [r, g, b, alpha] = color.to_screen();
    let linear = |part: f32| if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) };
    let light = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    let bytes = [r, g, b].map(|part| (part * 255.0).round() as i32);
    let most = bytes.iter().copied().max().unwrap_or(0);
    // The brightest part goes up or down by the step, and the others keep their share of it.
    let moved = |by: i32| {
        let to = (most + by).clamp(0, 255);
        let [r, g, b] = bytes.map(|part| if most == 0 { to } else { part * to / most } as u8);
        Color::rgba(r, g, b, alpha)
    };
    match light {
        // What is nearly black has no darker side, so both are lighter.
        ..0.0145 => [moved(STEP), moved(2 * STEP)],
        ..0.8315 => [moved(-STEP), moved(STEP)],
        _ => [moved(-STEP), color],
    }
}

impl Scene<'_> {
    /// The sides at which a piece of an inline box goes on elsewhere: top, right, bottom and left.
    fn cut_sides(&self, piece: usize) -> [bool; 4] {
        let id = self.pieces[piece].id;
        let boxed = &self.boxes.boxes[id];
        if boxed.kind != Kind::Inline {
            return [false; 4];
        }
        let (first, last) = self.ends[id];
        let before = piece != first || boxed.is_cut[0];
        let after = piece != last || boxed.is_cut[1];
        Flow::of(&boxed.style).edges(crate::layout::geometry::Sides { inline_start: before, inline_end: after, block_start: false, block_end: false })
    }

    pub fn decor(&self, brush: &mut Brush, piece: usize, scale: f64) {
        let style = self.style(piece);
        let own = &self.pieces[piece];
        let mut rect = brush.map.snapped(own.flat, scale);
        let mut border = own.border;
        if self.is_collapsed(piece) {
            border = [0.0; 4];
        }
        let is_empty_cell = style.list.empty_cells == EmptyCells::Hide
            && style.layout.display == Display::TableCell
            && self.pieces.get(piece + 1).is_none_or(|next| next.parent != Some(piece));
        if is_empty_cell && !self.is_collapsed(piece) {
            return;
        }
        // The upper border of a fieldset runs through the middle of its legend.
        let legend = self.boxes.boxes[own.id].legend.map(|legend| self.ends[legend].0).filter(|legend| *legend != usize::MAX);
        let legend = legend.map(|legend| self.pieces[legend].flat);
        if let Some(legend) = legend {
            rect.top += ((legend.height() - border[0] as f64) / 2.0).max(0.0).floor();
        }
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            // Without any area a shadow with a spread can still be seen.
            if style.border.box_shadow.iter().all(|shadow| shadow.spread <= 0.0) {
                return;
            }
        }
        let radii = radii(style, rect, self.cut_sides(piece));
        for shadow in style.border.box_shadow.iter().rev().filter(|shadow| !shadow.is_inset) {
            self.shadow(brush, shadow, rect, radii, style);
        }
        if self.canvas != Some(piece) && has_ground(style) {
            self.grounds(brush, piece, rect, border, radii, scale);
        }
        let inside = shrunk(rect, border);
        for shadow in style.border.box_shadow.iter().rev().filter(|shadow| shadow.is_inset) {
            self.shadow(brush, shadow, inside, inner_radii(radii, border), style);
        }
        if border == [0.0; 4] {
            return;
        }
        let b = &style.border;
        let lines = [b.border_top_style, b.border_right_style, b.border_bottom_style, b.border_left_style];
        let inks = [b.border_top_color, b.border_right_color, b.border_bottom_color, b.border_left_color];
        // Without a colour of its own a border that looks raised or sunk is light grey in Chromium, but not that of a table.
        let is_table = matches!(style.layout.display, Display::Table | Display::InlineTable | Display::TableCell);
        let colors = std::array::from_fn(|i| match (inks[i], lines[i]) {
            (Ink::Current, Line::Inset | Line::Outset | Line::Groove | Line::Ridge) if !is_table => Color::rgba(238, 238, 238, 1.0),
            (ink, _) => self.color(ink, style),
        });
        if self.is_themed(piece, lines, &colors) {
            let color = if style.paint.opacity < 1.0 { colors[0] } else { Color::rgba(118, 118, 118, 1.0) };
            let radii = if radii == SHARP { [(2.0, 2.0); 4] } else { radii };
            frame(brush, rect.grown([-1.0; 4]).grown([1.0; 4]), radii, [1.0; 4], [Line::Solid; 4], [color; 4]);
            return;
        }
        match legend {
            Some(legend) => {
                let out = Path::rect(rect.grown([10.0; 4])).and(Path::rect(Rect { top: legend.top.min(rect.top - 9.0), ..legend }));
                let mut clip = brush.clip.clone();
                clip.masks.push(Rc::new(mask_of(&out, true, &brush.map, brush.area())));
                let mut brush = Brush { canvas: brush.canvas, clip: &clip, map: brush.map };
                frame(&mut brush, rect, radii, border, lines, colors);
            }
            None => frame(brush, rect, radii, border, lines, colors),
        }
    }

    /// Whether a control still has the border that the browser gives it, which is drawn as one thin line.
    fn is_themed(&self, piece: usize, lines: [Line; 4], colors: &[Color; 4]) -> bool {
        let boxed = &self.boxes.boxes[self.pieces[piece].id];
        let is_control = boxed.node.and_then(|node| self.tree.element(node)).is_some_and(|e| e.ns == Ns::Html && matches!(e.name, n::INPUT | n::TEXTAREA | n::BUTTON | n::SELECT));
        let is_usual = |line: &Line| matches!(line, Line::Inset | Line::Outset);
        is_control && !boxed.style.extra.appearance.has("none") && lines.iter().all(is_usual) && colors.iter().all(|color| *color == colors[0])
    }

    fn shadow(&self, brush: &mut Brush, shadow: &Shadow, rect: Rect, radii: Radii, style: &Computed) {
        let color = self.color(shadow.ink, style);
        if color.alpha == 0.0 {
            return;
        }
        let spread = if shadow.is_inset { -shadow.spread } else { shadow.spread } as f64;
        let (x, y) = (shadow.x as f64, shadow.y as f64);
        let cast = rect.grown([spread; 4]).moved(x, y);
        let deviation = (shadow.blur as f64 / 2.0 * brush.map.size()).min(MOST_SOFT);
        // Sharp corners stay so, and small ones grow by less than the whole spread.
        let grow = |r: f64| {
            let share = if r < spread { 1.0 + (r / spread - 1.0).powi(3) } else { 1.0 };
            if r <= 0.0 { 0.0 } else { (r + spread * share).max(0.0) }
        };
        let cast_radii = fitted(radii.map(|(x, y)| (grow(x), grow(y))), cast);
        let is_empty = cast.width() <= 0.0 || cast.height() <= 0.0;
        if is_empty && !shadow.is_inset {
            return;
        }
        let more = (deviation * 3.0).ceil() as i32 + 1;
        let around = brush.area().grown(more);
        let shape = Path::round(cast, cast_radii);
        let mut mask = mask_of(&shape, false, &brush.map, if deviation > 0.0 { around } else { brush.area() });
        if deviation > 0.0 {
            // The mask is only as large as the shape, and the blur needs room beside it.
            let mut wide = super::raster::Mask { area: mask.area.grown(more).within(around.grown(more)), cover: Vec::new() };
            wide.cover = vec![0; wide.area.wide() * wide.area.high()];
            for y in mask.area.y0..mask.area.y1 {
                let from = (y - mask.area.y0) as usize * mask.area.wide();
                let to = (y - wide.area.y0) as usize * wide.area.wide() + (mask.area.x0 - wide.area.x0) as usize;
                wide.cover[to..to + mask.area.wide()].copy_from_slice(&mask.cover[from..from + mask.area.wide()]);
            }
            blur(&mut wide, deviation);
            mask = wide;
        }
        let mut clip: Clip = brush.clip.clone();
        let own = Path::round(rect, radii);
        let ink = pixel(color);
        if shadow.is_inset {
            let inside = mask_of(&own, false, &brush.map, brush.area());
            clip.area = clip.area.within(inside.area);
            clip.masks.push(Rc::new(inside));
            let is_in = |x: i32, y: i32| x >= mask.area.x0 && x < mask.area.x1 && y >= mask.area.y0 && y < mask.area.y1;
            let light = |x: i32, y: i32| if is_empty || !is_in(x, y) { 0 } else { mask.cover[(y - mask.area.y0) as usize * mask.area.wide() + (x - mask.area.x0) as usize] };
            let pick = |x: i32, y: i32| super::raster::faded(ink, 255 - light(x, y));
            let area = clip.area;
            brush.canvas.fill(&Shape::Rect(area), &clip, &Source::Each(&pick), &super::raster::over);
        } else {
            // Nothing of it is seen through the box.
            let far = brush.map.inverse().map_or(rect, |back| back.rect(Rect { left: around.x0 as f64, top: around.y0 as f64, right: around.x1 as f64, bottom: around.y1 as f64 }));
            let out = Path::rect(far.around_both(rect).grown([1.0; 4])).and(own);
            clip.masks.push(Rc::new(mask_of(&out, true, &brush.map, brush.area())));
            brush.canvas.fill(&Shape::Mask(&mask), &clip, &Source::Plain(ink), &super::raster::over);
        }
    }

    /// The colour and the pictures behind a box.
    fn grounds(&self, brush: &mut Brush, piece: usize, rect: Rect, border: [f32; 4], radii: Radii, scale: f64) {
        let style = self.style(piece);
        let p = &style.paint;
        let padding = self.pieces[piece].padding;
        let inside = shrunk(rect, border);
        let content = shrunk(inside, padding);
        let clip_of = |i: usize| match p.background_clip[i % p.background_clip.len()] {
            BackgroundClip::PaddingBox => (inside, inner_radii(radii, border)),
            BackgroundClip::ContentBox => {
                let both = std::array::from_fn(|i| border[i] + padding[i]);
                (brush.map.snapped(content, scale), inner_radii(radii, both))
            }
            _ => (rect, radii),
        };
        let last = p.background_image.len() - 1;
        let color = self.color(p.background_color, style);
        let shapes: Vec<(Rect, Radii)> = (0..=last).map(clip_of).collect();
        let is_text = p.background_clip.contains(&BackgroundClip::Text);
        let mut clip = brush.clip.clone();
        if is_text {
            // The letters in the box are the hole that its background is seen through.
            let area = brush.area();
            let mut letters = super::Canvas::new(area, [0; 4]);
            let whole = Clip { area, masks: Vec::new() };
            let is_in = |other: &usize| std::iter::successors(Some(*other), |at| self.pieces[*at].parent).any(|at| at == piece || self.pieces[piece].parent == Some(at) && self.boxes.boxes[self.pieces[piece].id].kind == Kind::Inline);
            for other in (piece + 1..self.pieces.len()).take_while(is_in).filter(|other| self.pieces[*other].text.is_some()) {
                let mut brush = Brush { canvas: &mut letters, clip: &whole, map: brush.map };
                self.letters(&mut brush, other, Some(Color::BLACK));
            }
            clip.masks.push(Rc::new(super::raster::Mask { area, cover: letters.pixels.iter().map(|pixel| pixel[3]).collect() }));
        }
        let mut brush = Brush { canvas: brush.canvas, clip: &clip, map: brush.map };
        if color.alpha > 0.0 {
            round(&mut brush, shapes[last].0, shapes[last].1, &Source::Plain(pixel(color)));
        }
        for (i, image) in p.background_image.iter().enumerate().rev().filter(|(_, image)| **image != Image::None) {
            let area = match p.background_origin[i % p.background_origin.len()] {
                _ if p.background_attachment[i % p.background_attachment.len()] == Attachment::Fixed => Rect::new(0.0, 0.0, self.view.0, self.view.1),
                BackgroundBox::BorderBox => rect,
                BackgroundBox::PaddingBox => inside,
                BackgroundBox::ContentBox => content,
            };
            let ground = Ground::of(p, i, area);
            self.image(&mut brush, image, &ground, shapes[i], style.text.color);
        }
    }

    /// The ground of the whole page, which has no end.
    pub fn ground(&self, brush: &mut Brush, piece: usize, scale: f64) {
        let style = self.style(piece);
        let p = &style.paint;
        let Some(root) = self.boxes.root.map(|root| self.ends[root].0) else { return };
        let around = brush.canvas.area;
        let whole = Rect { left: around.x0 as f64, top: around.y0 as f64, right: around.x1 as f64, bottom: around.y1 as f64 };
        let whole = Map::scale(1.0 / scale, 1.0 / scale).rect(whole);
        brush.map = Map::scale(scale, scale);
        let color = self.color(p.background_color, style);
        if color.alpha > 0.0 {
            brush.rect(whole, &Source::Plain(pixel(color)));
        }
        let own = &self.pieces[root];
        let rect = brush.map.snapped(own.flat, scale);
        for (i, image) in p.background_image.iter().enumerate().rev().filter(|(_, image)| **image != Image::None) {
            let area = match p.background_origin[i % p.background_origin.len()] {
                _ if p.background_attachment[i % p.background_attachment.len()] == Attachment::Fixed => Rect::new(0.0, 0.0, self.view.0, self.view.1),
                BackgroundBox::BorderBox => rect,
                BackgroundBox::PaddingBox => shrunk(rect, own.border),
                BackgroundBox::ContentBox => shrunk(shrunk(rect, own.border), own.padding),
            };
            self.image(brush, image, &Ground::of(p, i, area), (whole, SHARP), style.text.color);
        }
    }

    /// The background of a row or a column in one of its cells.
    pub fn part(&self, brush: &mut Brush, cell: usize, part: usize, scale: f64) {
        let style = self.style(part);
        let rect = brush.map.snapped(self.pieces[cell].flat, scale);
        let color = self.color(style.paint.background_color, style);
        if color.alpha > 0.0 {
            brush.rect(rect, &Source::Plain(pixel(color)));
        }
        let area = brush.map.snapped(self.pieces[part].flat, scale);
        for (i, image) in style.paint.background_image.iter().enumerate().rev() {
            self.image(brush, image, &Ground::of(&style.paint, i, area), (rect, SHARP), style.text.color);
        }
    }

    /// The borders of a cell whose neighbours have the same ones.
    pub fn edges(&self, brush: &mut Brush, piece: usize, scale: f64) {
        let own = &self.pieces[piece];
        let Some(edges) = self.boxes.edges.get(&own.id) else { return };
        let half = |i: usize| edges[i].map_or(0.0, |edge| edge.width as f64 / 2.0);
        let flat = own.flat;
        for (i, edge) in edges.iter().enumerate() {
            let Some(edge) = edge.filter(|edge| edge.width > 0.0 && !matches!(edge.line, Line::None | Line::Hidden)) else { continue };
            let rect = match i {
                0 => Rect { left: flat.left - half(3), right: flat.right + half(1), top: flat.top - half(0), bottom: flat.top + half(0) },
                1 => Rect { left: flat.right - half(1), right: flat.right + half(1), top: flat.top - half(0), bottom: flat.bottom + half(2) },
                2 => Rect { left: flat.left - half(3), right: flat.right + half(1), top: flat.bottom - half(2), bottom: flat.bottom + half(2) },
                _ => Rect { left: flat.left - half(3), right: flat.left + half(3), top: flat.top - half(0), bottom: flat.bottom + half(2) },
            };
            let rect = brush.map.snapped(rect, scale);
            let line = match edge.line {
                Line::Inset => Line::Ridge,
                Line::Outset => Line::Groove,
                line => line,
            };
            side(brush, rect, i, line, edge.color);
        }
    }

    pub fn outline(&self, brush: &mut Brush, piece: usize, scale: f64) {
        let style = self.style(piece);
        let b = &style.border;
        let color = self.color(b.outline_color, style);
        let (width, offset) = (b.outline_width.0, b.outline_offset.0 as f64);
        let flat = brush.map.snapped(self.pieces[piece].flat, scale);
        let rect = flat.grown([offset; 4]);
        let rect = Rect { right: rect.right.max(rect.left), bottom: rect.bottom.max(rect.top), ..rect }.grown([width as f64; 4]);
        let more = offset + width as f64;
        let radii = radii(style, flat, self.cut_sides(piece)).map(|(x, y)| if x > 0.0 { ((x + more).max(0.0), (y + more).max(0.0)) } else { (0.0, 0.0) });
        let line = match b.outline_style {
            OutlineLine::None => return,
            OutlineLine::Auto | OutlineLine::Solid => Line::Solid,
            OutlineLine::Dotted => Line::Dotted,
            OutlineLine::Dashed => Line::Dashed,
            OutlineLine::Double => Line::Double,
            OutlineLine::Groove => Line::Groove,
            OutlineLine::Ridge => Line::Ridge,
            OutlineLine::Inset => Line::Inset,
            OutlineLine::Outset => Line::Outset,
        };
        frame(brush, rect, radii, [width; 4], [line; 4], [color; 4]);
    }

    /// A picture in its tiles, as far as a shape shows it.
    pub fn image(&self, brush: &mut Brush, image: &Image, ground: &Ground, (rect, radii): (Rect, Radii), current: Color) {
        let (image, density) = match image {
            Image::Set(set) => match pick(set) {
                Some((image, density)) => (image, density),
                None => return,
            },
            image => (image, 1.0),
        };
        let area = ground.area;
        let room = (area.width(), area.height());
        let natural = match image {
            Image::Url(url) => match self.styles.pictures.natural(url) {
                Some(Natural { width, height, ratio }) => Natural { width: width.map(|w| w / density), height: height.map(|h| h / density), ratio },
                None => return,
            },
            Image::Gradient(_) => Natural::default(),
            _ => return,
        };
        let usual = natural.size((room.0 as f32, room.1 as f32));
        let usual = (usual.0 as f64, usual.1 as f64);
        let ratio = natural.ratio.filter(|(w, h)| *w > 0.0 && *h > 0.0).map(|(w, h)| w as f64 / h as f64);
        let (mut wide, mut high) = match ground.size {
            BackgroundSize::Cover | BackgroundSize::Contain => match ratio {
                None => room,
                Some(ratio) if (room.0 / ratio > room.1) == (*ground.size == BackgroundSize::Cover) => (room.0, room.0 / ratio),
                Some(ratio) => (room.1 * ratio, room.1),
            },
            BackgroundSize::Sizes(None, None) => usual,
            BackgroundSize::Sizes(wide, high) => {
                let own = (wide.as_ref().map(|w| w.exact(room.0 as f32)), high.as_ref().map(|h| h.exact(room.1 as f32)));
                match own {
                    (Some(w), Some(h)) => (w, h),
                    (Some(w), None) => (w, ratio.map_or(natural.height.map_or(room.1, f64::from), |ratio| w / ratio)),
                    (None, Some(h)) => (ratio.map_or(natural.width.map_or(room.0, f64::from), |ratio| h * ratio), h),
                    _ => usual,
                }
            }
        };
        if wide <= 0.0 || high <= 0.0 || room.0 <= 0.0 && room.1 <= 0.0 {
            return;
        }
        let (keeps_wide, keeps_high) = match ground.size {
            BackgroundSize::Sizes(wide, high) => (wide.is_none(), high.is_none()),
            _ => (false, false),
        };
        let fits = |room: f64, size: f64| room / (room / size).round().max(1.0);
        let old = (wide, high);
        if ground.repeat.0 == Repeat::Round {
            wide = fits(room.0, wide);
        }
        if ground.repeat.1 == Repeat::Round {
            high = fits(room.1, high);
        }
        if let Some(ratio) = ratio {
            // What was left to the picture keeps its shape.
            if ground.repeat.0 == Repeat::Round && ground.repeat.1 != Repeat::Round && keeps_high && wide != old.0 {
                high = wide / ratio;
            } else if ground.repeat.1 == Repeat::Round && ground.repeat.0 != Repeat::Round && keeps_wide && high != old.1 {
                wide = high * ratio;
            }
        }
        let place = |room: f64, size: f64, at: &Length, repeat: Repeat| {
            let usual = at.exact((room - size) as f32);
            let count = (room / size + 1e-6).floor();
            match repeat {
                Repeat::Space if count >= 2.0 => (0.0, size + (room - size * count) / (count - 1.0), true),
                Repeat::Space | Repeat::NoRepeat => (usual, size, false),
                _ => (usual, size, true),
            }
        };
        let (x, step_x, repeats_x) = place(room.0, wide, ground.x, ground.repeat.0);
        let (y, step_y, repeats_y) = place(room.1, high, ground.y, ground.repeat.1);
        let tiles = Tiles { tile: Rect::new(area.left + x, area.top + y, wide, high), step: (step_x, step_y), repeats: (repeats_x, repeats_y) };
        let Some(back) = brush.map.inverse() else { return };
        let size = brush.map.size();
        let put = |brush: &mut Brush, pick: &dyn Fn(f64, f64) -> Pixel| {
            let each = through(back, |x, y| tiles.place(x, y).map_or([0; 4], |(x, y)| pick(x, y)));
            round(brush, rect, radii, &Source::Each(&each));
        };
        match image {
            Image::Url(url) => {
                let Some(picture) = self.picture(url, (wide * size, high * size), usual) else { return };
                let shrink = shrink(&picture, wide * size, high * size);
                put(brush, &|x, y| picture.pick(x / wide, y / high, shrink));
            }
            Image::Gradient(g) => put(brush, &*gradient(g, (wide, high), current)),
            _ => {}
        }
    }

    /// What stands in a box that has no boxes inside: a picture, a bullet, a drawing or a control.
    pub fn content(&self, brush: &mut Brush, piece: usize, scale: f64) {
        let (style, own) = (self.style(piece), &self.pieces[piece]);
        let flat = brush.map.snapped(own.flat, scale);
        let both: [f32; 4] = std::array::from_fn(|i| own.border[i] + own.padding[i]);
        let room = shrunk(flat, both);
        let color = style.text.color;
        let full = BackgroundSize::Sizes(Some(Length::Percent(100.0)), Some(Length::Percent(100.0)));
        match self.boxes.drawn.get(&own.id) {
            Some(Drawn::Bullet(name, ascent)) => return bullet(brush, own.flat, name, *ascent, color),
            Some(Drawn::Picture(image)) => return self.image(brush, image, &whole(&full, room), (room, SHARP), color),
            Some(Drawn::Missing) => return missing(brush, room),
            None => {}
        }
        let boxed = &self.boxes.boxes[own.id];
        let Some((node, element)) = boxed.node.and_then(|node| Some((node, self.tree.element(node)?))) else { return };
        if self.styles.pictures.of(node).flatten().is_none()
            && let Some(words) = instead::words(self.tree, node)
        {
            self.label(brush, &words, style, room);
        }
        if element.ns == Ns::Svg {
            let is_open = style.layout.overflow_x == Overflow::Visible;
            super::svg::draw(self.tree, self.styles, node, brush, room, is_open);
            return;
        }
        if let crate::style::properties::Content::Parts(parts, _) = &style.extra.content
            && let [crate::style::properties::ContentPart::Image(image)] = &parts[..]
        {
            return self.image(brush, image, &whole(&full, room), (room, SHARP), color);
        }
        match element.name {
            n::INPUT | n::SELECT if self.styles.pictures.address(node).is_none() => return control(self, brush, node, style, room, flat),
            n::PROGRESS | n::METER => return control(self, brush, node, style, room, flat),
            _ => {}
        }
        let Some(url) = self.styles.pictures.address(node) else { return };
        let Some(Some(natural)) = self.styles.pictures.of(node) else { return };
        let usual = natural.size((room.width() as f32, room.height() as f32));
        let usual = (usual.0 as f64, usual.1 as f64);
        let Point(x, y, _) = &style.extra.object_position;
        let place = fit(style.extra.object_fit, usual, room, &|across, down| (x.exact(across as f32), y.exact(down as f32)));
        if place.width() <= 0.0 || place.height() <= 0.0 {
            return;
        }
        let size = brush.map.size();
        let Some(picture) = self.picture(url, (place.width() * size, place.height() * size), usual) else {
            // A drawing in SVG is there but not painted.
            return self.label(brush, self.tree.attr(node, n::ALT).unwrap_or(""), style, room);
        };
        let Some(back) = brush.map.inverse() else { return };
        let shrink = shrink(&picture, place.width() * size, place.height() * size);
        let pick = through(back, |x, y| {
            let (x, y) = ((x - place.left) / place.width(), (y - place.top) / place.height());
            if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) { picture.pick(x, y, shrink) } else { [0; 4] }
        });
        let radii = inner_radii(radii(style, flat, [false; 4]), both);
        round(brush, room, radii, &Source::Each(&pick));
    }
}

/// How many times smaller a picture is drawn than it is.
fn shrink(picture: &Picture, wide: f64, high: f64) -> f64 {
    (picture.levels[0].wide as f64 / wide).min(picture.levels[0].high as f64 / high)
}

/// A picture that fills its room.
fn whole(size: &BackgroundSize, area: Rect) -> Ground<'_> {
    Ground { size, x: &Length::ZERO, y: &Length::ZERO, repeat: (Repeat::NoRepeat, Repeat::NoRepeat), area }
}

/// The four borders of a box.
fn frame(brush: &mut Brush, rect: Rect, radii: Radii, widths: [f32; 4], lines: [Line; 4], colors: [Color; 4]) {
    let is_there = |i: usize| widths[i] > 0.0 && !matches!(lines[i], Line::None | Line::Hidden);
    let Some(first) = (0..4).find(|i| is_there(*i)) else { return };
    let is_same = (0..4).filter(|i| is_there(*i)).all(|i| lines[i] == lines[first] && colors[i] == colors[first]);
    let widths: [f32; 4] = std::array::from_fn(|i| if is_there(i) { widths[i] } else { 0.0 });
    let ring = |out: [f32; 4], inside: [f32; 4]| {
        let (a, b) = (shrunk(rect, out), shrunk(rect, inside));
        let inner = if b.width() > 0.0 && b.height() > 0.0 { Path::round(b, inner_radii(radii, inside)) } else { Path::default() };
        Path::round(a, inner_radii(radii, out)).and(inner)
    };
    let ink = Source::Plain(pixel(colors[first]));
    if colors[first].alpha == 0.0 && is_same {
        return;
    }
    if is_same && lines[first] == Line::Solid {
        if radii != SHARP {
            return brush.path(&ring([0.0; 4], widths), true, &ink);
        }
        let inside = shrunk(rect, widths);
        let (top, bottom) = (inside.top.min(rect.bottom), inside.bottom.max(inside.top.min(rect.bottom)));
        brush.rect(Rect { bottom: top, ..rect }, &ink);
        brush.rect(Rect { top: bottom, ..rect }, &ink);
        brush.rect(Rect { top, bottom, right: inside.left.min(rect.right), ..rect }, &ink);
        brush.rect(Rect { top, bottom, left: inside.right.max(inside.left.min(rect.right)), ..rect }, &ink);
        return;
    }
    if is_same && lines[first] == Line::Double && widths.iter().all(|width| *width == 0.0 || *width >= 3.0) {
        let third = widths.map(|width| (width / 3.0).ceil());
        brush.path(&ring([0.0; 4], third), true, &ink);
        brush.path(&ring(std::array::from_fn(|i| widths[i] - third[i]), widths), true, &ink);
        return;
    }
    if is_same && radii != SHARP && matches!(lines[first], Line::Dotted | Line::Dashed) && widths.iter().all(|width| *width == widths[0]) {
        // Chromium draws along whole pixels and cuts off what sticks out.
        let half = widths.map(|width| (width / 2.0).floor().max(0.5));
        let mask = mask_of(&Path::round(rect, radii), false, &brush.map, brush.area());
        let mut clip = brush.clip.clone();
        clip.area = clip.area.within(mask.area);
        clip.masks.push(Rc::new(mask));
        let mut brush = Brush { canvas: brush.canvas, clip: &clip, map: brush.map };
        let middle = Path::round(shrunk(rect, half), inner_radii(radii, half));
        let width = widths[0] as f64;
        for (points, _) in middle.flat(&|p| p) {
            let length: f64 = (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()])).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).sum();
            let (dash, gap) = dash_of(lines[first], width);
            let count = (length / (dash + gap)).round().max(1.0);
            let is_round = lines[first] == Line::Dotted && width >= 4.0;
            let (dash, cap) = if is_round { (0.001, Cap::Round) } else { (dash, Cap::Butt) };
            let lines: Vec<_> = dashed(&points, true, &[dash, length / count - dash], 0.0).into_iter().map(|line| (line, false)).collect();
            brush.lines(&lines, width, Join::Bevel, cap, &ink);
        }
        return;
    }
    for i in (0..4).filter(|i| is_there(*i)) {
        let is_raised = matches!(lines[i], Line::Inset | Line::Outset | Line::Groove | Line::Ridge);
        let is_one = |a: usize, b: usize| is_raised && radii == SHARP && is_there(a) && is_there(b) && lines[a] == lines[b] && colors[a] == colors[b];
        // Two sides of one shade are one shape, or the ground shows as a thin line between them.
        let part = match i {
            0 if is_one(0, 3) => part_of(rect, radii, widths, 0).and(part_of(rect, radii, widths, 3)),
            1 if is_one(1, 2) => part_of(rect, radii, widths, 1).and(part_of(rect, radii, widths, 2)),
            2 if is_one(1, 2) => continue,
            3 if is_one(0, 3) => continue,
            _ => part_of(rect, radii, widths, i),
        };
        let (line, color) = (lines[i], colors[i]);
        if color.alpha == 0.0 {
            continue;
        }
        let is_dash = matches!(line, Line::Dotted | Line::Dashed);
        let has_joint = |j: usize| is_there(j) && (lines[j] != line || colors[j] != color || !matches!(line, Line::Solid | Line::Dotted | Line::Dashed));
        if radii == SHARP && !has_joint((i + 1) % 4) && !has_joint((i + 3) % 4) || is_dash && radii == SHARP {
            side(brush, strip(rect, widths, i), i, line, color);
            continue;
        }
        let mask = mask_of(&part, false, &brush.map, brush.area());
        let mut clip = brush.clip.clone();
        clip.area = clip.area.within(mask.area);
        clip.masks.push(Rc::new(mask));
        let mut brush = Brush { canvas: brush.canvas, clip: &clip, map: brush.map };
        let half = widths.map(|width| (width / 2.0).round());
        let third = widths.map(|width| (width / 3.0).ceil());
        let is_dark = |line: Line| (line == Line::Inset) == matches!(i, 0 | 3);
        let [dark, lit] = shades(color);
        let shade = |line: Line| Source::Plain(pixel(if is_dark(line) { dark } else { lit }));
        match line {
            Line::Inset | Line::Outset => brush.path(&ring([0.0; 4], widths), true, &shade(line)),
            Line::Groove | Line::Ridge => {
                let (out, inside) = if line == Line::Groove { (Line::Inset, Line::Outset) } else { (Line::Outset, Line::Inset) };
                brush.path(&ring([0.0; 4], half), true, &shade(out));
                brush.path(&ring(half, widths), true, &shade(inside));
            }
            Line::Double if widths[i] >= 3.0 => {
                let ink = Source::Plain(pixel(color));
                brush.path(&ring([0.0; 4], third), true, &ink);
                brush.path(&ring(std::array::from_fn(|i| widths[i] - third[i]), widths), true, &ink);
            }
            _ if radii == SHARP => side(&mut brush, strip(rect, widths, i), i, line, color),
            _ => brush.path(&ring([0.0; 4], widths), true, &Source::Plain(pixel(color))),
        }
    }
}

/// The whole length of a side.
fn strip(rect: Rect, widths: [f32; 4], side: usize) -> Rect {
    let inside = shrunk(rect, widths);
    match side {
        0 => Rect { bottom: inside.top, ..rect },
        1 => Rect { left: inside.right, ..rect },
        2 => Rect { top: inside.bottom, ..rect },
        _ => Rect { right: inside.left, ..rect },
    }
}

/// The part of a frame that belongs to one side: at each corner it ends at the line from the outer to the inner corner.
fn part_of(rect: Rect, radii: Radii, widths: [f32; 4], side: usize) -> Path {
    let [top, right, bottom, left] = widths.map(f64::from);
    let more = |(rx, ry): P, across: f64, down: f64| {
        let by = if across > 0.0 { rx / across } else { 0.0 };
        by.max(if down > 0.0 { ry / down } else { 0.0 }).max(1.0)
    };
    let [a, b, c, d] = radii;
    let (ka, kb, kc, kd) = (more(a, left, top), more(b, right, top), more(c, right, bottom), more(d, left, bottom));
    let (mx, my) = ((rect.left + rect.right) / 2.0, (rect.top + rect.bottom) / 2.0);
    let corners = [(rect.left, rect.top), (rect.right, rect.top), (rect.right, rect.bottom), (rect.left, rect.bottom)];
    let inner = [
        ((rect.left + left * ka).min(mx.max(rect.left + left)), (rect.top + top * ka).min(my.max(rect.top + top))),
        ((rect.right - right * kb).max(mx.min(rect.right - right)), (rect.top + top * kb).min(my.max(rect.top + top))),
        ((rect.right - right * kc).max(mx.min(rect.right - right)), (rect.bottom - bottom * kc).max(my.min(rect.bottom - bottom))),
        ((rect.left + left * kd).min(mx.max(rect.left + left)), (rect.bottom - bottom * kd).max(my.min(rect.bottom - bottom))),
    ];
    let next = (side + 1) % 4;
    Path::polygon(&[corners[side], corners[next], inner[next], inner[side]])
}

/// How long a dash is and how much is between two, before both are made to fit.
fn dash_of(line: Line, width: f64) -> (f64, f64) {
    match line {
        Line::Dotted => (width, width),
        _ if width >= 3.0 => (width * 2.0, width),
        _ => (width * 3.0, width * 2.0),
    }
}

/// From where to where along a side something can be seen.
fn seen_along(brush: &Brush, rect: Rect, is_across: bool) -> P {
    let Some(back) = brush.map.inverse() else { return (0.0, 0.0) };
    let area = brush.area();
    let seen = back.rect(Rect { left: area.x0 as f64, top: area.y0 as f64, right: area.x1 as f64, bottom: area.y1 as f64 });
    if is_across { (seen.left - rect.left, seen.right - rect.left) } else { (seen.top - rect.top, seen.bottom - rect.top) }
}

/// One straight border, by the number of its side.
pub fn side(brush: &mut Brush, rect: Rect, number: usize, line: Line, color: Color) {
    let is_across = number.is_multiple_of(2);
    let (length, width) = if is_across { (rect.width(), rect.height()) } else { (rect.height(), rect.width()) };
    let ink = Source::Plain(pixel(color));
    let part = |from: f64, to: f64| {
        if is_across { Rect { top: rect.top + from, bottom: rect.top + to, ..rect } } else { Rect { left: rect.left + from, right: rect.left + to, ..rect } }
    };
    match line {
        Line::Dotted | Line::Dashed => {
            let (dash, gap) = dash_of(line, width);
            if line == Line::Dotted && width < 4.0 {
                // Squares: one at each end, and between them as many as fit, with what is left over at both sides.
                let inner = length - 2.0 * width;
                let fit = (inner - width) / (2.0 * width);
                let count = if width < 3.0 { (fit + 0.5).floor() } else { (fit - 0.5).ceil() }.max(0.0);
                let first = width + (inner - (2.0 * count - 1.0) * width) / 2.0;
                let seen = seen_along(brush, rect, is_across);
                let from = ((seen.0 - first) / (2.0 * width)).floor().clamp(0.0, count) as usize;
                let to = ((seen.1 - first) / (2.0 * width)).ceil().clamp(0.0, count) as usize;
                for at in (from..to).map(|i| first + i as f64 * 2.0 * width).chain([0.0, length - width]) {
                    let dot = if is_across { Rect { left: rect.left + at, right: rect.left + at + width, ..rect } } else { Rect { top: rect.top + at, bottom: rect.top + at + width, ..rect } };
                    brush.rect(brush.map.near(dot, 1.0), &ink);
                }
                return;
            }
            // As many as leave a gap that comes closest to the usual one.
            let step_of = |count: f64| if count > 1.0 { (length - dash) / (count - 1.0) } else { f64::MAX };
            let fewer = ((length + gap) / (dash + gap)).floor().max(1.0);
            let off = |count: f64| (step_of(count) - dash - gap).abs();
            let count = if off(fewer + 1.0) <= off(fewer) { fewer + 1.0 } else { fewer };
            let step = if count > 1.0 { step_of(count) } else { length };
            let is_round = line == Line::Dotted;
            let mut path = Path::default();
            // Only what can be seen is made, because a side can be very long.
            let (from, to) = seen_along(brush, rect, is_across);
            let (first, last) = (((from - dash) / step).floor().max(0.0), (to / step).ceil().min(count - 1.0));
            let mut i = first;
            while i <= last {
                let at = i * step;
                let piece = if is_across { Rect { left: rect.left + at, right: rect.left + at + dash, ..rect } } else { Rect { top: rect.top + at, bottom: rect.top + at + dash, ..rect } };
                path = path.and(if is_round { Path::ellipse(((piece.left + piece.right) / 2.0, (piece.top + piece.bottom) / 2.0), (width / 2.0, width / 2.0)) } else { Path::rect(piece) });
                i += 1.0;
            }
            brush.path(&path, false, &ink);
        }
        Line::Double if width >= 3.0 => {
            let third = (width / 3.0).ceil();
            brush.rect(part(0.0, third), &ink);
            brush.rect(part(width - third, width), &ink);
        }
        Line::Groove | Line::Ridge => {
            let half = (width / 2.0).round();
            let [dark, lit] = shades(color);
            let (first, second) = if (line == Line::Groove) == matches!(number, 0 | 3) { (dark, lit) } else { (lit, dark) };
            brush.rect(part(0.0, half), &Source::Plain(pixel(first)));
            brush.rect(part(half, width), &Source::Plain(pixel(second)));
        }
        Line::Inset | Line::Outset => {
            let is_dark = (line == Line::Inset) == matches!(number, 0 | 3);
            brush.rect(rect, &Source::Plain(pixel(shades(color)[!is_dark as usize])));
        }
        _ => brush.rect(rect, &ink),
    }
}

/// The mark of a list item. Its box is one pixel high and lies on the line of the letters.
fn bullet(brush: &mut Brush, flat: Rect, name: &str, ascent: f32, color: Color) {
    let ink = Source::Plain(pixel(color));
    let ascent = ascent as i32;
    let line = flat.bottom.round();
    if name.starts_with("disclosure") {
        let (size, x) = (flat.width(), flat.left);
        let middle = line - ascent as f64 * 0.4;
        let points = if name.ends_with("open") {
            [(x, middle - size * 0.35), (x + size, middle - size * 0.35), (x + size / 2.0, middle + size * 0.5)]
        } else {
            [(x, middle - size * 0.5), (x + size * 0.86, middle), (x, middle + size * 0.5)]
        };
        return brush.path(&Path::polygon(&points), false, &ink);
    }
    let size = ((ascent * 2 / 3 + 1) / 2) as f64;
    let top = line - ascent as f64 + (3 * (ascent - ascent * 2 / 3) / 2) as f64;
    let rect = Rect::new((flat.left + 1.0).round(), top, size, size);
    let half = size / 2.0;
    let center = (rect.left + half, rect.top + half);
    match name {
        "square" => brush.rect(rect, &ink),
        "circle" => {
            let ring = Path::ellipse(center, (half, half)).and(Path::ellipse(center, ((half - 1.0).max(0.0), (half - 1.0).max(0.0))));
            brush.path(&ring, true, &ink);
        }
        _ => brush.path(&Path::ellipse(center, (half, half)), false, &ink),
    }
}

/// A sheet with a hill on it, crossed out by its missing corner.
fn missing(brush: &mut Brush, r: Rect) {
    let grey = Source::Plain([140, 140, 140, 255]);
    let sheet = r.grown([-2.0, -3.0, -2.0, -3.0]);
    frame(brush, sheet, SHARP, [1.0; 4], [Line::Solid; 4], [Color::rgba(140, 140, 140, 1.0); 4]);
    let (x, y) = (sheet.left, sheet.bottom);
    brush.path(&Path::polygon(&[(x + 1.0, y - 1.0), (x + 4.0, y - 6.0), (x + 6.5, y - 3.0), (x + 7.5, y - 4.0), (x + 9.0, y - 1.0)]), false, &grey);
}

/// Quiet forms of what Chromium draws.
fn control(scene: &Scene, brush: &mut Brush, node: NodeId, style: &Computed, room: Rect, flat: Rect) {
    if style.extra.appearance.has("none") || !is_seen(style) {
        return;
    }
    let tree = scene.tree;
    let has = |name| tree.attr(node, name).is_some();
    let number = |name| tree.attr(node, name).and_then(|text| text.trim().parse::<f64>().ok());
    let named = |name: &str| tree.names.find(name).and_then(number);
    let (line, blue) = (Color::rgba(118, 118, 118, 1.0), Color::rgba(0, 117, 255, 1.0));
    let (line, blue) = if has(n::DISABLED) { (Color::rgba(200, 200, 200, 1.0), Color::rgba(200, 200, 200, 1.0)) } else { (line, blue) };
    let plain = |color: Color| Source::Plain(pixel(color));
    let (white, pale) = (Source::Plain([255; 4]), Color::rgba(239, 239, 239, 1.0));
    let (cx, cy) = ((room.left + room.right) / 2.0, (room.top + room.bottom) / 2.0);
    let Some(element) = tree.element(node) else { return };
    // A bar with the filled share of it.
    let bar = |brush: &mut Brush, bar: Rect, share: f64, color: Color| {
        let half = bar.height() / 2.0;
        round(brush, bar, fitted([(half, half); 4], bar), &plain(pale));
        frame(brush, bar, fitted([(half, half); 4], bar), [1.0; 4], [Line::Solid; 4], [Color::rgba(200, 200, 200, 1.0); 4]);
        let filled = Rect { right: bar.left + bar.width() * share.clamp(0.0, 1.0), ..bar };
        if filled.width() > 0.0 {
            round(brush, filled, fitted([(half, half); 4], filled), &plain(color));
        }
    };
    match element.name {
        n::PROGRESS => {
            let middle = Rect { top: cy - flat.height().min(8.0) / 2.0, bottom: cy + flat.height().min(8.0) / 2.0, ..room };
            bar(brush, middle, number(n::VALUE).unwrap_or(0.0) / named("max").unwrap_or(1.0).max(1e-9), blue);
        }
        n::METER => {
            let (low, high) = (named("min").unwrap_or(0.0), named("max").unwrap_or(1.0));
            let middle = Rect { top: cy - flat.height().min(8.0) / 2.0, bottom: cy + flat.height().min(8.0) / 2.0, ..room };
            bar(brush, middle, (number(n::VALUE).unwrap_or(0.0) - low) / (high - low).max(1e-9), Color::rgba(16, 124, 16, 1.0));
        }
        n::SELECT => {
            if has(n::MULTIPLE) || number(n::SIZE).is_some_and(|size| size > 1.0) {
                return;
            }
            let x = flat.right - 11.0;
            let arrow = vec![(vec![(x - 3.5, cy - 2.0), (x, cy + 1.5), (x + 3.5, cy - 2.0)], false)];
            brush.lines(&arrow, 1.6, Join::Miter(4.0), Cap::Butt, &plain(style.text.color));
        }
        _ => {
            let kind = tree.attr(node, n::TYPE).unwrap_or("").trim().to_ascii_lowercase();
            let is_on = has(n::CHECKED);
            match &*kind {
                "checkbox" => {
                    let corners = [(2.0, 2.0); 4];
                    if is_on {
                        round(brush, room, corners, &plain(blue));
                        let (w, h) = (room.width(), room.height());
                        let at = |x: f64, y: f64| (room.left + w * x, room.top + h * y);
                        brush.lines(&[(vec![at(0.22, 0.52), at(0.42, 0.72), at(0.8, 0.3)], false)], w * 0.14, Join::Miter(4.0), Cap::Butt, &white);
                    } else {
                        round(brush, room, corners, &white);
                        frame(brush, room, corners, [1.0; 4], [Line::Solid; 4], [line; 4]);
                    }
                }
                "radio" => {
                    let half = room.width().min(room.height()) / 2.0;
                    let circle = |r: f64| Path::ellipse((cx, cy), (r, r));
                    brush.path(&circle(half), false, &plain(if is_on { blue } else { line }));
                    brush.path(&circle(half - 1.0), false, &white);
                    if is_on {
                        brush.path(&circle(half * 0.6), false, &plain(blue));
                    }
                }
                "range" => {
                    let (low, high) = (named("min").unwrap_or(0.0), named("max").unwrap_or(100.0));
                    let share = ((number(n::VALUE).unwrap_or((low + high) / 2.0) - low) / (high - low).max(1e-9)).clamp(0.0, 1.0);
                    bar(brush, Rect { top: cy - 4.0, bottom: cy + 4.0, ..room }, share, blue);
                    let x = room.left + 8.0 + (room.width() - 16.0) * share;
                    brush.path(&Path::ellipse((x, cy), (8.0, 8.0)), false, &plain(blue));
                }
                "color" => {
                    let value = tree.attr(node, n::VALUE).and_then(crate::style::values::old_color).unwrap_or(Color::BLACK);
                    brush.rect(room.grown([-2.0; 4]), &plain(value));
                }
                _ => {}
            }
        }
    }
}
