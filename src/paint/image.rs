//! Pictures and gradients: what a box is filled with, by the place in its tile.

use super::brush::Map;
use super::raster::{P, Pixel, faded, over};
use crate::layout::transform::Rect;
use crate::style::properties::{Extent, Gradient, ObjectFit, Shape, Stop};
use crate::style::values::{Color, Length, Space};

/// A picture in memory, and smaller forms of it, each half as large as the one before.
pub struct Picture {
    pub levels: Vec<Level>,
}

pub struct Level {
    pub wide: usize,
    pub high: usize,
    pub pixels: Vec<Pixel>,
}

impl Level {
    fn at(&self, x: i64, y: i64) -> Pixel {
        let (x, y) = (x.clamp(0, self.wide as i64 - 1) as usize, y.clamp(0, self.high as i64 - 1) as usize);
        self.pixels[y * self.wide + x]
    }

    fn half(&self) -> Level {
        let (wide, high) = (self.wide.div_ceil(2), self.high.div_ceil(2));
        let pixel = |x: usize, y: usize| {
            let (x, y) = (x as i64 * 2, y as i64 * 2);
            let four = [self.at(x, y), self.at(x + 1, y), self.at(x, y + 1), self.at(x + 1, y + 1)];
            std::array::from_fn(|i| ((four.iter().map(|pixel| pixel[i] as u32).sum::<u32>() + 2) / 4) as u8)
        };
        Level { wide, high, pixels: (0..high).flat_map(|y| (0..wide).map(move |x| pixel(x, y))).collect() }
    }
}

impl Picture {
    pub fn new(wide: usize, high: usize, pixels: Vec<Pixel>) -> Option<Picture> {
        (wide > 0 && high > 0 && pixels.len() == wide * high).then(|| Picture { levels: vec![Level { wide, high, pixels }] })
    }

    /// Makes the smaller forms that a drawing in this size needs.
    pub fn prepare(&mut self, shrink: f64) {
        while shrink >= (1 << self.levels.len()) as f64 {
            let last = &self.levels[self.levels.len() - 1];
            if last.wide == 1 && last.high == 1 {
                return;
            }
            let half = last.half();
            self.levels.push(half);
        }
    }

    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|level| level.pixels.len() * 4).sum()
    }

    /// The colour at a place from 0 to 1 in both directions, drawn so many times smaller.
    pub fn pick(&self, x: f64, y: f64, shrink: f64) -> Pixel {
        let level = &self.levels[(shrink.max(1.0).log2() as usize).min(self.levels.len() - 1)];
        let (x, y) = (x * level.wide as f64 - 0.5, y * level.high as f64 - 0.5);
        let (left, top) = ((x + 1e-6).floor(), (y + 1e-6).floor());
        let (right, below) = (((x - left) * 256.0).round() as u32, ((y - top) * 256.0).round() as u32);
        let (left, top) = (left as i64, top as i64);
        if right == 0 && below == 0 {
            return level.at(left, top);
        }
        let four = [level.at(left, top), level.at(left + 1, top), level.at(left, top + 1), level.at(left + 1, top + 1)];
        std::array::from_fn(|i| {
            let [a, b, c, d] = four.map(|pixel| pixel[i] as u32);
            let (above, under) = (a * (256 - right) + b * right, c * (256 - right) + d * right);
            ((above * (256 - below) + under * below + 32768) >> 16) as u8
        })
    }
}

/// How large a picture of this size is in a box, and where in it.
pub fn fitted(fit: ObjectFit, natural: P, room: Rect, place: &dyn Fn(f64, f64) -> P) -> Rect {
    let (wide, high) = (room.width(), room.height());
    let scale = |by: f64| (natural.0 * by, natural.1 * by);
    let (across, down) = (wide / natural.0, high / natural.1);
    let (w, h) = match fit {
        _ if natural.0 <= 0.0 || natural.1 <= 0.0 => (wide, high),
        ObjectFit::Fill => (wide, high),
        ObjectFit::Contain => scale(across.min(down)),
        ObjectFit::Cover => scale(across.max(down)),
        ObjectFit::None => natural,
        ObjectFit::ScaleDown => scale(across.min(down).min(1.0)),
    };
    let (x, y) = place(wide - w, high - h);
    Rect::new(room.left + x, room.top + y, w, h)
}

