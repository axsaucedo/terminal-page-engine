//! From elements to boxes: which there are, what is inside which, and what kind each is.

use super::geometry::{Axes, Flow};
use super::inline::{Content, generated};
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns, Tree};
use crate::style::properties::{Computed, Display, Float, Overflow, Position, Size, TransformStyle, WhiteSpaceCollapse};
use crate::style::values::Length;
use crate::style::{Pseudo, Styles};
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
    /// The inline boxes around a block, whose rectangle holds it too.
    pub inside: Vec<BoxId>,
    /// For an absolute box what it is placed in. None is the window.
    pub holder: Option<Holder>,
    /// The axes in which its own style lets it scroll, also if the window does it in its place.
    pub scrolled: Axes<bool>,
}

/// The box that an absolute box is placed in, or an inline element whose lines stand in that box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holder {
    pub block: BoxId,
    pub inline: Option<NodeId>,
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
    /// The text of ::before or ::after, which its style holds.
    Generated,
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
    let mut builder = Builder { tree, styles, first, boxes: Vec::new(), scrolled_by_window: None, holders: [None; 2] };
    let root = tree.children(DOCUMENT).find(|node| tree.element(*node).is_some());
    let style = root.and_then(|root| styles.get(root)).filter(|style| style.layout.display != Display::None);
    let root = style.map(|style| {
        let root = root.unwrap_or(DOCUMENT);
        let body = tree.children(root).find(|node| tree.element(*node).is_some_and(|e| e.name == n::BODY));
        let mut style = style.clone();
        let is_free = |s: &Computed| {
            let kind = &s.layout.container_type;
            *s.paint.contain.0 == *"none" && !kind.has("size") && !kind.has("inline-size")
        };
        // The lines of the whole page run as those of the body do.
        if let Some(body) = body.and_then(|body| styles.get(body)) {
            let is_shown = !matches!(body.layout.display, Display::None | Display::Contents);
            if is_shown && is_free(body) && is_free(&style) {
                let text = Rc::make_mut(&mut Rc::make_mut(&mut style).text);
                (text.writing_mode, text.direction) = (body.text.writing_mode, body.text.direction);
            }
        }
        // The window takes what the root element says of scroll bars, or the body if that says nothing. The one it takes from does not scroll.
        let is_silent = style.layout.overflow_x == Overflow::Visible;
        builder.scrolled_by_window = if is_silent && is_free(&style) {
            body.filter(|body| styles.get(*body).is_some_and(|body| is_free(body)))
        } else {
            Some(root)
        };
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
    /// What an absolute box would be placed in at this point, and a fixed one.
    holders: [Option<Holder>; 2],
}

/// The children of one box while they are sorted into blocks and lines.
struct Children {
    of: BoxId,
    /// The style that a box without an element takes after.
    style: Rc<Computed>,
    blocks: Vec<BoxId>,
    line: Vec<BoxId>,
    /// The inline boxes that are open at this point, outermost first.
    open: Vec<BoxId>,
}

impl Builder<'_> {
    fn add(&mut self, style: Rc<Computed>, node: Option<NodeId>, kind: Kind) -> BoxId {
        let scrolled = scrolled(&style);
        self.boxes.push(Box { style, node, kind, children: Vec::new(), is_cut: [false; 2], inside: Vec::new(), holder: None, scrolled });
        self.boxes.len() - 1
    }

    fn element(&mut self, node: NodeId, mut style: Rc<Computed>) -> BoxId {
        let own = scrolled(&style);
        if self.scrolled_by_window == Some(node) {
            let layout = Rc::make_mut(&mut Rc::make_mut(&mut style).layout);
            (layout.overflow_x, layout.overflow_y) = (Overflow::Visible, Overflow::Visible);
        }
        let kind = self.kind(node, &style);
        let id = self.add(style.clone(), Some(node), kind);
        self.boxes[id].scrolled = own;
        self.boxes[id].holder = self.holders[(style.layout.position == Position::Fixed) as usize];
        if matches!(kind, Kind::Replaced(_)) {
            return id;
        }
        let before = self.hold(&style, Holder { block: id, inline: None });
        let mut content = Children { of: id, style, blocks: Vec::new(), line: Vec::new(), open: Vec::new() };
        self.children(node, &mut content);
        self.holders = before;
        self.fill(id, content);
        id
    }

    fn fill(&mut self, id: BoxId, mut content: Children) {
        // Floats and nothing else are blocks, and else they stand in the lines that go around them.
        if content.blocks.is_empty() && self.boxes[id].kind == Kind::Block && !self.is_blank(&content.line) {
            self.boxes[id].kind = Kind::Lines;
            self.boxes[id].children = content.line;
        } else {
            self.wrap(&mut content);
            self.boxes[id].children = content.blocks;
        }
    }

    /// Makes a box the holder of the absolute boxes in it, if it is one. Gives back what was there before.
    fn hold(&mut self, style: &Computed, holder: Holder) -> [Option<Holder>; 2] {
        let before = self.holders;
        for (place, is_holder) in self.holders.iter_mut().zip(holds(style, holder.inline.is_some())) {
            if is_holder {
                *place = Some(holder);
            }
        }
        before
    }

    fn children(&mut self, parent: NodeId, content: &mut Children) {
        self.generated(parent, Pseudo::Before, content);
        let (tree, summary) = (self.tree, summary_of_closed(self.tree, parent));
        if let Some(summary) = summary {
            self.some(tree.children(parent).filter(|node| Some(*node) == summary), parent, content);
            // Chromium lays out what is closed, but its box has no height.
            let mut style = Computed::child_of(&content.style, &self.first);
            let layout = Rc::make_mut(&mut style.layout);
            (layout.display, layout.height) = (Display::Block, Size::Length(Length::Px(0.0)));
            (layout.overflow_x, layout.overflow_y) = (Overflow::Hidden, Overflow::Hidden);
            let style = Rc::new(style);
            let id = self.add(style.clone(), None, Kind::Block);
            let mut closed = Children { of: id, style, blocks: Vec::new(), line: Vec::new(), open: Vec::new() };
            self.some(tree.children(parent).filter(|node| Some(*node) != summary), parent, &mut closed);
            self.fill(id, closed);
            self.whole(id, content);
        } else {
            self.some(tree.children(parent), parent, content);
        }
        self.generated(parent, Pseudo::After, content);
    }

    fn some(&mut self, nodes: impl Iterator<Item = NodeId>, parent: NodeId, content: &mut Children) {
        for node in nodes {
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
                    let before = self.hold(&style, Holder { block: content.of, inline: Some(node) });
                    let id = self.add(style, Some(node), if is_break { Kind::Break } else { Kind::Inline });
                    self.put(id, content);
                    content.open.push(id);
                    self.children(node, content);
                    content.open.pop();
                    self.holders = before;
                }
                _ => {
                    let id = self.element(node, style);
                    self.whole(id, content);
                }
            }
        }
    }

    /// A box that is laid out on its own, in a line or as a block.
    fn whole(&mut self, id: BoxId, content: &mut Children) {
        let style = &self.boxes[id].style;
        // What is out of the flow stands in a line only if one is open there.
        let is_in_line = !content.open.is_empty() || !self.is_blank(&content.line);
        let is_float = !is_away(style) && style.layout.float != Float::None;
        if is_inline_level(style.layout.display) || is_float || is_away(style) && is_in_line {
            self.put(id, content);
        } else {
            self.block(id, content);
        }
    }

    /// The box of ::before or ::after. STAND-IN for phase 5b: only its texts are in it, and no counters, quotes or pictures.
    fn generated(&mut self, parent: NodeId, which: Pseudo, content: &mut Children) {
        let Some(style) = self.styles.pseudo.get(&(parent, which)).cloned() else { return };
        match style.layout.display {
            Display::None | Display::Contents => {}
            Display::Inline => {
                let text = self.add(style.clone(), None, Kind::Generated);
                let id = self.add(style, None, Kind::Inline);
                self.boxes[id].children.push(text);
                self.put(id, content);
            }
            display => {
                let holder = self.holders[(style.layout.position == Position::Fixed) as usize];
                let text = self.add(style.clone(), None, Kind::Generated);
                let mut kind = kind_of(display);
                if kind == Kind::Block && !self.is_blank(&[text]) {
                    kind = Kind::Lines;
                }
                let id = self.add(style, None, kind);
                self.boxes[id].holder = holder;
                if kind == Kind::Lines {
                    self.boxes[id].children.push(text);
                }
                self.whole(id, content);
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
        self.boxes[id].inside = content.open.clone();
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
        let is_float = |id: &BoxId| is_out_of_flow(&self.boxes[*id].style) && !matches!(self.boxes[*id].kind, Kind::Text(_) | Kind::Generated);
        // The floats before the first words are blocks of their own, as in Chromium.
        let first = line.iter().position(|id| !self.is_blank(&[*id])).unwrap_or(line.len());
        content.blocks.extend(line[..first].iter().filter(|id| is_float(id)));
        let line = line[first..].to_vec();
        if line.is_empty() {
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
            Kind::Text(node) => match &self.tree[node].data {
                Data::Text(text) => is_white(text, &self.boxes[*id].style),
                _ => true,
            },
            _ if !is_away(&self.boxes[*id].style) && is_out_of_flow(&self.boxes[*id].style) => true,
            Kind::Generated => is_white(&generated(&self.boxes[*id].style), &self.boxes[*id].style),
            _ => false,
        })
    }

    fn kind(&self, node: NodeId, style: &Computed) -> Kind {
        natural_size(self.tree, node).map_or(kind_of(style.layout.display), Kind::Replaced)
    }
}

