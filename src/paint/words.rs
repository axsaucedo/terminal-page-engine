//! Letters, and the lines under, over and through them.

use super::brush::{Brush, Map, pixel};
use super::decor::side;
use super::raster::{Cap, Clip, Join, MOST_SOFT, Mask, P, Path, Shape, Source, Step, blur, over};
use super::{Area, Canvas, Scene};
use crate::layout::inline::{Content, gaps, language_of};
use crate::layout::lines::is_middled;
use crate::layout::transform::Rect;
use crate::layout::tree::{Kind, is_away, is_inline_level};
use crate::mac::Pen;
use crate::style::properties::{Auto, Computed, DecorationStyle, Float, Line as Stroke, Overflow, TextOrientation, TextOverflow, Thickness, WritingMode};
use crate::style::values::Color;
use crate::text::breaks::class;
use crate::text::shape::{Glyph, shape};
use std::collections::HashMap;
use std::rc::Rc;

/// The font, the glyph, what becomes of a step to the right and down, the quarter of a pixel that it starts at, and how much thicker it is.
type Key = (usize, u16, [u32; 4], [u8; 2], u32);

/// Glyphs as pixels, each around the point where the pen stands.
#[derive(Default)]
pub struct Stamps {
    known: HashMap<Key, Option<Rc<Drawn>>>,
    alive: HashMap<usize, crate::mac::Font>,
}

struct Drawn {
    mask: Mask,
    colors: Option<Vec<[u8; 4]>>,
}

const MOST_STAMPS: usize = 20_000;

/// A line that runs with some letters.
struct Decoration {
    /// From the baseline down to its upper edge.
    top: f64,
    thickness: f64,
    /// Before it went down to whole pixels. The size of dots, dashes and waves follows it.
    exact: f64,
    style: DecorationStyle,
    color: Color,
    is_through: bool,
    skips: bool,
}

/// A text on its line: from its start to the right, and from its baseline down.
struct Line<'a> {
    content: Rc<Content>,
    style: &'a Computed,
    from: usize,
    to: usize,
    gap: f32,
    is_back: bool,
    length: f64,
    /// Without the spaces that hang over the end.
    seen: f64,
    /// From the line to the page.
    map: Map,
    is_vertical: bool,
}

impl Line<'_> {
    /// The start and the end of some letters, as if they ran to the right.
    fn reach(&self, from: usize, to: usize) -> P {
        let at = |i: usize| {
            let wider: usize = if self.gap > 0.0 { (self.from..i).map(|i| gaps(&self.content.text, i)).sum() } else { 0 };
            self.content.reach(self.from, self.to, i) + wider as f64 * self.gap as f64
        };
        let (start, end) = (at(from), at(to));
        if self.is_back { (self.length - end, self.length - start) } else { (start, end) }
    }
}

