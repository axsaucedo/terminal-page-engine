//! Draws on a canvas through a map from the page to the screen.

use super::raster::{Area, Canvas, Cap, Clip, Join, Mask, P, Path, Pixel, Shape, Source, fill, over, stroke};
use crate::layout::transform::{Matrix, Rect};
use crate::style::values::Color;

/// Where a point of the page stands on the screen: three rows of three.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map(pub [[f64; 3]; 3]);

impl Map {
    pub const NONE: Map = Map([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    pub fn scale(x: f64, y: f64) -> Map {
        Map([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, 1.0]])
    }

    pub fn shift(x: f64, y: f64) -> Map {
        Map([[1.0, 0.0, x], [0.0, 1.0, y], [0.0, 0.0, 1.0]])
    }

    /// First the matrix of a box, if it has one, and then this.
    pub fn over(self, matrix: Option<Matrix>) -> Map {
        matrix.map_or(self, |matrix| self.after(Map(matrix.plane())))
    }

    pub fn after(self, first: Map) -> Map {
        Map(std::array::from_fn(|row| std::array::from_fn(|column| (0..3).map(|i| self.0[row][i] * first.0[i][column]).sum())))
    }

    pub fn point(&self, (x, y): P) -> P {
        let [a, b, w] = self.0.map(|row| row[0] * x + row[1] * y + row[2]);
        if w == 1.0 { (a, b) } else { (a / w.max(1e-5), b / w.max(1e-5)) }
    }

    /// Rectangles stay upright, and nothing is mirrored.
    pub fn is_straight(&self) -> bool {
        let m = &self.0;
        m[0][1] == 0.0 && m[1][0] == 0.0 && m[2] == [0.0, 0.0, 1.0] && m[0][0] > 0.0 && m[1][1] > 0.0
    }

    /// The way back. None if all of the page falls on a line.
    pub fn inverse(&self) -> Option<Map> {
        let m = &self.0;
        let minor = |r: usize, c: usize| {
            let (a, b, x, y) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            m[a][x] * m[b][y] - m[a][y] * m[b][x]
        };
        let determinant: f64 = (0..3).map(|c| m[0][c] * minor(0, c)).sum();
        let out = Map(std::array::from_fn(|i| std::array::from_fn(|j| minor(j, i) / determinant)));
        // The last row of a flat map stays exact.
        (determinant.abs() > 1e-12).then(|| if m[2] == [0.0, 0.0, 1.0] { Map([out.0[0], out.0[1], [0.0, 0.0, 1.0]]) } else { out })
    }

    /// The rectangle around what becomes of this one.
    pub fn rect(&self, r: Rect) -> Rect {
        let corners = [(r.left, r.top), (r.right, r.top), (r.right, r.bottom), (r.left, r.bottom)].map(|p| self.point(p));
        let points = corners.map(|(x, y)| Rect::new(x, y, 0.0, 0.0));
        points[0].around_both(points[1]).around_both(points[2]).around_both(points[3])
    }

    /// How much longer a line becomes, on the whole.
    pub fn size(&self) -> f64 {
        (self.0[0][0] * self.0[1][1] - self.0[0][1] * self.0[1][0]).abs().sqrt()
    }

    /// The edges of a box: first at whole pixels of the page, as in Chromium's pictures, then between those of the screen.
    pub fn snapped(&self, r: Rect, scale: f64) -> Rect {
        self.near(r.whole(), scale)
    }

    /// A rectangle whose edges stand between pixels of the screen, before anything is turned.
    pub fn near(&self, r: Rect, scale: f64) -> Rect {
        if self.is_straight() {
            let (m, whole) = (&self.0, |at: f64| (at + 0.5).floor());
            let back_x = |at: f64| (whole(at * m[0][0] + m[0][2]) - m[0][2]) / m[0][0];
            let back_y = |at: f64| (whole(at * m[1][1] + m[1][2]) - m[1][2]) / m[1][1];
            return Rect { left: back_x(r.left), top: back_y(r.top), right: back_x(r.right), bottom: back_y(r.bottom) };
        }
        let whole = |at: f64| (at * scale + 0.5).floor() / scale;
        Rect { left: whole(r.left), top: whole(r.top), right: whole(r.right), bottom: whole(r.bottom) }
    }
}

pub struct Brush<'a> {
    pub canvas: &'a mut Canvas,
    pub clip: &'a Clip,
    pub map: Map,
}

impl Brush<'_> {
    pub fn area(&self) -> Area {
        self.canvas.area.within(self.clip.area)
    }

    /// The mask of a path in the part of the canvas that can be seen.
    pub fn mask(&self, path: &Path, is_even_odd: bool) -> Mask {
        mask_of(path, is_even_odd, &self.map, self.area())
    }

    pub fn path(&mut self, path: &Path, is_even_odd: bool, source: &Source) {
        let mask = self.mask(path, is_even_odd);
        self.put(&mask, source);
    }

    pub fn put(&mut self, mask: &Mask, source: &Source) {
        self.canvas.fill(&Shape::Mask(mask), self.clip, source, &over);
    }

    /// A rectangle is filled without any mask where its edges stand between pixels.
    pub fn rect(&mut self, r: Rect, source: &Source) {
        if r.right <= r.left || r.bottom <= r.top {
            return;
        }
        let seen = self.map.rect(r);
        let is_whole = |side: f64| (side - side.round()).abs() < 1e-4;
        if self.map.is_straight() && [seen.left, seen.top, seen.right, seen.bottom].into_iter().all(is_whole) {
            let near = Rect { left: seen.left.round(), top: seen.top.round(), right: seen.right.round(), bottom: seen.bottom.round() };
            self.canvas.fill(&Shape::Rect(Area::around(near)), self.clip, source, &over);
        } else {
            self.path(&Path::rect(r), false, source);
        }
    }

    /// Lines of this width in the page along the points.
    pub fn lines(&mut self, lines: &[(Vec<P>, bool)], width: f64, join: Join, cap: Cap, source: &Source) {
        let mask = self.line_mask(lines, width, join, cap);
        self.put(&mask, source);
    }

    pub fn line_mask(&self, lines: &[(Vec<P>, bool)], width: f64, join: Join, cap: Cap) -> Mask {
        let mut polygons = Vec::new();
        for (points, is_closed) in lines {
            stroke(points, *is_closed, width, join, cap, &mut polygons);
        }
        let mirrors = self.map.0[0][0] * self.map.0[1][1] - self.map.0[0][1] * self.map.0[1][0] < 0.0;
        for polygon in &mut polygons {
            polygon.iter_mut().for_each(|p| *p = self.map.point(*p));
            if mirrors {
                polygon.reverse();
            }
        }
        fill(polygons.iter().map(|polygon| &polygon[..]), false, self.area())
    }
}

pub fn mask_of(path: &Path, is_even_odd: bool, map: &Map, area: Area) -> Mask {
    let parts = path.flat(&|p| map.point(p));
    fill(parts.iter().map(|part| &part.0[..]), is_even_odd, area)
}

pub fn pixel(color: Color) -> Pixel {
    mixed(color.to_screen())
}

/// Red, green, blue and alpha from 0 to 1 as a pixel.
pub fn mixed([r, g, b, alpha]: [f32; 4]) -> Pixel {
    let byte = |part: f32| (part * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let alpha = byte(alpha);
    [super::raster::times(byte(r), alpha), super::raster::times(byte(g), alpha), super::raster::times(byte(b), alpha), alpha]
}
