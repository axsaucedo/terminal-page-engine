//! The words that stand in for what is not drawn, so that no place is empty without a word.

use crate::parse::builder::parse;
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns, Tree};
use std::collections::HashSet;

/// For a drawing, a film, a sound, a page in the page or a canvas. None if it has no words, or none that a reader would miss.
pub fn words(tree: &Tree, node: NodeId) -> Option<String> {
    let element = tree.element(node)?;
    let clean = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let named = |name: &str| tree.names.find(name).and_then(|name| tree.attr(node, name)).map(clean);
    let name = || named("aria-label").or_else(|| named("title")).filter(|name| !name.is_empty());
    let found = match (element.ns, element.name) {
        (Ns::Svg, n::SVG) => {
            let is_quiet = named("aria-hidden").is_some_and(|value| value == "true");
            let is_title = |child: &NodeId| tree.element(*child).is_some_and(|e| e.ns == Ns::Svg && e.name == n::TITLE);
            let title = || tree.children(node).find(is_title).map(|title| clean(&tree.text(title)));
            Some(clean(&drawn(tree, node))).filter(|text| !text.is_empty()).or_else(|| name().or_else(title).filter(|_| !is_quiet))
        }
        (Ns::Html, n::VIDEO) => Some(name().unwrap_or("video".into())),
        (Ns::Html, n::AUDIO) if named("controls").is_some() => Some(name().unwrap_or("audio".into())),
        (Ns::Html, n::IFRAME) if tree.attr(node, n::SRCDOC).is_some() => {
            let page = parse(tree.attr(node, n::SRCDOC).unwrap_or(""), false);
            let is_told = |node: &NodeId| page[*node].parent.and_then(|parent| page.element(parent)).is_none_or(|e| !matches!(e.name, n::STYLE | n::SCRIPT | n::TITLE));
            let texts = page.descendants(DOCUMENT).filter(is_told).filter_map(|node| if let Data::Text(text) = &page[node].data { Some(clean(text)) } else { None });
            Some(clean(&texts.collect::<Vec<_>>().join(" "))).filter(|text| !text.is_empty()).or_else(name)
        }
        (Ns::Html, n::IFRAME | n::EMBED | n::CANVAS | n::OBJECT) => name(),
        _ => None,
    };
    found.filter(|text| !text.is_empty())
}

/// The words in the texts of a drawing, and in the pages inside of it.
fn drawn(tree: &Tree, svg: NodeId) -> String {
    let (mut out, mut inside) = (String::new(), HashSet::new());
    for node in tree.descendants(svg) {
        let is_inside = tree[node].parent.is_some_and(|parent| inside.contains(&parent));
        match &tree[node].data {
            Data::Text(text) if is_inside => out += text,
            Data::Element(e) if !matches!(e.name, n::STYLE | n::SCRIPT | n::TITLE) => {
                let is_text = e.ns == Ns::Svg && matches!(e.name, n::TEXT | n::FOREIGN_OBJECT);
                // A part of a line with a place of its own is most often the next line.
                let is_placed = |name| tree.names.find(name).is_some_and(|name| tree.attr(node, name).is_some());
                let is_in_line = if e.ns == Ns::Svg { !is_placed("x") && !is_placed("dy") } else { matches!(e.name, n::SPAN | n::A | n::B | n::I | n::EM | n::STRONG | n::CODE) };
                if is_text || is_inside {
                    inside.insert(node);
                    out += if is_text || !is_in_line { " " } else { "" };
                }
            }
            _ => {}
        }
    }
    out
}

/// What stands in a field that somebody types into, and whether it is only a hint of what to type.
pub fn field(tree: &Tree, node: NodeId) -> Option<(String, bool)> {
    let element = tree.element(node).filter(|e| e.ns == Ns::Html)?;
    let typed = match element.name {
        n::TEXTAREA => tree.text(node),
        n::INPUT => {
            let kind = tree.attr(node, n::TYPE).unwrap_or("text").to_ascii_lowercase();
            let is_secret = ["hidden", "password", "checkbox", "radio", "range", "color", "image", "file", "submit", "reset", "button"].contains(&&*kind);
            if is_secret && kind != "password" {
                return None;
            }
            // The words of a password stay hidden, as everywhere.
            tree.attr(node, n::VALUE).filter(|_| !is_secret).unwrap_or("").to_string()
        }
        _ => return None,
    };
    if !typed.trim().is_empty() {
        return Some((typed, false));
    }
    tree.attr(node, n::PLACEHOLDER).filter(|hint| !hint.trim().is_empty()).map(|hint| (hint.to_string(), true))
}

/// What stands on a button that is an input, and what is chosen in a list. A list that is open shows all of its choices.
pub fn choice(tree: &Tree, node: NodeId) -> Option<String> {
    let element = tree.element(node).filter(|e| e.ns == Ns::Html)?;
    match element.name {
        n::INPUT => {
            let usual = match &*tree.attr(node, n::TYPE)?.to_ascii_lowercase() {
                "submit" => "Submit",
                "reset" => "Reset",
                "button" => "",
                _ => return None,
            };
            Some(tree.attr(node, n::VALUE).unwrap_or(usual).to_string())
        }
        n::SELECT => {
            let has = |node: NodeId, name| tree.attr(node, name).is_some();
            let options: Vec<NodeId> = tree.descendants(node).filter(|node| tree.element(*node).is_some_and(|e| e.name == n::OPTION)).collect();
            if has(node, n::MULTIPLE) || tree.attr(node, n::SIZE).and_then(|size| size.trim().parse::<u32>().ok()).is_some_and(|size| size > 1) {
                return Some(options.into_iter().map(|option| tree.text(option)).collect::<Vec<_>>().join(" "));
            }
            let chosen = options.iter().rfind(|option| has(**option, n::SELECTED)).or_else(|| options.iter().find(|option| !has(**option, n::DISABLED)));
            chosen.map(|option| tree.text(*option))
        }
        _ => None,
    }
}

/// Whether a canvas or an object holds words for programs that show neither. Then it is a box like any other.
pub fn holds_words(tree: &Tree, node: NodeId) -> bool {
    tree.descendants(node).any(|node| matches!(&tree[node].data, Data::Text(text) if !text.trim().is_empty()))
}
