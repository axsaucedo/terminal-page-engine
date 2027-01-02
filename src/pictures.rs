//! The pictures of a page: which ones it shows, their files, and how large they are. Nothing is drawn here.

use crate::load::{self, Page};
use crate::mac;
use crate::parse::builder::parse;
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, NodeId, Ns, Tree};
use crate::parse::url::{self, Url};
use crate::style::properties::{Content, ContentPart, Display, Image};
use crate::style::{Styles, Screen};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;

/// What something from outside says of its own size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Natural {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub ratio: Option<(f32, f32)>,
}

impl Natural {
    pub fn new(width: f32, height: f32) -> Natural {
        Natural { width: Some(width), height: Some(height), ratio: Some((width, height)) }
    }

    /// Its size where the place would have it this large: https://drafts.csswg.org/css-images/#default-sizing
    pub fn size(self, usual: (f32, f32)) -> (f32, f32) {
        let ratio = self.ratio.filter(|(width, height)| *width > 0.0 && *height > 0.0).map(|(width, height)| width / height);
        match (self.width, self.height, ratio) {
            (Some(width), Some(height), _) => (width, height),
            (Some(width), None, ratio) => (width, ratio.map_or(usual.1, |ratio| width / ratio)),
            (None, Some(height), ratio) => (ratio.map_or(usual.0, |ratio| height * ratio), height),
            (None, None, Some(ratio)) if usual.0 / ratio <= usual.1 => (usual.0, usual.0 / ratio),
            (None, None, Some(ratio)) => (usual.1 * ratio, usual.1),
            _ => usual,
        }
    }

    /// The same with so many of its points in a pixel.
    fn denser(self, density: f32) -> Natural {
        Natural { width: self.width.map(|width| width / density), height: self.height.map(|height| height / density), ..self }
    }
}

#[derive(Default)]
pub struct Pictures {
    /// By address. None is a picture that cannot be had.
    files: HashMap<Rc<str>, Option<(Natural, Arc<Vec<u8>>)>>,
    /// The address that an element chose, and its density.
    chosen: HashMap<NodeId, (Rc<str>, f32)>,
}

impl Pictures {
    /// The picture of an element. The outer None means that it names none.
    pub fn of(&self, node: NodeId) -> Option<Option<Natural>> {
        let (url, density) = self.chosen.get(&node)?;
        Some(self.natural(url).map(|natural| natural.denser(*density)))
    }

    pub fn natural(&self, url: &str) -> Option<Natural> {
        self.files.get(url)?.as_ref().map(|(natural, _)| *natural)
    }

    pub fn bytes(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        self.files.get(url)?.as_ref().map(|(_, bytes)| bytes.clone())
    }

    /// The address of the picture of an element.
    pub fn address(&self, node: NodeId) -> Option<&Rc<str>> {
        self.chosen.get(&node).map(|(url, _)| url)
    }

    /// A picture in a style. None if there is none or it cannot be had.
    pub fn styled(&self, image: &Image) -> Option<Natural> {
        match image {
            Image::None => None,
            Image::Url(url) => self.natural(url),
            Image::Gradient(_) | Image::Other(_) => Some(Natural::default()),
            Image::Set(set) => pick(set).and_then(|(image, density)| self.styled(image).map(|natural| natural.denser(density))),
        }
    }
}

/// The least density that is enough for the screen, or else the most.
pub fn pick(set: &[(Image, f32, Option<Rc<str>>)]) -> Option<(&Image, f32)> {
    let enough = set.iter().filter(|(_, density, _)| *density >= 1.0).min_by(|a, b| a.1.total_cmp(&b.1));
    enough.or_else(|| set.iter().max_by(|a, b| a.1.total_cmp(&b.1))).map(|(image, density, _)| (image, *density))
}

fn address<'a>(image: &'a Image, out: &mut Vec<&'a Rc<str>>) {
    match image {
        Image::Url(url) => out.push(url),
        Image::Set(set) => pick(set).into_iter().for_each(|(image, _)| address(image, out)),
        _ => {}
    }
}

