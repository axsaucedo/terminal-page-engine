//! Inline and block, and what they are on the screen. Layout itself never says left or top: this mapping is used where a parent reads a child
//! that runs across it, and at the end for the place on the page.

use crate::style::properties::{Computed, Direction, WritingMode};

/// One thing for each axis of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Axes<T> {
    pub inline: T,
    pub block: T,
}

impl<T> Axes<T> {
    pub fn new(inline: T, block: T) -> Self {
        Axes { inline, block }
    }

    /// The same two things seen from a box that runs across, if it does.
    pub fn turned(self, is_across: bool) -> Self {
        if is_across { Axes { inline: self.block, block: self.inline } } else { self }
    }
}

impl Axes<f32> {
    pub fn plus(self, other: Self) -> Self {
        Axes { inline: self.inline + other.inline, block: self.block + other.block }
    }
}

/// One thing for each edge of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sides<T> {
    pub inline_start: T,
    pub inline_end: T,
    pub block_start: T,
    pub block_end: T,
}

impl<T> Sides<T> {
    /// The same four things with the two axes in each other's place.
    pub fn turned(self) -> Sides<T> {
        let Sides { inline_start, inline_end, block_start, block_end } = self;
        Sides { inline_start: block_start, inline_end: block_end, block_start: inline_start, block_end: inline_end }
    }

    /// The same seen from the other end of each axis that is flipped.
    pub fn flipped(self, is_flipped: Axes<bool>) -> Sides<T> {
        let Sides { inline_start, inline_end, block_start, block_end } = self;
        let (inline_start, inline_end) =
            if is_flipped.inline { (inline_end, inline_start) } else { (inline_start, inline_end) };
        let (block_start, block_end) =
            if is_flipped.block { (block_end, block_start) } else { (block_start, block_end) };
        Sides { inline_start, inline_end, block_start, block_end }
    }
}

impl Sides<f32> {
    pub fn inline(&self) -> f32 {
        self.inline_start + self.inline_end
    }

    pub fn block(&self) -> f32 {
        self.block_start + self.block_end
    }
}

/// The way lines run and stack in a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Flow {
    pub mode: WritingMode,
    pub is_rtl: bool,
}

impl Flow {
    pub const ROOT: Flow = Flow { mode: WritingMode::HorizontalTb, is_rtl: false };

    pub fn of(style: &Computed) -> Flow {
        Flow { mode: style.text.writing_mode, is_rtl: style.text.direction == Direction::Rtl }
    }

    pub fn is_vertical(self) -> bool {
        self.mode != WritingMode::HorizontalTb
    }

    pub fn is_across(self, other: Flow) -> bool {
        self.is_vertical() != other.is_vertical()
    }

    /// Lines start at the right or at the bottom.
    fn starts_far(self) -> bool {
        self.is_rtl != (self.mode == WritingMode::SidewaysLr)
    }

    /// Lines stack from right to left.
    fn stacks_back(self) -> bool {
        matches!(self.mode, WritingMode::VerticalRl | WritingMode::SidewaysRl)
    }

    /// Whether the start of each axis is at the right or at the bottom.
    pub fn far(self) -> Axes<bool> {
        Axes::new(self.starts_far(), self.stacks_back())
    }

    /// Whether each axis runs against that of the other, for the axes of this one.
    pub fn against(self, other: Flow) -> Axes<bool> {
        let (own, other) = (self.far(), other.far().turned(self.is_across(other)));
        Axes::new(own.inline != other.inline, own.block != other.block)
    }

    /// From top, right, bottom and left.
    pub fn sides<T>(self, [top, right, bottom, left]: [T; 4]) -> Sides<T> {
        let (near, far, first, last) =
            if self.is_vertical() { (top, bottom, left, right) } else { (left, right, top, bottom) };
        let (inline_start, inline_end) = if self.starts_far() { (far, near) } else { (near, far) };
        let (block_start, block_end) = if self.stacks_back() { (last, first) } else { (first, last) };
        Sides { inline_start, inline_end, block_start, block_end }
    }

    /// Back to top, right, bottom and left.
    pub fn edges<T>(self, sides: Sides<T>) -> [T; 4] {
        let Sides { inline_start, inline_end, block_start, block_end } = sides;
        let (near, far) = if self.starts_far() { (inline_end, inline_start) } else { (inline_start, inline_end) };
        let (first, last) = if self.stacks_back() { (block_end, block_start) } else { (block_start, block_end) };
        if self.is_vertical() { [near, last, far, first] } else { [first, far, last, near] }
    }

    /// Width and height, or back from them.
    pub fn size(self, size: Axes<f32>) -> (f32, f32) {
        let size = size.turned(self.is_vertical());
        (size.inline, size.block)
    }

    /// Where a point stands in these directions, from its left and top.
    pub fn unplace(self, (left, top): (f32, f32), around: (f32, f32)) -> Axes<f32> {
        let point = Axes::new(left, top).turned(self.is_vertical());
        let around = Axes::new(around.0, around.1).turned(self.is_vertical());
        Axes {
            inline: if self.starts_far() { around.inline - point.inline } else { point.inline },
            block: if self.stacks_back() { around.block - point.block } else { point.block },
        }
    }

    /// Left and top of a box, given as the way from the start corner of the box around it to its own start corner.
    pub fn place(self, offset: Axes<f32>, size: (f32, f32), around: (f32, f32)) -> (f32, f32) {
        let (size, around) = (
            Axes::new(size.0, size.1).turned(self.is_vertical()),
            Axes::new(around.0, around.1).turned(self.is_vertical()),
        );
        let inline = if self.starts_far() { around.inline - offset.inline - size.inline } else { offset.inline };
        let block = if self.stacks_back() { around.block - offset.block - size.block } else { offset.block };
        self.size(Axes::new(inline, block))
    }
}
