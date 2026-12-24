//! From style sheets to the computed style of every element.

mod cascade;
mod conditions;
mod declarations;
mod font;
mod hints;
pub mod properties;
mod selectors;
mod syntax;
mod values;

pub use cascade::{Styles, compute};
pub use selectors::Pseudo;

use properties::{Computed, LONGHANDS, TextWrapMode, WhiteSpaceCollapse};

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
