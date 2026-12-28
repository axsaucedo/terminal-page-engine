//! The attributes that styled a page before there were style sheets, written as declarations.
//! HTML gives them the weight of a rule that stands before all others of the page.

use super::selectors::Facts;
use super::values::old_color;
use crate::parse::names::{self as n, Name};
use crate::parse::tree::{NodeId, Ns};

/// Declarations for one element, or nothing for most. The width and height of a picture may be those of another element.
pub fn css(facts: &Facts, node: NodeId, sized_by: NodeId) -> String {
    let tree = facts.tree;
    let Some(element) = tree.element(node) else { return String::new() };
    let mut out = String::new();
    if element.ns == Ns::Svg {
        svg(facts, node, &mut out);
        return out;
    }
    if element.ns != Ns::Html
        || element.attrs.is_empty()
            && sized_by == node
            && !matches!(element.name, n::TD | n::TH | n::TABLE | n::BDI)
            && !is_table_part(element.name)
    {
        return out;
    }
    let get = |name: Name| tree.attr(node, name);
    let other = |name: &str| tree.names.find(name).and_then(|name| tree.attr(node, name));
    let mut set = |name: &str, value: &str| {
        out.push_str(name);
        out.push(':');
        out.push_str(value);
        out.push(';');
    };
    let name = element.name;
    if let Some(is_rtl) = facts.own_direction(node) {
        set("direction", if is_rtl { "rtl" } else { "ltr" });
        let is_auto = get(n::DIR).is_some_and(|dir| dir.eq_ignore_ascii_case("auto"));
        let is_plain = is_auto && matches!(name, n::TEXTAREA | n::PRE);
        if name != n::BDO {
            set("unicode-bidi", if is_plain { "plaintext" } else { "isolate" });
        }
    }
    if let Some(hidden) = get(n::HIDDEN) {
        if hidden.eq_ignore_ascii_case("until-found") {
            set("content-visibility", "hidden")
        } else {
            set("display", "none")
        }
    }
    let takes_size = matches!(name, n::IMG | n::IFRAME | n::EMBED | n::OBJECT | n::VIDEO | n::MARQUEE | n::TABLE)
        || (name == n::INPUT && get(n::TYPE).is_some_and(|kind| kind.eq_ignore_ascii_case("image")));
    if takes_size {
        for (attr, property) in [(n::WIDTH, "width"), (n::HEIGHT, "height")] {
            // A table takes no width of nothing.
            if let Some(size) = tree.attr(sized_by, attr).and_then(|value| dimension(value, name == n::TABLE)) {
                set(property, &size);
            }
        }
    }
    if matches!(name, n::IMG | n::VIDEO | n::CANVAS) || (name == n::INPUT && takes_size) {
        let number = |attr: Name| {
            tree.attr(sized_by, attr).and_then(dimension_number).filter(|(_, is_percent)| !is_percent).map(|(number, _)| number)
        };
        if let (Some(width), Some(height)) = (number(n::WIDTH), number(n::HEIGHT)) {
            set("aspect-ratio", &format!("auto {width} / {height}"));
        }
    }
    if matches!(name, n::IMG | n::IFRAME | n::EMBED | n::OBJECT | n::VIDEO | n::MARQUEE)
        || (name == n::INPUT && takes_size)
    {
        for (attr, sides) in
            [(n::HSPACE, ["margin-left", "margin-right"]), (n::VSPACE, ["margin-top", "margin-bottom"])]
        {
            if let Some(size) = get(attr).filter(|_| name != n::VIDEO).and_then(|value| dimension(value, false)) {
                sides.iter().for_each(|side| set(side, &size));
            }
        }
        if !matches!(name, n::VIDEO | n::MARQUEE) {
            let align = get(n::ALIGN).unwrap_or("").to_ascii_lowercase();
            let (float, vertical) = match align.as_str() {
                "left" => ("left", "top"),
                "right" => ("right", "top"),
                "top" => ("", "top"),
                "middle" | "center" => ("", "-webkit-baseline-middle"),
                "absmiddle" => ("", "middle"),
                "bottom" | "baseline" => ("", "baseline"),
                "absbottom" => ("", "bottom"),
                "texttop" => ("", "text-top"),
                _ => ("", ""),
            };
            if !float.is_empty() {
                set("float", float);
            }
            if !vertical.is_empty() {
                set("vertical-align", vertical);
            }
        }
        if matches!(name, n::IMG | n::INPUT | n::OBJECT)
            && let Some(width) = get(n::BORDER).map(|value| whole(value).unwrap_or(0))
        {
            set("border-width", &format!("{width}px"));
            set("border-style", "solid");
        }
    }
    let color = |set: &mut dyn FnMut(&str, &str), attr: Option<&str>, property: &str| {
        if let Some(color) = attr.and_then(old_color) {
            let mut text = String::new();
            color.print(&mut text);
            set(property, &text);
        }
    };
    let background = |set: &mut dyn FnMut(&str, &str)| {
        if let Some(address) = get(n::BACKGROUND).map(str::trim).filter(|address| !address.is_empty()) {
            set("background-image", &format!("url(\"{}\")", address.replace(['"', '\\', '\n'], "")));
        }
    };
    // On a block or a part of a table the word also places the boxes inside, and on all others only the text.
    let align = |set: &mut dyn FnMut(&str, &str), with_boxes: bool| {
        let word = get(n::ALIGN).unwrap_or("").to_ascii_lowercase();
        match word.as_str() {
            "center" | "middle" => set("text-align", if with_boxes { "-webkit-center" } else { "center" }),
            _ if name == n::CAPTION => {}
            "left" => set("text-align", if with_boxes { "-webkit-left" } else { "left" }),
            "right" => set("text-align", if with_boxes { "-webkit-right" } else { "right" }),
            "justify" => set("text-align", "justify"),
            _ => {}
        }
    };
    let is_text_aligned = !takes_size
        && !matches!(name, n::P | n::DIV | n::BUTTON | n::INPUT | n::SELECT | n::TEXTAREA | n::HR | n::CAPTION)
        && !matches!(name, n::TD | n::TH)
        && !is_table_part(name)
        || name == n::VIDEO;
    if is_text_aligned {
        align(&mut set, false);
    }
    match name {
        n::BODY => {
            background(&mut set);
            color(&mut set, get(n::BGCOLOR), "background-color");
            color(&mut set, get(n::TEXT), "color");
            for (attrs, sides) in [
                (["marginheight", "topmargin"], ["margin-top", "margin-bottom"]),
                (["marginwidth", "leftmargin"], ["margin-left", "margin-right"]),
            ] {
                if let Some(size) = attrs.iter().find_map(|attr| other(attr)).and_then(|value| dimension(value, false))
                {
                    sides.iter().for_each(|side| set(side, &size));
                }
            }
        }
        // The colour of all links of a page stands at its body.
        n::A if get(n::HREF).is_some() => {
            let body = tree.children(crate::parse::tree::DOCUMENT).find(|id| tree.element(*id).is_some());
            let body = body
                .and_then(|html| tree.children(html).find(|id| tree.element(*id).is_some_and(|e| e.name == n::BODY)));
            color(&mut set, body.and_then(|body| tree.attr(body, n::LINK)), "color");
        }
        n::FONT => {
            color(&mut set, get(n::COLOR), "color");
            if let Some(face) = get(n::FACE).filter(|face| !face.trim().is_empty()) {
                set("font-family", &face.replace([';', '{', '}'], ""));
            }
            if let Some(size) = get(n::SIZE).and_then(font_size) {
                set("font-size", size);
            }
        }
        n::P | n::DIV => align(&mut set, true),
        n::BR => {
            let clear = other("clear").unwrap_or("").to_ascii_lowercase();
            if matches!(clear.as_str(), "left" | "right" | "both" | "all") {
                set("clear", if clear == "all" { "both" } else { &clear });
            }
        }
        n::HR => {
            match get(n::ALIGN).unwrap_or("").to_ascii_lowercase().as_str() {
                "left" => {
                    set("margin-left", "0px");
                    set("margin-right", "auto");
                }
                "right" => {
                    set("margin-left", "auto");
                    set("margin-right", "0px");
                }
                _ if get(n::ALIGN).is_some() => {
                    set("margin-left", "auto");
                    set("margin-right", "auto");
                }
                _ => {}
            }
            if let Some(width) = get(n::WIDTH).and_then(|value| dimension(value, false)) {
                set("width", &width);
            }
            let has_color = get(n::COLOR).and_then(old_color).is_some();
            color(&mut set, get(n::COLOR), "border-color");
            color(&mut set, get(n::COLOR), "background-color");
            if has_color || other("noshade").is_some() {
                set("border-style", "solid");
                if !has_color {
                    set("border-color", "rgb(128, 128, 128)");
                    set("background-color", "rgb(128, 128, 128)");
                }
            }
            if let Some(size) = get(n::SIZE).and_then(whole) {
                if size > 1 { set("height", &format!("{}px", size - 2)) } else { set("border-bottom-width", "0px") }
            }
        }
        n::OL | n::UL | n::LI => {
            let kind = get(n::TYPE).unwrap_or("");
            let style = match kind {
                "a" => "lower-alpha",
                "A" => "upper-alpha",
                "i" => "lower-roman",
                "I" => "upper-roman",
                "1" => "decimal",
                _ => ["disc", "circle", "square", "none"]
                    .into_iter()
                    .find(|word| kind.eq_ignore_ascii_case(word))
                    .unwrap_or(""),
            };
            if !style.is_empty() {
                set("list-style-type", style);
            }
        }
        n::PRE => {
            if get(n::WRAP).is_some() {
                set("white-space", "pre-wrap");
            }
        }
        n::TEXTAREA => {
            if get(n::WRAP).is_some_and(|wrap| wrap.eq_ignore_ascii_case("off")) {
                set("white-space", "pre");
                set("overflow-wrap", "normal");
            }
        }
        n::IFRAME => {
            if other("frameborder").is_some_and(|value| whole(value).unwrap_or(0) == 0) {
                set("border-width", "0px");
            }
        }
        n::MARQUEE => color(&mut set, get(n::BGCOLOR), "background-color"),
        n::CAPTION => {
            let word = get(n::ALIGN).unwrap_or("").to_ascii_lowercase();
            if word == "bottom" { set("caption-side", "bottom") } else { align(&mut set, true) }
        }
        n::TABLE => {
            table(facts, node, &mut set);
            background(&mut set);
            color(&mut set, get(n::BGCOLOR), "background-color");
        }
        n::TR | n::TD | n::TH | n::TBODY | n::THEAD | n::TFOOT | n::COL | n::COLGROUP => {
            table_part(facts, node, &mut set);
            background(&mut set);
            color(&mut set, get(n::BGCOLOR), "background-color");
            align(&mut set, true);
            let vertical = get(n::VALIGN).unwrap_or("").to_ascii_lowercase();
            if matches!(vertical.as_str(), "top" | "middle" | "bottom" | "baseline") {
                set("vertical-align", &vertical);
            }
            let is_cell = matches!(name, n::TD | n::TH);
            if (is_cell || matches!(name, n::COL | n::COLGROUP))
                && let Some(width) = get(n::WIDTH).and_then(|value| dimension(value, is_cell))
            {
                set("width", &width);
            }
            if let Some(height) = get(n::HEIGHT)
                .filter(|_| !matches!(name, n::COL | n::COLGROUP))
                .and_then(|value| dimension(value, is_cell))
            {
                set("height", &height);
            }
            if is_cell && get(n::NOWRAP).is_some() {
                set("white-space", "nowrap");
            }
        }
        _ => {}
    }
    out
}