/// Colours along a line, each with its place from 0 to 1 and beyond.
pub struct Ramp {
    pub stops: Vec<(f64, [f32; 4])>,
    pub is_repeating: bool,
}

fn premultiplied([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [r * a, g * a, b * a, a]
}

impl Ramp {
    pub fn at(&self, t: f64) -> Pixel {
        let (first, last) = (self.stops[0], self.stops[self.stops.len() - 1]);
        let mut t = t;
        if self.is_repeating {
            let whole = last.0 - first.0;
            t = if whole > 1e-9 { first.0 + (t - first.0).rem_euclid(whole) } else { last.0 };
        }
        let next = self.stops.partition_point(|stop| stop.0 <= t);
        let color = match (next.checked_sub(1).map(|i| self.stops[i]), self.stops.get(next)) {
            (None, _) => first.1,
            (_, None) => last.1,
            (Some((from, a)), Some((to, b))) => {
                let share = ((t - from) / (to - from)) as f32;
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share)
            }
        };
        color.map(|part| (part * 255.0 + 0.5).clamp(0.0, 255.0) as u8)
    }

    /// The stops of a gradient with all places filled in. The length is what a place in pixels is a part of.
    pub fn new(stops: &[Stop], is_repeating: bool, space: &str, length: f64, current: Color) -> Ramp {
        let share = |at: &Length| {
            if length > 0.0 { at.exact(length as f32) / length } else { at.exact(0.0).signum() * 1e6 * (at.exact(1.0) != 0.0) as u8 as f64 }
        };
        let mut places: Vec<Option<f64>> = stops.iter().map(|stop| stop.at.as_ref().map(share)).collect();
        let count = places.len();
        places[0] = places[0].or(Some(0.0));
        places[count - 1] = places[count - 1].or(Some(1.0));
        let mut most = f64::MIN;
        for place in places.iter_mut().flatten() {
            most = most.max(*place);
            *place = most;
        }
        let mut at = 0;
        while at < count {
            let Some(from) = places[at] else { at += 1; continue };
            let Some(next) = (at + 1..count).find(|i| places[*i].is_some()) else { break };
            let to = places[next].unwrap_or(from);
            for i in at + 1..next {
                places[i] = Some(from + (to - from) * (i - at) as f64 / (next - at) as f64);
            }
            at = next;
        }
        let colors: Vec<Option<Color>> = stops.iter().map(|stop| stop.ink.map(|ink| ink.color(current))).collect();
        let is_old = colors.iter().flatten().all(|color| matches!(color.space, Space::Rgb | Space::Hsl | Space::Hwb));
        let mut words = space.split(' ').skip(1);
        let (name, way) = (words.next().unwrap_or(if is_old { "srgb" } else { "oklab" }), words.next().unwrap_or("shorter"));
        let mut out: Vec<(f64, [f32; 4])> = Vec::new();
        let mut before: Option<(f64, Color)> = None;
        let mut hint = None;
        for (place, color) in places.iter().map(|place| place.unwrap_or(0.0)).zip(colors) {
            let Some(color) = color else {
                hint = Some(place);
                continue;
            };
            if let Some((from, first)) = before {
                let middle = hint.filter(|_| place > from).map(|hint| ((hint - from) / (place - from)).clamp(1e-6, 1.0 - 1e-6));
                let steps = if name == "srgb" && middle.is_none() { 1 } else { 32 };
                for i in 1..steps {
                    let t = i as f64 / steps as f64;
                    let share = middle.map_or(t, |middle| t.powf(0.5f64.ln() / middle.ln()));
                    out.push((from + (place - from) * t, premultiplied(blend(first, color, share as f32, name, way))));
                }
            }
            out.push((place, premultiplied(color.to_screen())));
            (before, hint) = (Some((place, color)), None);
        }
        Ramp { stops: out, is_repeating }
    }
}