/// Loads every picture whose size the layout asks for, and with grounds also those that are only painted. One that cannot be had becomes a warning of the page.
pub fn load(page: &mut Page, styles: &mut Styles, size: (u32, u32), with_grounds: bool) {
    let base = load::document_base(page);
    let screen = Screen::new(size);
    let mut wanted: Vec<Rc<str>> = Vec::new();
    let mut chosen = HashMap::new();
    for node in page.tree.descendants(DOCUMENT) {
        let Some(style) = styles.get(node).filter(|style| style.layout.display != Display::None) else { continue };
        if let Some((address, density, _)) = source(&page.tree, node, &screen) {
            // A picture without a valid address is missing too.
            let url: Rc<str> = url::parse(&address, Some(&base)).map_or(address, |url| url.to_string()).into();
            wanted.push(url.clone());
            chosen.insert(node, (url, density));
        }
        let mut found = Vec::new();
        if with_grounds {
            style.paint.background_image.iter().chain(&style.paint.mask_image).for_each(|image| address(image, &mut found));
        }
        if super::layout::counters::is_list_item(style.layout.display) {
            address(&style.list.list_style_image, &mut found);
        }
        if let Content::Parts(parts, _) = &style.extra.content {
            parts.iter().for_each(|part| if let ContentPart::Image(image) = part { address(image, &mut found) });
        }
        wanted.extend(found.into_iter().cloned());
    }
    for style in styles.pseudo.values() {
        let mut found = Vec::new();
        if with_grounds {
            style.paint.background_image.iter().chain(&style.paint.mask_image).for_each(|image| address(image, &mut found));
        }
        address(&style.list.list_style_image, &mut found);
        if let Content::Parts(parts, _) = &style.extra.content {
            parts.iter().for_each(|part| if let ContentPart::Image(image) = part { address(image, &mut found) });
        }
        wanted.extend(found.into_iter().cloned());
    }
    let mut seen = std::collections::HashSet::new();
    wanted.retain(|url| seen.insert(url.clone()));
    let texts: Vec<&str> = wanted.iter().map(|url| &**url).collect();
    load::ask(texts.iter().filter_map(|text| url::parse(text, None)), page);
    let (from, root, files) = (&page.url, page.root.as_deref(), &page.files);
    let load = |text: &str| {
        // Only the check of a picture that breaks sets this to the end of its address, see suite/opening.py.
        if std::env::var("PAGE_ENGINE_PANIC").is_ok_and(|end| text.ends_with(&end)) {
            panic!("told to");
        }
        let url: Url = url::parse(text, None).ok_or(format!("not a valid address: {text}"))?;
        let (url, _, bytes) = load::load_part(&url, from, root, files, false)?;
        let natural = natural(&bytes).ok_or_else(|| format!("not a picture: {}", short(&url.to_string())))?;
        Ok::<_, String>((natural, Arc::new(bytes)))
    };
    // Two at a time.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut out = Vec::new();
        while let Some((i, text)) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|i| Some((i, *texts.get(i)?))) {
            // One that breaks takes no other with it, and is named.
            out.push((i, catch_unwind(AssertUnwindSafe(|| load(text))).unwrap_or_else(|_| Err("a picture broke the engine".into()))));
        }
        out
    };
    let mut loaded = std::thread::scope(|scope| {
        let threads = [scope.spawn(work), scope.spawn(work)];
        threads.into_iter().flat_map(|thread| thread.join().unwrap_or_default()).collect::<Vec<_>>()
    });
    loaded.sort_by_key(|(i, _)| *i);
    let mut files = HashMap::new();
    for (i, result) in loaded {
        if let Err(why) = &result {
            page.warnings.push(format!("no picture: {why}"));
        }
        files.insert(wanted[i].clone(), result.ok());
    }
    styles.pictures = Pictures { files, chosen };
}

/// A data address can be as long as a file.
pub fn short(url: &str) -> String {
    if url.len() > 200 { url.chars().take(100).chain("...".chars()).collect() } else { url.into() }
}

/// The element whose width and height count for a picture: https://html.spec.whatwg.org/multipage/images.html#dimension-attribute-source
pub fn sized_by(tree: &Tree, node: NodeId, screen: impl FnOnce() -> Screen) -> NodeId {
    let is = |node, name| tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == name);
    if !is(node, n::IMG) || !tree[node].parent.is_some_and(|parent| is(parent, n::PICTURE)) {
        return node;
    }
    let source = source(tree, node, &screen()).map_or(node, |(_, _, source)| source);
    if [n::WIDTH, n::HEIGHT].iter().any(|name| tree.attr(source, *name).is_some()) { source } else { node }
}

/// The address of the picture that an element shows, its density, and the element that names it.
fn source(tree: &Tree, node: NodeId, screen: &Screen) -> Option<(String, f32, NodeId)> {
    let element = tree.element(node).filter(|e| e.ns == Ns::Html)?;
    let get = |node, name| tree.attr(node, name).filter(|text: &&str| !text.trim().is_empty());
    let plain = |name| get(node, name).map(|address| (address.trim().to_string(), 1.0, node));
    match element.name {
        n::IMG => {
            let parent = tree[node].parent.filter(|parent| tree.element(*parent).is_some_and(|e| e.name == n::PICTURE));
            let sources = parent.into_iter().flat_map(|parent| tree.children(parent)).take_while(|child| *child != node);
            for source in sources.filter(|child| tree.element(*child).is_some_and(|e| e.name == n::SOURCE)) {
                let is_known = |kind: &str| {
                    let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
                    ["png", "apng", "jpeg", "jpg", "gif", "webp", "avif", "bmp", "x-icon", "svg+xml"].iter().any(|known| kind == format!("image/{known}"))
                };
                if get(source, n::MEDIA).is_some_and(|media| !screen.fits(media)) || !get(source, n::TYPE).is_none_or(is_known) {
                    continue;
                }
                let set = candidates(get(source, n::SRCSET).unwrap_or(""), get(source, n::SIZES), None, screen);
                if let Some((address, density)) = best(set) {
                    return Some((address, density, source));
                }
            }
            best(candidates(get(node, n::SRCSET).unwrap_or(""), get(node, n::SIZES), get(node, n::SRC), screen)).map(|(address, density)| (address, density, node))
        }
        n::INPUT if get(node, n::TYPE).is_some_and(|kind| kind.eq_ignore_ascii_case("image")) => plain(n::SRC),
        n::VIDEO => plain(n::POSTER),
        n::EMBED if is_picture(get(node, n::TYPE), get(node, n::SRC)) => plain(n::SRC),
        n::OBJECT if is_picture(get(node, n::TYPE), get(node, n::DATA)) => plain(n::DATA),
        _ => None,
    }
}