fn is_table_part(name: Name) -> bool {
    matches!(name, n::TBODY | n::THEAD | n::TFOOT | n::COL | n::COLGROUP | n::TR)
}

fn table(facts: &Facts, node: NodeId, set: &mut dyn FnMut(&str, &str)) {
    let get = |name: Name| facts.tree.attr(node, name);
    match get(n::ALIGN).unwrap_or("").to_ascii_lowercase().as_str() {
        "left" => set("float", "left"),
        "right" => set("float", "right"),
        "center" => {
            set("margin-inline-start", "auto");
            set("margin-inline-end", "auto");
        }
        _ => {}
    }
    if let Some(space) = get(n::CELLSPACING).and_then(|value| dimension(value, false)) {
        set("border-spacing", &space);
    }
    let border = table_border(facts, node);
    if let Some(width) = border {
        set("border-width", &format!("{width}px"));
    }
    if let Some(color) = attr_color(facts, node, "bordercolor") {
        set("border-color", &color);
    }
    let rules = rules_of(facts, node);
    if !rules.is_empty() {
        set("border-collapse", "collapse");
        set("border-style", if border.is_some_and(|width| width > 0) { "outset" } else { "hidden" });
    } else if border.is_some_and(|width| width > 0) {
        set("border-style", if attr_color(facts, node, "bordercolor").is_some() { "solid" } else { "outset" });
    }
    let frame = facts.tree.names.find("frame").and_then(get).unwrap_or("").to_ascii_lowercase();
    let sides = match frame.as_str() {
        "void" => [false; 4],
        "above" => [true, false, false, false],
        "below" => [false, false, true, false],
        "hsides" => [true, false, true, false],
        "vsides" => [false, true, false, true],
        "lhs" => [false, false, false, true],
        "rhs" => [false, true, false, false],
        "box" | "border" => [true; 4],
        _ => return,
    };
    set("border-width", "1px");
    set("border-style", &sides.map(|has| if has { "solid" } else { "hidden" }).join(" "));
}

