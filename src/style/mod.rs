//! From style sheets to the computed style of every element.

mod cascade;
mod conditions;
mod declarations;
mod hints;
pub mod properties;
mod selectors;
pub mod syntax;
pub mod values;

pub use crate::text::font;
pub use cascade::{Styles, compute, compute_to_read};
pub use conditions::Screen;
pub use selectors::Pseudo;

use crate::parse::tree::{DOCUMENT, NodeId, Tree};
use properties::{Computed, LONGHANDS, TextWrapMode, WhiteSpaceCollapse};
use std::cell::Cell;

/// The elements that a selector takes, in the order of the page. An error names the part that is no selector here.
pub fn select(tree: &Tree, text: &str) -> Result<Vec<NodeId>, String> {
    let facts = selectors::Facts::new(tree);
    let parser = selectors::Parser {
        facts: &facts,
        namespaces: &Default::default(),
        parent: None,
        is_strict: true,
        has_parent: Cell::default(),
        in_has: Cell::default(),
    };
    let sheet = syntax::Sheet::new(text);
    if text.trim().is_empty() {
        return Err("the selector is empty".into());
    }
    let list = parser.list(&mut syntax::Cursor::new(&sheet.tokens)).ok_or(format!("not a selector: {text}"))?;
    if list.iter().any(|selector| selector.pseudo.is_some()) {
        return Err(format!("a selector takes whole elements, and not a part such as ::before: {text}"));
    }
    let is_taken = |node: &NodeId| tree.element(*node).is_some() && list.iter().any(|s| facts.matches(s, *node));
    Ok(tree.descendants(DOCUMENT).filter(is_taken).collect())
}

/// The value of a property as getComputedStyle gives it. None for a property that this program does not have.
pub fn print(style: &Computed, name: &str) -> Option<String> {
    if name == "white-space" {
        use WhiteSpaceCollapse::*;
        let (collapse, wrap) = (style.text.white_space_collapse, style.text.text_wrap_mode);
        let text = match (collapse, wrap) {
            (Collapse, TextWrapMode::Wrap) => "normal",
            (Collapse, TextWrapMode::Nowrap) => "nowrap",
            (Preserve, TextWrapMode::Wrap) => "pre-wrap",
            (Preserve, TextWrapMode::Nowrap) => "pre",
            (PreserveBreaks, TextWrapMode::Wrap) => "pre-line",
            (_, TextWrapMode::Wrap) => collapse.word(),
            (_, TextWrapMode::Nowrap) => return Some(format!("{} nowrap", collapse.word())),
        };
        return Some(text.into());
    }
    LONGHANDS.iter().find(|(known, ..)| *known == name).map(|(_, prop, _)| style.print(*prop))
}
