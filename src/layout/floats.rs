//! Floats, and the room that they leave. All places count from the corner of the box that starts the formatting context: across from the left end
//! of its lines, whatever way they run, and down from the start of its content.

use super::block::Content;
use super::geometry::{Axes, Flow, Sides};
use super::position::moved;
use super::tree::BoxId;
use super::{Frame, Inner, Layout, Placed, Work};
use crate::style::properties::{Clear, Computed, Float};
use std::rc::Rc;

/// The margin box of a float.
#[derive(Clone, Copy, Debug)]
struct Area {
    is_left: bool,
    /// The end that lines keep away from, and the other one.
    edge: f32,
    back: f32,
    top: f32,
    bottom: f32,
    /// How far down the floats on the left and on the right reach, up to this one.
    lowest: [f32; 2],
}

/// The floats of one formatting context, in the order in which they were placed.
#[derive(Debug, Default)]
pub struct Floats {
    all: Vec<Area>,
    /// The least and the most that open margins were taken for when a place was needed before they were known.
    pub guessed: Option<(f32, f32)>,
    /// How many floats there were before those margins.
    pub first: usize,
    /// In a box that clears floats, the edge that it cleared. In Chromium no block in its flow starts above that.
    pub cleared: Option<f32>,
    /// Whether the marker of an item still waits for its first line.
    pub has_marker: bool,
}

const NOWHERE: f32 = f32::NEG_INFINITY;

impl Floats {
    pub fn count(&self) -> usize {
        self.all.len()
    }

    /// Forgets the floats that were placed after there were so many.
    pub fn truncate(&mut self, count: usize) {
        self.all.truncate(count);
    }

    /// The floats as they were when there were so many.
    pub fn first(&self, count: usize) -> Floats {
        Floats { all: self.all[..count].to_vec(), ..Floats::default() }
    }

    pub fn guess(&mut self, margins: f32) {
        let (least, most) = self.guessed.unwrap_or((margins, margins));
        self.guessed = Some((least.min(margins), most.max(margins)));
    }

    /// What the open margins were taken for when the floats were placed that move with them. None if there are none.
    pub fn moving(&self) -> Option<f32> {
        self.guessed.filter(|_| self.all.len() > self.first).map(|(least, _)| least)
    }

    fn lowest(&self) -> [f32; 2] {
        self.all.last().map_or([NOWHERE; 2], |area| area.lowest)
    }

    /// How far down all floats reach.
    pub fn end(&self) -> f32 {
        let [left, right] = self.lowest();
        left.max(right)
    }

    /// Where the floats end that something has to stay below.
    pub fn cleared(&self, sides: [bool; 2]) -> f32 {
        let [left, right] = self.lowest();
        (if sides[0] { left } else { NOWHERE }).max(if sides[1] { right } else { NOWHERE })
    }

    /// The same for the floats that move with the open margins.
    pub fn cleared_since(&self, sides: [bool; 2]) -> f32 {
        self.all[self.first.min(self.all.len())..].iter().filter(|area| sides[!area.is_left as usize]).map(|area| area.bottom).fold(NOWHERE, f32::max)
    }

    /// What is left between two ends for something of this height.
    pub fn sides(&self, top: f32, height: f32, (mut left, mut right): (f32, f32)) -> (f32, f32) {
        if top >= self.end() {
            return (left, right);
        }
        // Something without a width fits beside one float that is too wide for these ends.
        let ends = (left, right);
        for area in self.all.iter().filter(|area| area.bottom > top && (area.top < top + height || area.top <= top)) {
            if area.is_left {
                left = left.max(area.edge);
            } else {
                right = right.min(area.edge.max(ends.0));
            }
        }
        (left, if right == ends.1 { right.max(left) } else { right })
    }

    /// Whether Chromium passes over the room at this place, whatever is to stand there between these ends. Floats from both ends may meet there. It keeps the room between two floats
    /// as it was only if a float further down reaches into it, and else it takes the ends of that float for the room above it too.
    pub fn is_lost(&self, top: f32, height: f32, ends: (f32, f32)) -> bool {
        let narrow = |(left, right): (f32, f32), area: &Area| if area.is_left { (left.max(area.edge), right) } else { (left, right.min(area.edge)) };
        let beside = self.all.iter().filter(|area| area.bottom > top && area.top <= top);
        let mut room = beside.fold((NOWHERE, f32::INFINITY), narrow);
        let first = room;
        let over = self.all.iter().filter(|area| area.bottom > top && area.top < top + height).fold(room, narrow);
        if room.0 > room.1 || over.0 > over.1 {
            return true;
        }
        let mut is_kept = false;
        for area in self.all.iter().filter(|area| area.top > top && area.edge.is_finite()) {
            let (left, right) = if area.is_left { (area.back, area.edge) } else { (area.edge, area.back) };
            is_kept |= left <= room.1 && right >= room.0 && first.0 <= ends.1 && first.1 >= ends.0;
            room = narrow(room, area);
            if room.0 > room.1 {
                return !is_kept;
            }
        }
        false
    }

