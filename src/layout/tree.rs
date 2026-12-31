//! From elements to boxes: which there are, what is inside which, and what kind each is.

use super::controls;
use super::geometry::{Axes, Flow, Sides};
use super::counters::{Counters, is_list_item, written};
use super::inline::{Content, language_of};
use crate::text::instead;
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns, Tree};
use crate::pictures::{Natural, natural_of_svg};
use crate::style::properties::{
    Line as Stroke, Auto, Computed, Content as Written, ContentPart, CounterStyle, Display, Float, Image, ListStylePosition, Overflow, Position, Size, TextTransform,
    TransformStyle, UnicodeBidi, WhiteSpaceCollapse, Words,
};
use crate::style::values::{Color, Length};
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
    /// The box beside a list item that holds its number or its bullet.
    pub marker: Option<BoxId>,
    /// The legend of a fieldset, which stands on its upper border.
    pub legend: Option<BoxId>,
    /// It is a marker in the line that ends with a space, and other spaces after that one fold.
    pub ends_in_space: bool,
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
    /// A row, a group of rows, a column or a group of columns. Only the table around it lays it out.
    TablePart,
    /// Something from outside, such as a picture, with its own width and height.
    Replaced(Natural),
    /// An inline element. It stands only in lines.
    Inline,
    Text(NodeId),
    /// A text that no node holds, by its number among the words of the tree.
    Generated(usize),
    Break,
    /// A place where a line may end.
    Chance,
}

#[derive(Default)]
pub struct BoxTree {
    pub boxes: Vec<Box>,
    /// The texts of ::marker, ::before and ::after.
    pub words: Vec<String>,
    /// The letters of each box of the kind Lines, once they are measured.
    pub inline: RefCell<HashMap<BoxId, Rc<Content>>>,
    pub root: Option<BoxId>,
    /// What is seen in a box of the kind Replaced that no element stands behind.
    pub drawn: HashMap<BoxId, Drawn>,
    /// The borders of cells that share them with their neighbours: top, right, bottom and left.
    pub edges: HashMap<BoxId, [Option<Edge>; 4]>,
}

pub enum Drawn {
    /// The word of list-style-type, and how high the letters beside it are.
    Bullet(Rc<str>, f32),
    Picture(Image),
    /// The sign for a picture that is missing.
    Missing,
}

/// The border that won where two cells meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub width: f32,
    pub line: Stroke,
    pub color: Color,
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
    let mut builder = Builder { drawn: HashMap::new(), tree, styles, first, boxes: Vec::new(), words: Vec::new(), counters: Counters::default(), scrolled_by_window: None, holders: [None; 2] };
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
        builder.counters.enter(tree, Some(root), &style);
        builder.element(root, style)
    });
    BoxTree { boxes: builder.boxes, words: builder.words, drawn: builder.drawn, root, ..BoxTree::default() }
}

pub struct Builder<'a> {
    pub tree: &'a Tree,
    pub styles: &'a Styles,
    pub first: Computed,
    pub boxes: Vec<Box>,
    words: Vec<String>,
    drawn: HashMap<BoxId, Drawn>,
    counters: Counters,
    scrolled_by_window: Option<NodeId>,
    /// What an absolute box would be placed in at this point, and a fixed one.
    holders: [Option<Holder>; 2],
}

/// The children of one box while they are sorted into blocks and lines.
pub struct Children {
    of: BoxId,
    /// The style that a box without an element takes after.
    pub style: Rc<Computed>,
    pub blocks: Vec<BoxId>,
    line: Vec<BoxId>,
    /// The inline boxes that are open at this point, outermost first.
    open: Vec<BoxId>,
    /// The table or the part of one that nobody wrote, around parts that stand where they cannot, and white space that may stand between two of them.
    stray: Option<std::boxed::Box<Children>>,
    between: Vec<BoxId>,
}

/// What is looking for its place among the children of a box.
#[derive(Clone, Copy, PartialEq)]
enum Child {
    Box(Display),
    /// An absolute box, whatever its display.
    Away,
    /// A text of nothing but white space.
    White,
}

impl Children {
    fn new(of: BoxId, style: Rc<Computed>) -> Children {
        Children { of, style, blocks: Vec::new(), line: Vec::new(), open: Vec::new(), stray: None, between: Vec::new() }
    }