fn scrolled(style: &Computed) -> Axes<bool> {
    let scrolls = |overflow| !matches!(overflow, Overflow::Visible | Overflow::Clip);
    Axes::new(scrolls(style.layout.overflow_x), scrolls(style.layout.overflow_y)).turned(Flow::of(style).is_vertical())
}

fn kind_of(display: Display) -> Kind {
    use Display::*;
    match display {
        Flex | InlineFlex => Kind::Flex,
        Grid | InlineGrid => Kind::Grid,
        Table | InlineTable => Kind::Table,
        _ => Kind::Block,
    }
}

/// For a details element that is not open, the child that still shows, if there is one.
pub fn summary_of_closed(tree: &Tree, node: NodeId) -> Option<Option<NodeId>> {
    let is = |node: NodeId, name| tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == name);
    (is(node, n::DETAILS) && tree.attr(node, n::OPEN).is_none())
        .then(|| tree.children(node).find(|child| is(*child, n::SUMMARY)))
}

fn is_white(text: &str, style: &Computed) -> bool {
    let is_kept = |c: char| match style.text.white_space_collapse {
        WhiteSpaceCollapse::Collapse => false,
        WhiteSpaceCollapse::PreserveBreaks => c == '\n',
        _ => true,
    };
    text.chars().all(|c| c.is_ascii_whitespace() && !is_kept(c))
}

