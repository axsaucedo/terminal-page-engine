//! `page-engine serve ROOT`: one JSON request per line in, one line out. The test runners ask through it.

use crate::layout;
use crate::paint::{Area, Scene};
use crate::json::Json;
use crate::parse::builder::{parse, parse_fragment};
use crate::parse::tokenizer::{State, Token, Tokenizer, normalize};
use crate::parse::tree::{AttrNs, DOCUMENT, Data, NodeId, Ns, Tree};
use crate::parse::url;
use crate::{boxes, load, pictures, style};
use std::io::{self, BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// A hostile page may nest deep. This is only address space until a request uses it.
pub const STACK: usize = 256 << 20;

pub fn serve(root: &Path) -> io::Result<()> {
    let (mut input, mut out) = (io::stdin().lock(), io::stdout().lock());
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line)? > 0 {
        let answer = answer(&line, root);
        writeln!(out, "{answer}")?;
        out.flush()?;
        line.clear();
    }
    Ok(())
}

/// One request on a thread of its own, so that a page that breaks costs one answer and not the program.
fn answer(line: &[u8], root: &Path) -> Json {
    let work = || match catch_unwind(AssertUnwindSafe(|| request(line, root))) {
        Ok(result) => result,
        Err(_) => Err("the engine panicked on this request".to_string()),
    };
    let result = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work);
        thread.map_err(|e| format!("no thread for this request: {e}"))?.join().unwrap_or(Err("the thread died".into()))
    });
    result.unwrap_or_else(|error| Json::Object(vec![("error".into(), Json::Text(error))]))
}

fn request(line: &[u8], root: &Path) -> Result<Json, String> {
    let text = std::str::from_utf8(line).map_err(|_| "the line is not UTF-8")?;
    let request = Json::parse(text)?;
    let kind = request.get("kind").and_then(Json::as_str).ok_or("the request has no kind")?;
    let input = request.get("input").and_then(Json::as_str);
    let input = || input.ok_or("the request has no input");
    match kind {
        "tokens" => tokens(input()?, &request),
        "tree" => tree(input()?, &request),
        "url" => Ok(url(input()?, &request)),
        "style" => styles(&request, root),
        "boxes" => {
            let (mut page, mut styles, view) = open(&request, root, style::compute)?;
            pictures::load(&mut page, &mut styles, view, false);
            boxes::all(&page.tree, &styles, view, matches!(request.get("words"), Some(Json::Bool(true))))
        }
        "paint" => paint(&request, root),
        _ => Err(format!("unknown kind: {kind}")),
    }
}

/// The tokens of the input in the form of html5lib-tests.
fn tokens(input: &str, request: &Json) -> Result<Json, String> {
    let state = request.get("state").and_then(Json::as_str).unwrap_or("Data state");
    let state = State::from_name(state).ok_or_else(|| format!("unknown state: {state}"))?;
    let input = normalize(input);
    let mut tokenizer = Tokenizer::new(&input, state);
    if let Some(name) = request.get("last-start-tag").and_then(Json::as_str) {
        tokenizer.last_start = name.to_string();
    }
    let text = |s: &str| Json::Text(s.to_string());
    let or_null = |s: Option<String>| s.map_or(Json::Null, Json::Text);
    let mut out = Vec::new();
    loop {
        out.push(Json::List(match tokenizer.next() {
            Token::Doctype(d) => {
                vec![
                    text("DOCTYPE"),
                    or_null(d.name),
                    or_null(d.public),
                    or_null(d.system),
                    Json::Bool(!d.force_quirks),
                ]
            }
            Token::Start(tag) => {
                let attrs = tag.attrs.into_iter().map(|(name, value)| (name, Json::Text(value))).collect();
                let mut token = vec![text("StartTag"), Json::Text(tag.name), Json::Object(attrs)];
                token.extend(tag.self_closing.then_some(Json::Bool(true)));
                token
            }
            Token::End(tag) => vec![text("EndTag"), Json::Text(tag.name)],
            Token::Comment(data) => vec![text("Comment"), Json::Text(data)],
            Token::Instruction(target, data) => {
                vec![text("ProcessingInstruction"), Json::Text(target), Json::Text(data)]
            }
            Token::Text(data) => vec![text("Character"), Json::Text(data)],
            Token::Eof => return Ok(Json::List(out)),
        }));
    }
}