/// None if the table does not say, and 1 if what it says is no number.
fn table_border(facts: &Facts, table: NodeId) -> Option<u32> {
    let value = facts.tree.attr(table, n::BORDER)?;
    Some(whole(value).unwrap_or(1))
}

fn rules_of(facts: &Facts, table: NodeId) -> String {
    let rules = facts.tree.attr(table, n::RULES).unwrap_or("").to_ascii_lowercase();
    if matches!(rules.as_str(), "none" | "groups" | "rows" | "cols" | "all") { rules } else { String::new() }
}

fn attr_color(facts: &Facts, node: NodeId, name: &str) -> Option<String> {
    let color = old_color(facts.tree.attr(node, facts.tree.names.find(name)?)?)?;
    let mut text = String::new();
    color.print(&mut text);
    Some(text)
}

/// What the parts of a table take from the table around them.
fn table_part(facts: &Facts, node: NodeId, set: &mut dyn FnMut(&str, &str)) {
    let tree = facts.tree;
    let Some(name) = tree.element(node).map(|e| e.name) else { return };
    let mut table = facts.parent(node);
    while let Some(id) = table
        && tree.element(id).is_some_and(|e| is_table_part(e.name))
    {
        table = facts.parent(id);
    }
    if let Some(color) = attr_color(facts, node, "bordercolor") {
        set("border-color", &color);
    }
    let Some(table) = table.filter(|id| tree.element(*id).is_some_and(|e| e.name == n::TABLE && e.ns == Ns::Html))
    else {
        return;
    };
    let rules = rules_of(facts, table);
    let line = |set: &mut dyn FnMut(&str, &str), sides: &[&str], style: &str| {
        for side in sides {
            set(&format!("border-{side}-width"), "1px");
            set(&format!("border-{side}-style"), style);
        }
    };
    if matches!(name, n::TD | n::TH) {
        // The usual 1px stands here and not in the default style sheet, because revert takes it away.
        let padding = tree.attr(table, n::CELLPADDING).and_then(|value| dimension(value, false));
        set("padding", padding.as_deref().unwrap_or("1px"));
        if !rules.is_empty() {
            set("border-color", "inherit");
        }
        match rules.as_str() {
            "rows" => line(set, &["top", "bottom"], "solid"),
            "cols" => line(set, &["left", "right"], "solid"),
            "all" => line(set, &["top", "right", "bottom", "left"], "solid"),
            "" if table_border(facts, table).is_some_and(|width| width > 0) => {
                let has_color = attr_color(facts, table, "bordercolor").is_some();
                line(set, &["top", "right", "bottom", "left"], if has_color { "solid" } else { "inset" });
                set("border-color", "inherit");
            }
            _ => {}
        }
    } else if rules == "groups" {
        match name {
            n::COLGROUP => line(set, &["left", "right"], "solid"),
            n::TBODY | n::THEAD | n::TFOOT => line(set, &["top", "bottom"], "solid"),
            _ => {}
        }
    }
}

