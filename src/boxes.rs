//! What a script would read of the boxes of a page: all of it for the test runners, and the rectangles for `page-engine boxes PAGE SELECTOR`.

use crate::json::Json;
use crate::layout::{self, Found, tree::is_away};
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Quirks, Tree};
use crate::style::properties::{Computed, Position};
use crate::style::values::print_px;
use crate::style::{self, Styles};

/// One object for each element, in the order of the page.
pub fn all(tree: &Tree, styles: &Styles, view: (u32, u32)) -> Result<Json, String> {
    let view = (view.0 as f32, view.1 as f32);
    let (boxes, flow, window) = layout::layout(tree, styles, view)?;
    let found = layout::found(tree, &boxes, flow, &window);
    let mut out = Vec::new();
    for node in tree.descendants(DOCUMENT) {
        let (Some(element), Some(style)) = (tree.element(node), styles.get(node)) else { continue };
        let mut object = vec![("tag".to_string(), Json::Text(tree.names.text(element.name).to_string()))];
        let mut add = |name: &str, value: Json| object.push((name.to_string(), value));
        let number = |value: f32| Json::Number(value as f64);
        let whole = |value: f32| Json::Number((value as f64 + 0.5).floor());
        let place = &found[node.index()];
        let nothing = Found::default();
        let b = place.as_ref().unwrap_or(&nothing);
        let (left, top) = if place.is_some() { offset(tree, styles, &found, node, b) } else { (0.0, 0.0) };
        let is_window = element.name == n::HTML && tree.quirks != Quirks::Yes
            || element.name == n::BODY && tree.quirks == Quirks::Yes;
        let client = match () {
            _ if is_window => view,
            _ if b.is_inline => (0.0, 0.0),
            _ => (b.width - b.border[1] - b.border[3], b.height - b.border[0] - b.border[2]),
        };
        let (client_left, client_top) = if b.is_inline { (0.0, 0.0) } else { (b.border[3], b.border[0]) };
        for (name, value) in [
            ("offsetLeft", left),
            ("offsetTop", top),
            ("offsetWidth", if element.name == n::BR { 0.0 } else { b.width }),
            ("offsetHeight", if element.name == n::BR { 0.0 } else { b.height }),
            ("clientLeft", client_left),
            ("clientTop", client_top),
            ("clientWidth", client.0),
            ("clientHeight", client.1),
            // STAND-IN for phase 4b: nothing sticks out of a box.
            ("scrollWidth", client.0),
            ("scrollHeight", client.1),
        ] {
            add(name, whole(value));
        }
        for (name, value) in [("rectX", b.x), ("rectY", b.y), ("rectWidth", b.width), ("rectHeight", b.height)] {
            add(name, number(value));
        }
        add("drawn", Json::Bool(place.is_some()));
        add("display", style::print(style, "display").map_or(Json::Null, Json::Text));
        for (kind, sides) in [("padding", &b.padding), ("margin", &b.margin)] {
            for (side, value) in ["Top", "Right", "Bottom", "Left"].iter().zip(sides) {
                let written = || style::print(style, &format!("{kind}-{}", side.to_lowercase()));
                let text = if place.is_some() { pixels(*value) } else { written().unwrap_or_default() };
                add(&format!("{kind}{side}"), Json::Text(text));
            }
        }
        out.push(Json::Object(object));
    }
    Ok(Json::List(out))
}

fn pixels(value: f32) -> String {
    let mut out = String::new();
    print_px(&mut out, value);
    out
}

