//! Grids, after CSS Grid Layout 2 without subgrid. In `Axes` the columns stand in the place of inline and the rows in that of block, in the directions
//! of the grid itself.

use super::align::{self, Baselines};
use super::block::Content;
use super::geometry::{Axes, Flow, Sides};
use super::position::{Edge, Waiting, edge, moved};
use super::sizes::asked;
use super::tree::{BoxId, Kind, is_away};
use super::{Available, Inner, Layout, Placed, Space, Work, scrolls};
use crate::style::properties::{
    Align, AlignWord, Areas, Auto, Breadth, Computed, Gap, GridLine, Size, Times, Track as Asked, TrackItem, Tracks,
    WritingMode,
};
use crate::style::values::{Length, snap};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// No line is further than this from the first one, and no item spans more tracks.
const MOST_TRACKS: i32 = 10_000;

/// The least that a track can be.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Least {
    Length(f32),
    Auto,
    MinContent,
    MaxContent,
}

/// The most that a track can be.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Most {
    Length(f32),
    Auto,
    MinContent,
    MaxContent,
    /// As large as its content, up to this length.
    Fit(f32),
    Share(f32),
}

#[derive(Clone, Copy, Debug)]
struct Track {
    least: Least,
    most: Most,
    size: f32,
    /// How far it grows before the space goes to others.
    limit: f32,
    /// Whether that limit gives way to the widest content.
    is_open: bool,
    /// A track of auto-fit without items. It has no size, and no gap beside it.
    is_gone: bool,
    /// The tracks that one definition makes between two edges of items count as one in Chromium. This is where the first of them stands.
    set: usize,
}

/// Which size of an item its tracks have to hold.
#[derive(Clone, Copy, PartialEq)]
enum Need {
    Least,
    MinContent,
    MaxContent,
}

/// The lines of the template along one axis. The first has the number 0, and there are lines before it and after the last.
struct Lines<'a> {
    template: Vec<&'a Asked>,
    /// Those that a repeat with auto-fit made.
    fitted: Range<usize>,
    /// How many tracks the template and the areas make.
    count: i32,
    names: HashMap<Rc<str>, Vec<i32>>,
    auto: &'a [Asked],
}

struct Item {
    id: BoxId,
    own: Flow,
    is_across: bool,
    /// The tracks that it stands in, by their numbers in the whole grid.
    area: Axes<Range<usize>>,
    align: Axes<Align>,
    /// Margins that are auto, in the directions of the grid.
    auto: Sides<bool>,
    /// Whether it fills its area, and whether it would if it had no ratio.
    stretch: Axes<bool>,
    fills: Axes<bool>,
    /// The room it leaves so that its baseline stands on that of its neighbours, and whether that is at its end.
    shim: Axes<Option<f32>>,
    /// Where its baseline along the lines was when that room was found.
    measured: f32,
    is_at_end: Axes<bool>,
}

/// One axis of the grid once its tracks have their sizes.
struct Line {
    tracks: Vec<Track>,
    /// Where each track starts and ends.
    ends: Vec<(f32, f32)>,
}

struct Grid<'a> {
    style: &'a Computed,
    flow: Flow,
    lines: Axes<Lines<'a>>,
    /// How many tracks stand before the first line of the template.
    before: Axes<i32>,
    tracks: Axes<Vec<Track>>,
    items: Vec<Item>,
}

/// What one axis is sized for.
#[derive(Clone, Copy)]
struct Room {
    available: Available,
    /// What percentages are of.
    basis: Option<f32>,
    /// The least and the most that the grid can be, where the size is not known.
    limits: (f32, f32),
    gap: f32,
}

impl<'a> Lines<'a> {
    /// The room is what tells how often a repeat fills it: the size or else the most, and the least.
    fn of(
        tracks: &'a Tracks,
        auto: &'a [Asked],
        areas: &Areas,
        is_inline: bool,
        room: (Option<f32>, f32),
        basis: Option<f32>,
        gap: f32,
    ) -> Self {
        let mut out = Lines { template: Vec::new(), fitted: 0..0, count: 0, names: HashMap::new(), auto };
        if !tracks.is_subgrid {
            let times = repeats(tracks, room, basis, gap);
            for item in &tracks.items {
                match item {
                    TrackItem::Repeat(count, inner) => {
                        let first = out.template.len();
                        let count = if let Times::Count(count) = count { *count as usize } else { times };
                        for _ in 0..count {
                            inner.iter().for_each(|item| out.add(item));
                        }
                        if let TrackItem::Repeat(Times::Fit, _) = item {
                            out.fitted = first..out.template.len();
                        }
                    }
                    item => out.add(item),
                }
            }
        }
        out.count = out.template.len() as i32;
        let columns = areas.0.first().map_or(0, Vec::len);
        out.count = out.count.max(if is_inline { columns } else { areas.0.len() } as i32);
        let mut found: HashMap<&Rc<str>, (i32, i32)> = HashMap::new();
        for (y, row) in areas.0.iter().enumerate() {
            for (x, name) in row.iter().enumerate() {
                let at = if is_inline { x } else { y } as i32;
                if let Some(name) = name {
                    let (start, end) = found.entry(name).or_insert((at, at + 1));
                    (*start, *end) = ((*start).min(at), (*end).max(at + 1));
                }
            }
        }
        for (name, (start, end)) in found {
            out.names.entry(format!("{name}-start").into()).or_default().push(start);
            out.names.entry(format!("{name}-end").into()).or_default().push(end);
        }
        for lines in out.names.values_mut() {
            lines.sort();
            lines.dedup();
        }
        out
    }

    fn add(&mut self, item: &'a TrackItem) {
        match item {
            TrackItem::Track(track) => {
                if self.template.len() < MOST_TRACKS as usize {
                    self.template.push(track)
                }
            }
            TrackItem::Names(names) => {
                let at = self.template.len() as i32;
                names.iter().for_each(|name| self.names.entry(name.clone()).or_default().push(at));
            }
            TrackItem::Repeat(..) => {}
        }
    }

    /// The track with this number, which can be one before the first of the template.
    fn track(&self, at: i32) -> &'a Asked {
        let (known, count) = (self.template.len() as i32, self.auto.len() as i32);
        match at {
            0.. if at < known => self.template[at as usize],
            0.. => &self.auto[((at - known) % count) as usize],
            _ => &self.auto[at.rem_euclid(count) as usize],
        }
    }

    /// The line that a value means by itself. None for auto and a span.
    fn line(&self, line: &GridLine, is_end: bool) -> Option<i32> {
        if line.is_span || line.number.is_none() && line.name.is_none() {
            return None;
        }
        let number = line.number.map(|number| number.clamp(-MOST_TRACKS, MOST_TRACKS));
        let Some(name) = &line.name else {
            return number.map(|number| if number > 0 { number - 1 } else { self.count + 1 + number });
        };
        if number.is_none()
            && let Some(lines) = self.names.get(&*format!("{name}-{}", if is_end { "end" } else { "start" }))
        {
            return Some(lines[0]);
        }
        let number = number.unwrap_or(1);
        let lines = self.names.get(name).map_or(&[][..], |lines| lines);
        let count = lines.len() as i32;
        // All lines outside of the template have every name.
        Some(match number {
            1.. if number <= count => lines[number as usize - 1],
            1.. => self.count + number - count,
            _ if -number <= count => lines[(count + number) as usize],
            _ => number + count,
        })
    }

    /// The other line of an item that spans up to it from this one.
    fn spanned(&self, from: i32, span: &GridLine, is_back: bool) -> i32 {
        let number = span_of(span);
        let Some(name) = &span.name else { return if is_back { from - number } else { from + number } };
        let lines = self.names.get(name).map_or(&[][..], |lines| lines);
        if is_back {
            let mut found = lines.iter().rev().filter(|line| **line < from);
            let count = found.clone().count() as i32;
            found.nth(number as usize - 1).copied().unwrap_or(from.min(0) - (number - count))
        } else {
            let mut found = lines.iter().filter(|line| **line > from);
            let count = found.clone().count() as i32;
            found.nth(number as usize - 1).copied().unwrap_or(from.max(self.count) + number - count)
        }
    }

    /// Where an item stands, or how many tracks it spans if it can stand anywhere.
    fn place(&self, start: &GridLine, end: &GridLine) -> Result<Range<i32>, i32> {
        let (first, last) = match (self.line(start, false), self.line(end, true)) {
            (Some(first), Some(last)) if first == last => (first, first + 1),
            (Some(first), Some(last)) => (first.min(last), first.max(last)),
            (Some(first), None) => (first, if end.is_span { self.spanned(first, end, false) } else { first + 1 }),
            (None, Some(last)) => (if start.is_span { self.spanned(last, start, true) } else { last - 1 }, last),
            (None, None) => {
                // A name says nothing without a line to count from.
                let span = if start.is_span { start } else { end };
                return Err(if span.is_span && span.name.is_none() { span_of(span) } else { 1 });
            }
        };
        let first = first.clamp(-MOST_TRACKS, MOST_TRACKS - 1);
        Ok(first..last.clamp(first + 1, MOST_TRACKS))
    }
}