/// Whether an embedded file is a picture, by its type or else by its name.
fn is_picture(kind: Option<&str>, address: Option<&str>) -> bool {
    let ending = address.and_then(|address| address.split(['?', '#']).next()?.rsplit_once('.')).map(|(_, ending)| ending.to_ascii_lowercase());
    match kind {
        Some(kind) => kind.trim().to_ascii_lowercase().starts_with("image/"),
        None => {
            address.is_some_and(|address| address.starts_with("data:image/"))
                || matches!(ending.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico"))
        }
    }
}

/// The candidates of srcset, each with its density.
fn candidates(set: &str, sizes: Option<&str>, src: Option<&str>, screen: &Screen) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    let mut rest = set.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
    while !rest.is_empty() {
        let end = rest.find(|c: char| c.is_ascii_whitespace()).unwrap_or(rest.len());
        let (mut address, mut after) = rest.split_at(end);
        let mut words = "";
        if address.ends_with(',') {
            address = address.trim_end_matches(',');
        } else {
            let end = after.find(',').unwrap_or(after.len());
            (words, after) = after.split_at(end);
        }
        rest = after.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        let mut density = Some(1.0);
        for word in words.split_ascii_whitespace() {
            let number = |unit| word.strip_suffix(unit).and_then(|number| number.parse::<f32>().ok()).filter(|number| *number >= 0.0);
            density = match (number('x'), number('w')) {
                (Some(density), _) => Some(density),
                (_, Some(width)) if width > 0.0 => Some(width / screen.source_size(sizes).max(0.01)),
                _ if number('h').is_some() => density,
                _ => None,
            };
        }
        out.extend(density.map(|density| (address.to_string(), density)));
    }
    if let Some(src) = src.filter(|_| !out.iter().any(|(_, density)| *density == 1.0)) {
        out.push((src.trim().to_string(), 1.0));
    }
    out
}

/// The candidate for a screen with one point in a pixel: the least that is enough, or else the most.
fn best(mut set: Vec<(String, f32)>) -> Option<(String, f32)> {
    set.sort_by(|a, b| a.1.total_cmp(&b.1));
    let at = set.iter().position(|(_, density)| *density >= 1.0).unwrap_or(set.len().max(1) - 1);
    let density = set.get(at)?.1;
    set.into_iter().find(|candidate| candidate.1 == density)
}

/// The size of a picture that Chromium can show.
fn natural(bytes: &[u8]) -> Option<Natural> {
    let is_known = matches!(load::signature(bytes), Some("png" | "jpeg" | "gif" | "bmp" | "ico" | "webp" | "avif"));
    if is_known {
        return mac::picture_size(bytes).map(|(width, height)| Natural::new(width as f32, height as f32));
    }
    let tree = parse(&String::from_utf8_lossy(bytes), false);
    let svg = tree.descendants(DOCUMENT).find(|node| tree.element(*node).is_some_and(|e| e.ns == Ns::Svg && e.name == n::SVG))?;
    Some(natural_of_svg(&tree, svg))
}

/// The size that a svg element gives itself.
pub fn natural_of_svg(tree: &Tree, svg: NodeId) -> Natural {
    let length = |name| {
        let text = tree.attr(svg, name)?.trim();
        let end = text.find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+')).unwrap_or(text.len());
        let unit = match text[end..].trim() {
            "" | "px" => 1.0,
            "pt" => 96.0 / 72.0,
            "pc" => 16.0,
            "in" => 96.0,
            "cm" => 96.0 / 2.54,
            "mm" => 96.0 / 25.4,
            "em" | "rem" => 16.0,
            "ex" => 8.0,
            _ => return None,
        };
        text[..end].parse::<f32>().ok().map(|number| number * unit).filter(|length| *length >= 0.0)
    };
    let view: Vec<f32> = tree
        .attr(svg, n::VIEW_BOX)
        .map_or(Vec::new(), |view| view.split(|c: char| c.is_whitespace() || c == ',').filter_map(|number| number.parse().ok()).collect());
    let (width, height) = (length(n::WIDTH), length(n::HEIGHT));
    let ratio = match (width.zip(height), &view[..]) {
        (Some(size), _) => Some(size),
        (_, [_, _, width, height]) if *width > 0.0 && *height > 0.0 => Some((*width, *height)),
        _ => None,
    };
    Natural { width, height, ratio }
}