    /// The box that must stand between this one and a child with that display. None if the child can stand right in it.
    fn missing(&self, child: Display) -> Option<Display> {
        use Display::*;
        use std::option::Option::None;
        let is_part = is_table_part(child);
        match self.style.layout.display {
            Table | InlineTable if matches!(child, TableCell | TableRow) || !is_part => Some(TableRowGroup),
            TableRowGroup | TableHeaderGroup | TableFooterGroup if child != TableRow => Some(TableRow),
            TableRow if child != TableCell => Some(TableCell),
            Table | InlineTable | TableRowGroup | TableHeaderGroup | TableFooterGroup | TableRow => None,
            TableColumnGroup | TableColumn => None,
            _ if is_part && self.open.is_empty() => Some(Table),
            _ if is_part => Some(InlineTable),
            _ => None,
        }
    }
}

impl Builder<'_> {
    pub fn add(&mut self, style: Rc<Computed>, node: Option<NodeId>, kind: Kind) -> BoxId {
        let scrolled = scrolled(&style);
        self.boxes.push(Box { style, node, kind, children: Vec::new(), is_cut: [false; 2], inside: Vec::new(), holder: None, scrolled, marker: None, legend: None, ends_in_space: false });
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
        let mut content = Children::new(id, style);
        if is_list_item(content.style.layout.display) {
            self.boxes[id].marker = self.marker(Some(node), &mut content);
        }
        self.children(node, &mut content);
        self.holders = before;
        self.fill(id, content);
        if self.is(node, n::FIELDSET) {
            let legend = self.boxes[id].children.iter().position(|child| self.is_legend(*child));
            self.boxes[id].legend = legend.map(|at| self.boxes[id].children.remove(at));
        }
        id
    }

    fn is(&self, node: NodeId, name: n::Name) -> bool {
        self.tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == name)
    }

    fn is_legend(&self, id: BoxId) -> bool {
        self.boxes[id].node.is_some_and(|node| self.is(node, n::LEGEND)) && !is_out_of_flow(&self.boxes[id].style)
    }

    /// The children among which something belongs, with the parts of a table around it that are missing. None if it has no place at all.
    fn place<'c>(&mut self, content: &'c mut Children, child: Child) -> Option<&'c mut Children> {
        use Display::*;
        use std::option::Option::None;
        let around = content.style.layout.display;
        let is_table = matches!(around, Table | InlineTable | TableRow | TableRowGroup | TableHeaderGroup | TableFooterGroup);
        if around == TableColumn || around == TableColumnGroup && child != Child::Box(TableColumn) {
            return None;
        }
        let Child::Box(display) = child else {
            // Neither of these two makes a part of a table, but a cell that is open takes them.
            return match content.stray.is_some() && is_table {
                true => self.place(content.stray.as_mut()?, child),
                false => (!is_table || child == Child::Away).then_some(content),
            };
        };
        let Some(missing) = content.missing(display) else {
            self.close(content);
            return Some(content);
        };
        if content.stray.as_ref().is_none_or(|stray| stray.style.layout.display != missing) {
            self.close(content);
            let mut style = Computed::child_of(&content.style, &self.first);
            Rc::make_mut(&mut style.layout).display = missing;
            let style = Rc::new(style);
            let id = self.add(style.clone(), None, kind_of(missing));
            content.stray = Some(std::boxed::Box::new(Children::new(id, style)));
        }
        content.between.clear();
        self.place(content.stray.as_mut()?, child)
    }

    /// A text among the children. White space between the parts of a table is nothing.
    fn text(&mut self, id: BoxId, content: &mut Children) {
        let is_white = match self.boxes[id].kind {
            Kind::Text(node) => matches!(&self.tree[node].data, Data::Text(text) if text.chars().all(|c| c.is_ascii_whitespace())),
            Kind::Generated(words) => self.words[words].chars().all(|c| c.is_ascii_whitespace()),
            _ => false,
        };
        let child = if is_white { Child::White } else { Child::Box(Display::Inline) };
        match self.place(content, child) {
            Some(content) if content.stray.is_some() => content.between.push(id),
            Some(content) => self.put(id, content),
            None => {}
        }
    }

    /// Ends what is open around stray parts of a table.
    fn close(&mut self, content: &mut Children) {
        if let Some(stray) = content.stray.take() {
            let id = stray.of;
            self.fill(id, *stray);
            self.whole(id, content);
        }
        for id in std::mem::take(&mut content.between) {
            self.put(id, content);
        }
    }

    fn fill(&mut self, id: BoxId, mut content: Children) {
        self.close(&mut content);
        // A list item with nothing in it has a line all the same, for its marker.
        if self.boxes[id].marker.is_some() && content.blocks.is_empty() && self.is_blank(&content.line) {
            let line = self.add(Rc::new(Computed::child_of(&content.style, &self.first)), None, Kind::Chance);
            content.line.push(line);
        }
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
            if summary.is_none() {
                self.usual_summary(content);
            }
            self.some(tree.children(parent).filter(|node| Some(*node) == summary), parent, content);
            // Chromium lays out what is closed, but its box has no height.
            let mut style = Computed::child_of(&content.style, &self.first);
            let layout = Rc::make_mut(&mut style.layout);
            (layout.display, layout.height) = (Display::Block, Size::Length(Length::Px(0.0)));
            (layout.overflow_x, layout.overflow_y) = (Overflow::Hidden, Overflow::Hidden);
            let style = Rc::new(style);
            let id = self.add(style.clone(), None, Kind::Block);
            let mut closed = Children::new(id, style);
            self.some(tree.children(parent).filter(|node| Some(*node) != summary), parent, &mut closed);
            self.fill(id, closed);
            self.whole(id, content);
        } else if self.is(parent, n::DETAILS) && !tree.children(parent).any(|child| self.is(child, n::SUMMARY)) {
            self.usual_summary(content);
            self.some(tree.children(parent), parent, content);
        } else if self.is_missing(parent) {
            self.put_instead(parent, content);
        } else if !self.put_control(parent, content) {
            self.some(tree.children(parent), parent, content);
        }
        self.generated(parent, Pseudo::After, content);
    }

    fn some(&mut self, nodes: impl Iterator<Item = NodeId>, parent: NodeId, content: &mut Children) {
        for node in nodes {
            if self.boxes.len() > MOST_BOXES {
                return;
            }
            let Some(mut style) = self.styles.get(node).cloned() else {
                if let (Data::Text(_), Some(style)) = (&self.tree[node].data, self.styles.get(parent)) {
                    let id = self.add(style.clone(), None, Kind::Text(node));
                    self.text(id, content);
                }
                continue;
            };
            if style.layout.display == Display::None || self.is_nothing(node) {
                continue;
            }
            // The words for a missing picture are no part of a table, whatever it says, and stand in a line.
            if is_table_part(style.layout.display) && !is_away(&style) && self.is_missing(node) {
                Rc::make_mut(&mut Rc::make_mut(&mut style).layout).display = Display::Inline;
            }
            let style = if self.is_missing(node) { self.without_picture(node, style) } else { self.control_style(node, style) };
            let mut style = style;
            if is_inline_level(style.layout.display) && self.is(node, n::LEGEND) && self.is(parent, n::FIELDSET) {
                Rc::make_mut(&mut Rc::make_mut(&mut style).layout).display = Display::Block;
            }
            let place = match style.layout.display {
                Display::Contents => Some(&mut *content),
                _ if is_away(&style) => self.place(content, Child::Away),
                // What comes from outside is no part of a table, whatever it says.
                _ if matches!(self.kind(node, &style), Kind::Replaced(_)) => self.place(content, Child::Box(Display::Inline)),
                display => self.place(content, Child::Box(display)),
            };
            let Some(content) = place else { continue };
            // The end of a line stays one, also among items.
            let is_break = self.tree.element(node).is_some_and(|e| e.name == n::BR);
            self.counters.enter(self.tree, Some(node), &style);
            match style.layout.display {
                _ if self.tree.element(node).is_some_and(|e| e.name == n::WBR) => {
                    let id = self.add(style, None, Kind::Chance);
                    self.put(id, content);
                }
                Display::Contents => self.children(node, content),
                display
                    if is_break
                        || matches!(display, Display::Inline | Display::Ruby | Display::RubyText | Display::Math)
                            && !matches!(self.kind(node, &style), Kind::Replaced(_)) =>
                {
                    let before = self.hold(&style, Holder { block: content.of, inline: Some(node) });
                    let id = self.add(style, Some(node), if is_break { Kind::Break } else { Kind::Inline });
                    self.put(id, content);
                    content.open.push(id);
                    self.children(node, content);
                    self.close(content);
                    content.open.pop();
                    self.holders = before;
                }
                _ => {
                    let id = self.element(node, style);
                    self.whole(id, content);
                }
            }
            self.counters.leave();
        }
    }

    /// Details without a summary have one that says so.
    fn usual_summary(&mut self, content: &mut Children) {
        let mut style = Computed::child_of(&content.style, &self.first);
        Rc::make_mut(&mut style.layout).display = Display::Block;
        let id = self.add(Rc::new(style), None, Kind::Lines);
        let (inner, mut out) = (Rc::new(Computed::child_of(&self.boxes[id].style, &self.first)), Vec::new());
        self.words(&mut "Details".to_string(), &inner, &mut out);
        self.boxes[id].children = out;
        content.blocks.push(id);
    }

    /// A picture that cannot be had: its words stand for it.
    fn is_missing(&self, node: NodeId) -> bool {
        self.tree.element(node).is_some_and(|e| e.ns == Ns::Html && (e.name == n::IMG || e.name == n::INPUT && self.tree.attr(node, n::TYPE).is_some_and(|kind| kind.eq_ignore_ascii_case("image")))) && self.styles.pictures.of(node).flatten().is_none()
    }

    /// As in Chromium, an embed element without an address makes no box.
    fn is_nothing(&self, node: NodeId) -> bool {
        self.tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == n::EMBED) && [n::SRC, n::TYPE].iter().all(|name| self.tree.attr(node, *name).is_none())
    }

    /// The words for a missing picture, and whether there is a small sign before them.
    fn instead(&self, node: NodeId) -> (&str, bool) {
        let get = |name| self.tree.attr(node, name);
        if self.tree.element(node).is_some_and(|e| e.name == n::INPUT) {
            return (get(n::ALT).or(get(n::TITLE)).filter(|words| !words.trim().is_empty()).unwrap_or("Submit"), true);
        }
        let words = get(n::ALT).or(get(n::TITLE)).unwrap_or("").trim();
        (words, !words.is_empty() || get(n::ALT) != Some("") && get(n::SRC).or(get(n::SRCSET)).is_some())
    }

    /// In a line Chromium takes the asked size of a missing picture only if it has no words and both sides are given.
    fn without_picture(&self, node: NodeId, mut style: Rc<Computed>) -> Rc<Computed> {
        let is_sized = !matches!(style.layout.width, Size::Auto) && !matches!(style.layout.height, Size::Auto) && self.instead(node).0.is_empty();
        if style.layout.display == Display::Inline {
            let layout = Rc::make_mut(&mut Rc::make_mut(&mut style).layout);
            layout.display = Display::InlineBlock;
            if !is_sized {
                (layout.width, layout.height, layout.aspect_ratio) = (Size::Auto, Size::Auto, self.first.layout.aspect_ratio.clone());
            }
        }
        style
    }

    fn put_instead(&mut self, node: NodeId, content: &mut Children) {
        let (words, has_sign) = self.instead(node);
        let (mut words, mut out) = (words.to_string(), Vec::new());
        if has_sign {
            let mut style = Computed::child_of(&content.style, &self.first);
            Rc::make_mut(&mut style.layout).float = Float::Left;
            let sign = self.add(Rc::new(style), None, Kind::Replaced(Natural::new(16.0, 16.0)));
            self.drawn.insert(sign, Drawn::Missing);
            out.push(sign);
        }
        let style = Rc::new(Computed::child_of(&content.style, &self.first));
        self.words(&mut words, &style, &mut out);
        content.line.extend(out);
    }

    /// A box that is laid out on its own, in a line or as a block.
    fn whole(&mut self, id: BoxId, content: &mut Children) {
        let style = &self.boxes[id].style;
        // What is out of the flow stands in a line only if one is open there.
        let is_in_line = !content.open.is_empty() || !self.is_blank(&content.line);
        let is_float = !is_away(style) && style.layout.float != Float::None;
        // Among items everything but text is a block, whatever stands before it.
        if content.style.layout.blockifies {
            self.block(id, content);
        } else if is_inline_level(style.layout.display) || is_float || is_away(style) && is_in_line {
            self.put(id, content);
        } else {
            self.block(id, content);
        }
    }

    /// The box of ::before or ::after.
    fn generated(&mut self, parent: NodeId, which: Pseudo, content: &mut Children) {
        let Some(style) = self.styles.pseudo.get(&(parent, which)).cloned() else { return };
        if style.layout.display == Display::None {
            return;
        }
        let place = match style.layout.display {
            Display::Contents => Some(&mut *content),
            _ if is_away(&style) => self.place(content, Child::Away),
            display => self.place(content, Child::Box(display)),
        };
        let Some(content) = place else { return };
        self.counters.enter(self.tree, None, &style);
        match style.layout.display {
            Display::Contents => self.parts(parent, &style).into_iter().for_each(|id| self.text(id, content)),
            Display::Inline => {
                let id = self.add(style.clone(), None, Kind::Inline);
                self.boxes[id].children = self.parts(parent, &style);
                self.put(id, content);
            }
            display => {
                let id = self.add(style.clone(), None, kind_of(display));
                self.boxes[id].holder = self.holders[(style.layout.position == Position::Fixed) as usize];
                let mut own = Children::new(id, style.clone());
                if is_list_item(display) {
                    self.boxes[id].marker = self.marker(None, &mut own);
                }
                self.parts(parent, &style).into_iter().for_each(|part| self.text(part, &mut own));
                self.fill(id, own);
                self.whole(id, content);
            }
        }
        self.counters.leave();
    }

    /// What the property content says: texts and pictures.
    fn parts(&mut self, node: NodeId, style: &Rc<Computed>) -> Vec<BoxId> {
        let Written::Parts(parts, _) = &style.extra.content else { return Vec::new() };
        let inner = Rc::new(Computed::child_of(style, &self.first));
        let (mut out, mut words) = (Vec::new(), String::new());
        for part in parts {
            let is_open = matches!(part, ContentPart::OpenQuote | ContentPart::NoOpenQuote);
            match part {
                ContentPart::Text(text) => words.push_str(text),
                ContentPart::Counter(name, between, style) => words.push_str(&self.counters.write(name, between.as_deref(), style)),
                ContentPart::OpenQuote | ContentPart::CloseQuote | ContentPart::NoOpenQuote | ContentPart::NoCloseQuote => {
                    let is_silent = matches!(part, ContentPart::NoOpenQuote | ContentPart::NoCloseQuote);
                    let language = language_of(self.tree, self.tree[node].parent);
                    words.push_str(&self.counters.quote(is_open, is_silent, &style.list.quotes, language));
                }
                ContentPart::Image(image) => {
                    let Some(natural) = self.styles.pictures.styled(image) else { continue };
                    self.words(&mut words, &inner, &mut out);
                    let picture = self.add(inner.clone(), None, Kind::Replaced(natural));
                    self.drawn.insert(picture, Drawn::Picture(image.clone()));
                    out.push(picture);
                }
            }
        }
        self.words(&mut words, &inner, &mut out);
        out
    }

    pub fn words(&mut self, words: &mut String, style: &Rc<Computed>, out: &mut Vec<BoxId>) {
        if !words.is_empty() {
            self.words.push(std::mem::take(words));
            out.push(self.add(style.clone(), None, Kind::Generated(self.words.len() - 1)));
        }
    }

    /// The marker of a list item: the first thing on its line, or a box beside it, which it gives back. How large a bullet is and how far away it stands is
    /// measured from Chromium.
    fn marker(&mut self, node: Option<NodeId>, content: &mut Children) -> Option<BoxId> {
        let item = content.style.clone();
        let own = node.and_then(|node| self.styles.pseudo.get(&(node, Pseudo::Marker)));
        let mut style = own.map_or_else(|| Computed::child_of(&item, &self.first), |own| (**own).clone());
        let is_inside = item.list.list_style_position == ListStylePosition::Inside;
        let layout = Rc::make_mut(&mut style.layout);
        layout.display = if is_inside { Display::Inline } else { Display::Block };
        layout.unicode_bidi = UnicodeBidi::Isolate;
        let text = Rc::make_mut(&mut style.text);
        (text.white_space_collapse, text.text_wrap_mode) = (WhiteSpaceCollapse::Preserve, item.text.text_wrap_mode);
        (text.text_transform, text.text_indent) = (TextTransform::None, self.first.text.text_indent.clone());
        // Numbers stand under each other, unless the page says something else for the marker.
        if style.font.font_variant_numeric == item.font.font_variant_numeric {
            Rc::make_mut(&mut style.font).font_variant_numeric = Words::of("tabular-nums");
        }
        let style = Rc::new(style);
        let flow = Flow::of(&item);
        let ascent = self.styles.fonts.metrics(&style.font).ascent as i32;
        let size = style.font.drawn_size();
        // A box of this width with this much before and after it.
        let spaced = |mut own: Computed, before: f32, after: f32| {
            let layout = Rc::make_mut(&mut own.layout);
            let sides = flow.edges(Sides { inline_start: before, inline_end: after, ..Sides::default() });
            [layout.margin_top, layout.margin_right, layout.margin_bottom, layout.margin_left] = sides.map(|side| Auto::Is(Length::Px(side)));
            own
        };
        // Beside the item the space after it is that of the whole marker.
        let (mut gap, mut ends_in_space) = (0.0, true);
        let mut bullet = |work: &mut Self, natural: Natural, before: f32, after: f32, drawn: Drawn| {
            let own = Computed::child_of(&style, &work.first);
            let own = if is_inside { spaced(own, before, after) } else { own };
            gap = after;
            let (width, height) = natural.size((0.0, 0.0));
            let natural = if flow.is_vertical() { Natural::new(height, width) } else { natural };
            let id = work.add(Rc::new(own), None, Kind::Replaced(natural));
            work.drawn.insert(id, drawn);
            vec![id]
        };
        // Chromium keeps the room of a missing picture inside, and shows the bullet outside.
        let picture = self.styles.pictures.styled(&style.list.list_style_image);
        let picture = picture.or((is_inside && style.list.list_style_image != Image::None).then(Natural::default));
        let parts = match (&style.extra.content, picture) {
            (Written::None, _) => return None,
            (Written::Parts(..), _) => {
                let parts = node.map_or(Vec::new(), |node| self.parts(node, &style));
                ends_in_space = parts.last().is_some_and(|last| matches!(self.boxes[*last].kind, Kind::Generated(words) if self.words[words].ends_with(' ')));
                parts
            }
            (_, Some(natural)) => {
                let (width, height) = natural.size((ascent as f32 / 2.0, ascent as f32 / 2.0));
                ends_in_space = false;
                bullet(self, Natural::new(width, height), 0.0, 7.0, Drawn::Picture(style.list.list_style_image.clone()))
            }
            _ => match &style.list.list_style_type {
                CounterStyle::None => return None,
                CounterStyle::Name(name) if matches!(&**name, "disc" | "circle" | "square") => {
                    let (width, away) = (((ascent * 2 / 3 + 1) / 2 + 2) as f32, (ascent * 2 / 3 + 8) as f32);
                    let (before, after) = if is_inside { (-1.0, floor(size)) } else { (0.0, away - width) };
                    // It lies on the line and is no reason to make that higher.
                    bullet(self, Natural::new(width, 1.0), before, after, Drawn::Bullet(name.clone(), ascent as f32))
                }
                CounterStyle::Name(name) if name.starts_with("disclosure-") => {
                    bullet(self, Natural::new(floor(size * 0.66), 1.0), 0.0, if is_inside { floor(size * 0.4) } else { 8.0 }, Drawn::Bullet(name.clone(), ascent as f32))
                }
                kind => {
                    let (mut words, after) = written(kind, self.counters.item());
                    words.push_str(after);
                    ends_in_space = words.ends_with(' ');
                    let (inner, mut out) = (Rc::new(Computed::child_of(&style, &self.first)), Vec::new());
                    self.words(&mut words, &inner, &mut out);
                    out
                }
            },
        };
        if parts.is_empty() {
            return None;
        }
        let style = if gap > 0.0 && !is_inside { Rc::new(spaced((*style).clone(), 0.0, gap)) } else { style };
        let id = self.add(style, None, if is_inside { Kind::Inline } else { Kind::Lines });
        self.boxes[id].children = parts;
        self.boxes[id].ends_in_space = ends_in_space;
        if is_inside {
            content.line.push(id);
        }
        (!is_inside).then_some(id)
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
        let is_white = |id: &BoxId| match self.boxes[*id].kind {
            Kind::Text(node) => matches!(&self.tree[node].data, Data::Text(text) if text.chars().all(|c| c.is_ascii_whitespace())),
            _ => false,
        };
        // White space makes no item, not even where it is kept.
        if self.is_blank(&line) || content.style.layout.blockifies && line.iter().all(is_white) {
            // Floats without words around them are blocks.
            content.blocks.extend(line.into_iter().filter(|id| !matches!(self.boxes[*id].kind, Kind::Text(_) | Kind::Generated(_))));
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
            Kind::Generated(words) => is_white(&self.words[words], &self.boxes[*id].style),
            _ => false,
        })
    }

    fn kind(&self, node: NodeId, style: &Computed) -> Kind {
        // A picture as the content of an element takes its place.
        if let Written::Parts(parts, _) = &style.extra.content
            && let [ContentPart::Image(image)] = &parts[..]
            && let Some(natural) = self.styles.pictures.styled(image)
        {
            return Kind::Replaced(natural);
        }
        if self.tree.element(node).is_some_and(|e| matches!(e.name, n::INPUT | n::SELECT | n::TEXTAREA)) {
            return controls::natural(self.tree, node, style).or(self.styles.pictures.of(node).flatten()).map_or(Kind::Block, Kind::Replaced);
        }
        natural_size(self.styles, self.tree, node).map_or(kind_of(style.layout.display), Kind::Replaced)
    }
}