fn span_of(line: &GridLine) -> i32 {
    line.number.unwrap_or(1).clamp(1, MOST_TRACKS)
}

/// How often the repeat of auto-fill or auto-fit is there.
fn repeats(tracks: &Tracks, (most, least): (Option<f32>, f32), basis: Option<f32>, gap: f32) -> usize {
    let length = |breadth: &Breadth| match breadth {
        Breadth::Length(Length::Px(px)) => Some(snap(*px as f64)),
        Breadth::Length(length) => basis.map(|basis| length.resolve(basis)),
        _ => None,
    };
    // How long the tracks in a list are, and how many.
    let measure = |items: &[TrackItem]| {
        items.iter().fold((0.0f64, 0usize), |(sum, count), item| {
            let TrackItem::Track(track) = item else { return (sum, count) };
            let size = match track {
                Asked::Is(size) => length(size),
                Asked::MinMax(least, most) => match (length(least), length(most)) {
                    (Some(least), Some(most)) => Some(least.max(most)),
                    (least, most) => most.or(least),
                },
                Asked::FitContent(_) => None,
            };
            (sum + size.unwrap_or(0.0).max(0.0) as f64, count + 1)
        })
    };
    let (mut others, mut each) = ((0.0, 0), None);
    for item in &tracks.items {
        let (length, count) = match item {
            TrackItem::Repeat(Times::Count(times), inner) => {
                let (length, count) = measure(inner);
                (length * *times as f64, count * *times as usize)
            }
            TrackItem::Repeat(_, inner) => {
                each = Some(measure(inner));
                continue;
            }
            item => measure(std::slice::from_ref(item)),
        };
        others = (others.0 + length, others.1 + count);
    }
    let Some((length, count)) = each else { return 0 };
    // Each round adds its tracks and as many gaps, and there is one gap less than tracks.
    let step = (length + gap as f64 * count as f64).max(1.0);
    let rest = others.0 + gap as f64 * (others.1 as f64 - 1.0);
    let times = match most {
        Some(most) => ((most as f64 - rest) / step).floor(),
        None if least > 0.0 => ((least as f64 - rest) / step).ceil(),
        None => 1.0,
    };
    (times.max(1.0) as usize).min(MOST_TRACKS as usize / count.max(1))
}

/// Which tracks are taken, row by row, or column by column in a grid that fills its columns first. Major is the axis of these, minor the one along them.
#[derive(Default)]
struct Taken(HashMap<i32, Vec<Range<i32>>>);

impl Taken {
    fn add(&mut self, major: &Range<i32>, minor: &Range<i32>) {
        major.clone().for_each(|at| self.0.entry(at).or_default().push(minor.clone()));
    }

    /// The end of something that stands in the way, if there is any.
    fn clash(&self, major: &Range<i32>, minor: &Range<i32>) -> Option<i32> {
        let rows = major.clone().filter_map(|at| self.0.get(&at));
        rows.flatten().filter(|taken| taken.start < minor.end && minor.start < taken.end).map(|taken| taken.end).max()
    }

    /// The first place in these tracks from this one on.
    fn free(&self, major: &Range<i32>, mut from: i32, span: i32) -> i32 {
        while let Some(end) = self.clash(major, &(from..from + span)) {
            from = end;
        }
        from
    }
}

/// Gives every item its place. The sizes of the template come along, because items can stand outside of it.
fn place_items(
    asked: &[Axes<Result<Range<i32>, i32>>],
    counts: Axes<i32>,
    is_column: bool,
    is_dense: bool,
) -> Vec<Axes<Range<i32>>> {
    // Major comes first from here on, as the inline part.
    let asked: Vec<_> = asked.iter().map(|item| item.clone().turned(!is_column)).collect();
    let counts = counts.turned(!is_column);
    let mut taken = Taken::default();
    let mut out: Vec<Option<(Range<i32>, Range<i32>)>> = vec![None; asked.len()];
    for (item, out) in asked.iter().zip(&mut out) {
        if let (Ok(major), Ok(minor)) = (&item.inline, &item.block) {
            taken.add(major, minor);
            *out = Some((major.clone(), minor.clone()));
        }
    }
    let known = |of: fn(&Axes<Result<Range<i32>, i32>>) -> &Result<Range<i32>, i32>| {
        asked.iter().filter_map(move |item| of(item).as_ref().ok())
    };
    let first_minor = known(|item| &item.block).map(|range| range.start).min().unwrap_or(0).min(0);
    let first_major = known(|item| &item.inline).map(|range| range.start).min().unwrap_or(0).min(0);
    // Those that say their row but not their column.
    let mut cursors: HashMap<i32, i32> = HashMap::new();
    for (item, out) in asked.iter().zip(&mut out) {
        if let (Ok(major), Err(span)) = (&item.inline, &item.block) {
            let from = if is_dense { first_minor } else { *cursors.get(&major.start).unwrap_or(&first_minor) };
            let at = taken.free(major, from, *span);
            cursors.insert(major.start, at + span);
            taken.add(major, &(at..at + span));
            *out = Some((major.clone(), at..at + span));
        }
    }
    let end = known(|item| &item.block).map(|range| range.end).max().unwrap_or(0);
    let end = end.max(counts.block);
    let end = out.iter().flatten().map(|(_, minor)| minor.end).fold(end, i32::max);
    let spans = asked.iter().filter_map(|item| item.block.as_ref().err().copied());
    let last_minor = spans.fold(end, |end, span| end.max(first_minor + span));
    let (mut major_at, mut minor_at) = (first_major, first_minor);
    for (item, out) in asked.iter().zip(&mut out) {
        let Err(major_span) = item.inline else { continue };
        if is_dense {
            (major_at, minor_at) = (first_major, first_minor);
        }
        let tracks = |at: i32| at..at + major_span;
        let minor = match &item.block {
            Ok(minor) => {
                major_at += (minor.start < minor_at) as i32;
                while taken.clash(&tracks(major_at), minor).is_some() {
                    major_at += 1;
                }
                minor.clone()
            }
            Err(span) => loop {
                let at = taken.free(&tracks(major_at), minor_at, *span);
                if at + span <= last_minor {
                    break at..at + span;
                }
                (major_at, minor_at) = (major_at + 1, first_minor);
            },
        };
        minor_at = minor.start;
        taken.add(&tracks(major_at), &minor);
        *out = Some((tracks(major_at), minor));
    }
    out.into_iter().flatten().map(|(major, minor)| Axes::new(major, minor).turned(!is_column)).collect()
}

impl Track {
    fn of(track: &Asked, basis: Option<f32>, is_gone: bool, set: usize) -> Track {
        // A part of what is not known is as good as auto.
        let length = |length: &Length| {
            match length {
                Length::Px(px) => Some(snap(*px as f64)),
                length => basis.map(|basis| length.resolve(basis)),
            }
            .map(|length| length.max(0.0))
        };
        let least = |breadth: &Breadth| match breadth {
            Breadth::MinContent => Least::MinContent,
            Breadth::MaxContent => Least::MaxContent,
            Breadth::Length(size) => length(size).map_or(Least::Auto, Least::Length),
            Breadth::Auto | Breadth::Fr(_) => Least::Auto,
        };
        let most = |breadth: &Breadth| match breadth {
            Breadth::MinContent => Most::MinContent,
            Breadth::MaxContent => Most::MaxContent,
            Breadth::Length(size) => length(size).map_or(Most::Auto, Most::Length),
            Breadth::Auto => Most::Auto,
            Breadth::Fr(share) => Most::Share(*share),
        };
        let (least, most) = match track {
            _ if is_gone => (Least::Length(0.0), Most::Length(0.0)),
            Asked::Is(size) => (least(size), most(size)),
            Asked::MinMax(a, b) => (least(a), most(b)),
            Asked::FitContent(size) => (Least::Auto, length(size).map_or(Most::MaxContent, Most::Fit)),
        };
        Track { least, most, size: 0.0, limit: 0.0, is_open: false, is_gone, set }
    }

    fn share(&self) -> Option<f32> {
        if let Most::Share(share) = self.most { Some(share) } else { None }
    }
}

fn floor(length: f64) -> f32 {
    ((length * 64.0).floor() / 64.0) as f32
}

