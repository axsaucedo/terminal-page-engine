//! The words of a page as innerText gives them: what is shown, in the order of the source.

use super::instead;
use crate::layout::inline::Content;
use crate::layout::tree::{self, Kind, is_inline_level, summary_of_closed};
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns, Tree};
use crate::style::Styles;
use crate::style::properties::{Display, Position, Visibility};
use std::collections::HashMap;

/// The text, and from which byte to which each element reaches in it, for the pane. Line breaks before its words count as its own.
pub fn plain(tree: &Tree, styles: &Styles) -> Result<(String, Vec<(NodeId, usize, usize)>), String> {
    let boxes = tree::build(tree, styles);
    if boxes.boxes.len() > tree::MOST_BOXES {
        return Err(format!("too much work: more than {} boxes", tree::MOST_BOXES));
    }
    let mut texts = HashMap::new();
    for (id, _) in boxes.boxes.iter().enumerate().filter(|(_, boxed)| boxed.kind == Kind::Lines) {
        let content = Content::of(tree, &boxes, id);
        for item in &content.items {
            if let Kind::Text(node) = boxes.boxes[item.id].kind {
                // A page must not drive the terminal, so no other control character gets out.
                let is_kept = |c: &&char| !c.is_control() || matches!(c, '\n' | '\t');
                texts.insert(node, content.text[item.from..item.to].iter().filter(is_kept).collect());
            }
        }
    }
    let mut plain = Plain { tree, styles, texts, out: String::new(), breaks: 0, has_gap: false, places: Vec::new() };
    plain.children(DOCUMENT);
    if !plain.out.is_empty() && !plain.out.ends_with('\n') {
        plain.out.push('\n');
    }
    Ok((plain.out, plain.places))
}

struct Plain<'a> {
    tree: &'a Tree,
    styles: &'a Styles,
    /// Each text with its white space folded and its letters transformed.
    texts: HashMap<NodeId, String>,
    out: String,
    /// So many line breaks come before the next word. At the start and at the end there are none.
    breaks: usize,
    /// The last words stood in for something, and a space comes before the next ones in their line.
    has_gap: bool,
    places: Vec<(NodeId, usize, usize)>,
}

impl Plain<'_> {
    fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let breaks = std::mem::take(&mut self.breaks);
        if !self.out.is_empty() {
            self.out.extend(std::iter::repeat_n('\n', breaks));
        }
        if std::mem::take(&mut self.has_gap) && breaks == 0 && !text.starts_with(char::is_whitespace) {
            self.out.push(' ');
        }
        self.out.push_str(text);
    }

    /// Words that no text of the page is, apart from those beside them.
    fn apart(&mut self, words: &str) {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let words: String = words.chars().filter(|c| !c.is_control()).collect();
        if words.is_empty() {
            return;
        }
        self.has_gap |= self.breaks == 0 && !self.out.is_empty() && !self.out.ends_with(char::is_whitespace);
        self.push(&words);
        self.has_gap = true;
    }

    fn children(&mut self, parent: NodeId) {
        let is_seen = self.styles.get(parent).is_some_and(|style| style.text.visibility == Visibility::Visible);
        let closed = summary_of_closed(self.tree, parent);
        if closed == Some(None) && is_seen {
            // As in the picture, one without a title has one that says so.
            self.push("Details");
        }
        for node in self.tree.children(parent) {
            if closed.is_some_and(|summary| summary != Some(node)) {
                continue;
            }
            let Data::Element(element) = &self.tree[node].data else {
                if is_seen && let Some(text) = self.texts.remove(&node) {
                    self.push(&text);
                }
                continue;
            };
            let Some(style) = self.styles.get(node) else { continue };
            let is_hidden = style.layout.display == Display::None || style.extra.content_visibility.has("hidden");
            if is_hidden {
                continue;
            }
            // Nothing is drawn here, so a picture gives its words too.
            let alt = (element.ns == Ns::Html && element.name == n::IMG).then(|| self.tree.attr(node, n::ALT).unwrap_or("").to_string());
            let words = alt.or_else(|| instead::field(self.tree, node).map(|(words, _)| words)).or_else(|| instead::choice(self.tree, node)).or_else(|| {
                let is_box = matches!(element.name, n::CANVAS | n::OBJECT) && instead::holds_words(self.tree, node);
                instead::words(self.tree, node).filter(|_| !is_box)
            });
            if let Some(words) = words.filter(|_| style.text.visibility == Visibility::Visible) {
                let start = self.out.len();
                self.apart(&words);
                self.places.push((node, start, self.out.len()));
            }
            if element.ns == Ns::Svg || matches!(element.name, n::SELECT | n::TEXTAREA | n::VIDEO | n::AUDIO | n::IFRAME) {
                continue;
            }
            if element.name == n::BR {
                self.push("\n");
                continue;
            }
            let display = style.layout.display;
            let breaks = match display {
                _ if element.ns == Ns::Html && element.name == n::P => 2,
                Display::Contents | Display::TableCell | Display::TableRow => 0,
                Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => 0,
                display if is_inline_level(display) => 0,
                _ => 1,
            };
            self.breaks = self.breaks.max(breaks);
            let start = self.out.len();
            self.children(node);
            self.places.push((node, start, self.out.len()));
            self.breaks = self.breaks.max(breaks);
            match display {
                Display::TableCell if self.has_next(node, display) => self.push("\t"),
                Display::TableRow if self.has_next(node, display) => self.push("\n"),
                _ => {}
            }
        }
    }

    /// Whether another cell follows in the row, or another row in the table.
    fn has_next(&self, node: NodeId, display: Display) -> bool {
        let is_shown = |node: NodeId, wanted: &[Display]| self.styles.get(node).is_some_and(|style| wanted.contains(&style.layout.display));
        let parent = self.tree[node].parent;
        // In a table all else gets a row and a cell of its own.
        let is_inside = parent.is_some_and(|parent| {
            is_shown(
                parent,
                &[
                    Display::Table,
                    Display::InlineTable,
                    Display::TableRow,
                    Display::TableRowGroup,
                    Display::TableHeaderGroup,
                    Display::TableFooterGroup,
                ],
            )
        });
        let is_stray = |node: NodeId| match &self.tree[node].data {
            Data::Element(_) => self.styles.get(node).is_some_and(|style| {
                !matches!(style.layout.position, Position::Absolute | Position::Fixed)
                    && !matches!(style.layout.display, Display::None | Display::TableCaption)
                    && !matches!(style.layout.display, Display::TableColumn | Display::TableColumnGroup)
            }),
            _ => self.texts.get(&node).is_some_and(|text| !text.trim().is_empty()),
        };
        let mut at = self.tree[node].next;
        while let Some(next) = at {
            if is_inside && is_stray(next) {
                return true;
            }
            if is_shown(next, &[display, Display::TableRowGroup, Display::TableHeaderGroup, Display::TableFooterGroup]) {
                return true;
            }
            at = self.tree[next].next;
        }
        display == Display::TableRow
            && parent.is_some_and(|parent| is_shown(parent, &[Display::TableRowGroup, Display::TableHeaderGroup, Display::TableFooterGroup]) && self.has_next(parent, display))
    }
}
