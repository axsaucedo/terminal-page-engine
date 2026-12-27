//! Transforms as matrices, and the rectangles that they leave.

use crate::style::properties::{Computed, Point, Px, Rotation, Transform, TransformKind};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn new(left: f64, top: f64, width: f64, height: f64) -> Rect {
        Rect { left, top, right: left + width, bottom: top + height }
    }

    pub fn width(self) -> f64 {
        self.right - self.left
    }

    pub fn height(self) -> f64 {
        self.bottom - self.top
    }

    fn is_empty(self) -> bool {
        self.width() <= 0.0 || self.height() <= 0.0
    }

    /// The smallest one around both, but one more without an area counts nothing.
    pub fn with(self, other: Rect) -> Rect {
        if other.is_empty() { self } else { self.around_both(other) }
    }

    /// Out to whole 1/64 pixels, but not for a hair that only the arithmetic left.
    pub fn snapped(self) -> Rect {
        const HAIR: f64 = 1e-3;
        let down = |side: f64| (side * 64.0 + HAIR).floor() / 64.0;
        let up = |side: f64| (side * 64.0 - HAIR).ceil() / 64.0;
        Rect { left: down(self.left), top: down(self.top), right: up(self.right), bottom: up(self.bottom) }
    }

    /// What of it lies in the other one.
    pub fn within(self, other: Rect) -> Rect {
        Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub fn around_both(self, other: Rect) -> Rect {
        Rect {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// Larger by so much at the top, right, bottom and left.
    pub fn grown(self, [top, right, bottom, left]: [f64; 4]) -> Rect {
        Rect { left: self.left - left, top: self.top - top, right: self.right + right, bottom: self.bottom + bottom }
    }

    pub fn moved(self, x: f64, y: f64) -> Rect {
        Rect { left: self.left + x, top: self.top + y, right: self.right + x, bottom: self.bottom + y }
    }
}

/// Four rows of four. A point is a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix([[f64; 4]; 4]);

impl Matrix {
    pub const NONE: Matrix =
        Matrix([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    fn with(cells: &[(usize, usize, f64)]) -> Matrix {
        let mut out = Matrix::NONE;
        cells.iter().for_each(|(row, column, value)| out.0[*row][*column] = *value);
        out
    }

    pub fn shift(x: f64, y: f64, z: f64) -> Matrix {
        Matrix::with(&[(0, 3, x), (1, 3, y), (2, 3, z)])
    }

    fn scale(x: f64, y: f64, z: f64) -> Matrix {
        Matrix::with(&[(0, 0, x), (1, 1, y), (2, 2, z)])
    }

    fn perspective(depth: f64) -> Matrix {
        // Chromium takes nothing for closer than one pixel.
        Matrix::with(&[(3, 2, -1.0 / depth.max(1.0))])
    }

    fn turn([x, y, z]: [f64; 3], degrees: f64) -> Matrix {
        let length = (x * x + y * y + z * z).sqrt();
        if length == 0.0 {
            return Matrix::NONE;
        }
        let (x, y, z) = (x / length, y / length, z / length);
        // A quarter turn is exact, so that a rectangle stays one.
        let (sin, cos) = match degrees.rem_euclid(360.0) {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            degrees => degrees.to_radians().sin_cos(),
        };
        let rest = 1.0 - cos;
        Matrix([
            [x * x * rest + cos, x * y * rest - z * sin, x * z * rest + y * sin, 0.0],
            [y * x * rest + z * sin, y * y * rest + cos, y * z * rest - x * sin, 0.0],
            [z * x * rest - y * sin, z * y * rest + x * sin, z * z * rest + cos, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    fn skew(x: f64, y: f64) -> Matrix {
        Matrix::with(&[(0, 1, x.to_radians().tan()), (1, 0, y.to_radians().tan())])
    }

    /// First the other one, then this one.
    pub fn after(self, other: Matrix) -> Matrix {
        let cell = |row: usize, column: usize| (0..4).map(|i| self.0[row][i] * other.0[i][column]).sum();
        Matrix(std::array::from_fn(|row| std::array::from_fn(|column| cell(row, column))))
    }

    /// Around this point instead of the corner.
    pub fn around(self, x: f64, y: f64, z: f64) -> Matrix {
        Matrix::shift(x, y, z).after(self).after(Matrix::shift(-x, -y, -z))
    }

    /// What is in the box is drawn onto its plane, and only then the plane is turned.
    pub fn flat(mut self) -> Matrix {
        for i in 0..4 {
            (self.0[2][i], self.0[i][2]) = (0.0, 0.0);
        }
        self.0[2][2] = 1.0;
        self
    }

    /// What is left of it for a plane, as three rows of three.
    pub fn plane(self) -> [[f64; 3]; 3] {
        [0, 1, 3].map(|row: usize| [0, 1, 3].map(|column: usize| self.0[row][column]))
    }

    /// The rectangle around what becomes of this one.
    pub fn rect(self, rect: Rect) -> Rect {
        let point = |x: f64, y: f64| {
            // What stands behind the eye comes out upside down, as in Chromium.
            let [x, y, _, w] = self.0.map(|row| row[0] * x + row[1] * y + row[3]);
            let w = if w == 0.0 { 1e-5 } else { w };
            Rect::new(x / w, y / w, 0.0, 0.0)
        };
        point(rect.left, rect.top)
            .around_both(point(rect.right, rect.top))
            .around_both(point(rect.left, rect.bottom))
            .around_both(point(rect.right, rect.bottom))
    }
}

/// What the properties of a box of this size do to it, from its own corner. None if nothing.
pub fn of(style: &Computed, (width, height): (f32, f32)) -> Option<Matrix> {
    if !super::tree::is_transformed(style) {
        return None;
    }
    let p = &style.paint;
    let mut out = Matrix::NONE;
    if let Some(Point(x, y, z)) = &p.translate {
        out = Matrix::shift(x.exact(width), y.exact(height), *z as f64);
    }
    if let Some(Rotation(axis, degrees)) = p.rotate {
        out = out.after(Matrix::turn(axis.map(|part| part as f64), degrees as f64));
    }
    if let Some([x, y, z]) = p.scale {
        out = out.after(Matrix::scale(x as f64, y as f64, z as f64));
    }
    for step in &p.transform.0 {
        out = out.after(step_of(step, width, height));
    }
    let Point(x, y, z) = &p.transform_origin;
    Some(out.around(x.exact(width), y.exact(height), *z as f64))
}

fn step_of(step: &Transform, width: f32, height: f32) -> Matrix {
    use TransformKind::*;
    let has = |i: usize| i < step.args.len();
    let number = |i: usize| step.args.get(i).map_or(0.0, |arg| arg.exact(0.0));
    let x = |i: usize| step.args.get(i).map_or(0.0, |arg| arg.exact(width));
    let y = |i: usize| step.args.get(i).map_or(0.0, |arg| arg.exact(height));
    match step.kind {
        Matrix => self::Matrix::with(&[
            (0, 0, number(0)),
            (1, 0, number(1)),
            (0, 1, number(2)),
            (1, 1, number(3)),
            (0, 3, number(4)),
            (1, 3, number(5)),
        ]),
        Matrix3d => self::Matrix(std::array::from_fn(|row| std::array::from_fn(|column| number(column * 4 + row)))),
        Translate | Translate3d => self::Matrix::shift(x(0), y(1), number(2)),
        TranslateX => self::Matrix::shift(x(0), 0.0, 0.0),
        TranslateY => self::Matrix::shift(0.0, y(0), 0.0),
        TranslateZ => self::Matrix::shift(0.0, 0.0, number(0)),
        Scale => self::Matrix::scale(number(0), number(if has(1) { 1 } else { 0 }), 1.0),
        ScaleX => self::Matrix::scale(number(0), 1.0, 1.0),
        ScaleY => self::Matrix::scale(1.0, number(0), 1.0),
        ScaleZ => self::Matrix::scale(1.0, 1.0, number(0)),
        Scale3d => self::Matrix::scale(number(0), number(1), number(2)),
        Rotate | RotateZ => self::Matrix::turn([0.0, 0.0, 1.0], number(0)),
        RotateX => self::Matrix::turn([1.0, 0.0, 0.0], number(0)),
        RotateY => self::Matrix::turn([0.0, 1.0, 0.0], number(0)),
        Rotate3d => self::Matrix::turn([number(0), number(1), number(2)], number(3)),
        Skew => self::Matrix::skew(number(0), number(1)),
        SkewX => self::Matrix::skew(number(0), 0.0),
        SkewY => self::Matrix::skew(0.0, number(0)),
        Perspective => self::Matrix::perspective(number(0)),
    }
}

/// How a box of this size shows the depth of the boxes in it, from its own corner. None if it does not.
pub fn depth(style: &Computed, (width, height): (f32, f32)) -> Option<Matrix> {
    let (Px(px), Point(x, y, _)) = (style.paint.perspective?, &style.paint.perspective_origin);
    Some(Matrix::perspective(px as f64).around(x.exact(width), y.exact(height), 0.0))
}
