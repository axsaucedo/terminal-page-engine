//! What a script would read of the boxes of a page: all of it for the test runners, and the rectangles for `page-engine boxes PAGE SELECTOR`.

use crate::json::Json;
use crate::layout::inline::{gaps, up};
use crate::layout::place::{Found, Shown, found};
use crate::layout::tree::{BoxTree, holds, is_away};
use crate::layout::{self, place::Page};
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, Data, NodeId, Ns, Quirks, Tree};
use crate::style::properties::{BorderCollapse, Direction, Display, Position, WritingMode};
use crate::style::values::print_px;
use crate::style::{self, Styles};
use std::collections::HashSet;

/// One object for each element, in the order of the page. With words it also has the place of each word in the text directly in it.
pub fn all(tree: &Tree, styles: &Styles, view: (u32, u32), with_words: bool) -> Result<Json, String> {
    let (boxes, flow, window) = layout::layout(tree, styles, (view.0 as f32, view.1 as f32))?;
    let view = (view.0 as f64, view.1 as f64);
    let Page { mut found, shown, scroll: page, .. } = found(tree, &boxes, flow, &window);
    shapes(tree, styles, &mut found);
    // The tops of the lines, and the words, by the element around the text.
    let mut tops: Vec<HashSet<i64>> = vec![HashSet::new(); tree.len()];
    let mut words: Vec<Vec<Json>> = vec![Vec::new(); if with_words { tree.len() } else { 0 }];
    let mut last: Option<&Shown> = None;
    for piece in &shown {
        // As in Chromium, nothing tells where the words of an option are.
        let Some(parent) = tree[piece.node].parent.filter(|parent| tree.element(*parent).is_none_or(|e| e.name != n::OPTION)) else { continue };
        let parent = parent.index();
        let has_words = matches!(&tree[piece.node].data, Data::Text(text) if !text.trim().is_empty());
        if has_words && piece.flat.width() > 0.0 {
            tops[parent].insert((piece.flat.top + 0.5).floor() as i64);
        }
        if with_words {
            let (list, own) = (&mut words[parent], words_in(&boxes, piece));
            // The two halves of a word that runs both ways come from left to right.
            let is_split = last.is_some_and(|last| {
                last.text.lines == piece.text.lines && last.text.to == piece.text.from && (last.flat.top == piece.flat.top && last.flat.left > piece.flat.left || last.flat.left == piece.flat.left && last.flat.top > piece.flat.top)
            }) && splits_word(&boxes, piece);
            let at = if is_split { list.len().saturating_sub(1) } else { list.len() };
            list.splice(at..at, own);
            last = Some(piece);
        }
    }
    let mut out = Vec::new();
    for node in tree.descendants(DOCUMENT) {
        let (Some(element), Some(style)) = (tree.element(node), styles.get(node)) else { continue };
        let mut object = vec![("tag".to_string(), Json::Text(tree.names.text(element.name).to_string()))];
        let mut add = |name: &str, value: Json| object.push((name.to_string(), value));
        let whole = |value: f64| Json::Number((value + 0.5).floor());
        let place = &found[node.index()];
        let nothing = Found::default();
        let b = place.as_ref().unwrap_or(&nothing);
        let (left, top) = if place.is_some() { offset(tree, styles, &found, node, b) } else { (0.0, 0.0) };
        let is_window = element.name == n::HTML && tree.quirks != Quirks::Yes
            || element.name == n::BODY && tree.quirks == Quirks::Yes;
        let is_table = matches!(style.layout.display, Display::Table | Display::InlineTable);
        let client = match () {
            _ if is_window => view,
            _ if b.is_inline || element.name == n::BR => (0.0, 0.0),
            _ if is_table => (b.flat.width(), b.flat.height()),
            _ => {
                let size = (b.flat.width() - side(b, 1) - side(b, 3), b.flat.height() - side(b, 0) - side(b, 2));
                (size.0.max(0.0), size.1.max(0.0))
            }
        };
        let scroll = match () {
            _ if is_window && !(b.is_scroller && element.name == n::BODY) => page,
            _ if b.is_inline || element.name == n::BR => (0.0, 0.0),
            // Where borders collapse only those at the start are left out.
            _ if is_table && style.list.border_collapse == BorderCollapse::Collapse => {
                let start = if style.text.direction == Direction::Rtl { 1 } else { 3 };
                (b.scroll.0.max(b.flat.width() - side(b, start)), b.scroll.1.max(b.flat.height() - side(b, 0)))
            }
            _ => (b.scroll.0.max(0.0), b.scroll.1.max(0.0)),
        };
        let is_thin = matches!(style.layout.display, Display::TableColumn | Display::TableColumnGroup) && b.flat.width() == 0.0;
        let (client_left, client_top) = if b.is_inline { (0.0, 0.0) } else { (side(b, 3), side(b, 0)) };
        for (name, value) in [
            ("offsetLeft", left),
            ("offsetTop", top),
            ("offsetWidth", if element.name == n::BR { 0.0 } else { b.flat.width() }),
            ("offsetHeight", if element.name == n::BR || is_thin { 0.0 } else { b.flat.height() }),
            ("clientLeft", client_left),
            ("clientTop", client_top),
            ("clientWidth", client.0),
            ("clientHeight", client.1),
            ("scrollWidth", scroll.0),
            ("scrollHeight", scroll.1),
        ] {
            add(name, whole(value));
        }
        for (name, value) in ["rectX", "rectY", "rectWidth", "rectHeight"].into_iter().zip(sides(b)) {
            add(name, Json::Number(value));
        }
        add("lines", Json::Number(tops[node.index()].len() as f64));
        if with_words {
            add("words", Json::List(std::mem::take(&mut words[node.index()])));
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

/// Whether a piece starts in the middle of a word.
fn splits_word(boxes: &BoxTree, piece: &Shown) -> bool {
    let known = boxes.inline.borrow();
    let is_in_word = |i: usize| known.get(&piece.text.lines).and_then(|content| content.text.get(i)).is_some_and(|c| !c.is_whitespace());
    piece.text.from > 0 && is_in_word(piece.text.from - 1) && is_in_word(piece.text.from)
}

/// Left, top, width and height of each word on a line, and the word.
fn words_in(boxes: &BoxTree, piece: &Shown) -> Vec<Json> {
    let known = boxes.inline.borrow();
    let Some(content) = known.get(&piece.text.lines) else { return Vec::new() };
    let layout::Text { from, to, gap, is_back, .. } = piece.text;
    let mode = boxes.boxes[piece.text.lines].style.text.writing_mode;
    let is_vertical = mode != WritingMode::HorizontalTb;
    let [x, y, wide, high] = [piece.flat.left, piece.flat.top, piece.flat.width(), piece.flat.height()];
    let length = if is_vertical { high } else { wide } as f32;
    let (mut out, mut start, mut wider) = (Vec::new(), None, 0.0);
    for i in from..=to {
        let is_word = i < to && !content.text[i].is_whitespace();
        if is_word && start.is_none() {
            start = Some((i, up(content.reach(from, to, i)) + wider, wider));
        }
        if let (false, Some((first, at, had))) = (is_word, start) {
            let width = up(content.reach(from, to, i) - content.reach(from, to, first)) + wider - had;
            // The last gap of a line stays as it is.
            let width = if gap > 0.0 { width.min(length - at) } else { width };
            let word: String = content.text[first..i].iter().collect();
            let mut add = |at: f32, width: f32| {
                let at = if is_back { length - at - width } else { at };
                let (at, width) = (at as f64, width as f64);
                let place = match mode {
                    WritingMode::HorizontalTb => [x + at, y, width, high],
                    WritingMode::SidewaysLr => [x, y + high - at - width, wide, width],
                    _ => [x, y + at, wide, width],
                };
                out.push(Json::List(place.into_iter().map(Json::Number).chain([Json::Text(word.clone())]).collect()));
            };
            add(at, width);
            // A soft hyphen that shows at the end of a line is a piece of its own in Chromium.
            if i == to && content.text[i - 1] == '\u{AD}' && length - at - width > 1.0 / 32.0 {
                add(at + width, length - at - width);
            }
            start = None;
        }
        if i < to && gap > 0.0 {
            wider += gap * gaps(&content.text, i) as f32;
        }
    }
    out
}

/// STAND-IN for phase 7b: what is drawn in a picture made of shapes has a box, and until the shapes are known it is that of the whole picture.
fn shapes(tree: &Tree, styles: &Styles, found: &mut [Option<Found>]) {
    const AROUND: [&str; 7] = ["svg", "g", "a", "switch", "text", "tspan", "textPath"];
    const DRAWN: [&str; 10] =
        ["path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "use", "image", "foreignObject"];
    let name = |node: NodeId| {
        tree.element(node).filter(|e| e.ns == Ns::Svg).map_or("", |element| tree.names.text(element.name))
    };
    for node in tree.descendants(DOCUMENT) {
        let own = name(node);
        let Some(parent) = tree[node].parent.filter(|parent| AROUND.contains(&name(*parent))) else { continue };
        let is_shown = styles.get(node).is_some_and(|style| style.layout.display != Display::None);
        if is_shown
            && (AROUND.contains(&own) || DRAWN.contains(&own))
            && let Some(around) = &found[parent.index()]
        {
            let Found { rect, flat, start, .. } = *around;
            found[node.index()] = Some(Found { rect, flat, start, is_inline: true, ..Found::default() });
        }
    }
}

fn sides(b: &Found) -> [f64; 4] {
    [b.rect.left, b.rect.top, b.rect.width(), b.rect.height()]
}

/// The width of a border, by the number of its side.
fn side(b: &Found, side: usize) -> f64 {
    b.border[side] as f64
}

fn pixels(value: f32) -> String {
    let mut out = String::new();
    print_px(&mut out, value);
    out
}

/// offsetLeft and offsetTop: from inside the border of the nearest box that others are placed in, or from the page.
fn offset(tree: &Tree, styles: &Styles, found: &[Option<Found>], node: NodeId, b: &Found) -> (f64, f64) {
    let is = |node: NodeId, names: &[n::Name]| tree.element(node).is_some_and(|e| names.contains(&e.name));
    let Some(own) = styles.get(node) else { return (0.0, 0.0) };
    if is(node, &[n::BODY, n::BR]) {
        return (0.0, 0.0);
    }
    let (x, y) = b.start;
    let mut parent = tree[node].parent;
    let is_fixed = own.layout.position == Position::Fixed;
    let mut is_away_from_root = is_away(own);
    while let Some(at) = parent {
        parent = tree[at].parent;
        let (Some(style), Some(place)) = (styles.get(at), &found[at.index()]) else { continue };
        let is_body = is(at, &[n::BODY]);
        let is_placed = style.layout.position != Position::Static && !is_fixed;
        let is_holder = is_placed
            || !is_body && holds(style, place.is_inline)[is_fixed as usize]
            || own.layout.position == Position::Static && is(at, &[n::TD, n::TH, n::TABLE]);
        if is_body && !is_holder {
            // An old habit of browsers: from the element html, unless the box is placed in the window itself.
            let root = parent.and_then(|root| found[root.index()].as_ref()).filter(|_| !is_away_from_root);
            return root.map_or((x, y), |root| (x - root.flat.left, y - root.flat.top));
        }
        is_away_from_root |= is_away(style);
        if is_holder {
            return (x - place.flat.left - side(place, 3), y - place.flat.top - side(place, 0));
        }
    }
    (x, y)
}

/// The answer of the command: one object on each line, and whether there is any.
pub fn chosen(tree: &Tree, styles: &Styles, view: (u32, u32), selector: &str) -> Result<(String, bool), String> {
    let nodes = style::select(tree, selector)?;
    if nodes.is_empty() {
        return Ok(("[]\n".into(), false));
    }
    let (boxes, flow, window) = layout::layout(tree, styles, (view.0 as f32, view.1 as f32))?;
    let mut found = found(tree, &boxes, flow, &window).found;
    shapes(tree, styles, &mut found);
    let line = |node: &NodeId| {
        let attr = |name| Json::Text(tree.attr(*node, name).unwrap_or_default().to_string());
        let tag = tree.element(*node).map_or("", |e| tree.names.text(e.name));
        let place = found[node.index()].as_ref().map_or(Json::Null, |b| {
            let names = ["x", "y", "width", "height"].into_iter();
            Json::Object(names.zip(sides(b)).map(|(name, value)| (name.to_string(), Json::Number(value))).collect())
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
