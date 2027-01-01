//! The controls of a form as boxes without any function. All sizes are measured from Chromium, which has no rule for them but its own.

use super::geometry::Flow;
use super::tree::{Builder, Children, Kind, flat};
use crate::style::values::Color;
use crate::text::instead;
use crate::parse::names as n;
use crate::parse::tree::{NodeId, Ns, Tree};
use crate::pictures::Natural;
use crate::style::properties::{TextWrapMode, WhiteSpaceCollapse, Align, AlignWord, BoxSizing, Computed, Display, LineHeight, Overflow, Size, Visibility};
use crate::style::values::Length;
use std::rc::Rc;

/// What stands in a control in place of its children.
#[derive(Clone, Copy, PartialEq)]
enum Control {
    /// So many letters in a line.
    Field(f32),
    /// Parts of a date: the width without any letter and that for each pixel of a letter, and more height than the line has.
    Date(f32, f32, f32),
    File,
    /// A button with the words of its value.
    Words,
    Area,
    /// A list that opens, and one that is open.
    Menu,
    List,
    /// A button with its own content.
    Button,
}

fn kind_of(tree: &Tree, node: NodeId) -> String {
    tree.attr(node, n::TYPE).unwrap_or("").trim().to_ascii_lowercase()
}

/// A positive number in an attribute.
fn count(tree: &Tree, node: NodeId, name: n::Name) -> Option<u32> {
    tree.attr(node, name).and_then(|value| value.trim().parse().ok()).filter(|count| *count > 0)
}

fn control(tree: &Tree, node: NodeId) -> Option<Control> {
    let element = tree.element(node).filter(|e| e.ns == Ns::Html)?;
    match element.name {
        n::BUTTON => Some(Control::Button),
        n::TEXTAREA => Some(Control::Area),
        n::SELECT if tree.attr(node, n::MULTIPLE).is_some() || count(tree, node, n::SIZE).is_some_and(|size| size > 1) => Some(Control::List),
        n::SELECT => Some(Control::Menu),
        n::INPUT => match &*kind_of(tree, node) {
            "image" | "checkbox" | "radio" | "range" | "color" | "hidden" => None,
            "submit" | "reset" | "button" => Some(Control::Words),
            "file" => Some(Control::File),
            "date" => Some(Control::Date(9.7, 13.7, 2.33)),
            "time" => Some(Control::Date(16.77, 6.9, 5.0)),
            "month" => Some(Control::Date(7.25, 17.76, 2.33)),
            "week" => Some(Control::Date(6.74, 16.82, 2.33)),
            "datetime-local" => Some(Control::Date(13.5, 20.73, 2.33)),
            _ => Some(Control::Field(count(tree, node, n::SIZE).unwrap_or(20) as f32)),
        },
        _ => None,
    }
}

/// The size of an input that is nothing but a picture.
pub fn natural(tree: &Tree, node: NodeId, style: &Computed) -> Option<Natural> {
    match &*kind_of(tree, node) {
        "checkbox" | "radio" if style.extra.appearance.has("none") => Some(flat(0.0, 0.0)),
        "checkbox" | "radio" => Some(flat(13.0, 13.0)),
        "range" => Some(flat(129.0, 16.0)),
        "color" => Some(flat(44.0, 23.0)),
        _ => None,
    }
}

/// The style of the box of a control: it never stands in a line in pieces, and what is in it stands in the middle of its height.
fn styled(control: Control, mut style: Rc<Computed>, fonts: &crate::style::font::Fonts, rows: Option<u32>, has_options: bool) -> Rc<Computed> {
    let own = Rc::make_mut(&mut style);
    if own.layout.display == Display::Inline {
        Rc::make_mut(&mut own.layout).display = Display::InlineBlock;
    }
    let is_block = control != Control::Button || matches!(own.layout.display, Display::Block | Display::InlineBlock);
    if is_block && !matches!(control, Control::File | Control::Area | Control::List) && own.flex.align_content.word == AlignWord::Normal {
        Rc::make_mut(&mut own.flex).align_content = Align { word: AlignWord::Center, ..Align::NORMAL };
    }
    if control == Control::List && own.layout.height == Size::Auto {
        let line = (fonts.metrics(&own.font).line()).max(1.2 * own.font.drawn_size());
        let borders = if own.layout.box_sizing == BoxSizing::BorderBox { 2.0 } else { 0.0 };
        let height = rows.unwrap_or(4) as f32 * (line + if has_options { 1.0 } else { 0.0 }) + borders;
        Rc::make_mut(&mut own.layout).height = Size::Length(Length::Px(height));
    }
    style
}