/// Shares out a length among parts, none of them over its room. Those with the least room come first, and each takes the same part of what is left,
/// cut to 1/64 pixels. Gives back what nobody has room for.
fn fill(mut length: f32, rooms: &[(usize, f32)], mut give: impl FnMut(usize, f32)) -> f32 {
    let mut order: Vec<&(usize, f32)> = rooms.iter().collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (i, (at, room)) in order.iter().enumerate() {
        let part = floor(length as f64 / (order.len() - i) as f64).min(*room);
        give(*at, part);
        length -= part;
    }
    length
}

/// Shares out a length by weight. What is cut off one part goes to the next.
fn by_weight(length: f64, weights: impl Iterator<Item = f64>) -> Vec<f32> {
    let mut rest = 0.0;
    let part = |weight: f64| {
        // The sum is rounded as Chromium rounds it, so that 1.9 times 55 is not cut off below 104.5.
        let wanted = (length * weight) as f32 as f64 * 64.0 + rest;
        rest = wanted - wanted.floor();
        (wanted.floor() / 64.0) as f32
    };
    weights.map(part).collect()
}

/// The size of tracks beside each other, with the gaps between them.
fn length_of(tracks: &[Track], gap: f32) -> f32 {
    let shown = tracks.iter().filter(|track| !track.is_gone).count();
    tracks.iter().map(|track| track.size).sum::<f32>() + gaps(shown, gap)
}

/// The same before they are sized, if all of them are lengths.
fn firm_length(tracks: &[Track], gap: f32) -> Option<f32> {
    let size = |track: &Track| if let Most::Length(size) = track.most { Some(size) } else { None };
    let sizes: Option<f32> = tracks.iter().map(size).sum();
    sizes.map(|sizes| sizes + gaps(tracks.iter().filter(|track| !track.is_gone).count(), gap))
}

fn gaps(count: usize, gap: f32) -> f32 {
    gap * count.saturating_sub(1) as f32
}

/// How much 1fr is if these tracks fill a length.
fn share_in(tracks: &[Track], gap: f32, length: f32) -> f64 {
    let shown = tracks.iter().filter(|track| !track.is_gone).count();
    let mut is_firm = vec![false; tracks.len()];
    loop {
        // The shares are summed with single precision, as in Chromium, so that 984 for 2fr and 0.4fr makes a little less than 820.
        let (mut left, mut shares) = ((length - gaps(shown, gap)) as f64, 0.0f32);
        for (track, is_firm) in tracks.iter().zip(&is_firm) {
            match track.share() {
                Some(share) if !is_firm => shares += share,
                _ => left -= track.size as f64,
            }
        }
        let one = left.max(0.0) / shares.max(1.0) as f64;
        let mut is_done = true;
        for (track, is_firm) in tracks.iter().zip(&mut is_firm) {
            if !*is_firm && track.share().is_some_and(|share| share as f64 * one < track.size as f64) {
                (*is_firm, is_done) = (true, false);
            }
        }
        if is_done {
            return one;
        }
    }
}

impl Item {
    /// Whether Chromium takes the margin of the other side where this item stands on a shared baseline: along text that runs upwards, and beside
    /// lines of another mode that stack the same way.
    fn is_turned(&self, grid: &Grid, is_inline: bool) -> bool {
        if is_inline {
            return grid.flow.mode == WritingMode::SidewaysLr;
        }
        !self.is_across && self.own.mode != grid.flow.mode && self.own.far().block == grid.flow.far().block
    }
}

/// Whether a size hangs on the area, and so is as good as auto as long as that is not known.
fn is_of_area(size: &Size) -> bool {
    matches!(size, Size::Auto | Size::Stretch | Size::FitContent | Size::Length(Length::Percent(_) | Length::Calc(_)))
}

impl Line {
    /// Puts the tracks where the content is aligned to.
    fn of(
        tracks: &[Track],
        gap: f32,
        room: f32,
        align: Align,
        is_twice: bool,
        edge: impl Fn(AlignWord) -> Option<Edge>,
    ) -> Line {
        use AlignWord::*;
        let shown = tracks.iter().filter(|track| !track.is_gone).count();
        let length = length_of(tracks, gap);
        let shared = |free: f32| {
            let part = |parts: usize| floor(free as f64 / parts as f64);
            match align.word {
                SpaceBetween if free > 0.0 && shown > 1 => (0.0, part(shown - 1)),
                SpaceAround if free > 0.0 && shown > 0 => (part(shown * 2), part(shown)),
                SpaceEvenly if free > 0.0 => (part(shown + 1), part(shown + 1)),
                SpaceBetween | SpaceAround | SpaceEvenly => (0.0, 0.0),
                _ if free < 0.0 && align.is_safe == Some(true) => (0.0, 0.0),
                word => (edge(word).unwrap_or_default().along(free), 0.0),
            }
        };
        let free = room - length;
        let (mut start, mut more) = shared(free);
        if is_twice && more > 0.0 {
            // What stands between the tracks by now counts as taken, and is kept.
            let (again, rest) = shared(free - gaps(shown, more));
            (start, more) = (again, more + rest);
        }
        let (mut at, mut is_first) = (start, true);
        let mut ends = Vec::with_capacity(tracks.len());
        for track in tracks {
            if !track.is_gone && !std::mem::take(&mut is_first) {
                at += gap + more;
            }
            ends.push((at, at + track.size));
            at += track.size;
        }
        Line { tracks: tracks.to_vec(), ends }
    }

    /// Where these tracks start, and how long they are.
    fn span(&self, range: &Range<usize>) -> (f32, f32) {
        let shown = range.clone().find(|at| !self.tracks[*at].is_gone).unwrap_or(range.start);
        let start = self.ends[shown].0;
        (start, self.ends[range.end - 1].1 - start)
    }
}

impl<'a> Work<'a> {
    pub fn lay_grid(&mut self, id: BoxId, inner: &Inner) -> Content {
        let boxes = self.boxes;
        let style = &*boxes.boxes[id].style;
        let columns = Room {
            available: Available::Length(inner.inline),
            basis: Some(inner.inline),
            limits: (0.0, f32::INFINITY),
            gap: gap(&style.flex.column_gap, Some(inner.inline)),
        };
        let rows = self.rows_room(style, inner);
        let mut grid = self.grid_of(id, inner.flow, &columns, &rows, None);
        let (columns, rows, height, length) = {
            let (across, down, length) = self.size_grid(&mut grid, &columns, &rows);
            // The height of a ratio gives way to the content.
            let grown = inner.block.map(|block| if inner.grows && self.has_ratio(id) { block.max(length.min(rows.limits.1)) } else { block });
            let height = grown.unwrap_or(length.min(rows.limits.1).max(rows.limits.0));
            // Rows that are a part of the height count by their content first, and then the height is known.
            let is_part = |track: &Asked| match track {
                Asked::Is(size) => is_percentage(size),
                Asked::MinMax(least, most) => is_percentage(least) || is_percentage(most),
                Asked::FitContent(size) => !matches!(size, Length::Px(_)),
            };
            let lines = &grid.lines.block;
            let has_parts = (0..down.len() as i32).any(|at| is_part(lines.track(at - grid.before.block)));
            let has_part_gap = matches!(style.flex.row_gap.0, Some(Length::Percent(_) | Length::Calc(_)));
            // Shares of less than a whole take only that much of what is left.
            let shares: f32 = down.iter().filter_map(Track::share).sum();
            let is_short = inner.block.is_none() && shares > 0.0 && shares < 1.0;
            if (rows.basis.is_none() || grown != inner.block) && (has_parts || has_part_gap || is_short) {
                let known = Room {
                    available: Available::Length(height),
                    basis: Some(height),
                    limits: rows.limits,
                    gap: gap(&style.flex.row_gap, Some(height)),
                };
                grid.tracks.block = grid.tracks_of(false, Some(height));
                let widths = grid.areas(true, &across, &columns);
                let down = self.size_tracks(&mut grid, false, &known, &widths);
                ((across, columns.gap), (down, known.gap), height, length)
            } else {
                ((across, columns.gap), (down, rows.gap), height, length)
            }
        };
        let across = grid.line(true, &columns.0, columns.1, inner.inline, false);
        // Chromium shares out the room twice where the content can count more than the ratio.
        let least = asked(style).block[1];
        // A gap that hangs on the height makes it do all of it again, and then the room is shared out once.
        let is_part = matches!(grid.style.flex.row_gap.0, Some(Length::Percent(_) | Length::Calc(_)));
        let is_twice = self.has_ratio(id)
            && !is_part
            && *least == Size::Auto
            && !grid.items.iter().any(|item| {
                item.is_across || self.has_ratio_within(item.id) && firm_length(&grid.tracks.block[item.area.block.clone()], 0.0).is_none()
            });
        let down = grid.line(false, &rows.0, rows.1, height, is_twice);
        // With a height the room between the lines counts as content.
        let spread = down.ends.first().zip(down.ends.last()).filter(|_| inner.block.is_some() && !self.has_ratio(id)).map_or(length, |(first, last)| last.1 - first.0);
        let mut out = Content { block: spread.max(length), rise: Some(0.0), ..Content::default() };
        let lines = Axes::new(across, down);
        let widths: Vec<_> = grid.items.iter().map(|item| Some(lines.inline.span(&item.area.inline).1)).collect();
        let heights: Vec<_> = grid.items.iter().map(|item| Some(lines.block.span(&item.area.block).1)).collect();
        self.share_baselines(&mut grid, true, &widths, &heights);
        self.share_baselines(&mut grid, false, &heights, &widths);
        self.place_grid(id, &grid, &lines, inner, height, &mut out);
        out
    }