/// A colour between two others in a space.
fn blend(a: Color, b: Color, share: f32, space: &str, way: &str) -> [f32; 4] {
    let (space, hue) = match space {
        "srgb" => (Space::Srgb, None),
        "srgb-linear" => (Space::SrgbLinear, None),
        "lab" => (Space::Lab, None),
        "lch" => (Space::Lch, Some(2)),
        "oklch" => (Space::Oklch, Some(2)),
        "hsl" => (Space::Hsl, Some(0)),
        "hwb" => (Space::Hwb, Some(0)),
        "display-p3" => (Space::DisplayP3, None),
        "xyz" | "xyz-d65" => (Space::XyzD65, None),
        "xyz-d50" => (Space::XyzD50, None),
        _ => (Space::Oklab, None),
    };
    let (mut a, mut b) = (a.to(space), b.to(space));
    for i in 0..3 {
        // What one of them does not say is that of the other.
        if a.missing & 1 << i != 0 {
            a.parts[i] = b.parts[i];
        } else if b.missing & 1 << i != 0 {
            b.parts[i] = a.parts[i];
        }
    }
    if let Some(i) = hue {
        let turn = b.parts[i] - a.parts[i];
        b.parts[i] += match way {
            "longer" if turn > 0.0 && turn < 180.0 => -360.0,
            "longer" if turn > -180.0 && turn <= 0.0 => 360.0,
            "increasing" if turn < 0.0 => 360.0,
            "decreasing" if turn > 0.0 => -360.0,
            "shorter" if turn > 180.0 => -360.0,
            "shorter" if turn < -180.0 => 360.0,
            _ => 0.0,
        };
    }
    let alpha = a.alpha + (b.alpha - a.alpha) * share;
    let parts = std::array::from_fn(|i| {
        if hue == Some(i) || alpha == 0.0 {
            return a.parts[i] + (b.parts[i] - a.parts[i]) * share;
        }
        (a.parts[i] * a.alpha * (1.0 - share) + b.parts[i] * b.alpha * share) / alpha
    });
    Color { space, parts, alpha, missing: 0 }.to_screen()
}

