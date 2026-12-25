//! From elements to boxes: which there are, what is inside which, and what kind each is.

use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns, Tree};
use crate::style::Styles;
use crate::style::properties::{Computed, Display, Float, Overflow, Position, WhiteSpaceCollapse};
use super::inline::Content;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub type BoxId = usize;

pub struct Box {
    pub style: Rc<Computed>,
    /// The element. None for a box that only holds what has no box of its own. A box around lines and blocks may come in pieces with one element.
    pub node: Option<NodeId>,
    pub kind: Kind,
    /// Of the kind Block these are all blocks, and of the kind Lines none is.
    pub children: Vec<BoxId>,
    /// For an inline box that a block breaks in pieces: whether this one goes on from another, and whether another goes on from it.
    pub is_cut: [bool; 2],
    /// The inline elements around a block, whose rectangle holds it too.
    pub inside: Vec<NodeId>,
}

/// How the inside of a box is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Blocks one below the other.
    Block,
    /// Lines of text, inline boxes and blocks that stand in a line.
    Lines,
    Flex,
    Grid,
    Table,
    /// Something from outside, such as a picture, with its own width and height.
    Replaced(Option<(f32, f32)>),
    /// An inline element. It stands only in lines.
    Inline,
    Text(NodeId),
    Break,
    /// A place where a line may end.
    Chance,
}

#[derive(Default)]
pub struct BoxTree {
    pub boxes: Vec<Box>,
    /// The letters of each box of the kind Lines, once they are measured.
    pub inline: RefCell<HashMap<BoxId, Rc<Content>>>,
    pub root: Option<BoxId>,
}

/// More than this is no page.
pub const MOST_BOXES: usize = 5_000_000;

pub fn build(tree: &Tree, styles: &Styles) -> BoxTree {
    let mut first = Computed::first();
    // A border is 3 pixels wide before it has a style, and a box without an element has none.
    let border = Rc::make_mut(&mut first.border);
    for width in [
        &mut border.border_top_width,
        &mut border.border_right_width,
        &mut border.border_bottom_width,
        &mut border.border_left_width,
    ] {
        width.0 = 0.0;
    }
    let mut builder = Builder { tree, styles, first, boxes: Vec::new(), scrolled_by_window: None };
    let root = tree.children(DOCUMENT).find(|node| tree.element(*node).is_some());
    let style = root.and_then(|root| styles.get(root)).filter(|style| style.layout.display != Display::None);
    let root = style.map(|style| {
        let root = root.unwrap_or(DOCUMENT);
        let body = tree.children(root).find(|node| tree.element(*node).is_some_and(|e| e.name == n::BODY));
        let mut style = style.clone();
        // The lines of the whole page run as those of the body do.
        if let Some(body) = body.and_then(|body| styles.get(body)) {
            let is_shown = !matches!(body.layout.display, Display::None | Display::Contents);
            if is_shown && *body.paint.contain.0 == *"none" && *style.paint.contain.0 == *"none" {
                let text = Rc::make_mut(&mut Rc::make_mut(&mut style).text);
                (text.writing_mode, text.direction) = (body.text.writing_mode, body.text.direction);
            }
        }
        // The window takes what the body says of scroll bars if the root element says nothing, and the body does not scroll itself then.
        if style.layout.overflow_x == Overflow::Visible {
            let is_free = |node| styles.get(node).is_some_and(|s| *s.paint.contain.0 == *"none");
            builder.scrolled_by_window = body.filter(|body| is_free(root) && is_free(*body));
        }
        builder.element(root, style)
    });
    BoxTree { boxes: builder.boxes, root, ..BoxTree::default() }
}

struct Builder<'a> {
    tree: &'a Tree,
    styles: &'a Styles,
    first: Computed,
    boxes: Vec<Box>,
    scrolled_by_window: Option<NodeId>,
}

/// The children of one box while they are sorted into blocks and lines.
struct Children {
    /// The style that a box without an element takes after.
    style: Rc<Computed>,
    blocks: Vec<BoxId>,
    line: Vec<BoxId>,
    /// The inline boxes that are open at this point, outermost first.
    open: Vec<BoxId>,
}