    /// Whether rows repeat to fill the height. How often is only known with the height.
    pub fn has_filled_rows(&self, id: BoxId) -> bool {
        let is_open = |row: &TrackItem| matches!(row, TrackItem::Repeat(Times::Fill | Times::Fit, _));
        self.boxes.boxes[id].kind == Kind::Grid && self.style(id).flex.grid_template_rows.items.iter().any(is_open)
    }

    fn rows_room(&self, style: &Computed, inner: &Inner) -> Room {
        Room {
            available: inner.block.map_or(Available::Max, Available::Length),
            basis: inner.basis.filter(|_| inner.block.is_some()),
            limits: (inner.least, inner.most.unwrap_or(f32::INFINITY)),
            gap: gap(&style.flex.row_gap, inner.basis.filter(|_| inner.block.is_some())),
        }
    }

    /// The width of the content that a grid asks for. The sizes are those that the style gives, without borders: its own or its most, and its least.
    pub fn width_of_grid(&mut self, id: BoxId, inner: &Inner, sizes: (Option<f32>, f32), is_widest: bool) -> f32 {
        let boxes = self.boxes;
        let style = &*boxes.boxes[id].style;
        let columns = Room {
            available: if is_widest { Available::Max } else { Available::Min },
            basis: None,
            limits: (0.0, f32::INFINITY),
            gap: gap(&style.flex.column_gap, None),
        };
        let rows = self.rows_room(style, inner);
        let mut grid = self.grid_of(id, inner.flow, &columns, &rows, Some(sizes));
        let (across, ..) = self.size_grid(&mut grid, &columns, &rows);
        length_of(&across, columns.gap)
    }

