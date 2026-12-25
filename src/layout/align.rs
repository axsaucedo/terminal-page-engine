//! What flexboxes and grids share: free space between lines or tracks, and boxes that stand on a common baseline.

use super::Layout;
use super::geometry::Flow;
use super::position::Edge;
use crate::style::properties::{Align, AlignWord, WritingMode};
use crate::style::values::snap;

/// So much of a length falls to the first of several equal parts. The ends of the parts are rounded and not the parts, so nothing is left over.
pub fn share(length: f32, first: usize, parts: usize) -> f32 {
    ((length as f64 * 64.0 * first as f64 / parts as f64).round() / 64.0) as f32
}

/// How far each of several things in a row moves from its place, if this much is free behind them. The edge says where a word puts them all; the
/// words that share out the space, and those that say nothing, have none.
pub fn spread(align: Align, free: f32, count: usize, edge: impl Fn(AlignWord) -> Option<Edge>) -> Vec<f32> {
    use AlignWord::*;
    let start = edge(Start).unwrap_or_default();
    let shared = |first: f32, parts: usize| (0..count).map(|i| first + share(free, i, parts)).collect();
    let all = |edge: Edge| vec![edge.along(free); count];
    match align.word {
        SpaceBetween if free > 0.0 && count > 1 => shared(0.0, count - 1),
        SpaceAround if free > 0.0 && count > 0 => shared(snap(free as f64 / (2 * count) as f64), count),
        SpaceEvenly if free > 0.0 => shared(snap(free as f64 / (count + 1) as f64), count + 1),
        // Without room these two are centred, but never past the start.
        SpaceAround | SpaceEvenly => all(start),
        word => match edge(word) {
            Some(_) if free < 0.0 && align.is_safe == Some(true) => all(start),
            edge => all(edge.unwrap_or_default()),
        },
    }
}

/// Boxes that share a baseline, in two groups: those that keep to the start of their line and those that keep to its end. Each has the most that is
/// before the baseline and the most behind it, seen from its own side.
#[derive(Clone, Copy, Debug, Default)]
pub struct Baselines([Option<(f32, f32)>; 2]);

impl Baselines {
    pub fn add(&mut self, is_at_end: bool, before: f32, behind: f32) {
        let group = &mut self.0[is_at_end as usize];
        let (a, b) = group.unwrap_or((before, behind));
        *group = Some((a.max(before), b.max(behind)));
    }

    /// The room that the groups need.
    pub fn size(&self) -> f32 {
        self.0.iter().flatten().map(|(before, behind)| before + behind).fold(0.0, f32::max)
    }

    pub fn before(&self, is_at_end: bool) -> f32 {
        self.0[is_at_end as usize].map_or(0.0, |(before, _)| before)
    }
}

/// The baseline of a box along one axis of the box around it: whether it is measured from the end of that axis, and how far it is from that edge of the
/// box. Lines that run across the axis give one, and any other box stands on its edge.
pub fn baseline(layout: &Layout, own: Flow, around: Flow, is_inline: bool, is_last: bool) -> (bool, f32) {
    // Whether the lines of the box stack along the axis.
    let is_along = own.is_across(around) == is_inline;
    let is_axis_vertical = around.is_vertical() == is_inline;
    let mode = match () {
        _ if is_along => own.mode,
        _ if is_axis_vertical => WritingMode::HorizontalTb,
        _ if around.is_vertical() => around.mode,
        _ => WritingMode::VerticalLr,
    };
    let lines = Flow { mode, is_rtl: false };
    let size = if is_along { layout.size.block } else { layout.size.inline };
    let from_start = layout.baselines[is_last as usize].filter(|_| is_along).unwrap_or(edge_line(mode, size));
    let far = around.far();
    let is_against = lines.far().block != if is_inline { far.inline } else { far.block };
    (is_against != is_last, if is_last { size - from_start } else { from_start })
}

/// The baseline of a box without lines is the edge under them, which is where the lines start if they stack from left to right.
pub fn edge_line(mode: WritingMode, size: f32) -> f32 {
    if mode == WritingMode::VerticalLr { 0.0 } else { size }
}
