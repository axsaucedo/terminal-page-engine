//! Shapes to pixels. A shape becomes a mask, which says how much of each pixel it covers, and a mask is filled with a colour or a picture.

use crate::layout::transform::Rect;

pub type P = (f64, f64);

/// Red, green, blue and alpha, the first three multiplied by the last.
pub type Pixel = [u8; 4];

/// Whole pixels, from the first to the one behind the last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Area {
    pub fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub fn wide(self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    pub fn high(self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    pub fn within(self, other: Area) -> Area {
        Area { x0: self.x0.max(other.x0), y0: self.y0.max(other.y0), x1: self.x1.min(other.x1), y1: self.y1.min(other.y1) }
    }

    pub fn grown(self, by: i32) -> Area {
        Area { x0: self.x0 - by, y0: self.y0 - by, x1: self.x1 + by, y1: self.y1 + by }
    }

    /// All pixels that a rectangle touches.
    pub fn around(rect: Rect) -> Area {
        // A page can ask for places that no number of pixels has.
        let whole = |side: f64| side.clamp(-1e9, 1e9) as i32;
        Area { x0: whole(rect.left.floor()), y0: whole(rect.top.floor()), x1: whole(rect.right.ceil()), y1: whole(rect.bottom.ceil()) }
    }

    fn index(self, x: i32, y: i32) -> usize {
        (y - self.y0) as usize * self.wide() + (x - self.x0) as usize
    }
}

/// How much of each pixel in an area is covered, from 0 to 255.
#[derive(Clone, Debug)]
pub struct Mask {
    pub area: Area,
    pub cover: Vec<u8>,
}

/// Lines and curves. Each part of it is closed when it is filled.
#[derive(Clone, Debug, Default)]
pub struct Path(pub Vec<Step>);

#[derive(Clone, Copy, Debug)]
pub enum Step {
    Move(P),
    Line(P),
    Curve(P, P, P),
    Close,
}

/// How far the handles of a curve reach that is a quarter of a circle.
pub const ROUND: f64 = 0.5522847498;

impl Path {
    pub fn polygon(points: &[P]) -> Path {
        let step = |(i, point): (usize, &P)| if i == 0 { Step::Move(*point) } else { Step::Line(*point) };
        Path(points.iter().enumerate().map(step).chain([Step::Close]).collect())
    }

    pub fn rect(r: Rect) -> Path {
        Path::polygon(&[(r.left, r.top), (r.right, r.top), (r.right, r.bottom), (r.left, r.bottom)])
    }

    pub fn ellipse((x, y): P, (rx, ry): P) -> Path {
        Path::round(Rect::new(x - rx, y - ry, rx * 2.0, ry * 2.0), [(rx, ry); 4])
    }

    pub fn moved(mut self, x: f64, y: f64) -> Path {
        let to = |(a, b): P| (a + x, b + y);
        for step in &mut self.0 {
            *step = match *step {
                Step::Move(p) => Step::Move(to(p)),
                Step::Line(p) => Step::Line(to(p)),
                Step::Curve(a, b, c) => Step::Curve(to(a), to(b), to(c)),
                Step::Close => Step::Close,
            };
        }
        self
    }

    /// A rectangle with the two radii of each corner, from the top left one on clockwise.
    pub fn round(r: Rect, corners: [P; 4]) -> Path {
        if corners.iter().all(|(x, y)| *x <= 0.0 || *y <= 0.0) {
            return Path::rect(r);
        }
        let [a, b, c, d] = corners.map(|(x, y)| if x > 0.0 && y > 0.0 { (x, y) } else { (0.0, 0.0) });
        let k = 1.0 - ROUND;
        let Rect { left, top, right, bottom } = r;
        use Step::*;
        Path(vec![
            Move((left + a.0, top)),
            Line((right - b.0, top)),
            Curve((right - b.0 * k, top), (right, top + b.1 * k), (right, top + b.1)),
            Line((right, bottom - c.1)),
            Curve((right, bottom - c.1 * k), (right - c.0 * k, bottom), (right - c.0, bottom)),
            Line((left + d.0, bottom)),
            Curve((left + d.0 * k, bottom), (left, bottom - d.1 * k), (left, bottom - d.1)),
            Line((left, top + a.1)),
            Curve((left, top + a.1 * k), (left + a.0 * k, top), (left + a.0, top)),
            Close,
        ])
    }

    pub fn and(mut self, other: Path) -> Path {
        self.0.extend(other.0);
        self
    }

    /// The straight lines that nobody can tell from it, after each point went through a map. The flag says that a part is closed.
    pub fn flat(&self, map: &dyn Fn(P) -> P) -> Vec<(Vec<P>, bool)> {
        let mut out: Vec<(Vec<P>, bool)> = Vec::new();
        let mut start = (0.0, 0.0);
        for step in &self.0 {
            let is_open = out.last().is_some_and(|part| !part.1);
            match step {
                Step::Move(p) => {
                    start = map(*p);
                    out.push((vec![start], false));
                }
                Step::Close => {
                    if let Some(last) = out.last_mut() {
                        last.1 = true;
                    }
                }
                Step::Line(p) => {
                    if !is_open {
                        out.push((vec![start], false));
                    }
                    if let Some(last) = out.last_mut() {
                        last.0.push(map(*p));
                    }
                }
                Step::Curve(a, b, c) => {
                    if !is_open {
                        out.push((vec![start], false));
                    }
                    let Some(last) = out.last_mut() else { continue };
                    let from = last.0[last.0.len() - 1];
                    let (a, b, c) = (map(*a), map(*b), map(*c));
                    let far = |p: P, q: P, r: P| (p.0 - 2.0 * q.0 + r.0).hypot(p.1 - 2.0 * q.1 + r.1);
                    // So many pieces that none is further than a tenth of a pixel from the curve.
                    let count = ((0.75 * far(from, a, b).max(far(a, b, c)) / 0.1).sqrt().ceil()).clamp(1.0, 200.0) as usize;
                    for i in 1..=count {
                        let t = i as f64 / count as f64;
                        let u = 1.0 - t;
                        let at = |f: fn(P) -> f64| u * u * u * f(from) + 3.0 * u * u * t * f(a) + 3.0 * u * t * t * f(b) + t * t * t * f(c);
                        last.0.push((at(|p| p.0), at(|p| p.1)));
                    }
                }
            }
        }
        out
    }

    /// The smallest rectangle around it. None if it has no point.
    pub fn bounds(&self, map: &dyn Fn(P) -> P) -> Option<Rect> {
        let parts = self.flat(map);
        // A part that is only a point stands for nothing.
        let points = parts.iter().filter(|part| part.0.len() > 1).flat_map(|part| &part.0);
        points.map(|(x, y)| Rect::new(*x, *y, 0.0, 0.0)).reduce(Rect::around_both)
    }
}

/// Rows in a pixel. Along a row the edges are exact.
const ROWS: i32 = 16;

/// What of an area lies in the polygons, each of them closed. Where they overlap, either all counts that they go around, or every second part.
pub fn fill<'a>(polygons: impl Iterator<Item = &'a [P]>, is_even_odd: bool, area: Area) -> Mask {
    // Top, bottom, the place at the top, the step for each row, and the way it runs.
    let mut edges: Vec<(f64, f64, f64, f64, i32)> = Vec::new();
    let mut touched: Option<Rect> = None;
    for points in polygons {
        for (i, from) in points.iter().enumerate() {
            let to = points[(i + 1) % points.len()];
            if !(from.0.is_finite() && from.1.is_finite() && to.0.is_finite() && to.1.is_finite()) {
                continue;
            }
            let own = Rect::new(from.0, from.1, 0.0, 0.0);
            touched = Some(touched.map_or(own, |all| all.around_both(own)));
            if from.1 == to.1 {
                continue;
            }
            let (a, b, way) = if from.1 < to.1 { (*from, to, 1) } else { (to, *from, -1) };
            edges.push((a.1, b.1, a.0, (b.0 - a.0) / (b.1 - a.1), way));
        }
    }
    let area = touched.map_or(Area::default(), |rect| area.within(Area::around(rect)));
    if area.is_empty() {
        return Mask { area: Area::default(), cover: Vec::new() };
    }
    let mut mask = Mask { area, cover: vec![0; area.wide() * area.high()] };
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (left, wide) = (area.x0 as f64, area.wide());
    let (mut next, mut active): (usize, Vec<usize>) = (0, Vec::new());
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    let mut steps = vec![0.0f32; wide + 2];
    for y in area.y0..area.y1 {
        let mut is_touched = false;
        for row in 0..ROWS {
            let at = y as f64 + (row as f64 + 0.5) / ROWS as f64;
            while next < edges.len() && edges[next].0 <= at {
                active.push(next);
                next += 1;
            }
            active.retain(|i| edges[*i].1 > at);
            crossings.clear();
            crossings.extend(active.iter().map(|i| (edges[*i].2 + (at - edges[*i].0) * edges[*i].3 - left, edges[*i].4)));
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut turns = 0;
            for pair in 0..crossings.len() {
                turns += crossings[pair].1;
                let is_inside = if is_even_odd { pair % 2 == 0 } else { turns != 0 };
                let Some(end) = crossings.get(pair + 1).filter(|_| is_inside) else { continue };
                for (x, sign) in [(crossings[pair].0, 1.0f32), (end.0, -1.0)] {
                    let x = x.clamp(0.0, wide as f64);
                    let (i, share) = (x as usize, x.fract() as f32);
                    steps[i] += sign * (1.0 - share);
                    steps[i + 1] += sign * share;
                    is_touched = true;
                }
            }
        }
        if !is_touched {
            continue;
        }
        let start = (y - area.y0) as usize * wide;
        let mut sum = 0.0;
        for (step, cover) in steps.iter_mut().zip(&mut mask.cover[start..start + wide]) {
            sum += std::mem::take(step);
            *cover = (sum * (255.0 / ROWS as f32) + 0.5).clamp(0.0, 255.0) as u8;
        }
        steps.fill(0.0);
    }
    mask
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    /// With the most length of its tip, in widths of the line.
    Miter(f64),
    Round,
    Bevel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

/// The polygons that a line of some width along these points covers. They overlap and all turn the same way.
pub fn stroke(points: &[P], is_closed: bool, width: f64, join: Join, cap: Cap, out: &mut Vec<Vec<P>>) {
    let half = width / 2.0;
    let mut line: Vec<P> = Vec::with_capacity(points.len());
    for p in points {
        if line.last().is_none_or(|last| (last.0 - p.0).hypot(last.1 - p.1) > 1e-6) {
            line.push(*p);
        }
    }
    let is_closed = is_closed && {
        if line.len() > 1 && (line[0].0 - line[line.len() - 1].0).hypot(line[0].1 - line[line.len() - 1].1) <= 1e-6 {
            line.pop();
        }
        line.len() > 1
    };
    let mut put = |mut polygon: Vec<P>| {
        let turn: f64 = (0..polygon.len()).map(|i| (polygon[i], polygon[(i + 1) % polygon.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
        if turn < 0.0 {
            polygon.reverse();
        }
        out.push(polygon);
    };
    let circle = |(x, y): P| {
        let count = ((half * 8.0).sqrt() * 4.0).clamp(8.0, 200.0) as usize;
        (0..count).map(|i| (i as f64 / count as f64 * std::f64::consts::TAU).sin_cos()).map(|(sin, cos)| (x + half * cos, y + half * sin)).collect()
    };
    if line.len() == 1 {
        let (x, y) = line[0];
        match cap {
            Cap::Butt => {}
            Cap::Round => put(circle((x, y))),
            Cap::Square => put(vec![(x - half, y - half), (x + half, y - half), (x + half, y + half), (x - half, y + half)]),
        }
        return;
    }
    let count = if is_closed { line.len() } else { line.len().saturating_sub(1) };
    let way = |i: usize| {
        let (a, b) = (line[i], line[(i + 1) % line.len()]);
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        ((b.0 - a.0) / length, (b.1 - a.1) / length)
    };
    for i in 0..count {
        let (mut a, mut b, (dx, dy)) = (line[i], line[(i + 1) % line.len()], way(i));
        if cap == Cap::Square && !is_closed {
            if i == 0 {
                a = (a.0 - dx * half, a.1 - dy * half);
            }
            if i == count - 1 {
                b = (b.0 + dx * half, b.1 + dy * half);
            }
        }
        let (nx, ny) = (-dy * half, dx * half);
        put(vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]);
    }
    if cap == Cap::Round && !is_closed && count > 0 {
        put(circle(line[0]));
        put(circle(line[line.len() - 1]));
    }
    let joins = if is_closed { 0..line.len() } else { 1..line.len().saturating_sub(1) };
    for i in joins {
        let (p, before, after) = (line[i], way((i + line.len() - 1) % line.len()), way(i));
        let turn = before.0 * after.1 - before.1 * after.0;
        if turn.abs() < 1e-9 && before.0 * after.0 + before.1 * after.1 > 0.0 {
            continue;
        }
        if join == Join::Round {
            put(circle(p));
            continue;
        }
        // The outer side is that away from the turn.
        let side = if turn > 0.0 { half } else { -half };
        let a = (p.0 + before.1 * side, p.1 - before.0 * side);
        let b = (p.0 + after.1 * side, p.1 - after.0 * side);
        // The tip is so many half widths away as one over the cosine of half the turn.
        let cos = ((1.0 + before.0 * after.0 + before.1 * after.1) / 2.0).max(0.0).sqrt();
        match join {
            Join::Miter(limit) if cos > 1e-6 && 1.0 / cos <= limit => {
                let middle = ((a.0 + b.0) / 2.0 - p.0, (a.1 + b.1) / 2.0 - p.1);
                let scale = 1.0 / (cos * cos);
                put(vec![p, a, (p.0 + middle.0 * scale, p.1 + middle.1 * scale), b]);
            }
            _ => put(vec![p, a, b]),
        }
    }
}

/// Cuts a line into dashes: the lengths of dashes and gaps in turn, from so far behind the start on.
pub fn dashed(points: &[P], is_closed: bool, pattern: &[f64], offset: f64) -> Vec<Vec<P>> {
    let whole: f64 = pattern.iter().sum();
    let mut line = points.to_vec();
    if is_closed {
        line.extend(points.first());
    }
    if !(whole > 0.0) || pattern.iter().any(|part| *part < 0.0) {
        return vec![line];
    }
    let length: f64 = line.windows(2).map(|pair| (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1)).sum();
    // So many dashes only a page makes that wants to waste time.
    if length / whole * pattern.len() as f64 > 20_000.0 {
        return vec![line];
    }
    let (mut at, mut left) = (0, offset.rem_euclid(whole * if pattern.len() % 2 == 1 { 2.0 } else { 1.0 }));
    while left >= pattern[at % pattern.len()] {
        left -= pattern[at % pattern.len()];
        at += 1;
    }
    let mut left = pattern[at % pattern.len()] - left;
    let mut out: Vec<Vec<P>> = Vec::new();
    if at % 2 == 0 {
        out.extend(line.first().map(|first| vec![*first]));
    }
    for pair in line.windows(2) {
        let (mut from, to) = (pair[0], pair[1]);
        loop {
            let rest = (from.0 - to.0).hypot(from.1 - to.1);
            if rest <= left {
                left -= rest;
                if at % 2 == 0 && let Some(last) = out.last_mut() {
                    last.push(to);
                }
                break;
            }
            let share = left / rest;
            from = (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
            if at % 2 == 0 {
                if let Some(last) = out.last_mut() {
                    last.push(from);
                }
            } else {
                out.push(vec![from]);
            }
            at += 1;
            left = pattern[at % pattern.len()];
        }
    }
    out
}

/// The softest shadow, in pixels of the screen, measured in Chromium. It also bounds the memory that a shadow takes.
pub const MOST_SOFT: f64 = 133.0;

/// Makes a mask soft, as if each pixel ran out by this much on all sides. The area has to have room for it.
pub fn blur(mask: &mut Mask, deviation: f64) {
    let (wide, high) = (mask.area.wide(), mask.area.high());
    if deviation <= 0.0 || wide == 0 || high == 0 {
        return;
    }
    // Three times the middle of so many pixels comes close to a bell.
    let size = ((deviation.min(1e6) * 3.0 * std::f64::consts::TAU.sqrt() / 4.0 + 0.5).floor() as usize).max(1);
    // An even number of pixels has no middle, so two of the passes lean to either side.
    let half = size / 2;
    let sides = if size % 2 == 1 { [(half, half); 3] } else { [(half, half - 1), (half - 1, half), (half, half)] };
    let mut line = Vec::new();
    let mut pass = |start: usize, step: usize, count: usize, cover: &mut [u8]| {
        for (before, after) in sides {
            let size = before + after + 1;
            line.clear();
            line.extend((0..count).map(|i| cover[start + i * step] as u32));
            let mut sum: u32 = line.iter().take(after).sum();
            for i in 0..count {
                sum += line.get(i + after).copied().unwrap_or(0);
                cover[start + i * step] = ((sum + size as u32 / 2) / size as u32) as u8;
                sum -= if i >= before { line[i - before] } else { 0 };
            }
        }
    };
    for y in 0..high {
        pass(y * wide, 1, wide, &mut mask.cover);
    }
    for x in 0..wide {
        pass(x, wide, high, &mut mask.cover);
    }
}

/// What a part of a page is seen through.
#[derive(Clone, Default)]
pub struct Clip {
    pub area: Area,
    pub masks: Vec<std::rc::Rc<Mask>>,
}

pub enum Shape<'a> {
    Rect(Area),
    Mask(&'a Mask),
}

/// What a shape is filled with, by the place of each pixel.
pub enum Source<'a> {
    Plain(Pixel),
    Each(&'a dyn Fn(i32, i32) -> Pixel),
}

pub struct Canvas {
    pub area: Area,
    pub pixels: Vec<Pixel>,
}

/// a times b, where 255 is one.
pub fn times(a: u8, b: u8) -> u8 {
    let product = a as u32 * b as u32 + 128;
    ((product + (product >> 8)) >> 8) as u8
}

pub fn faded(pixel: Pixel, by: u8) -> Pixel {
    if by == 255 { pixel } else { pixel.map(|part| times(part, by)) }
}

pub fn over(top: Pixel, below: Pixel) -> Pixel {
    match top[3] {
        255 => top,
        0 => below,
        alpha => std::array::from_fn(|i| top[i].saturating_add(times(below[i], 255 - alpha))),
    }
}

impl Canvas {
    pub fn new(area: Area, pixel: Pixel) -> Canvas {
        Canvas { area, pixels: vec![pixel; area.wide() * area.high()] }
    }

    pub fn fill(&mut self, shape: &Shape, clip: &Clip, source: &Source, mix: &dyn Fn(Pixel, Pixel) -> Pixel) {
        let own = match shape {
            Shape::Rect(area) => *area,
            Shape::Mask(mask) => mask.area,
        };
        let mut area = own.within(self.area).within(clip.area);
        for mask in &clip.masks {
            area = area.within(mask.area);
        }
        if area.is_empty() {
            return;
        }
        for y in area.y0..area.y1 {
            let start = self.area.index(area.x0, y);
            let row = &mut self.pixels[start..start + area.wide()];
            if let (Shape::Rect(_), [], Source::Plain(pixel)) = (shape, &clip.masks[..], source) && pixel[3] == 255 {
                row.iter_mut().for_each(|below| *below = mix(*pixel, *below));
                continue;
            }
            for (i, below) in row.iter_mut().enumerate() {
                let x = area.x0 + i as i32;
                let mut cover = match shape {
                    Shape::Rect(_) => 255,
                    Shape::Mask(mask) => mask.cover[mask.area.index(x, y)],
                };
                for mask in &clip.masks {
                    if cover != 0 {
                        cover = times(cover, mask.cover[mask.area.index(x, y)]);
                    }
                }
                if cover == 0 {
                    continue;
                }
                let pixel = match source {
                    Source::Plain(pixel) => *pixel,
                    Source::Each(pick) => pick(x, y),
                };
                *below = mix(faded(pixel, cover), *below);
            }
        }
    }

    pub fn at(&self, x: i32, y: i32) -> Pixel {
        let Area { x0, y0, x1, y1 } = self.area;
        if x < x0 || y < y0 || x >= x1 || y >= y1 { [0; 4] } else { self.pixels[self.area.index(x, y)] }
    }
}