/// The colours of a gradient in a tile of this size, by the place in it.
pub fn gradient(g: &Gradient, (wide, high): P, current: Color) -> Box<dyn Fn(f64, f64) -> Pixel> {
    let ramp = |length: f64| Ramp::new(&g.stops, g.is_repeating, &g.space, length, current);
    let center = |at: &Option<(Length, Length)>| at.as_ref().map_or((wide / 2.0, high / 2.0), |(x, y)| (x.exact(wide as f32), y.exact(high as f32)));
    match &g.shape {
        Shape::Angle(_) | Shape::Corner(..) => {
            let (dx, dy) = match g.shape {
                Shape::Angle(degrees) => {
                    let (sin, cos) = (degrees as f64).to_radians().sin_cos();
                    // A straight one has no hair of the other direction.
                    if degrees % 90.0 == 0.0 { (sin.round(), -cos.round()) } else { (sin, -cos) }
                }
                Shape::Corner(right, 0) => (right as f64, 0.0),
                Shape::Corner(0, down) => (0.0, down as f64),
                Shape::Corner(right, down) => {
                    // The line through the other two corners has one colour.
                    let (x, y) = (right as f64 * high, down as f64 * wide);
                    let length = x.hypot(y).max(1e-9);
                    (x / length, y / length)
                }
                _ => (0.0, 1.0),
            };
            let length = (wide * dx).abs() + (high * dy).abs();
            let ramp = ramp(length);
            Box::new(move |x, y| ramp.at(((x - wide / 2.0) * dx + (y - high / 2.0) * dy) / length.max(1e-9) + 0.5))
        }
        Shape::Radial { is_circle, extent, at } => {
            let (cx, cy) = center(at);
            let (near_x, far_x) = (cx.abs().min((wide - cx).abs()), cx.abs().max((wide - cx).abs()));
            let (near_y, far_y) = (cy.abs().min((high - cy).abs()), cy.abs().max((high - cy).abs()));
            let corner = |x: f64, y: f64, side_x: f64, side_y: f64| {
                if *is_circle {
                    return (x.hypot(y), x.hypot(y));
                }
                // As the ellipse to the sides, but through the corner.
                if side_x <= 0.0 || side_y <= 0.0 { (side_x, side_y) } else { let by = (x / side_x).hypot(y / side_y); (side_x * by, side_y * by) }
            };
            let (rx, ry) = match extent {
                Extent::ClosestSide if *is_circle => (near_x.min(near_y), near_x.min(near_y)),
                Extent::FarthestSide if *is_circle => (far_x.max(far_y), far_x.max(far_y)),
                Extent::ClosestSide => (near_x, near_y),
                Extent::FarthestSide => (far_x, far_y),
                Extent::ClosestCorner => corner(near_x, near_y, near_x, near_y),
                Extent::FarthestCorner => corner(far_x, far_y, far_x, far_y),
                Extent::Radii(x, y) => {
                    let first = x.exact(wide as f32);
                    (first, y.as_ref().map_or(first, |y| y.exact(high as f32)))
                }
            };
            let ramp = ramp(rx);
            let (rx, ry) = (rx.max(1e-6), ry.max(1e-6));
            Box::new(move |x, y| ramp.at(((x - cx) / rx).hypot((y - cy) / ry)))
        }
        Shape::Conic { from, at } => {
            let ((cx, cy), from) = (center(at), *from as f64);
            // Px stands for degrees here.
            let ramp = ramp(360.0);
            Box::new(move |x, y| ramp.at(((x - cx).atan2(cy - y).to_degrees() - from).rem_euclid(360.0) / 360.0))
        }
    }
}

/// A picture for a box, by the place in the page: how it lies in its tile, and where the next tile starts.
pub struct Tiles {
    pub tile: Rect,
    pub step: P,
    pub repeats: (bool, bool),
}

impl Tiles {
    /// The place in the tile that covers a point, from 0 to its size. None between two tiles.
    pub fn place(&self, x: f64, y: f64) -> Option<P> {
        let along = |at: f64, start: f64, size: f64, step: f64, repeats: bool| {
            let at = at - start;
            let at = if repeats && step > 0.0 { at.rem_euclid(step) } else { at };
            (at >= 0.0 && at < size).then_some(at)
        };
        Some((
            along(x, self.tile.left, self.tile.width(), self.step.0, self.repeats.0)?,
            along(y, self.tile.top, self.tile.height(), self.step.1, self.repeats.1)?,
        ))
    }
}

/// The colour of each pixel of the screen, through the way back to the page.
pub fn through<'a>(back: Map, pick: impl Fn(f64, f64) -> Pixel + 'a) -> impl Fn(i32, i32) -> Pixel + 'a {
    move |x, y| {
        let (x, y) = back.point((x as f64 + 0.5, y as f64 + 0.5));
        pick(x, y)
    }
}