/// An input that a share of nothing makes narrow.
pub fn is_wide(tree: &Tree, node: Option<NodeId>) -> bool {
    node.is_some_and(|node| !matches!(&*kind_of(tree, node), "checkbox" | "radio" | "button" | "submit" | "reset" | "file"))
}

/// How far above its lower edge the baseline of a control without words is. Its margin does not count, unlike that of other boxes.
pub fn baseline(tree: &Tree, node: Option<NodeId>, style: &Computed, edge: f32) -> Option<f32> {
    let node = node?;
    match tree.element(node).filter(|e| e.ns == Ns::Html)?.name {
        n::BUTTON => Some(edge),
        n::INPUT if !style.extra.appearance.has("none") => match &*kind_of(tree, node) {
            "checkbox" | "radio" | "range" => Some(0.0),
            "color" => Some(6.0),
            _ => None,
        },
        _ => None,
    }
}

impl Builder<'_> {
    pub fn control_style(&self, node: NodeId, style: Rc<Computed>) -> Rc<Computed> {
        let Some(control) = control(self.tree, node) else { return style };
        let has_options = control == Control::List && self.options(node).next().is_some();
        styled(control, style, &self.styles.fonts, count(self.tree, node, n::SIZE), has_options)
    }

    fn options(&self, node: NodeId) -> impl Iterator<Item = NodeId> {
        self.tree.descendants(node).filter(|node| self.tree.element(*node).is_some_and(|e| e.name == n::OPTION))
    }

    /// Puts what stands for the content of a control into its box. False if its own children do.
    pub fn put_control(&mut self, node: NodeId, content: &mut Children) -> bool {
        let Some(control) = control(self.tree, node).filter(|control| !matches!(control, Control::Button | Control::List)) else { return false };
        let around = content.style.clone();
        let is_vertical = Flow::of(&around).is_vertical();
        let metrics = self.styles.fonts.metrics(&around.font);
        let letters = |count: f32| (metrics.letter.0 * count as f64 + metrics.letter.1).ceil() as f32;
        // A line of a control is never lower than its font.
        let line = super::lines::line_height(&around, &metrics).max(metrics.line());
        let mut part = |work: &mut Self, words: &str, width: Option<f32>, height: Option<f32>, change: &dyn Fn(&mut Computed)| {
            let mut style = Computed::child_of(&around, &work.first);
            let layout = Rc::make_mut(&mut style.layout);
            layout.display = Display::Block;
            let (width, height) = if is_vertical { (height, width) } else { (width, height) };
            let whole = Size::Length(Length::Percent(100.0));
            if let Some(width) = width {
                (layout.width, layout.max_width) = (Size::Length(Length::Px(width)), whole.clone());
            }
            if let Some(height) = height {
                (layout.height, layout.max_height) = (Size::Length(Length::Px(height)), whole);
            }
            Rc::make_mut(&mut style.flex).align_content = Align { word: AlignWord::Center, ..Align::NORMAL };
            Rc::make_mut(&mut style.font).line_height = LineHeight::Px(line);
            change(&mut style);
            let style = Rc::new(style);
            let id = work.add(style.clone(), None, Kind::Lines);
            let (mut inside, mut words) = (Vec::new(), words.to_string());
            let inner = Rc::new(Computed::child_of(&style, &work.first));
            if words.is_empty() {
                inside.push(work.add(inner, None, Kind::Chance));
            } else {
                work.words(&mut words, &inner, &mut inside);
            }
            work.boxes[id].children = inside;
            content.blocks.push(id);
        };
        let as_it_is = |_: &mut Computed| {};
        match control {
            Control::Field(count) => {
                let (words, is_hint) = instead::field(self.tree, node).unwrap_or_default();
                part(self, &words, Some(letters(count)), None, &|style| typed(style, is_hint, false));
            }
            Control::Date(width, more, height) => part(self, &instead::field(self.tree, node).unwrap_or_default().0, Some(width + more * metrics.zero_width as f32), Some(line + height), &as_it_is),
            Control::File => part(self, "", Some((metrics.zero_width * 34.0).ceil() as f32), None, &|style| pad(style, 3.0, [0.0; 2])),
            Control::Words => {
                let usual = match &*kind_of(self.tree, node) {
                    "submit" => "Submit",
                    "reset" => "Reset",
                    _ => "",
                };
                let words = self.tree.attr(node, n::VALUE).unwrap_or(usual).to_string();
                part(self, &words, None, None, &as_it_is)
            }
            Control::Area => {
                let is_hidden = around.layout.overflow_y == Overflow::Hidden;
                let count = |name| count(self.tree, node, name);
                // The 16 are for a bar to scroll with.
                let width = (metrics.letter.0 * count(n::COLS).unwrap_or(20) as f64).ceil() as f32 + if is_hidden { 0.0 } else { 16.0 };
                let height = count(n::ROWS).unwrap_or(2) as f32 * super::lines::line_height(&around, &metrics);
                let (words, is_hint) = instead::field(self.tree, node).unwrap_or_default();
                part(self, &words, Some(width), Some(height), &|style| {
                    Rc::make_mut(&mut style.flex).align_content = Align::NORMAL;
                    typed(style, is_hint, true);
                });
            }
            Control::Menu => {
                // The arrow stands in the room at the end.
                let (block, inline) = if around.extra.appearance.has("none") { (0.0, [0.0; 2]) } else { (1.0, [4.0, 12.0]) };
                // Only one that is drawn as a plain box takes the line height that the page gives.
                let is_plain = around.extra.appearance.has("none") && around.font.line_height != LineHeight::Normal;
                let line = if is_plain { super::lines::line_height(&around, &metrics) } else { (metrics.ascent + metrics.descent) as f32 };
                // Every choice makes it as wide as itself and no higher, and nobody sees it there. The chosen one shows in a line of its own.
                let options = self.options(node).collect::<Vec<_>>();
                let has = |option: &NodeId, name| self.tree.attr(*option, name).is_some();
                let chosen = options.iter().rfind(|option| has(option, n::SELECTED)).or_else(|| options.iter().find(|option| !has(option, n::DISABLED))).copied();
                let mut shown = String::new();
                for option in options {
                    let is_in_group = self.tree[option].parent.is_some_and(|parent| self.tree.element(parent).is_some_and(|e| e.name == n::OPTGROUP));
                    let words = self.tree.attr(option, n::LABEL).filter(|label| !label.is_empty()).map_or_else(|| self.tree.text(option), str::to_string);
                    let words = words.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
                    if chosen == Some(option) {
                        shown = words.clone();
                    }
                    // Chromium measures word by word, without the kerning of letters with spaces. U+200C keeps those apart.
                    let words = format!("{}{words}", if is_in_group { "    " } else { "" }).replace(' ', "\u{200C} \u{200C}");
                    part(self, &words, None, Some(0.0), &|style| {
                        pad(style, 0.0, inline);
                        let layout = Rc::make_mut(&mut style.layout);
                        (layout.overflow_x, layout.overflow_y) = (Overflow::Clip, Overflow::Clip);
                        Rc::make_mut(&mut style.font).line_height = LineHeight::Px(line + 2.0 * block);
                        Rc::make_mut(&mut style.text).visibility = Visibility::Hidden;
                    });
                }
                part(self, &shown, None, None, &|style| {
                    pad(style, block, inline);
                    Rc::make_mut(&mut style.font).line_height = LineHeight::Px(line);
                });
            }
            Control::Button | Control::List => {}
        }
        true
    }
}

fn pad(style: &mut Computed, block: f32, [start, end]: [f32; 2]) {
    let sides = Flow::of(style).edges(super::geometry::Sides { inline_start: start, inline_end: end, block_start: block, block_end: block });
    let layout = Rc::make_mut(&mut style.layout);
    [layout.padding_top, layout.padding_right, layout.padding_bottom, layout.padding_left] = sides.map(Length::Px);
}

/// How the words in a field look: a hint is grey, and what is too long is cut.
fn typed(style: &mut Computed, is_hint: bool, wraps: bool) {
    let text = Rc::make_mut(&mut style.text);
    text.white_space_collapse = WhiteSpaceCollapse::Preserve;
    text.text_wrap_mode = if wraps { TextWrapMode::Wrap } else { TextWrapMode::Nowrap };
    if is_hint {
        text.color = Color::rgba(117, 117, 117, 1.0);
    }
    let layout = Rc::make_mut(&mut style.layout);
    (layout.overflow_x, layout.overflow_y) = (Overflow::Clip, Overflow::Clip);
}