    /// The items in their places. The widths are what repeated columns fill where the room is not known.
    fn grid_of(
        &self,
        id: BoxId,
        flow: Flow,
        columns: &Room,
        rows: &Room,
        widths: Option<(Option<f32>, f32)>,
    ) -> Grid<'a> {
        let boxed = &self.boxes.boxes[id];
        let style = &*boxed.style;
        let f = &style.flex;
        let room = |room: &Room| match room.available {
            Available::Length(length) => (Some(length), 0.0),
            _ => (Some(room.limits.1.max(room.limits.0)).filter(|most| most.is_finite()), room.limits.0),
        };
        let areas = &f.grid_template_areas;
        // A height that a column of a flexbox gives is none that rows repeat to fill, as long as percentages are of nothing known.
        // Only a least height of its own still counts, and not the one that was given.
        let own = if let Size::Length(Length::Px(least)) = asked(style).block[1] { snap(*least as f64) } else if is_of_area(asked(style).block[1]) && *asked(style).block[1] != Size::Auto { rows.limits.0 } else { 0.0 };
        let loose = Room { available: Available::Max, limits: (rows.limits.0.min(own), rows.limits.1), ..*rows };
        let (across, down) = (widths.unwrap_or(room(columns)), room(if rows.basis.is_none() && !self.has_ratio(id) { &loose } else { rows }));
        let lines = Axes::new(
            Lines::of(
                &f.grid_template_columns,
                &f.grid_auto_columns.0,
                areas,
                true,
                across,
                columns.basis,
                columns.gap,
            ),
            Lines::of(&f.grid_template_rows, &f.grid_auto_rows.0, areas, false, down, rows.basis, rows.gap),
        );
        let mut children: Vec<BoxId> = boxed.children.iter().copied().filter(|id| !is_away(self.style(*id))).collect();
        children.sort_by_key(|id| self.style(*id).flex.order);
        let asked: Vec<_> = children
            .iter()
            .map(|id| {
                let f = &self.style(*id).flex;
                let across = lines.inline.place(&f.grid_column_start, &f.grid_column_end);
                Axes::new(across, lines.block.place(&f.grid_row_start, &f.grid_row_end))
            })
            .collect();
        let counts = Axes::new(lines.inline.count, lines.block.count);
        let places = place_items(&asked, counts, f.grid_auto_flow.is_column, f.grid_auto_flow.is_dense);
        let first =
            |of: fn(&Axes<Range<i32>>) -> &Range<i32>| -places.iter().map(|at| of(at).start).min().unwrap_or(0).min(0);
        let before = Axes::new(first(|at| &at.inline), first(|at| &at.block));
        let mut grid = Grid { style, flow, lines, before, tracks: Axes::default(), items: Vec::new() };
        grid.items = children.into_iter().zip(places).map(|(id, place)| self.grid_item(id, &grid, place)).collect();
        grid.tracks = Axes::new(grid.tracks_of(true, columns.basis), grid.tracks_of(false, rows.basis));
        for item in &mut grid.items {
            // Lines that run across fill a row whose height is given, and the ratio makes the width.
            let sizes = super::sizes::asked(self.style(item.id)).turned(true).block;
            let has_word = sizes[1..].iter().any(|size| matches!(size, Size::MinContent | Size::MaxContent | Size::FitContent));
            let is_open = *sizes[0] == Size::Auto && !has_word && item.align.inline.word != AlignWord::Stretch;
            let is_firm = || firm_length(&grid.tracks.block[item.area.block.clone()], 0.0).is_some();
            if item.is_across && is_open && item.stretch.inline && item.fills.block && self.has_ratio(item.id) && is_firm() {
                item.stretch = Axes::new(false, true);
            }
        }
        grid
    }

    fn grid_item(&self, id: BoxId, grid: &Grid, place: Axes<Range<i32>>) -> Item {
        let style = self.style(id);
        let (own, l, f) = (Flow::of(style), &style.layout, &style.flex);
        let is_across = own.is_across(grid.flow);
        let or = |own: Align, all: Align| if own.word == AlignWord::Auto { all } else { own };
        let align =
            Axes::new(or(f.justify_self, grid.style.flex.justify_items), or(f.align_self, grid.style.flex.align_items));
        let is_auto = [&l.margin_top, &l.margin_right, &l.margin_bottom, &l.margin_left].map(|m| *m == Auto::Auto);
        let auto = grid.flow.sides(is_auto);
        let is_told = |align: Align| align.word == AlignWord::Stretch;
        let is_firm = matches!(self.boxes.boxes[id].kind, Kind::Replaced(_));
        let fills =
            |align: Align| is_told(align) || !is_firm && matches!(align.word, AlignWord::Normal | AlignWord::Auto);
        let mut stretch = Axes::new(
            fills(align.inline) && !auto.inline_start && !auto.inline_end,
            fills(align.block) && !auto.block_start && !auto.block_end,
        );
        let moved = |range: Range<i32>, by: i32| (range.start + by) as usize..(range.end + by) as usize;
        let fills = stretch;
        let sizes = asked(style).turned(is_across);
        match sizes.inline[0] {
            Size::MinContent | Size::MaxContent | Size::FitContent => stretch.inline = false,
            _ => {}
        }
        let is_wide = is_told(align.inline) && stretch.inline && *sizes.inline[0] == Size::Auto && *sizes.block[0] != Size::Auto;
        if is_wide && self.has_ratio(id) {
            // The word counts more than a height that is given.
            stretch.block = true;
        } else if self.has_ratio(id)
            // With a ratio one side settles the other, unless both are told to stretch.
            && stretch.inline
            && stretch.block
            && !(is_told(align.inline) && is_told(align.block) && *sizes.block[0] == Size::Auto)
        {
            // A least or a most width by content is that which the height of the area makes with the ratio.
            let has_word = sizes.inline[1..].iter().any(|size| matches!(size, Size::MinContent | Size::MaxContent | Size::FitContent));
            let is_open = *sizes.block[0] == Size::Auto;
            if (is_told(align.block) || *sizes.inline[0] != Size::Auto) && is_open {
                stretch.inline = false
            } else if !(has_word && is_open && *sizes.block[2] == Size::None) {
                stretch.block = false
            }
        }
        Item {
            id,
            own,
            is_across,
            area: Axes::new(moved(place.inline, grid.before.inline), moved(place.block, grid.before.block)),
            align,
            auto,
            stretch,
            fills,
            shim: Axes::default(),
            measured: 0.0,
            is_at_end: Axes::default(),
        }
    }

    /// Columns first, then rows. Where the width of an item hangs on its height the columns come again. The last part is the height of the first rows, which Chromium keeps as that of the grid.
    fn size_grid(&mut self, grid: &mut Grid, columns: &Room, rows: &Room) -> (Vec<Track>, Vec<Track>, f32) {
        let heights: Vec<Option<f32>> =
            grid.items.iter().map(|item| firm_length(&grid.tracks.block[item.area.block.clone()], rows.gap)).collect();
        let mut across = self.size_tracks(grid, true, columns, &heights);
        let widths = grid.areas(true, &across, columns);
        let mut down = self.size_tracks(grid, false, rows, &widths);
        let length = length_of(&down, rows.gap);
        if grid.items.iter().any(|item| item.is_across || self.has_ratio_within(item.id)) {
            let known = grid.areas(false, &down, rows);
            if known != heights {
                across = self.size_tracks(grid, true, columns, &known);
                let again = grid.areas(true, &across, columns);
                let differs = |item: usize| grid.items[item].is_across && known[item] != heights[item];
                if again != widths || (0..grid.items.len()).any(differs) && rows.limits.1 < length {
                    // By now the height is settled.
                    let height = length.min(rows.limits.1).max(rows.limits.0);
                    let available =
                        if rows.available == Available::Max { Available::Length(height) } else { rows.available };
                    down = self.size_tracks(grid, false, &Room { available, ..*rows }, &again);
                }
            }
        }
        (across, down, length)
    }

    /// Whether the width that a box asks for can hang on its height, because of its ratio or that of an item in it.
    fn has_ratio_within(&self, id: BoxId) -> bool {
        let boxed = &self.boxes.boxes[id];
        self.has_ratio(id)
            || matches!(boxed.kind, Kind::Flex | Kind::Grid)
                && boxed.children.iter().any(|id| self.has_ratio_within(*id))
    }

    /// The space of an item for its parts, in its own axes. Along each axis it is as much room as is known.
    fn space_in_area(&self, grid: &Grid, item: &Item, room: Axes<Available>) -> Space {
        let known = |room| if let Available::Length(length) = room { Some(length) } else { None };
        Space {
            available: room,
            stretch: item.stretch,
            is_by_ratio: self.has_ratio(item.id) && item.align.block.word != AlignWord::Stretch,
            basis: Axes::new(known(room.inline), known(room.block)),
            ..Space::unknown(grid.flow.mode)
        }
        .turned(item.is_across)
    }

    /// The size that an item asks for along one axis, with its margins. The other is the size of its area across, if that is known.
    fn asked_in(&mut self, grid: &Grid, item: &Item, is_inline: bool, other: Option<f32>, is_widest: bool) -> f32 {
        // Lines that run across have the most height there can be.
        let has_view = item.is_across && is_inline && !self.has_ratio(item.id);
        // How often rows repeat hangs on the columns only if those have a length, and not if they go by their content.
        let is_filled = item.is_across && !is_inline && *asked(self.style(item.id)).block[0] == Size::Auto && self.has_filled_rows(item.id);
        let other = if is_filled { firm_length(&grid.tracks.inline[item.area.inline.clone()], 0.0) } else { other };
        let other = other.or_else(|| has_view.then(|| self.view_across(grid.flow)));
        // Lines that run across and share a baseline with the row take no more height than they must.
        let is_least = !is_inline && matches!(item.align.block.word, AlignWord::Baseline | AlignWord::LastBaseline);
        let own = if is_widest && !is_least { Available::Max } else { Available::Min };
        let other = other.map_or(Available::Max, Available::Length);
        let is_own_inline = is_inline != item.is_across;
        // Down its own lines a box has only one size for its content.
        let own = if is_own_inline { own } else { Available::Max };
        let mut space = self.space_in_area(grid, item, Axes::new(own, other).turned(!is_inline));
        if is_own_inline {
            // The width is what is asked for, so with a ratio the height settles it.
            space.stretch = Axes::new(false, if is_inline { item.fills.block } else { item.fills.inline });
            space.is_by_ratio = false;
        }
        let frame = self.frame(item.id, &space);
        let shim = if is_inline { item.shim.inline } else { item.shim.block }.unwrap_or(0.0);
        // The room was found with the least width, and in Chromium the baseline of another width moves the item but not its neighbours.
        let moved = if is_inline && item.shim.inline.is_some() {
            let layout = self.lay(item.id, &space);
            item.measured - self.baseline_in(grid, item, true, &layout, &space).1
        } else {
            0.0
        };
        moved + shim + if is_own_inline {
            self.inline_size(item.id, &space, &frame) + frame.margin.inline()
        } else {
            let fills = item.fills.turned(item.is_across);
            if space.stretch.block
                && space.available.block == Available::Max
                && *asked(self.style(item.id)).block[0] == Size::Auto
                && self.has_ratio(item.id)
            {
                // Nothing is known yet that it could fill down its lines.
                space.stretch = Axes::new(fills.inline, false);
            }
            self.lay(item.id, &space).size.block + frame.margin.block()
        }
    }

    /// The least size that an item asks of the tracks in which it stands.
    fn least_in(
        &mut self,
        grid: &Grid,
        item: &Item,
        is_inline: bool,
        other: Option<f32>,
        tracks: &[Track],
        gap: f32,
    ) -> f32 {
        let style = self.style(item.id);
        let sizes = asked(style).turned(item.is_across);
        let [size, least, most] = if is_inline { sizes.inline } else { sizes.block };
        // A picture that is a part of its area can shrink to nothing, also if only its most is such a part:
        // https://drafts.csswg.org/css-sizing/#replaced-percentage-min-contribution
        let is_part = |size: &Size| is_of_area(size) && !matches!(size, Size::Auto | Size::FitContent | Size::Stretch);
        let shrinks = is_inline && matches!(self.boxes.boxes[item.id].kind, Kind::Replaced(_)) && (is_part(size) || is_part(most));
        if !is_of_area(size) && !shrinks {
            return self.asked_in(grid, item, is_inline, other, false);
        }
        let is_own_inline = is_inline != item.is_across;
        let other_room = other.map_or(Available::Max, Available::Length);
        let space = self.space_in_area(grid, item, Axes::new(Available::Max, other_room).turned(!is_inline));
        let frame = self.frame(item.id, &space);
        let shim = if is_inline { item.shim.inline } else { item.shim.block }.unwrap_or(0.0);
        let (edge, margin) = if is_own_inline {
            (frame.edge.inline(), frame.margin.inline())
        } else {
            (frame.edge.block(), frame.margin.block())
        };
        let nothing = edge + margin + shim;
        if *least != Size::Auto {
            if !is_own_inline && matches!(least, Size::MinContent | Size::MaxContent | Size::FitContent) {
                return nothing;
            }
            // The room is not known yet, and then it is as narrow as it can be.
            let least = if is_own_inline && *least == Size::FitContent { Size::MinContent } else { least.clone() };
            return self
                .resolved(item.id, &space, &frame, &least, is_own_inline)
                .map_or(nothing, |least| least.max(edge) + margin + if is_inline { 0.0 } else { shim });
        }
        let scrolled = self.boxes.boxes[item.id].scrolled.turned(item.is_across);
        let is_scrolled = scrolls(style) && if is_inline { scrolled.inline } else { scrolled.block };
        let has_auto = tracks.iter().any(|track| track.least == Least::Auto);
        if is_scrolled
            || shrinks
            || !has_auto
            || tracks.len() > 1 && tracks.iter().any(|track| track.share().is_some())
        {
            return nothing;
        }
        // Tracks that cannot grow over a length hold back what the content asks for.
        let own_most = |track: &Track| if let Most::Length(most) = track.most { Some(most) } else { None };
        let most: Option<f32> = tracks.iter().map(own_most).sum();
        let content = self.asked_in(grid, item, is_inline, other, false);
        most.map_or(content, |most| content.min(most + gaps(tracks.len(), gap)).max(nothing))
    }

    /// The sizes of the tracks along one axis. The others are the sizes of the areas of the items across it.
    fn size_tracks(&mut self, grid: &mut Grid, is_inline: bool, room: &Room, others: &[Option<f32>]) -> Vec<Track> {
        let mut tracks = if is_inline { grid.tracks.inline.clone() } else { grid.tracks.block.clone() };
        let areas = grid.items.iter().map(|item| if is_inline { &item.area.inline } else { &item.area.block });
        let owns: Vec<Option<f32>> = areas.map(|area| firm_length(&tracks[area.clone()], room.gap)).collect();
        self.share_baselines(grid, is_inline, &owns, others);
        for track in &mut tracks {
            track.size = if let Least::Length(size) = track.least { size } else { 0.0 };
            track.limit = if let Most::Length(size) = track.most { size.max(track.size) } else { f32::INFINITY };
        }
        let range = |item: &Item| if is_inline { item.area.inline.clone() } else { item.area.block.clone() };
        // Items over one track come first, then those over two and so on, and those over a track with a share last.
        let mut order: Vec<(bool, usize, usize)> = Vec::new();
        for (at, item) in grid.items.iter().enumerate() {
            let own = &tracks[range(item)];
            let is_asked = own.iter().any(|track| {
                !matches!((track.least, track.most), (Least::Length(_), Most::Length(_) | Most::Share(_)))
            });
            if is_asked {
                let has_share = own.iter().any(|track| track.share().is_some());
                order.push((has_share, if has_share { 0 } else { own.len() }, at));
            }
        }
        order.sort();
        for group in order.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let group: Vec<usize> = group.iter().map(|(_, _, at)| *at).collect();
            self.size_group(grid, is_inline, room.gap, others, &group, &mut tracks);
        }
        for track in &mut tracks {
            if track.limit == f32::INFINITY {
                track.limit = track.size;
            }
        }
        let gap = room.gap;
        // Up to their limits.
        let grow = |tracks: &mut [Track], length: f32| {
            let free = length - length_of(tracks, gap);
            let rooms: Vec<_> = tracks
                .iter()
                .enumerate()
                .filter(|(_, track)| track.limit > track.size)
                .map(|(at, track)| (at, track.limit - track.size))
                .collect();
            if free > 0.0 {
                fill(free, &rooms, |at, part| tracks[at].size += part);
            }
        };
        match room.available {
            Available::Length(length) => grow(&mut tracks, length),
            Available::Min => {}
            Available::Max => {
                let small = tracks.clone();
                tracks.iter_mut().for_each(|track| track.size = track.limit);
                // Chromium keeps to the most that the grid can be only if tracks share what is left.
                if length_of(&tracks, gap) > room.limits.1 && tracks.iter().any(|track| track.share().is_some()) {
                    tracks = small;
                    grow(&mut tracks, room.limits.1);
                }
            }
        }
        if tracks.iter().any(|track| track.share().is_some()) {
            self.size_shares(grid, is_inline, room, others, &mut tracks);
        }
        // What is still free goes to the tracks that are auto.
        let align = if is_inline { grid.style.flex.justify_content } else { grid.style.flex.align_content };
        let length = match room.available {
            Available::Length(length) => length,
            Available::Min => 0.0,
            Available::Max => room.limits.0,
        };
        let free = length - length_of(&tracks, gap);
        if free > 0.0 && matches!(align.word, AlignWord::Normal | AlignWord::Stretch) {
            let autos: Vec<_> = tracks
                .iter()
                .enumerate()
                .filter(|(_, track)| track.most == Most::Auto)
                .map(|(at, _)| (at, f32::INFINITY))
                .collect();
            fill(free, &autos, |at, part| tracks[at].size += part);
        }
        tracks
    }

    /// Tracks that take shares of what is left.
    fn size_shares(&mut self, grid: &Grid, is_inline: bool, room: &Room, others: &[Option<f32>], tracks: &mut [Track]) {
        let gap = room.gap;
        // Tracks that count as one share what they have, and what is cut off one of them does not make 1fr larger.
        let mut sums = vec![(0.0, 0.0); tracks.len()];
        for track in tracks.iter() {
            let (size, count) = &mut sums[track.set];
            (*size, *count) = (*size + track.size as f64, *count + 1.0);
        }
        let whole: Vec<f64> = tracks.iter().map(|track| sums[track.set].0 / sums[track.set].1).collect();
        for (track, size) in tracks.iter_mut().zip(&whole).filter(|(track, _)| track.share().is_some()) {
            track.size = floor(*size);
        }
        let set = |tracks: &mut [Track], one: f64| {
            let sizes = by_weight(one, tracks.iter().map(|track| track.share().unwrap_or(0.0) as f64));
            for (track, size) in tracks.iter_mut().zip(sizes) {
                if track.share().is_some() {
                    track.size = track.size.max(size);
                }
            }
        };
        match room.available {
            Available::Length(length) => set(tracks, share_in(tracks, gap, length)),
            Available::Min => {}
            Available::Max => {
                let own = tracks.iter().zip(&whole).filter_map(|(track, size)| Some(size / track.share()?.max(1.0) as f64));
                let mut one = own.fold(0.0, f64::max);
                for (item, other) in grid.items.iter().zip(others) {
                    let range = if is_inline { item.area.inline.clone() } else { item.area.block.clone() };
                    if tracks[range.clone()].iter().any(|track| track.share().is_some()) {
                        let size = self.asked_in(grid, item, is_inline, *other, true);
                        one = one.max(share_in(&tracks[range], gap, size));
                    }
                }
                let small = tracks.to_vec();
                set(tracks, one);
                let length = length_of(tracks, gap);
                let limited = length.min(room.limits.1).max(room.limits.0);
                if limited != length {
                    tracks.copy_from_slice(&small);
                    set(tracks, share_in(tracks, gap, limited));
                }
            }
        }
    }

    /// Makes the tracks large enough for items that all span as many. As in Chromium the least size counts also where the grid is as wide as its content.
    fn size_group(
        &mut self,
        grid: &Grid,
        is_inline: bool,
        gap: f32,
        others: &[Option<f32>],
        group: &[usize],
        tracks: &mut [Track],
    ) {
        let range =
            |at: usize| if is_inline { grid.items[at].area.inline.clone() } else { grid.items[at].area.block.clone() };
        let has_share = tracks[range(group[0])].iter().any(|track| track.share().is_some());
        // Which tracks grow, for which size of the items, and whether it is the limit that grows.
        type Step = (fn(&Track) -> bool, Need, bool);
        let steps: [Step; 5] = [
            (|t| !matches!(t.least, Least::Length(_)), Need::Least, false),
            (|t| matches!(t.least, Least::MinContent | Least::MaxContent), Need::MinContent, false),
            (|t| t.least == Least::MaxContent, Need::MaxContent, false),
            (|t| !matches!(t.most, Most::Length(_) | Most::Share(_)), Need::MinContent, true),
            (|t| matches!(t.most, Most::Auto | Most::MaxContent | Most::Fit(_)), Need::MaxContent, true),
        ];
        for (number, (grows, need, is_limit)) in steps.into_iter().enumerate() {
            let grows = |track: &Track| grows(track) && !track.is_gone && (!has_share || track.share().is_some());
            // By how much each track grows. None if no item asks it.
            let mut planned: Vec<Option<f32>> = vec![None; tracks.len()];
            for &at in group {
                let own = &tracks[range(at)];
                if !own.iter().any(grows) {
                    continue;
                }
                let (item, other) = (&grid.items[at], others[at]);
                let size = match need {
                    Need::Least => self.least_in(grid, item, is_inline, other, own, gap),
                    need => self.asked_in(grid, item, is_inline, other, need == Need::MaxContent),
                };
                let now =
                    |track: &Track| if is_limit && track.limit < f32::INFINITY { track.limit } else { track.size };
                let shown = own.iter().filter(|track| !track.is_gone).count();
                let space = (size - own.iter().map(now).sum::<f32>() - gaps(shown, gap)).max(0.0);
                let chosen: Vec<usize> = range(at).filter(|at| grows(&tracks[*at])).collect();
                let mut more = vec![0.0; tracks.len()];
                let weights: f64 = chosen.iter().filter_map(|at| tracks[*at].share()).map(f64::from).sum();
                if weights > 0.0 {
                    let shares = chosen.iter().map(|at| tracks[*at].share().unwrap_or(0.0) as f64);
                    let parts = by_weight(space as f64 / weights, shares);
                    chosen.iter().zip(parts).for_each(|(at, part)| more[*at] = part);
                } else {
                    let room = |at: &usize| {
                        let track = &tracks[*at];
                        (*at, if is_limit && track.is_open { f32::INFINITY } else { track.limit - now(track) })
                    };
                    let rooms: Vec<_> = chosen.iter().map(room).collect();
                    let left = fill(space, &rooms, |at, part| more[at] += part);
                    if left > 0.0 {
                        // Past their limits, those first that have none of their own.
                        let is_soft = |at: &&usize| match tracks[**at].most {
                            Most::Fit(_) | Most::Auto | Most::MaxContent => true,
                            Most::MinContent => need != Need::MaxContent,
                            _ => false,
                        };
                        let soft: Vec<_> = chosen.iter().filter(|at| is_limit || is_soft(at)).copied().collect();
                        let soft = if soft.is_empty() { &chosen } else { &soft };
                        let rooms: Vec<_> = soft.iter().map(|at| (*at, f32::INFINITY)).collect();
                        fill(left, &rooms, |at, part| more[at] += part);
                    }
                }
                for at in chosen {
                    planned[at] = Some(planned[at].unwrap_or(0.0).max(more[at]));
                }
            }
            for (track, more) in tracks.iter_mut().zip(planned) {
                if let (Some(more), false) = (more, is_limit) {
                    track.size += more;
                } else if let Some(more) = more {
                    // A limit that comes from the narrowest content still gives way to the widest.
                    track.is_open = number == 3 && track.limit == f32::INFINITY;
                    track.limit = if track.limit == f32::INFINITY { track.size } else { track.limit } + more;
                    if let Most::Fit(most) = track.most {
                        track.limit = track.limit.min(most);
                    }
                }
                track.limit = track.limit.max(track.size);
                track.is_open &= number == 3;
            }
        }
    }

    /// Finds the room that items leave so that their baselines meet. The first sizes are those of their areas along this axis, if they are known.
    fn share_baselines(
        &mut self,
        grid: &mut Grid,
        is_inline: bool,
        owns: &[Option<f32>],
        others: &[Option<f32>],
    ) {
        let is_baseline = |align: Align| matches!(align.word, AlignWord::Baseline | AlignWord::LastBaseline);
        let mut found = Vec::new();
        let mut shared: HashMap<(usize, bool), Baselines> = HashMap::new();
        for (at, item) in grid.items.iter().enumerate() {
            let (align, auto, area) = if is_inline {
                (item.align.inline, item.auto.inline_start || item.auto.inline_end, &item.area.inline)
            } else {
                (item.align.block, item.auto.block_start || item.auto.block_end, &item.area.block)
            };
            let sizes = asked(self.style(item.id)).turned(item.is_across);
            let sizes = if is_inline { sizes.inline } else { sizes.block };
            // An item that is a part of tracks that go by their content cannot tell them where its edge is, so it stands at the side. What has a
            // baseline of its own can.
            let is_part = |size: &Size| is_of_area(size) && !matches!(size, Size::Auto | Size::FitContent);
            let tracks = if is_inline { &grid.tracks.inline } else { &grid.tracks.block };
            let is_firm = firm_length(&tracks[area.clone()], 0.0).is_some();
            if !is_baseline(align) || auto {
                continue;
            }
            let hangs = !is_firm && sizes.into_iter().any(is_part);
            let own = if item.is_across || is_inline { Available::Min } else { Available::Max };
            let own = owns[at].map_or(own, Available::Length);
            let other = others[at].map_or(Available::Max, Available::Length);
            let space = self.space_in_area(grid, item, Axes::new(own, other).turned(!is_inline));
            let layout = self.lay(item.id, &space);
            let is_last = align.word == AlignWord::LastBaseline;
            if hangs && (is_inline != item.is_across || layout.baselines[is_last as usize].is_none()) {
                continue;
            }
            let (is_at_end, before, size) = self.baseline_in(grid, item, is_inline, &layout, &space);
            let key = (if is_at_end { area.end - 1 } else { area.start }, is_at_end);
            shared.entry(key).or_default().add(is_at_end, before, size - before);
            found.push((at, key, before));
        }
        for item in &mut grid.items {
            *(if is_inline { &mut item.shim.inline } else { &mut item.shim.block }) = None;
        }
        for (at, key, before) in found {
            let shim = Some(shared[&key].before(key.1) - before);
            let item = &mut grid.items[at];
            if is_inline {
                (item.shim.inline, item.is_at_end.inline, item.measured) = (shim, key.1, before);
            } else {
                (item.shim.block, item.is_at_end.block) = (shim, key.1);
            }
        }
    }

    /// Whether the baseline of an item is measured from the end of its area, how far it is from there with the margin, and the size with margins.
    fn baseline_in(
        &self,
        grid: &Grid,
        item: &Item,
        is_inline: bool,
        layout: &Layout,
        space: &Space,
    ) -> (bool, f32, f32) {
        let align = if is_inline { item.align.inline } else { item.align.block };
        let is_last = align.word == AlignWord::LastBaseline;
        let (is_at_end, before) = align::baseline(layout, item.own, grid.style, is_inline, is_last);
        let margin = grid.flow.sides(item.own.edges(self.frame(item.id, space).margin));
        let size = layout.size.turned(item.is_across);
        let (start, end, size) = if is_inline {
            (margin.inline_start, margin.inline_end, size.inline)
        } else {
            (margin.block_start, margin.block_end, size.block)
        };
        (is_at_end, before + if is_at_end != item.is_turned(grid, is_inline) { end } else { start }, start + size + end)
    }

    /// Lays every item out in its area, and hands on the absolute children.
    fn place_grid(
        &mut self,
        id: BoxId,
        grid: &Grid,
        lines: &Axes<Line>,
        inner: &Inner,
        height: f32,
        out: &mut Content,
    ) {
        let boxes = self.boxes;
        // The first and the last item in the order of the grid, with those on a baseline before others in the same row.
        let mut firsts: [Option<((usize, bool, usize), f32)>; 2] = [None; 2];
        for item in &grid.items {
            if self.is_over() {
                break;
            }
            let (left, width) = lines.inline.span(&item.area.inline);
            let (top, height) = lines.block.span(&item.area.block);
            let space = self.space_in_area(grid, item, Axes::new(Available::Length(width), Available::Length(height)));
            let mut layout = self.lay(item.id, &space);
            if !item.is_across {
                // Chromium does not lay an item out again if its rows are as it asked and nothing in it is a part of its height.
                let known = Axes::new(Available::Length(width), Available::Max);
                let measured = self.lay(item.id, &self.space_in_area(grid, item, known));
                let frame = self.frame(item.id, &space);
                // It says how high the box is by the content that it has measured.
                let settled = self.block_size(item.id, &space, &frame, Some(layout.size.inline), Some(measured.natural));
                let is_same = measured.size == layout.size
                    || !matches!(boxes.boxes[item.id].kind, Kind::Flex | Kind::Grid)
                        && measured.size.inline == layout.size.inline
                        && settled == Some(measured.size.block);
                let hangs = measured.hangs || item.stretch.block && self.has_filled_rows(item.id);
                // The room that the lines of a grid stand in is what it was told to fill, also if a most height by its content takes that back.
                let told = self.block_size(item.id, &space, &frame, Some(layout.size.inline), None);
                let is_word = matches!(asked(self.style(item.id)).block[2], Size::MinContent | Size::MaxContent | Size::FitContent);
                let is_cut = boxes.boxes[item.id].kind == Kind::Grid && is_word && told != Some(measured.size.block);
                if !hangs && !is_cut && is_same {
                    layout = measured;
                }
            }
            if item.is_across && !self.has_filled_rows(item.id) {
                // What fills the room down its lines had none when it was measured.
                let known = Axes::new(Available::Max, Available::Length(height));
                let measured = self.lay(item.id, &self.space_in_area(grid, item, known));
                if !measured.hangs && measured.size == layout.size {
                    layout = measured;
                }
            }
            let size = layout.size.turned(item.is_across);
            // Auto margins move the item, and Chromium reports them as 0.
            let margin = grid.flow.sides(item.own.edges(self.frame(item.id, &space).margin));
            let free = Axes::new(width - size.inline - margin.inline(), height - size.block - margin.block());
            let before = if item.shim.inline.is_some() && item.is_turned(grid, true) { margin.inline_end } else { margin.inline_start };
            let across = before + self.move_in(grid, item, true, free.inline);
            let before = if item.shim.block.is_some() && item.is_turned(grid, false) { margin.block_end } else { margin.block_start };
            let down = before + self.move_in(grid, item, false, free.block);
            let place = inner.origin.plus(Axes::new(left + across, top + down));
            let moved = moved(self.style(item.id), grid.flow, Axes::new(Some(width), Some(height)));
            let offset = place.plus(moved);
            for (n, first) in firsts.iter_mut().enumerate() {
                let is_last = n == 1;
                // An item that shares its first baseline has only that one for the lines around the grid, and the same with its last.
                let word = if item.auto.block_start || item.auto.block_end { AlignWord::Start } else { item.align.block.word };
                let own = match word {
                    AlignWord::Baseline => 0,
                    AlignWord::LastBaseline => 1,
                    _ => n,
                };
                let line = layout.baselines[own].filter(|_| !item.is_across);
                let line = place.block + line.unwrap_or(align::edge_line(grid.style, grid.flow.mode, size.block));
                let is_on_line = matches!(word, AlignWord::Baseline | AlignWord::LastBaseline);
                let (rows, columns) = (lines.block.tracks.len(), lines.inline.tracks.len());
                let key = if is_last {
                    (rows - item.area.block.end, !is_on_line, columns - item.area.inline.end)
                } else {
                    (item.area.block.start, !is_on_line, item.area.inline.start)
                };
                if first.is_none_or(|(old, _)| key < old) {
                    *first = Some((key, line));
                }
            }
            out.waiting.extend(layout.waiting.iter().map(|w| w.lifted(item.own, layout.size, offset, grid.flow)));
            out.children.push(Placed { id: item.id, offset, moved, margin: grid.flow.edges(margin), layout });
        }
        let [first, last] = firsts.map(|first| first.map(|(_, line)| line));
        out.baselines = [first, last, last];
        out.tracks = Axes::new(
            lines.inline.ends.last().map_or(0.0, |end| end.1),
            lines.block.ends.last().map_or(0.0, |end| end.1),
        );
        // The area of an absolute box also counts if it is not a child.
        for waiting in out.waiting.iter_mut().filter(|waiting| waiting.area.is_none()) {
            waiting.area = self.area_of(id, waiting.id, grid, lines, inner);
        }
        // A limit by content holds also for the area in which an absolute child stands.
        let [_, least, most] = asked(grid.style).block.map(|size| matches!(size, Size::MinContent | Size::MaxContent | Size::FitContent));
        let height = if most { height.min(out.block) } else { height };
        let height = if least { height.max(out.block) } else { height };
        for &child in boxes.boxes[id].children.iter().filter(|id| is_away(self.style(**id))) {
            let item = self.grid_item(child, grid, Axes::new(0..1, 0..1));
            // It stands as if it were the only item of a grid with one area.
            let edge_of =
                |align: Align, is_inline| edge(align.word, grid.flow, item.own, is_inline).unwrap_or_default();
            let edge = Axes::new(edge_of(item.align.inline, true), edge_of(item.align.block, false));
            let area = self.area_of(id, child, grid, lines, inner);
            let at = Axes::new(edge.inline.along(inner.inline), edge.block.along(height));
            out.waiting.push(Waiting { id: child, offset: at.plus(inner.origin), edge, area, is_in_column: false });
        }
    }

    /// The area in which an absolute box stands, if this grid holds it.
    fn area_of(
        &self,
        id: BoxId,
        child: BoxId,
        grid: &Grid,
        lines: &Axes<Line>,
        inner: &Inner,
    ) -> Option<Axes<[Option<f32>; 2]>> {
        self.boxes.boxes[child].holder.filter(|holder| holder.block == id && holder.inline.is_none())?;
        let f = &self.style(child).flex;
        let across = grid.area_of(true, &f.grid_column_start, &f.grid_column_end, &lines.inline);
        let down = grid.area_of(false, &f.grid_row_start, &f.grid_row_end, &lines.block);
        let from = |ends: [Option<f32>; 2], origin: f32| ends.map(|end| end.map(|end| end + origin));
        Some(Axes::new(from(across, inner.origin.inline), from(down, inner.origin.block)))
    }

    /// How far an item is moved from the start of its area along one axis, if this much is free there. Auto margins take it first.
    fn move_in(&self, grid: &Grid, item: &Item, is_inline: bool, free: f32) -> f32 {
        let (auto, align, shim, is_at_end) = if is_inline {
            ([item.auto.inline_start, item.auto.inline_end], item.align.inline, item.shim.inline, item.is_at_end.inline)
        } else {
            ([item.auto.block_start, item.auto.block_end], item.align.block, item.shim.block, item.is_at_end.block)
        };
        match auto {
            [true, true] => return Edge::Center.along(free.max(0.0)),
            [true, false] => return free.max(0.0),
            [false, true] => return 0.0,
            _ => {}
        }
        // Without a baseline of their own they stand at the side. Down the page Chromium takes the wrong one where the text runs from the right.
        let is_turned = is_inline && !item.is_across && grid.flow.is_vertical() && grid.flow.is_rtl;
        match (align.word, shim) {
            (AlignWord::Baseline, None) if is_turned => free.max(0.0),
            (AlignWord::LastBaseline, None) if is_turned => 0.0,
            // Lines that run across have their last one at the end of their own way down.
            (AlignWord::LastBaseline, None) if !item.is_across || is_inline && item.own.far().block == grid.flow.far().inline => free.max(0.0),
            (AlignWord::LastBaseline, None) => 0.0,
            (AlignWord::Baseline | AlignWord::LastBaseline, Some(shim)) => {
                if is_at_end {
                    free - shim
                } else {
                    shim
                }
            }
            _ if free < 0.0 && align.is_safe == Some(true) => 0.0,
            (word, _) => edge(word, grid.flow, item.own, is_inline).unwrap_or_default().along(free),
        }
    }
}