/// One of the ways to change colours that filter names, with its share.
pub fn filtered(pixel: Pixel, name: &str, by: f32) -> Pixel {
    let alpha = pixel[3] as f32 / 255.0;
    if alpha == 0.0 {
        return pixel;
    }
    if name == "opacity" {
        return faded(pixel, (by * 255.0).round() as u8);
    }
    let [r, g, b] = [0, 1, 2].map(|i| pixel[i] as f32 / 255.0 / alpha);
    let grey = |r: [f32; 3], s: f32| r.map(|part| part * s);
    let rows = |m: [[f32; 3]; 3]| m.map(|row| row[0] * r + row[1] * g + row[2] * b);
    // Between the colour itself and the one that the matrix makes.
    let part = |to: [[f32; 3]; 3], share: f32| {
        let new = rows(to);
        [r, g, b].iter().zip(new).map(|(old, new)| old + (new - old) * share).collect::<Vec<f32>>()
    };
    let _ = grey;
    const LIGHT: [f32; 3] = [0.2126, 0.7152, 0.0722];
    let out: Vec<f32> = match name {
        "brightness" => vec![r * by, g * by, b * by],
        "contrast" => [r, g, b].iter().map(|part| (part - 0.5) * by + 0.5).collect(),
        "invert" => [r, g, b].iter().map(|part| part + (1.0 - 2.0 * part) * by).collect(),
        "grayscale" => part([LIGHT; 3], by),
        "saturate" => part([LIGHT; 3], 1.0 - by),
        "sepia" => part([[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]], by),
        "hue-rotate" => {
            let (sin, cos) = by.to_radians().sin_cos();
            let m = [[0.213, 0.715, 0.072]; 3];
            let c = [[0.787, -0.715, -0.072], [-0.213, 0.285, -0.072], [-0.213, -0.715, 0.928]];
            let s = [[-0.213, -0.715, 0.928], [0.143, 0.140, -0.283], [-0.787, 0.715, 0.072]];
            rows(std::array::from_fn(|i| std::array::from_fn(|j| m[i][j] + cos * c[i][j] + sin * s[i][j]))).to_vec()
        }
        _ => return pixel,
    };
    let byte = |part: f32| (part.clamp(0.0, 1.0) * alpha * 255.0 + 0.5) as u8;
    [byte(out[0]), byte(out[1]), byte(out[2]), pixel[3]]
}

/// Two pixels under one of the names of mix-blend-mode.
pub fn mixed(mode: crate::style::properties::BlendMode, top: Pixel, below: Pixel) -> Pixel {
    use crate::style::properties::BlendMode::*;
    if mode == Normal || top[3] == 0 || below[3] == 0 {
        return over(top, below);
    }
    let (s, d) = (top.map(|part| part as f32 / 255.0), below.map(|part| part as f32 / 255.0));
    let hard = |s: f32, d: f32| if s <= 0.5 { 2.0 * s * d } else { 1.0 - 2.0 * (1.0 - s) * (1.0 - d) };
    let blend = |s: f32, d: f32| match mode {
        Multiply => s * d,
        Screen => s + d - s * d,
        Overlay => hard(d, s),
        HardLight => hard(s, d),
        Darken => s.min(d),
        Lighten => s.max(d),
        Difference => (s - d).abs(),
        Exclusion => s + d - 2.0 * s * d,
        ColorDodge if d == 0.0 => 0.0,
        ColorDodge => if s >= 1.0 { 1.0 } else { (d / (1.0 - s)).min(1.0) },
        ColorBurn if d >= 1.0 => 1.0,
        ColorBurn => if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - d) / s).min(1.0) },
        SoftLight if s <= 0.5 => d - (1.0 - 2.0 * s) * d * (1.0 - d),
        SoftLight => d + (2.0 * s - 1.0) * (if d <= 0.25 { ((16.0 * d - 12.0) * d + 4.0) * d } else { d.sqrt() } - d),
        PlusLighter => (s + d).min(1.0),
        _ => s,
    };
    let alpha = s[3] + d[3] - s[3] * d[3];
    let part = |i: usize| s[i] * (1.0 - d[3]) + d[i] * (1.0 - s[3]) + s[3] * d[3] * blend(s[i] / s[3], d[i] / d[3]);
    [part(0), part(1), part(2), alpha].map(|part| (part * 255.0 + 0.5).clamp(0.0, 255.0) as u8)
}
