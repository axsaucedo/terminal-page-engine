//! STAND-IN for phase 5a: one line without words. It is as high as an empty line of the font, or as the highest box that stands in it, and
//! boxes stand beside each other in it. Phase 5a replaces this file and nothing else.

use super::block::{Content, Margins};
use super::geometry::{Axes, Flow};
use super::position::{Edge, Waiting, moved};
use super::tree::{BoxId, Kind, is_away, is_white};
use super::{Inner, Layout, Placed, Work};
use crate::style::properties::LineHeight;
use std::rc::Rc;

/// The one line while it is filled.
struct Line {
    at: f32,
    height: f32,
    is_there: bool,
}

impl Work<'_> {
    pub fn lines(&mut self, id: BoxId, inner: &Inner, open: Option<Margins>) -> Content {
        let mut line = Line { at: 0.0, height: 0.0, is_there: false };
        let mut out = Content::default();
        self.put(id, inner, &mut line, &mut out);
        let open = open.unwrap_or_default();
        if !line.is_there {
            // Nothing is on the line, and what is empty in it has no height either.
            let layouts = out.children.iter_mut().filter_map(|child| Rc::get_mut(&mut child.layout));
            layouts.for_each(|layout| layout.size.block = 0.0);
            return Content { open, ..out };
        }
        let style = self.style(id);
        let font = &style.font;
        let strut = match font.line_height {
            LineHeight::Normal => self.fonts.metrics(font).line(),
            LineHeight::Number(factor) => crate::style::values::snap(factor as f64 * font.font_size as f64),
            LineHeight::Px(px) => px,
        };
        Content { block: line.height.max(strut), rise: Some(open.sum()), ..out }
    }

    fn put(&mut self, parent: BoxId, inner: &Inner, line: &mut Line, out: &mut Content) {
        let boxes = self.boxes;
        for &id in &boxes.boxes[parent].children {
            let boxed = &boxes.boxes[id];
            let here = Axes::new(inner.origin.inline + line.at, inner.origin.block);
            let own = Flow::of(&boxed.style);
            let is_across = own.is_across(inner.flow);
            let space = self.space_in(inner, is_across);
            let moved = moved(&boxed.style, inner.flow, Axes::new(Some(inner.inline), inner.basis));
            let zero = Axes::default();
            match boxed.kind {
                Kind::Text(text) => line.is_there |= !is_white(self.tree, text, &boxed.style),
                Kind::Break => {
                    line.is_there = true;
                    let metrics = self.fonts.metrics(&boxed.style.font);
                    let size = Axes::new(0.0, (metrics.ascent + metrics.descent) as f32);
                    let layout = Rc::new(Layout { size, ..Layout::default() });
                    out.children.push(Placed { id, offset: here, moved: zero, margin: [0.0; 4], layout });
                }
                Kind::Inline => {
                    let frame = self.frame(id, &space);
                    line.is_there |= frame.edge.inline() != 0.0 || frame.margin.inline() != 0.0;
                    let (from, children, waiting) = (line.at, out.children.len(), out.waiting.len());
                    line.at += frame.margin.inline_start + frame.edge.inline_start;
                    self.put(id, inner, line, out);
                    line.at += frame.edge.inline_end;
                    let metrics = self.fonts.metrics(&boxed.style.font);
                    let size = Axes::new(
                        (line.at - from - frame.margin.inline_start).max(0.0),
                        (metrics.ascent + metrics.descent) as f32 + frame.edge.block(),
                    );
                    line.at += frame.margin.inline_end;
                    let layout = Layout { size, border: frame.border, padding: frame.padding, ..Layout::default() };
                    let offset =
                        Axes::new(here.inline + frame.margin.inline_start, here.block - frame.edge.block_start);
                    let margin = own.edges(frame.margin);
                    out.children.push(Placed { id, offset, moved: zero, margin, layout: Rc::new(layout) });
                    for child in &mut out.children[children..] {
                        (child.offset, child.moved) = (child.offset.plus(moved), child.moved.plus(moved));
                    }
                    out.waiting[waiting..].iter_mut().for_each(|w| w.offset = w.offset.plus(moved));
                }
                _ if is_away(&boxed.style) => {
                    out.waiting.push(Waiting { id, offset: here, edge: Axes::new(Edge::Start, Edge::Start) })
                }
                _ => {
                    let frame = self.frame(id, &space);
                    let layout = self.lay(id, &space);
                    let margin = inner.flow.sides(own.edges(frame.margin));
                    let size = layout.size.turned(is_across);
                    let place = Axes::new(here.inline + margin.inline_start, here.block + margin.block_start);
                    let offset = place.plus(moved);
                    line.at += size.inline + margin.inline();
                    line.height = line.height.max(size.block + margin.block());
                    line.is_there = true;
                    out.waiting.extend(layout.waiting.iter().map(|w| w.lifted(own, layout.size, offset, inner.flow)));
                    out.children.push(Placed { id, offset, moved, margin: own.edges(frame.margin), layout });
                }
            }
        }
    }

    pub fn width_of_lines(&mut self, id: BoxId, block: [Option<f32>; 2], is_widest: bool) -> f32 {
        let boxes = self.boxes;
        let (mut sum, mut most) = (0.0f32, 0.0f32);
        for &child in &boxes.boxes[id].children {
            let boxed = &boxes.boxes[child];
            let width = match boxed.kind {
                Kind::Text(_) | Kind::Break => continue,
                Kind::Inline => self.width_of_lines(child, block, is_widest),
                _ if is_away(&boxed.style) => continue,
                _ => self.outer_width(child, id, block, is_widest),
            };
            (sum, most) = (sum + width, most.max(width));
        }
        if is_widest { sum } else { most }
    }
}