impl Grid<'_> {
    /// Puts the tracks where the content is aligned to in this much room.
    fn line(&self, is_inline: bool, tracks: &[Track], gap: f32, room: f32, is_twice: bool) -> Line {
        let f = &self.style.flex;
        let align = if is_inline { f.justify_content } else { f.align_content };
        Line::of(tracks, gap, room, align, is_twice, |word| edge(word, self.flow, self.flow, is_inline))
    }

    /// The sizes of the areas of the items. What is shared out between the tracks counts, if the room is known.
    fn areas(&self, is_inline: bool, tracks: &[Track], room: &Room) -> Vec<Option<f32>> {
        let length = if let Available::Length(length) = room.available { length } else { 0.0 };
        let line = self.line(is_inline, tracks, room.gap, length, false);
        let area = |item: &Item| if is_inline { item.area.inline.clone() } else { item.area.block.clone() };
        self.items.iter().map(|item| Some(line.span(&area(item)).1)).collect()
    }

    fn tracks_of(&self, is_inline: bool, basis: Option<f32>) -> Vec<Track> {
        let (lines, before) =
            if is_inline { (&self.lines.inline, self.before.inline) } else { (&self.lines.block, self.before.block) };
        let areas = || self.items.iter().map(|item| if is_inline { &item.area.inline } else { &item.area.block });
        let end = areas().map(|area| area.end as i32).max().unwrap_or(0).max(if lines.count > 0 {
            before + lines.count
        } else {
            0
        });
        let mut is_used = vec![false; end as usize];
        if !lines.fitted.is_empty() {
            areas().for_each(|area| is_used[area.clone()].fill(true));
        }
        let is_gone =
            |at: i32| at >= before && lines.fitted.contains(&((at - before) as usize)) && !is_used[at as usize];
        let mut is_edge = vec![false; end as usize + 1];
        areas().for_each(|area| (is_edge[area.start], is_edge[area.end]) = (true, true));
        let (mut part, mut firsts) = (0, HashMap::new());
        let track = |at: i32| {
            let asked = lines.track(at - before);
            part += is_edge[at as usize] as usize;
            let set = *firsts.entry((asked as *const Asked, part)).or_insert(at as usize);
            Track::of(asked, basis, is_gone(at), set)
        };
        (0..end).map(track).collect()
    }

    /// Where the area of an absolute child starts and ends. None is the edge of the padding.
    fn area_of(&self, is_inline: bool, start: &GridLine, end: &GridLine, line: &Line) -> [Option<f32>; 2] {
        let (lines, before) =
            if is_inline { (&self.lines.inline, self.before.inline) } else { (&self.lines.block, self.before.block) };
        let (mut first, mut last) = (lines.line(start, false), lines.line(end, true));
        if let (Some(a), Some(b)) = (first, last) {
            (first, last) = (Some(a.min(b)), Some(if a == b { a + 1 } else { a.max(b) }));
        } else if let (Some(first), true) = (first, end.is_span) {
            last = Some(lines.spanned(first, end, false));
        } else if let (Some(last), true) = (last, start.is_span) {
            first = Some(lines.spanned(last, start, true));
        }
        let count = line.tracks.len();
        let known = |at: Option<i32>| {
            at.map(|at| at + before).filter(|at| (0..=count as i32).contains(at)).map(|at| at as usize)
        };
        let end_of = |at: usize| if at == 0 { 0.0 } else { line.ends[at - 1].1 };
        [
            known(first).map(|at| if at < count { line.ends[at].0 } else { end_of(at) }),
            known(last).map(|at| if at == 0 && count > 0 { line.ends[0].0 } else { end_of(at) }),
        ]
    }
}

fn gap(gap: &Gap, basis: Option<f32>) -> f32 {
    gap.0.as_ref().map_or(0.0, |gap| gap.resolve(basis.unwrap_or(0.0)))
}

fn is_percentage(breadth: &Breadth) -> bool {
    matches!(breadth, Breadth::Length(Length::Percent(_) | Length::Calc(_)))
}
