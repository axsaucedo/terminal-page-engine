//! Drawings in SVG are not painted yet: each of these leaves its place empty.
use super::brush::Brush;
use super::image::Picture;
use super::raster::Path;
use crate::layout::transform::Rect;
use crate::parse::tree::{NodeId, Tree};
use crate::style::Styles;
pub fn draw(_: &Tree, _: &Styles, _: NodeId, _: &mut Brush, _: Rect, _: bool) {}
pub fn path(_: &str) -> Path { Path::default() }
pub fn clip_shape(_: &Tree, _: &str, _: Rect) -> Option<Path> { None }
pub fn picture(_: &[u8], _: (usize, usize), _: (f64, f64)) -> Option<Picture> { None }