/// To a whole number of 1/64 pixels.
fn floor(length: f32) -> f32 {
    (length * 64.0).floor() / 64.0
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
        TableRow | TableRowGroup | TableHeaderGroup | TableFooterGroup | TableColumn | TableColumnGroup => Kind::TablePart,
        _ => Kind::Block,
    }
}

/// Whether a box with this display stands only in a table.
pub fn is_table_part(display: Display) -> bool {
    use Display::*;
    matches!(display, TableCell | TableCaption) || kind_of(display) == Kind::TablePart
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

/// A size without a ratio.
pub fn flat(width: f32, height: f32) -> Natural {
    Natural { ratio: None, ..Natural::new(width, height) }
}

/// What comes from outside, with its own size. None is an element with boxes inside.
fn natural_size(styles: &Styles, tree: &Tree, node: NodeId) -> Option<Natural> {
    let element = tree.element(node)?;
    if element.ns == Ns::Svg {
        return (element.name == n::SVG).then(|| natural_of_svg(tree, node));
    }
    if element.ns != Ns::Html {
        return None;
    }
    let number = |name| tree.attr(node, name).and_then(|value| value.trim().parse::<u32>().ok());
    let named = styles.pictures.of(node);
    let picture = named.flatten();
    let is_page = |name| tree.attr(node, name).is_some_and(|address| !address.trim().is_empty()) && named.is_none();
    match element.name {
        n::CANVAS | n::OBJECT if picture.is_none() && instead::holds_words(tree, node) => None,
        n::CANVAS => Some(Natural::new(number(n::WIDTH).unwrap_or(300) as f32, number(n::HEIGHT).unwrap_or(150) as f32)),
        n::VIDEO => Some(picture.unwrap_or(flat(300.0, 150.0))),
        n::AUDIO => Some(flat(300.0, 54.0)),
        n::EMBED => Some(picture.unwrap_or(if named.is_some() { flat(0.0, 0.0) } else { flat(300.0, 150.0) })),
        // Without a file its content stands for it.
        n::OBJECT => picture.or(is_page(n::DATA).then_some(flat(300.0, 150.0))),
        n::IFRAME => Some(flat(300.0, 150.0)),
        n::IMG => picture,
        n::PROGRESS => Some(flat(0.0, 0.0)),
        _ => None,
    }
}