/// The parts of an address, by the names they have in JavaScript.
fn url(input: &str, request: &Json) -> Json {
    let failure = || Json::Text("failure".to_string());
    let base = request.get("base").and_then(Json::as_str);
    let parsed = base.map(|base| url::parse(base, None));
    let Some(url) = parsed.map_or_else(|| url::parse(input, None), |base| url::parse(input, Some(&base?))) else {
        return failure();
    };
    let mark = |mark: &str, part: &Option<String>| match part.as_deref() {
        None | Some("") => String::new(),
        Some(part) => format!("{mark}{part}"),
    };
    let parts = [
        ("href", url.to_string()),
        ("origin", url.origin()),
        ("protocol", format!("{}:", url.scheme)),
        ("username", url.username.clone()),
        ("password", url.password.clone()),
        ("host", url.host_and_port()),
        ("hostname", url.host.clone().unwrap_or_default()),
        ("port", url.port.map_or(String::new(), |port| port.to_string())),
        ("pathname", url.pathname()),
        ("search", mark("?", &url.query)),
        ("hash", mark("#", &url.fragment)),
    ];
    Json::Object(parts.into_iter().map(|(name, value)| (name.to_string(), Json::Text(value))).collect())
}

/// The page of a request, its styles, and the size of its window.
fn open(request: &Json, root: &Path, compute: fn(&mut load::Page, (u32, u32)) -> style::Styles) -> Result<(load::Page, style::Styles, (u32, u32)), String> {
    let name = request.get("page").and_then(Json::as_str).ok_or("the request has no page")?;
    let size = |name: &str, usual: u32| match request.get(name) {
        Some(Json::Number(number)) => *number as u32,
        _ => usual,
    };
    let root = std::path::absolute(root).map_err(|error| error.to_string())?;
    let mut page = load::open(root.join(name).as_os_str())?;
    page.root = Some(root);
    let view = (size("width", 1000), size("height", 800));
    let styles = compute(&mut page, view);
    Ok((page, styles, view))
}

/// The computed style of every element, in the order of the page. "properties" names others than the usual twenty.
fn styles(request: &Json, root: &Path) -> Result<Json, String> {
    const USUAL: [&str; 20] = [
        "display",
        "position",
        "float",
        "clear",
        "visibility",
        "boxSizing",
        "overflowX",
        "whiteSpace",
        "color",
        "backgroundColor",
        "fontFamily",
        "fontSize",
        "fontWeight",
        "fontStyle",
        "lineHeight",
        "textAlign",
        "textTransform",
        "textDecorationLine",
        "listStyleType",
        "borderTopWidth",
    ];
    let asked = match request.get("properties") {
        Some(Json::List(names)) => names.iter().filter_map(Json::as_str).map(String::from).collect(),
        _ => USUAL.map(String::from).to_vec(),
    };
    let (page, styles, _) = open(request, root, style::compute)?;
    // textAlign is text-align.
    let css_name = |name: &str| {
        name.chars().fold(String::new(), |out, c| {
            if c.is_ascii_uppercase() { out + "-" + &c.to_ascii_lowercase().to_string() } else { out + &c.to_string() }
        })
    };
    let css_names: Vec<String> = asked.iter().map(|name| css_name(name)).collect();
    let mut out = Vec::new();
    for node in page.tree.descendants(DOCUMENT) {
        let (Some(element), Some(style)) = (page.tree.element(node), styles.get(node)) else { continue };
        let mut object = vec![("tag".to_string(), Json::Text(page.tree.names.text(element.name).to_string()))];
        for (name, css_name) in asked.iter().zip(&css_names) {
            object.push((name.clone(), style::print(style, css_name).map_or(Json::Null, Json::Text)));
        }
        out.push(Json::Object(object));
    }
    Ok(Json::List(out))
}