    /// The next place further down where there may be more room.
    pub fn below(&self, top: f32) -> Option<f32> {
        self.all.iter().map(|area| area.bottom).filter(|bottom| *bottom > top).min_by(f32::total_cmp)
    }

    /// Places a margin box of this size at the first height from the top on where it fits. Gives its left end and its top.
    pub fn place(&mut self, is_left: bool, size: Axes<f32>, top: f32, ends: (f32, f32)) -> (f32, f32) {
        // No float stands higher than one before it.
        let mut top = self.all.last().map_or(top, |last| last.top.max(top));
        let (left, right) = loop {
            let (left, right) = self.sides(top, 0.0, ends);
            if size.inline <= right - left || (left, right) == ends {
                break (left, right);
            }
            let Some(below) = self.below(top) else { break (left, right) };
            top = below;
        };
        let start = if is_left { left } else { right - size.inline };
        let bottom = top + size.block.max(0.0);
        let mut lowest = self.lowest();
        lowest[!is_left as usize] = lowest[!is_left as usize].max(bottom);
        // One without a width stands in nobody's way.
        let edge = match is_left {
            _ if size.inline <= 0.0 => if is_left { NOWHERE } else { f32::INFINITY },
            true => start + size.inline,
            false => start,
        };
        let back = if is_left { start } else { start + size.inline };
        self.all.push(Area { is_left, edge, back, top, bottom, lowest });
        (start, top)
    }
}

/// How wide floats are beside each other if nothing breaks their row.
#[derive(Default)]
pub struct Row {
    left: f32,
    right: f32,
    before: f32,
}

impl Row {
    pub fn add(&mut self, width: f32, is_left: bool, clears: [bool; 2]) {
        self.clear(clears);
        *(if is_left { &mut self.left } else { &mut self.right }) += width;
    }

    pub fn clear(&mut self, sides: [bool; 2]) {
        self.before = self.most();
        self.left = if sides[0] { 0.0 } else { self.left };
        self.right = if sides[1] { 0.0 } else { self.right };
    }

    pub fn ends(&self) -> (f32, f32) {
        (self.left, self.right)
    }

    pub fn most(&self) -> f32 {
        self.before.max(self.left + self.right)
    }
}

/// On which sides a box stays below the floats.
pub fn clears(style: &Computed, flow: Flow) -> [bool; 2] {
    match style.layout.clear {
        Clear::None => [false, false],
        Clear::Left => [true, false],
        Clear::Right => [false, true],
        Clear::Both => [true, true],
        Clear::InlineStart => [!flow.is_rtl, flow.is_rtl],
        Clear::InlineEnd => [flow.is_rtl, !flow.is_rtl],
    }
}

/// A float that is laid out and has no place yet.
#[derive(Clone)]
pub struct Loose {
    pub id: BoxId,
    layout: Rc<Layout>,
    margin: Sides<f32>,
    /// Its margin box.
    pub size: Axes<f32>,
}

impl Work<'_> {
    pub fn loose(&mut self, id: BoxId, inner: &Inner) -> Loose {
        let own = Flow::of(self.style(id));
        let is_across = own.is_across(inner.flow);
        let space = self.space_in(inner, is_across);
        let Frame { margin, .. } = self.frame(id, &space);
        let layout = self.lay(id, &space);
        let margin = inner.flow.sides(own.edges(margin));
        let size = layout.size.turned(is_across);
        Loose { id, layout, margin, size: Axes::new(size.inline + margin.inline(), size.block + margin.block()) }
    }

    pub fn is_left(&self, id: BoxId, flow: Flow) -> bool {
        match self.style(id).layout.float {
            Float::Right => false,
            Float::InlineStart => !flow.is_rtl,
            Float::InlineEnd => flow.is_rtl,
            _ => true,
        }
    }

    /// Finds the place for a float that stands no higher than this. Gives its left end and its top.
    pub fn settle(&self, loose: &Loose, floats: &mut Floats, top: f32, inner: &Inner) -> (f32, f32) {
        let top = top.max(floats.cleared(clears(self.style(loose.id), inner.flow)));
        floats.place(self.is_left(loose.id, inner.flow), loose.size, top, inner.ends())
    }

    /// Makes a float with a place a child of the box that it is in, whose content starts at this height.
    pub fn hang(&self, loose: Loose, (left, top): (f32, f32), start: f32, inner: &Inner, out: &mut Content) {
        let Loose { id, layout, margin, size } = loose;
        let (first, last) = inner.ends();
        let inline = if inner.flow.is_rtl { last - left - size.inline } else { left - first };
        let moved = moved(self.style(id), inner.flow, Axes::new(Some(inner.inline), inner.basis));
        let place = Axes::new(inner.origin.inline + inline + margin.inline_start, inner.origin.block + top - start + margin.block_start);
        let offset = place.plus(moved);
        let own = Flow::of(self.style(id));
        out.waiting.extend(layout.waiting.iter().map(|waiting| waiting.lifted(own, layout.size, offset, inner.flow)));
        out.children.push(Placed { id, offset, moved, margin: inner.flow.edges(margin), layout });
    }
}