/// offsetLeft and offsetTop: from inside the border of the nearest box that others are placed in, or from the page.
fn offset(tree: &Tree, styles: &Styles, found: &[Option<Found>], node: NodeId, b: &Found) -> (f32, f32) {
    let is = |node: NodeId, names: &[n::Name]| tree.element(node).is_some_and(|e| names.contains(&e.name));
    let Some(own) = styles.get(node) else { return (0.0, 0.0) };
    if is(node, &[n::BODY, n::BR]) {
        return (0.0, 0.0);
    }
    let (x, y) = b.start;
    let mut parent = tree[node].parent;
    let mut is_away_from_root = is_away(own);
    while let Some(at) = parent {
        parent = tree[at].parent;
        let (Some(style), Some(place)) = (styles.get(at), &found[at.index()]) else { continue };
        let is_body = is(at, &[n::BODY]);
        let is_placed = style.layout.position != Position::Static;
        let is_holder = is_placed
            || !is_body && holds(style)
            || own.layout.position == Position::Static && is(at, &[n::TD, n::TH, n::TABLE]);
        if is_body && !is_holder {
            // An old habit of browsers: from the element html, unless the box is placed in the window itself.
            let root = parent.and_then(|root| found[root.index()].as_ref()).filter(|_| !is_away_from_root);
            return root.map_or((x, y), |root| (x - root.x, y - root.y));
        }
        is_away_from_root |= is_away(style);
        if is_holder {
            return (x - place.x - place.border[3], y - place.y - place.border[0]);
        }
    }
    (x, y)
}

/// Whether absolute boxes in it are placed from this box.
pub fn holds(style: &Computed) -> bool {
    let p = &style.paint;
    let has = |name: &str| style::print(style, name).is_some_and(|value| value != "none");
    const WAYS: [&str; 7] = ["transform", "translate", "rotate", "scale", "filter", "backdrop-filter", "perspective"];
    style.layout.position != Position::Static
        || is_away(style)
        || WAYS.into_iter().any(|way| has(way) || p.will_change.has(way))
        || ["layout", "paint", "content", "strict"].into_iter().any(|word| p.contain.has(word))
        || style::print(style, "content-visibility").is_some_and(|value| value == "auto")
        || p.will_change.has("contain")
        || p.will_change.has("position")
}

/// The answer of the command: one object on each line, and whether there is any.
pub fn chosen(tree: &Tree, styles: &Styles, view: (u32, u32), selector: &str) -> Result<(String, bool), String> {
    let nodes = style::select(tree, selector)?;
    if nodes.is_empty() {
        return Ok(("[]\n".into(), false));
    }
    let (boxes, flow, window) = layout::layout(tree, styles, (view.0 as f32, view.1 as f32))?;
    let found = layout::found(tree, &boxes, flow, &window);
    let line = |node: &NodeId| {
        let attr = |name| Json::Text(tree.attr(*node, name).unwrap_or_default().to_string());
        let tag = tree.element(*node).map_or("", |e| tree.names.text(e.name));
        let place = found[node.index()].as_ref().map_or(Json::Null, |b| {
            let sides = [("x", b.x), ("y", b.y), ("width", b.width), ("height", b.height)];
            Json::Object(sides.map(|(name, value)| (name.to_string(), Json::Number(value as f64))).to_vec())
        });
        let entries = [
            ("tag", Json::Text(tag.to_string())),
            ("id", attr(n::ID)),
            ("class", attr(n::CLASS)),
            ("text", Json::Text(start_of_text(tree, *node))),
            ("box", place),
        ];
        Json::Object(entries.map(|(name, value)| (name.to_string(), value)).to_vec()).to_string()
    };
    let lines: Vec<String> = nodes.iter().map(line).collect();
    Ok((format!("[\n{}\n]\n", lines.join(",\n")), true))
}

/// The first 80 characters of the text in an element, with one space for all white space.
fn start_of_text(tree: &Tree, node: NodeId) -> String {
    let mut out = String::new();
    let (mut count, mut has_space) = (0, false);
    for node in tree.descendants(node) {
        let Data::Text(text) = &tree[node].data else { continue };
        for c in text.chars() {
            if c.is_ascii_whitespace() {
                has_space = count > 0;
                continue;
            }
            if has_space && count < 79 {
                out.push(' ');
                count += 1;
            } else if has_space {
                return out;
            }
            has_space = false;
            out.push(c);
            count += 1;
            if count >= 80 {
                return out;
            }
        }
    }
    out
}