/// The attributes of SVG that are properties too, for the properties that this program has.
fn svg(facts: &Facts, node: NodeId, out: &mut String) {
    const ATTRS: &str = "color cursor direction display font-family font-size font-stretch font-style font-variant font-weight letter-spacing
        opacity overflow text-decoration unicode-bidi visibility word-spacing writing-mode transform-origin filter clip-path";
    let tree = facts.tree;
    let Some(element) = tree.element(node) else { return };
    for attr in &element.attrs {
        let name = tree.names.text(attr.name);
        let is_size = matches!(name, "width" | "height") && element.name == n::SVG;
        if (!is_size && !ATTRS.split_ascii_whitespace().any(|known| known == name))
            || attr.value.contains([';', '{', '}', '!'])
        {
            continue;
        }
        // Lengths need no unit here.
        let is_number = attr.value.trim().parse::<f64>().is_ok();
        let takes_px = is_size || matches!(name, "font-size" | "letter-spacing" | "word-spacing");
        out.push_str(&format!("{name}:{}{};", attr.value.trim(), if is_number && takes_px { "px" } else { "" }));
    }
}

/// The number at the start of an attribute, and whether a percent sign follows.
fn dimension_number(text: &str) -> Option<(f64, bool)> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let text = text.strip_prefix('+').unwrap_or(text);
    let mut end = text.bytes().take_while(u8::is_ascii_digit).count();
    if end == 0 {
        return None;
    }
    if text[end..].starts_with('.') {
        end += 1 + text[end + 1..].bytes().take_while(u8::is_ascii_digit).count();
    }
    Some((text[..end].trim_end_matches('.').parse().ok()?, text[end..].starts_with('%')))
}

fn dimension(text: &str, above_zero: bool) -> Option<String> {
    let (number, is_percent) = dimension_number(text).filter(|(number, _)| !above_zero || *number > 0.0)?;
    Some(format!("{number}{}", if is_percent { "%" } else { "px" }))
}

fn whole(text: &str) -> Option<u32> {
    dimension_number(text).map(|(number, _)| number as u32)
}

fn font_size(text: &str) -> Option<&'static str> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let sign = text.chars().next().filter(|c| matches!(c, '+' | '-'));
    let digits = &text[sign.is_some() as usize..];
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    let number: i32 = digits[..end].parse().ok()?;
    let size = match sign {
        Some('+') => 3 + number,
        Some(_) => 3 - number,
        None => number,
    };
    Some(["x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"][(size.clamp(1, 7) - 1) as usize])
}