/// The tree of the input as a dump in the form of WPT's .dat files.
fn tree(input: &str, request: &Json) -> Result<Json, String> {
    let scripting = matches!(request.get("scripting"), Some(Json::Bool(true)));
    let (tree, root) = match request.get("fragment").and_then(Json::as_str) {
        Some(context) => parse_fragment(input, context, scripting),
        None => (parse(input, scripting), DOCUMENT),
    };
    let mut out = Vec::new();
    dump(&tree, root, 0, &mut out);
    Ok(Json::Text(out.join("\n")))
}

fn dump(tree: &Tree, parent: NodeId, depth: usize, out: &mut Vec<String>) {
    let pad = format!("| {}", "  ".repeat(depth));
    for id in tree.children(parent) {
        out.push(match &tree[id].data {
            Data::Document | Data::Contents => continue,
            Data::Doctype(name, public, system) if public.is_empty() && system.is_empty() => {
                format!("{pad}<!DOCTYPE {name}>")
            }
            Data::Doctype(name, public, system) => format!("{pad}<!DOCTYPE {name} \"{public}\" \"{system}\">"),
            Data::Text(text) => format!("{pad}\"{text}\""),
            Data::Comment(data) => format!("{pad}<!-- {data} -->"),
            Data::Instruction(target, data) => format!("{pad}<?{target} {data}?>"),
            Data::Element(element) => {
                let ns = match element.ns {
                    Ns::Html => "",
                    Ns::Svg => "svg ",
                    Ns::Math => "math ",
                };
                out.push(format!("{pad}<{ns}{}>", tree.names.text(element.name)));
                let attrs = element.attrs.iter().map(|attr| {
                    let ns = match attr.ns {
                        AttrNs::None => "",
                        AttrNs::XLink => "xlink ",
                        AttrNs::Xml => "xml ",
                        AttrNs::Xmlns => "xmlns ",
                    };
                    (format!("{ns}{}", tree.names.text(attr.name)), &attr.value)
                });
                let mut attrs: Vec<_> = attrs.collect();
                attrs.sort();
                out.extend(attrs.iter().map(|(name, value)| format!("{pad}  {name}=\"{value}\"")));
                if let Some(contents) = element.contents {
                    out.push(format!("{pad}  content"));
                    dump(tree, contents, depth + 2, out);
                }
                dump(tree, id, depth + 1, out);
                continue;
            }
        });
    }
}

/// Paints what a window shows into a file, as raw RGBA. "scale" is how many pixels of the picture stand in one of the page, and "top" how far the
/// page is scrolled.
fn paint(request: &Json, root: &Path) -> Result<Json, String> {
    let to = request.get("file").and_then(Json::as_str).ok_or("the request has no file")?;
    let number = |name: &str, usual: f64| match request.get(name) {
        Some(Json::Number(number)) => *number,
        _ => usual,
    };
    // As the viewer does.
    let (mut page, mut styles, view) = open(request, root, style::compute_to_read)?;
    pictures::load(&mut page, &mut styles, view, true);
    let (boxes, flow, window) = layout::layout(&page.tree, &styles, (view.0 as f32, view.1 as f32))?;
    let placed = layout::place::found(&page.tree, &boxes, flow, &window);
    let scene = Scene::new(&page.tree, &styles, &boxes, placed, view);
    let (scale, top) = (number("scale", 1.0), number("top", 0.0));
    let (wide, high, y) = ((view.0 as f64 * scale) as i32, (view.1 as f64 * scale) as i32, (top * scale) as i32);
    let canvas = scene.paint(Area { x0: 0, y0: y, x1: wide, y1: y + high }, scale);
    std::fs::write(to, canvas.pixels.as_flattened()).map_err(|error| format!("cannot write {to}: {error}"))?;
    Ok(Json::Object(Vec::new()))
}