impl Builder<'_> {
    fn add(&mut self, style: Rc<Computed>, node: Option<NodeId>, kind: Kind) -> BoxId {
        self.boxes.push(Box { style, node, kind, children: Vec::new(), is_cut: [false; 2], inside: Vec::new() });
        self.boxes.len() - 1
    }

    fn element(&mut self, node: NodeId, mut style: Rc<Computed>) -> BoxId {
        if self.scrolled_by_window == Some(node) {
            let layout = Rc::make_mut(&mut Rc::make_mut(&mut style).layout);
            (layout.overflow_x, layout.overflow_y) = (Overflow::Visible, Overflow::Visible);
        }
        let kind = self.kind(node, &style);
        let id = self.add(style.clone(), Some(node), kind);
        if matches!(kind, Kind::Replaced(_)) {
            return id;
        }
        let mut content = Children { style, blocks: Vec::new(), line: Vec::new(), open: Vec::new() };
        self.children(node, &mut content);
        if content.blocks.is_empty() && kind == Kind::Block && !self.is_blank(&content.line) {
            self.boxes[id].kind = Kind::Lines;
            self.boxes[id].children = content.line;
        } else {
            self.wrap(&mut content);
            self.boxes[id].children = content.blocks;
        }
        id
    }

    fn children(&mut self, parent: NodeId, content: &mut Children) {
        for node in self.tree.children(parent) {
            if self.boxes.len() > MOST_BOXES {
                return;
            }
            let Some(style) = self.styles.get(node).cloned() else {
                if let (Data::Text(_), Some(style)) = (&self.tree[node].data, self.styles.get(parent)) {
                    let text = self.add(style.clone(), None, Kind::Text(node));
                    self.put(text, content);
                }
                continue;
            };
            match style.layout.display {
                Display::None => {}
                _ if self.tree.element(node).is_some_and(|e| e.name == n::WBR) => {
                    let id = self.add(style, None, Kind::Chance);
                    self.put(id, content);
                }
                Display::Contents => self.children(node, content),
                Display::Inline | Display::Ruby | Display::RubyText | Display::Math
                    if !matches!(self.kind(node, &style), Kind::Replaced(_)) =>
                {
                    let is_break = self.tree.element(node).is_some_and(|e| e.name == n::BR);
                    let id = self.add(style, Some(node), if is_break { Kind::Break } else { Kind::Inline });
                    self.put(id, content);
                    content.open.push(id);
                    self.children(node, content);
                    content.open.pop();
                }
                _ => {
                    let id = self.element(node, style.clone());
                    // What is out of the flow stands in a line only if one is open there.
                    let is_in_line = !content.open.is_empty() || !self.is_blank(&content.line);
                    if is_inline_level(&style) || is_out_of_flow(&style) && is_in_line {
                        self.put(id, content);
                    } else {
                        self.block(id, content);
                    }
                }
            }
        }
    }

    /// A piece of a line, in the innermost inline box.
    fn put(&mut self, id: BoxId, content: &mut Children) {
        match content.open.last() {
            Some(open) => self.boxes[*open].children.push(id),
            None => content.line.push(id),
        }
    }

    /// A block among the lines. It ends the line, and the inline boxes around it go on after it as new pieces.
    fn block(&mut self, id: BoxId, content: &mut Children) {
        self.boxes[id].inside = content.open.iter().filter_map(|open| self.boxes[*open].node).collect();
        self.wrap(content);
        content.blocks.push(id);
        let mut around: Option<BoxId> = None;
        for open in &mut content.open {
            let (style, node) = (self.boxes[*open].style.clone(), self.boxes[*open].node);
            self.boxes[*open].is_cut[1] = true;
            *open = self.add(style, node, Kind::Inline);
            self.boxes[*open].is_cut[0] = true;
            match around {
                Some(around) => self.boxes[around].children.push(*open),
                None => content.line.push(*open),
            }
            around = Some(*open);
        }
    }

    /// Puts what stands on the open line into a box without an element, unless it is only white space.
    fn wrap(&mut self, content: &mut Children) {
        let line = std::mem::take(&mut content.line);
        if self.is_blank(&line) {
            return;
        }
        let mut style = Computed::child_of(&content.style, &self.first);
        Rc::make_mut(&mut style.layout).display = Display::Block;
        let id = self.add(Rc::new(style), None, Kind::Lines);
        self.boxes[id].children = line;
        content.blocks.push(id);
    }

    /// Nothing but white space that disappears.
    fn is_blank(&self, line: &[BoxId]) -> bool {
        line.iter().all(|id| match self.boxes[*id].kind {
            Kind::Text(node) => is_white(self.tree, node, &self.boxes[*id].style),
            _ => false,
        })
    }

    fn kind(&self, node: NodeId, style: &Computed) -> Kind {
        use Display::*;
        if let Some(size) = natural_size(self.tree, node) {
            return Kind::Replaced(size);
        }
        match style.layout.display {
            Flex | InlineFlex => Kind::Flex,
            Grid | InlineGrid => Kind::Grid,
            Table | InlineTable => Kind::Table,
            _ => Kind::Block,
        }
    }
}

pub fn is_white(tree: &Tree, text: NodeId, style: &Computed) -> bool {
    let Data::Text(text) = &tree[text].data else { return true };
    let is_kept = |c: char| match style.text.white_space_collapse {
        WhiteSpaceCollapse::Collapse => false,
        WhiteSpaceCollapse::PreserveBreaks => c == '\n',
        _ => true,
    };
    text.chars().all(|c| c.is_ascii_whitespace() && !is_kept(c))
}

pub fn is_inline_level(style: &Computed) -> bool {
    is_inline_display(style.layout.display)
}

pub fn is_inline_display(display: Display) -> bool {
    use Display::*;
    matches!(
        display,
        Inline
            | InlineBlock
            | InlineFlex
            | InlineGrid
            | InlineTable
            | InlineListItem
            | InlineBlockListItem
            | WebkitInlineBox
            | Ruby
            | RubyText
            | Math
    )
}

/// Absolute and fixed boxes. They wait for the box that holds them.
pub fn is_away(style: &Computed) -> bool {
    matches!(style.layout.position, Position::Absolute | Position::Fixed)
}

pub fn is_out_of_flow(style: &Computed) -> bool {
    is_away(style) || style.layout.float != Float::None
}

/// STAND-IN for phase 5b: what comes from outside. The outer None is an element with boxes inside, and the inner one has no size of its own.
fn natural_size(tree: &Tree, node: NodeId) -> Option<Option<(f32, f32)>> {
    let element = tree.element(node)?;
    if element.ns == Ns::Svg {
        return (element.name == n::SVG).then_some(Some((300.0, 150.0)));
    }
    if element.ns != Ns::Html {
        return None;
    }
    let number = |name| tree.attr(node, name).and_then(|value| value.trim().parse::<u32>().ok());
    match element.name {
        n::CANVAS => Some(Some((number(n::WIDTH).unwrap_or(300) as f32, number(n::HEIGHT).unwrap_or(150) as f32))),
        n::VIDEO | n::IFRAME | n::EMBED | n::OBJECT => Some(Some((300.0, 150.0))),
        n::IMG | n::INPUT | n::SELECT | n::TEXTAREA | n::PROGRESS => Some(None),
        _ => None,
    }
}
