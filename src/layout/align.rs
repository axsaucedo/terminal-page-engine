//! What flexboxes and grids share: free space between lines or tracks, and boxes that stand on a common baseline.

use super::Layout;
use super::geometry::Flow;
use super::lines::is_middled;
use super::position::Edge;
use crate::style::properties::{Align, AlignWord, Computed, WritingMode};
use crate::style::values::snap;

/// So much of a length falls to the first of several equal parts. The ends of the parts are rounded and not the parts, so nothing is left over.
pub fn share(length: f32, first: usize, parts: usize) -> f32 {
    ((length as f64 * 64.0 * first as f64 / parts as f64).round() / 64.0) as f32
}

/// Where an edge is on a line of this length. The middle is rounded towards the start, which is the other end of a line that is flipped.
pub fn along(edge: Edge, length: f32, is_flipped: bool) -> f32 {
    if is_flipped { length - edge.flipped(true).along(length) } else { edge.along(length) }
}

/// How far each of several things in a row moves from its place, if this much is free behind them. The edge says where a word puts them all; the
/// words that share out the space, and those that say nothing, have none. A row that is flipped runs in reverse, and is rounded from its other end.
pub fn spread(
    align: Align,
    free: f32,
    count: usize,
    is_flipped: bool,
    edge: impl Fn(AlignWord) -> Option<Edge>,
) -> Vec<f32> {
    use AlignWord::*;
    let start = edge(Start).unwrap_or_default();
    let shared = |first: f32, parts: usize| {
        let from_start = |i: usize| first + share(free, i, parts);
        (0..count).map(|i| if is_flipped { free - from_start(count - 1 - i) } else { from_start(i) }).collect()
    };
    let all = |edge: Edge| vec![along(edge, free, is_flipped); count];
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
/// box. Lines that stack along the axis give one, and any other box stands on its edge.
pub fn baseline(layout: &Layout, own: Flow, style: &Computed, is_inline: bool, is_last: bool) -> (bool, f32) {
    let around = Flow::of(style);
    let is_along = own.is_across(around) == is_inline;
    let far = if is_inline { around.far().inline } else { around.far().block };
    let (size, from_start, is_against) = if is_along {
        let size = layout.size.block;
        let line = layout.baselines[is_last as usize].unwrap_or(edge_line(style, own.mode, size));
        // Chromium turns this round for lines that run upwards.
        let is_against = (own.far().block != far) != (around.mode == WritingMode::SidewaysLr);
        // Across a row only lines of the same mode share a baseline.
        (size, line, if is_inline { is_against } else { own.mode != around.mode })
    } else {
        let size = layout.size.inline;
        // Such a box is seen as if its lines ran across the axis and stood on the side that the letters of the box around it have below them.
        match around.mode {
            WritingMode::HorizontalTb if is_inline => (size, if far { size } else { 0.0 }, false),
            mode => (
                size,
                edge_line(style, if is_inline { WritingMode::HorizontalTb } else { mode }, size),
                is_inline && (mode == WritingMode::SidewaysLr) != far,
            ),
        }
    };
    (is_against != is_last, if is_last { size - from_start } else { from_start })
}

/// The baseline of a box without lines, from the side where lines would start. It is the edge under them, or the middle in a box whose letters may
/// stand upright.
pub fn edge_line(around: &Computed, mode: WritingMode, size: f32) -> f32 {
    match mode {
        _ if is_middled(around) => snap(size as f64 / 2.0),
        WritingMode::VerticalLr => 0.0,
        _ => size,
    }
}