impl Scene<'_> {
    fn line(&self, piece: usize) -> Option<Line<'_>> {
        let own = &self.pieces[piece];
        let text = own.text?;
        let content = self.boxes.inline.borrow().get(&text.lines)?.clone();
        // Where letters may stand upright, layout goes by the middle of the line, and letters are drawn from their baseline.
        let style = self.style(piece);
        let above = if is_middled(style) { self.styles.fonts.metrics(&style.font).ascent } else { own.ascent as f64 };
        let flat = own.flat;
        let mode = self.boxes.boxes[text.lines].style.text.writing_mode;
        let map = match mode {
            WritingMode::HorizontalTb => Map::shift(flat.left, flat.top + above),
            WritingMode::SidewaysLr => Map([[0.0, 1.0, flat.left + above], [-1.0, 0.0, flat.bottom], [0.0, 0.0, 1.0]]),
            _ => Map([[0.0, -1.0, flat.right - above], [1.0, 0.0, flat.top], [0.0, 0.0, 1.0]]),
        };
        let is_vertical = mode != WritingMode::HorizontalTb;
        let length = if is_vertical { flat.height() } else { flat.width() };
        let (from, to) = (text.from.min(content.text.len()), text.to.min(content.text.len()));
        Some(Line { content, style, from, to, gap: text.gap, is_back: text.is_back, length, seen: length - text.hanging as f64, map, is_vertical })
    }

    /// Where some letters of a text stand on the page, before transforms.
    pub fn span(&self, piece: usize, from: usize, to: usize) -> Option<Rect> {
        let line = self.line(piece)?;
        let (start, end) = line.reach(from.max(line.from), to.min(line.to));
        let flat = self.pieces[piece].flat;
        Some(if line.is_vertical { Rect { top: flat.top + start, bottom: flat.top + end, ..flat } } else { Rect { left: flat.left + start, right: flat.left + end, ..flat } })
    }

    pub fn text(&self, brush: &mut Brush, piece: usize, _: f64) {
        let style = self.style(piece);
        for shadow in style.text.text_shadow.iter().rev() {
            let color = self.color(shadow.ink, style);
            if color.alpha == 0.0 {
                continue;
            }
            let deviation = (shadow.blur as f64 / 2.0 * brush.map.size()).min(MOST_SOFT);
            let around = brush.map.rect(self.reach(piece, super::What::Text));
            // The shadow turns with the box, and in Chromium with a line that runs down too.
            let Some(line) = self.line(piece) else { continue };
            let map = brush.map.after(line.map);
            let (from, to) = (map.point((0.0, 0.0)), map.point((shadow.x as f64, shadow.y as f64)));
            let whole = |by: f64| by.round().clamp(-1e8, 1e8) as i32;
            let (x, y) = (whole(to.0 - from.0), whole(to.1 - from.1));
            // Only the letters whose shadow can be seen, wherever they stand.
            let seen = brush.area();
            let seen = Area { x0: seen.x0 - x, x1: seen.x1 - x, y0: seen.y0 - y, y1: seen.y1 - y }.grown((deviation * 3.0) as i32 + 2);
            let area = Area::around(around).within(seen);
            if area.is_empty() {
                continue;
            }
            let mut canvas = Canvas::new(area, [0; 4]);
            let whole = Clip { area, masks: Vec::new() };
            self.letters(&mut Brush { canvas: &mut canvas, clip: &whole, map: brush.map }, piece, Some(Color::BLACK));
            let mut mask = Mask { area, cover: canvas.pixels.iter().map(|pixel| pixel[3]).collect() };
            blur(&mut mask, deviation);
            mask.area = Area { x0: area.x0 + x, x1: area.x1 + x, y0: area.y0 + y, y1: area.y1 + y };
            brush.put(&mask, &Source::Plain(pixel(color)));
        }
        self.letters(brush, piece, None);
    }

    /// The letters with their lines, in another colour if one is given.
    pub fn letters(&self, brush: &mut Brush, piece: usize, only: Option<Color>) {
        let Some(line) = self.line(piece) else { return };
        if line.from >= line.to {
            return;
        }
        let color = only.unwrap_or(line.style.text.color);
        let map = brush.map.after(line.map);
        let (mut end, mut is_cut) = (f64::MAX, false);
        if let Some(limit) = self.end_of_line(piece) {
            if limit <= 0.0 {
                return;
            }
            (end, is_cut) = (limit, true);
        }
        let language = match self.boxes.boxes[self.pieces[piece].id].kind {
            Kind::Text(node) => language_of(self.tree, self.tree[node].parent),
            _ => None,
        };
        let shaped = shape(&self.styles.fonts, &line.content.text[line.from..line.to], line.style, language);
        let mut last = 0.0;
        let mut glyphs: Vec<(&Glyph, P)> = Vec::with_capacity(shaped.glyphs.len());
        for glyph in &shaped.glyphs {
            let at = line.from + glyph.at;
            let (start, stop) = line.reach(at, at + 1);
            if stop > end + 0.01 && start > 0.0 {
                continue;
            }
            last = f64::max(last, stop);
            glyphs.push((glyph, (start + glyph.off.0 as f64, -glyph.off.1 as f64)));
        }
        let dots = |text: &str| shape(&self.styles.fonts, &text.chars().collect::<Vec<_>>(), line.style, None);
        let sign = match &line.style.extra.text_overflow {
            _ if is_cut => Some(dots(&self.ellipsis(piece))),
            // A soft hyphen shows only at the end of a line, where layout made room for it.
            _ if line.content.text[line.to - 1] == '\u{AD}' && line.length - line.content.reach(line.from, line.to, line.to) > 0.5 => {
                last = line.content.reach(line.from, line.to, line.to);
                Some(dots("-"))
            }
            _ => None,
        };
        if let Some(sign) = &sign {
            let mut pen = last;
            for (i, width) in sign.widths.iter().enumerate() {
                glyphs.extend(sign.glyphs.iter().filter(|glyph| glyph.at == i).map(|glyph| (glyph, (pen + glyph.off.0 as f64, 0.0))));
                pen += width;
            }
        }
        let seen = if is_cut { last } else { line.seen };
        let decorations = self.decorations(piece, line.style);
        for decoration in decorations.iter().filter(|decoration| !decoration.is_through) {
            self.decorate(brush, map, decoration, seen, &glyphs, only);
        }
        let ink = pixel(color);
        if ink[3] > 0 {
            for (glyph, at) in &glyphs {
                let (map, at) = if line.is_vertical { self.turned(&line, glyph, *at, map) } else { (map, *at) };
                self.put(brush, glyph, map, at, ink);
            }
        }
        for decoration in decorations.iter().filter(|decoration| decoration.is_through) {
            self.decorate(brush, map, decoration, seen, &glyphs, only);
        }
    }

    /// Words in a box that has no text of its own, from its upper left corner on, and cut where it ends.
    pub fn label(&self, brush: &mut Brush, words: &str, style: &Computed, room: Rect) {
        let metrics = self.styles.fonts.metrics(&style.font);
        let (high, ink) = ((metrics.ascent + metrics.descent).ceil(), pixel(style.text.color));
        let (mut left, mut top) = (0.0, 0.0);
        for word in words.split_whitespace() {
            let shaped = shape(&self.styles.fonts, &word.chars().chain([' ']).collect::<Vec<_>>(), style, None);
            let wide: f64 = shaped.widths.iter().take(shaped.widths.len() - 1).sum();
            if left > 0.0 && left + wide > room.width() {
                (left, top) = (0.0, top + high);
            }
            if wide > room.width() || top + high > room.height() + 1.0 {
                return;
            }
            let mut pens = vec![left];
            shaped.widths.iter().for_each(|width| pens.push(pens[pens.len() - 1] + width));
            for glyph in &shaped.glyphs {
                let at = (room.left + pens[glyph.at] + glyph.off.0 as f64, room.top + top + metrics.ascent - glyph.off.1 as f64);
                self.put(brush, glyph, brush.map, at, ink);
            }
            left = pens[pens.len() - 1];
        }
    }

    fn put(&self, brush: &mut Brush, glyph: &Glyph, map: Map, at: P, ink: super::raster::Pixel) {
        let Some((stamp, x, y)) = self.stamp(glyph, map, at, brush.area()) else { return };
        let area = stamp.mask.area;
        let moved = Area { x0: area.x0 + x, x1: area.x1 + x, y0: area.y0 + y, y1: area.y1 + y };
        match &stamp.colors {
            Some(colors) => {
                let wide = area.wide();
                let pick = |x: i32, y: i32| super::raster::faded(colors[(y - moved.y0) as usize * wide + (x - moved.x0) as usize], ink[3]);
                brush.canvas.fill(&Shape::Rect(moved), brush.clip, &Source::Each(&pick), &over);
            }
            None => {
                let mask = Mask { area: moved, cover: stamp.mask.cover.clone() };
                brush.put(&mask, &Source::Plain(ink));
            }
        }
    }

    /// In lines that run down, the letters of East Asia stand upright.
    fn turned(&self, line: &Line, glyph: &Glyph, at: P, map: Map) -> (Map, P) {
        let text = &line.style.text;
        let is_sideways = matches!(text.writing_mode, WritingMode::SidewaysLr | WritingMode::SidewaysRl) || text.text_orientation == TextOrientation::Sideways;
        let c = line.content.text.get(line.from + glyph.at).copied().unwrap_or(' ');
        let is_east = matches!(class(c), b'i' | b'N' | b'J' | b'c' | b'o' | b'D' | b'q');
        if is_sideways || !is_east && text.text_orientation != TextOrientation::Upright {
            return (map, at);
        }
        let metrics = self.styles.fonts.metrics(&line.style.font);
        let size = line.style.font.drawn_size() as f64;
        let middle = (metrics.descent - metrics.ascent) / 2.0;
        // Back to a glyph that stands, whose middle lies on the middle of the line.
        let stands = Map([[0.0, 1.0, at.0 + size * 0.88], [-1.0, 0.0, middle + glyph.font.advance(glyph.id) / 2.0], [0.0, 0.0, 1.0]]);
        (map.after(stands), (0.0, 0.0))
    }

    /// The pixels of a glyph, and the whole pixel that they stand at.
    fn stamp(&self, glyph: &Glyph, map: Map, at: P, seen: Area) -> Option<(Rc<Drawn>, i32, i32)> {
        let m = &map.0;
        let (x, y) = map.point(at);
        if !(x.abs() < 1e8 && y.abs() < 1e8) {
            return None;
        }
        // Far away from what is seen there is nothing to draw.
        let far = map.size() * glyph.font.measure(1.0).ascent.max(1.0) * 100.0 + 300.0;
        if x < seen.x0 as f64 - far || x > seen.x1 as f64 + far || y < seen.y0 as f64 - far || y > seen.y1 as f64 + far {
            return None;
        }
        let w = m[2][0] * at.0 + m[2][1] * at.1 + m[2][2];
        let right = [m[0][0] / w, m[1][0] / w];
        let mut down = [m[0][1] / w, m[1][1] / w];
        if glyph.leans {
            // As much to the left on the way down as a quarter of it.
            down = [down[0] - right[0] * 0.25, down[1] - right[1] * 0.25];
        }
        // Along a line letters stand at quarters of a pixel, and the line itself on whole ones.
        let quarter = |place: f64, is_whole: bool| {
            let place = if is_whole { place.round() } else { (place * 4.0).round() / 4.0 };
            (place.floor() as i32, ((place - place.floor()) * 4.0) as u8)
        };
        let ((x, part_x), (y, part_y)) = (quarter(x, right[0] == 0.0), quarter(y, right[1] == 0.0));
        let size = glyph.font.size();
        // Measured in Chromium from 10 to 60 pixels.
        let thicker = if glyph.is_thicker { size * (0.0225 + 0.0003 * (size.min(60.0) - 36.0).max(0.0)) } else { 0.0 };
        let key = (glyph.font.key(), glyph.id, [right[0], right[1], down[0], down[1]].map(|part| (part as f32).to_bits()), [part_x, part_y], (thicker as f32).to_bits());
        let mut stamps = self.stamps.borrow_mut();
        if stamps.known.len() > MOST_STAMPS {
            stamps.known.clear();
            stamps.alive.clear();
        }
        stamps.alive.entry(glyph.font.key()).or_insert_with(|| glyph.font.clone());
        let drawn = stamps.known.entry(key).or_insert_with(|| {
            let pen = Pen { right, down, at: [part_x as f64 / 4.0, part_y as f64 / 4.0], thicker };
            let stamp = glyph.font.stamp(glyph.id, &pen)?;
            let area = Area { x0: stamp.left, y0: stamp.top, x1: stamp.left + stamp.width as i32, y1: stamp.top + stamp.height as i32 };
            Some(Rc::new(Drawn { mask: Mask { area, cover: stamp.cover }, colors: stamp.colors }))
        });
        drawn.clone().map(|drawn| (drawn, x, y))
    }

    /// The box that cuts its lines with a sign, if this text stands in one, and how far the text may go before the sign. None if all of it fits.
    fn end_of_line(&self, piece: usize) -> Option<f64> {
        let holder = self.cutting(piece)?;
        let (own, around) = (self.pieces[piece].flat, &self.pieces[holder]);
        let edge = around.flat.right - (around.border[1] + around.padding[1]) as f64;
        // The line is cut where its last piece sticks out, which may be another one.
        let is_on_line = |other: &super::Piece| other.parent == self.pieces[piece].parent && other.flat.top < own.bottom && other.flat.bottom > own.top;
        let far = self.pieces[piece..].iter().take_while(|other| other.parent.is_some_and(|parent| parent >= holder)).take(200).filter(|other| is_on_line(other)).map(|other| other.flat.right).fold(own.right, f64::max);
        if far <= edge + 0.02 {
            return None;
        }
        let style = &self.boxes.boxes[self.pieces[piece].id].style;
        let wide: f64 = shape(&self.styles.fonts, &self.ellipsis(piece).chars().collect::<Vec<_>>(), style, None).widths.iter().sum();
        let limit = edge - wide - own.left;
        // This piece ends before the sign.
        if own.right <= edge - wide { None } else { Some(limit) }
    }

    fn cutting(&self, piece: usize) -> Option<usize> {
        if self.pieces[piece].text?.is_back {
            return None;
        }
        let parent = self.pieces[piece].parent?;
        let holders = [Some(parent), self.pieces[parent].parent.filter(|_| self.boxes.boxes[self.pieces[parent].id].node.is_none())];
        holders.into_iter().flatten().find(|holder| {
            let style = self.style(*holder);
            style.extra.text_overflow != TextOverflow::Clip && style.layout.overflow_x != Overflow::Visible && style.text.writing_mode == WritingMode::HorizontalTb
        })
    }

    fn ellipsis(&self, piece: usize) -> String {
        match self.cutting(piece).map(|holder| &self.style(holder).extra.text_overflow) {
            Some(TextOverflow::Text(text)) => text.to_string(),
            _ => "\u{2026}".into(),
        }
    }

    /// The lines that the boxes around a text give it.
    fn decorations(&self, piece: usize, style: &Computed) -> Vec<Decoration> {
        let mut out = Vec::new();
        let ascent = self.styles.fonts.metrics(&style.font).ascent;
        let mut at = self.parents[self.pieces[piece].id];
        while let Some(id) = at {
            let boxed = &self.boxes.boxes[id];
            let (style, e) = (&boxed.style, &boxed.style.extra);
            if *e.text_decoration_line.0 != *"none" {
                let size = style.font.drawn_size();
                let face = self.styles.fonts.faces(&style.font).first().map(|face| face.font.underline());
                let thickness = match &e.text_decoration_thickness {
                    Thickness::Auto => size as f64 / 10.0,
                    Thickness::FromFont => face.map_or(size as f64 / 10.0, |face| face.1),
                    Thickness::Length(length) => length.exact(size),
                };
                let exact = thickness.max(1.0);
                let thickness = exact.floor();
                let color = self.color(e.text_decoration_color, style);
                let mut add = |top: f64, is_through: bool, skips: bool| out.push(Decoration { top, thickness, exact, style: e.text_decoration_style, color, is_through, skips });
                if e.text_decoration_line.has("underline") {
                    let is_under = style.text.text_underline_position.has("under");
                    let gap = match &style.text.text_underline_offset {
                        Auto::Is(offset) => offset.exact(size),
                        _ if style.text.text_underline_position.has("from-font") => face.map_or(1.0, |face| face.0 - face.1 / 2.0),
                        _ => (exact / 2.0).ceil(),
                    };
                    add(if is_under { self.styles.fonts.metrics(&style.font).descent + gap } else { gap }.round(), false, !is_under);
                }
                if e.text_decoration_line.has("overline") {
                    add(-ascent - thickness, false, false);
                }
                if e.text_decoration_line.has("line-through") {
                    add((-ascent / 3.0 - thickness / 2.0).round(), true, false);
                }
            }
            // It does not go into what is laid out apart from the line.
            let l = &style.layout;
            if is_away(style) || l.float != Float::None || is_inline_level(l.display) && boxed.kind != Kind::Inline {
                break;
            }
            at = self.parents[id];
        }
        out.reverse();
        out
    }

    fn decorate(&self, brush: &mut Brush, map: Map, line: &Decoration, length: f64, glyphs: &[(&Glyph, P)], only: Option<Color>) {
        let source = Source::Plain(pixel(only.unwrap_or(line.color)));
        let (top, thick) = (line.top, line.thickness);
        let mut brush = Brush { canvas: brush.canvas, clip: brush.clip, map };
        let middle = top + thick / 2.0;
        // Those above the letters grow upwards.
        let is_over = top < 0.0 && !line.is_through;
        match line.style {
            DecorationStyle::Wavy => {
                // Measured in Chromium from 10 to 48 pixels.
                let step = (line.exact * 2.0).floor() + 1.5;
                let reach = line.exact * 3.0 + 1.0;
                // The part that is seen is enough of a long line.
                let count = (length / (2.0 * step)).ceil().min(5000.0) as usize;
                let away = ((line.exact + 1.5) * 2.0).round() / 2.0;
                let middle = if is_over { top + thick / 2.0 - away } else { top + away };
                let mut path = Path(vec![Step::Move((0.0, middle))]);
                for i in 0..count {
                    let x = i as f64 * 2.0 * step;
                    path.0.push(Step::Curve((x + step, middle + reach), (x + step, middle - reach), (x + 2.0 * step, middle)));
                }
                let mut lines = path.flat(&|p| p);
                lines.iter_mut().for_each(|line| line.0.retain(|point| point.0 <= length));
                brush.lines(&lines, line.exact, Join::Round, Cap::Butt, &source);
            }
            DecorationStyle::Dotted | DecorationStyle::Dashed => {
                let wide = line.exact.round();
                let rect = Rect::new(0.0, middle - wide / 2.0, length, wide);
                let kind = if line.style == DecorationStyle::Dotted { Stroke::Dotted } else { Stroke::Dashed };
                if kind == Stroke::Dashed || wide >= 4.0 {
                    return side(&mut brush, rect, 0, kind, only.unwrap_or(line.color));
                }
                let mut x = 0.0;
                while x + wide <= length {
                    brush.rect(brush.map.near(Rect { left: x, right: x + wide, ..rect }, 1.0), &source);
                    x += 2.0 * wide;
                }
            }
            _ => {
                let rows = if line.style == DecorationStyle::Double { vec![top, top + if is_over { -1.0 } else { 1.0 } * (line.exact + 1.0).round()] } else { vec![top] };
                for top in rows {
                    let mut holes: Vec<P> = Vec::new();
                    if line.skips {
                        for (glyph, at) in glyphs.iter().filter(|(glyph, _)| !glyph.is_emoji) {
                            holes.extend(self.hole(glyph, map, *at, top, thick, brush.area()));
                        }
                        holes.sort_by(|a, b| a.0.total_cmp(&b.0));
                    }
                    let mut from = 0.0;
                    for (start, end) in holes.into_iter().chain([(length, length)]) {
                        if start - from >= thick.max(1.0) || from == 0.0 && start >= length {
                            let rect = Rect { left: from, right: start.min(length), top, bottom: top + thick };
                            let rect = brush.map.near(rect, 1.0);
                            brush.rect(rect, &source);
                        }
                        from = f64::max(from, end);
                    }
                }
            }
        }
    }

    /// Where a glyph crosses an underline, with some room on both sides.
    fn hole(&self, glyph: &Glyph, map: Map, at: P, top: f64, thick: f64, seen: Area) -> Option<P> {
        if !map.is_straight() {
            return None;
        }
        let (stamp, x, y) = self.stamp(glyph, map, at, seen)?;
        let scale = map.0[1][1];
        let line = map.point((0.0, top));
        let area = stamp.mask.area;
        let first = (line.1.round() as i32 - y).max(area.y0);
        let last = ((line.1 + thick * scale).round() as i32 - y).min(area.y1);
        let mut hole: Option<(i32, i32)> = None;
        for row in first..last {
            for column in area.x0..area.x1 {
                if stamp.mask.cover.get((row - area.y0) as usize * area.wide() + (column - area.x0) as usize).is_some_and(|cover| *cover > 60) {
                    hole = Some(hole.map_or((column, column + 1), |(from, to)| (from.min(column), to.max(column + 1))));
                }
            }
        }
        let back = |column: i32| ((column + x) as f64 - map.0[0][2]) / map.0[0][0];
        hole.map(|(from, to)| (back(from) - thick, back(to) + thick))
    }
}