pub fn is_inline_level(display: Display) -> bool {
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

/// Whether absolute boxes in it are placed in this box, and whether fixed ones are.
pub fn holds(style: &Computed, is_inline: bool) -> [bool; 2] {
    let p = &style.paint;
    let will = |names: &[&str]| *p.will_change.0 != *"auto" && names.iter().any(|name| p.will_change.has(name));
    let contains = |word| p.contain.has(word);
    let visibility = &style.extra.content_visibility;
    let is_any = p.filter.is_some() || p.backdrop_filter.is_some() || will(&["filter", "backdrop-filter"]);
    // These mean nothing for an inline element.
    let is_block = !is_inline
        && (is_transformed(style)
            || p.perspective.is_some()
            || p.transform_style == TransformStyle::Preserve3d
            || will(&["transform", "translate", "rotate", "scale", "perspective", "contain"])
            || *p.contain.0 != *"none" && ["layout", "paint", "content", "strict"].into_iter().any(contains)
            || visibility.has("auto"));
    let for_fixed = is_any || is_block;
    [for_fixed || style.layout.position != Position::Static || will(&["position"]), for_fixed]
}

pub fn is_transformed(style: &Computed) -> bool {
    let p = &style.paint;
    !p.transform.0.is_empty() || p.translate.is_some() || p.rotate.is_some() || p.scale.is_some()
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
