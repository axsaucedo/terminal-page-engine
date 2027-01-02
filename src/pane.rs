//! page-engine PAGE in a terminal: the page as pictures of eight rows each, or as text where a terminal shows no pictures, with the keys of Vim.
//! All places here are in cells, from the top left of the page.

use crate::layout::place::Found;
use crate::layout::transform::Rect;
use crate::layout::tree::{BoxId, Kind};
use crate::layout;
use crate::load::{self, Page};
use crate::mac;
use crate::paint::{Area, Scene};
use crate::parse::names as n;
use crate::parse::tree::{DOCUMENT, NodeId, Ns, Tree};
use crate::parse::url;
use crate::term::{In, PLACE, ROWS, Size, Tty, place};
use crate::text::plain::plain;
use crate::{neon, pictures, serve, style};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// How long a movement takes.
const MOVES: Duration = Duration::from_millis(200);
/// The glow of phactory as a ground, and its red for an error.
const DEEP: [u8; 3] = [55, 13, 77];
const ERROR: [u8; 3] = [255, 92, 108];

/// A place in a page that lasts when the page is laid out again: letters of its texts, and how far below the top of the window each stands. The first that is
/// still seen counts, because a style sheet that comes later may hide some.
struct Anchor {
    letters: Vec<(NodeId, usize, f64)>,
    /// The row, if none of them is seen.
    row: f64,
}

/// What comes after a page.
enum Next {
    Quit,
    /// The same page in a window of another size.
    Again(Anchor),
    /// Another page, and where this one stands.
    Open(Page, Anchor),
    Back(Page, Anchor),
    /// The same page with this part of it opened, or closed again.
    Fold(NodeId, Anchor),
    /// It cannot be laid out.
    Broken(String),
}

/// What outlasts a page.
#[derive(Default)]
struct Kept {
    /// The pages before this one. None is a place in the same page as the one after it.
    history: Vec<(Option<Page>, Anchor)>,
    /// What the status line has to say, and whether it is an error.
    says: Option<(String, bool)>,
    needle: String,
    /// For the same page laid out again: the match of the search that is marked, of how many, and how far below the top of the window it stands.
    current: Option<(usize, usize, f64)>,
    /// And what was typed before a key.
    before: String,
    /// The pictures of the layout before. They go once the next one is drawn, so that nothing blinks.
    gone: Vec<u32>,
}

/// Opens a page from the web while the last line says so. None if the user has enough of it.
fn load_from_web(tty: &mut Tty, name: &OsStr) -> Result<Option<Page>, String> {
    let (shown, name, since) = (load::without_user(&name.to_string_lossy()), name.to_owned(), Instant::now());
    // A page may nest deep.
    let thread = std::thread::Builder::new().stack_size(serve::STACK).spawn(move || load::open(&name));
    let thread = thread.map_err(|error| format!("no thread for the page: {error}"))?;
    let mut said = None;
    while !thread.is_finished() {
        let seconds = since.elapsed().as_secs();
        if said.replace(seconds) != Some(seconds) {
            let time = if seconds < 2 { String::new() } else { format!(", {seconds} s") };
            let line = fitting(&clean(&format!(" loading {shown}{time}")), tty.size.cols, true);
            tty.write(&format!("\x1b[{};1H{}\x1b[K", tty.size.rows, label(&line, 0)));
        }
        if !tty.wait(10) {
            return Ok(None);
        }
        while let Some(typed) = tty.next() {
            if matches!(typed, In::Key(key) if key == "q" || key == "\x1b") {
                return Ok(None);
            }
        }
    }
    thread.join().map_err(|_| "the engine broke on this page".to_string())?.map(Some)
}

pub fn run(name: &OsStr) -> Result<(), String> {
    load::IS_PANE.store(true, Relaxed);
    let (mut page, mut tty) = if load::is_on_web(name) {
        let mut tty = Tty::open()?;
        let Some(page) = load_from_web(&mut tty, name)? else { return Ok(()) };
        (page, tty)
    } else {
        (load::open(name)?, Tty::open()?)
    };
    let (mut kept, mut at) = (Kept::default(), None);
    if !tty.shows {
        kept.says = Some(("words only: this terminal shows no pictures".into(), false));
    }
    loop {
        match show(&mut tty, &mut page, at.take(), &mut kept)? {
            Next::Quit => return Ok(()),
            Next::Again(anchor) => at = Some(anchor),
            Next::Open(next, anchor) => kept.history.push((Some(std::mem::replace(&mut page, next)), anchor)),
            Next::Back(old, anchor) => (page, at) = (old, Some(anchor)),
            Next::Fold(node, anchor) => {
                page.tree.fold(node);
                at = Some(anchor);
            }
            Next::Broken(why) => {
                let old = std::iter::from_fn(|| kept.history.pop()).find_map(|(page, anchor)| Some((page?, anchor)));
                let (old, anchor) = old.ok_or(why.clone())?;
                (page, at, kept.says) = (old, Some(anchor), Some((why, true)));
            }
        }
    }
}

/// Lays the page out for the window and shows it until something else comes.
fn show(tty: &mut Tty, page: &mut Page, at: Option<Anchor>, kept: &mut Kept) -> Result<Next, String> {
    let size = tty.size;
    page.warnings.retain(|warning| warning.starts_with(load::ANSWERED));
    page.files.take_news();
    // A style sheet that came since may hide less, or more.
    (page.shows_hidden, page.lays_down) = (false, false);
    page.stays_hidden.clear();
    page.is_plain = !tty.shows;
    // A cell this high means that two pixels of the screen stand in one of the page. The terminal does not say.
    let scale = if size.cell.1 >= 24 { 2.0 } else { 1.0 };
    let pixels = |cells: usize, cell: usize| ((cells * cell) as f64 / scale).max(1.0) as u32;
    let view = (pixels(size.cols, size.cell.0), pixels(size.rows - 1, size.cell.1));
    let mut styles = style::compute_to_read(page, view);
    if !tty.shows {
        let (text, places) = match plain(&page.tree, &styles) {
            Ok(plain) => plain,
            Err(why) => return Ok(Next::Broken(why)),
        };
        let facts = Facts::new(page, &[]);
        let text = Text::new(&page.tree, &text, places, size.cols);
        return View::new(tty, text, page, kept, facts).run(at);
    }
    pictures::load(page, &mut styles, view, true);
    let (boxes, flow, window) = match layout::layout(&page.tree, &styles, (view.0 as f32, view.1 as f32)) {
        Ok(laid) => laid,
        Err(why) => return Ok(Next::Broken(why)),
    };
    let mut placed = layout::place::found(&page.tree, &boxes, flow, &window);
    let found = std::mem::take(&mut placed.found);
    // Which fonts cannot be had shows only when a text wants them.
    let facts = Facts::new(page, &styles.fonts.failed.borrow());
    let picture = Picture::new(Scene::new(&page.tree, &styles, &boxes, placed, view), found, size, scale);
    View::new(tty, picture, page, kept, facts).run(at)
}

/// What the status line and the window say of a page.
struct Facts {
    title: String,
    parts: Vec<String>,
}

impl Facts {
    fn new(page: &Page, fonts: &[String]) -> Facts {
        let tree = &page.tree;
        let all = |name| tree.descendants(DOCUMENT).filter(move |node| tree.element(*node).is_some_and(|e| e.ns == Ns::Html && e.name == name));
        let title = all(n::TITLE).next().map_or(String::new(), |node| tree.text(node));
        let title = clean(&title.split_whitespace().collect::<Vec<_>>().join(" "));
        let title = if title.is_empty() { clean(&load::without_user(&page.url.to_string())) } else { title };
        let status = page.warnings.iter().find_map(|warning| warning.strip_prefix(load::ANSWERED)?.split(": ").next().map(clean));
        let mut parts: Vec<String> = status.into_iter().collect();
        let has_drawing = tree.descendants(DOCUMENT).any(|node| tree.element(node).is_some_and(|e| e.ns == Ns::Svg && e.name == n::SVG));
        // Data in a script element is nothing that would run.
        let runs = |node: NodeId| tree.attr(node, n::TYPE).is_none_or(|kind| kind.trim().is_empty() || kind == "module" || kind.contains("javascript"));
        for (word, is_there) in [("script", all(n::SCRIPT).any(runs)), ("form", all(n::FORM).next().is_some()), ("video", all(n::VIDEO).next().is_some()), ("canvas", all(n::CANVAS).next().is_some()), ("frame", all(n::IFRAME).next().is_some()), ("drawing", has_drawing)] {
            parts.extend(is_there.then(|| word.to_string()));
        }
        let warnings: HashSet<&String> = page.warnings.iter().chain(fonts).filter(|warning| !warning.starts_with(load::ANSWERED)).collect();
        let count = |word| warnings.iter().filter(|warning| warning.contains(word)).count();
        let (left_out, later) = (count(load::LEFT_OUT), count(load::LATER));
        parts.extend(page.shows_hidden.then(|| "hidden parts shown".to_string()));
        for (count, word) in [(later, "loading"), (left_out, "left out"), (warnings.len() - left_out - later, "missing")] {
            parts.extend((count > 0).then(|| format!("{count} {word}")));
        }
        Facts { title, parts }
    }
}

/// Without what drives a terminal, stands for a picture in it, or turns the direction of what follows.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !is_unseen(*c)).take(1000).collect()
}

fn is_unseen(c: char) -> bool {
    c.is_control() || matches!(c, PLACE | '\u{AD}' | '\u{61C}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E0FFF}')
}

/// How many cells a character takes.
fn wide(c: char) -> usize {
    match c {
        _ if is_unseen(c) => 0,
        '\u{300}'..='\u{36F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}' => 0,
        '\u{1100}'..='\u{115F}' | '\u{2E80}'..='\u{303E}' | '\u{3041}'..='\u{A4CF}' | '\u{A960}'..='\u{A97F}' | '\u{AC00}'..='\u{D7A3}' => 2,
        '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE6F}' | '\u{FF01}'..='\u{FF60}' | '\u{FFE0}'..='\u{FFE6}' | '\u{1F300}'..='\u{1F64F}' => 2,
        '\u{1F680}'..='\u{1F6FF}' | '\u{1F900}'..='\u{1FAFF}' | '\u{20000}'..='\u{3FFFD}' => 2,
        _ => 1,
    }
}

/// As much of a text as so many cells take. What a message names stands at its end, so there the middle goes.
fn fitting(text: &str, room: usize, keeps_end: bool) -> String {
    let count = |text: &str| text.chars().map(wide).sum::<usize>();
    let start = |room: usize| {
        let mut used = 0;
        let fits = |c: &char| {
            used += wide(*c);
            used <= room
        };
        text.chars().take_while(fits).collect::<String>()
    };
    if count(text) <= room || !keeps_end || room < 3 {
        return start(room);
    }
    let first = start(room / 3);
    let rest = text.char_indices().map(|(at, _)| &text[at..]).find(|rest| count(rest) + count(&first) < room);
    format!("{first}…{}", rest.unwrap_or(""))
}

/// One small letter for each, and one kind of space, so that places stay the same.
fn folded(text: &[char]) -> Vec<char> {
    text.iter().map(|c| if c.is_whitespace() { ' ' } else { c.to_lowercase().next().unwrap_or(*c) }).collect()
}

/// Where a word begins in a text, one after the other.
fn matches(text: &[char], needle: &[char]) -> Vec<usize> {
    let (mut out, mut at) = (Vec::new(), 0);
    while !needle.is_empty() && at + needle.len() <= text.len() {
        let is_here = text[at..].starts_with(needle);
        out.extend(is_here.then_some(at));
        at += if is_here { needle.len() } else { 1 };
    }
    out
}

/// The details element that this is the title of. One without a title is its own.
fn folds(tree: &Tree, node: NodeId) -> Option<NodeId> {
    let is = |node: NodeId, name| tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == name);
    let title = |node: NodeId| tree.children(node).find(|child| is(*child, n::SUMMARY));
    if is(node, n::DETAILS) {
        return title(node).is_none().then_some(node);
    }
    tree[node].parent.filter(|parent| is(node, n::SUMMARY) && is(*parent, n::DETAILS) && title(*parent) == Some(node))
}

/// The link that each node stands in, by its number.
fn links_around(tree: &Tree) -> Vec<Option<NodeId>> {
    let mut out: Vec<Option<NodeId>> = vec![None; tree.len()];
    for node in tree.descendants(DOCUMENT) {
        let is_link = tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == n::A) && tree.attr(node, n::HREF).is_some();
        // What stands in a part without a title does not close it.
        let is_part = |parent: NodeId| tree.element(parent).is_some_and(|e| e.name == n::DETAILS) && out[parent.index()] == Some(parent);
        let parent = tree[node].parent.and_then(|parent| if is_part(parent) { tree[parent].parent } else { Some(parent) });
        out[node.index()] = if is_link || folds(tree, node).is_some() { Some(node) } else { parent.and_then(|parent| out[parent.index()]) };
    }
    out
}

/// Letters that stand on the page at a row and a column.
type Label = (i64, usize, String);

/// A page that is laid out, as pictures or as text.
trait Sheet {
    /// How many rows it has.
    fn rows(&self) -> i64;
    /// Where the links are seen, the topmost last.
    fn links(&self) -> &[(NodeId, Rect)];
    /// The row that an element starts in.
    fn row_of(&self, node: NodeId) -> Option<f64>;
    /// Every place of a word, each with the parts that it is seen in.
    fn find(&self, needle: &str) -> Vec<Vec<Rect>>;
    fn anchor(&self, top: i64, high: i64) -> Anchor;
    /// The row that this place asks the window to start at.
    fn top_for(&self, anchor: &Anchor) -> f64;
    /// Makes the pictures for these rows that are not there yet.
    fn ready(&mut self, tty: &mut Tty, rows: (i64, i64), marked: &[Rect]) -> Result<(), String>;
    /// The characters of one row, with the labels in it from left to right.
    fn row(&self, row: i64, marked: &[Rect], labels: &[Label]) -> String;
    /// Lets go of the pictures outside of these rows.
    fn forget(&mut self, tty: &mut Tty, rows: (i64, i64));
    /// All pictures that are still in the terminal.
    fn leave(&mut self) -> Vec<u32>;
}

/// Eight rows of the page as a picture in the terminal.
struct Strip {
    id: u32,
    /// Without what is marked, so that a mark comes and goes without painting the page again.
    pixels: Vec<u8>,
    marks: Vec<[i32; 4]>,
}

struct Picture<'a> {
    scene: Scene<'a>,
    found: Vec<Option<Found>>,
    size: Size,
    scale: f64,
    /// Each piece of text that is seen, and the cut that it is seen through.
    texts: Vec<(usize, usize, Rect)>,
    links: Vec<(NodeId, Rect)>,
    strips: HashMap<i64, Strip>,
    /// Pictures that others took the place of. They go once no character names them.
    gone: Vec<u32>,
}

impl<'a> Picture<'a> {
    fn new(scene: Scene<'a>, found: Vec<Option<Found>>, size: Size, scale: f64) -> Picture<'a> {
        let mut out = Picture { scene, found, size, scale, texts: Vec::new(), links: Vec::new(), strips: HashMap::new(), gone: Vec::new() };
        let around = links_around(out.scene.tree);
        for (piece, cut) in out.scene.drawn() {
            let own = &out.scene.pieces[piece];
            let rect = out.cells(out.scene.seen_part(piece, cut, own.flat));
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                continue;
            }
            if own.text.is_some() {
                out.texts.push((piece, cut, rect));
            }
            // What ::before writes belongs to the element around it.
            let above = std::iter::successors(Some(piece), |piece| out.scene.pieces[*piece].parent);
            let node = above.into_iter().find_map(|piece| {
                let boxed = &out.scene.boxes.boxes[out.scene.pieces[piece].id];
                if let Kind::Text(node) = boxed.kind { Some(node) } else { boxed.node }
            });
            // Of a part without a title only the word that stands for one is to be touched, and not all of its room.
            let is_room = |link: &NodeId| own.text.is_none() && out.scene.tree.element(*link).is_some_and(|e| e.name == n::DETAILS);
            out.links.extend(node.and_then(|node| around[node.index()]).filter(|link| !is_room(link)).map(|link| (link, rect)));
        }
        out
    }

    fn cells(&self, r: Rect) -> Rect {
        let (x, y) = (self.scale / self.size.cell.0 as f64, self.scale / self.size.cell.1 as f64);
        Rect { left: r.left * x, right: r.right * x, top: r.top * y, bottom: r.bottom * y }
    }

    /// What the rows of a strip say, so that ph can read, copy and search the picture.
    fn words(&self, strip: i64) -> String {
        let first = strip * ROWS as i64;
        let mut rows: Vec<Vec<(Rect, usize)>> = vec![Vec::new(); ROWS];
        for (piece, _, rect) in &self.texts {
            let row = ((rect.top + rect.bottom) / 2.0).floor() as i64 - first;
            if (0..ROWS as i64).contains(&row) {
                rows[row as usize].push((*rect, *piece));
            }
        }
        let known = self.scene.boxes.inline.borrow();
        let line = |mut row: Vec<(Rect, usize)>| {
            row.sort_by(|a, b| a.0.left.total_cmp(&b.0.left));
            let (mut out, mut count, mut end) = (String::new(), 0, 0.0);
            for (rect, piece) in row {
                let Some(text) = self.scene.pieces[piece].text else { continue };
                let Some(content) = known.get(&text.lines) else { continue };
                // Letters are not as wide as cells, so a text may already reach over the start of the next one.
                let gap = (rect.left.max(0.0) as usize).saturating_sub(count).max((rect.left > end + 0.2 && count > 0 && !out.ends_with(' ')) as usize);
                out.extend(std::iter::repeat_n(' ', gap));
                let letters = content.text[text.from.min(content.text.len())..text.to.min(content.text.len())].iter();
                let letters: String = letters.map(|c| if c.is_whitespace() { ' ' } else { *c }).filter(|c| !is_unseen(*c) && *c != '\u{FFFC}').collect();
                count += gap + letters.chars().count();
                out += &letters;
                end = rect.right;
            }
            // A command of the protocol has 4096 bytes at most.
            let end = (0..=out.len().min(3072 / ROWS - 1)).rev().find(|at| out.is_char_boundary(*at)).unwrap_or(0);
            out.truncate(end);
            out
        };
        rows.into_iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// The marked places in the pixels of a strip.
    fn marks(&self, strip: i64, marked: &[Rect]) -> Vec<[i32; 4]> {
        let (wide, high) = (self.size.cell.0 as f64, self.size.cell.1 as f64);
        let (more, top) = (2.0 * self.scale, (strip * ROWS as i64) as f64 * high);
        let place = |r: &Rect| [r.left * wide - more, r.top * high - top - more, r.right * wide + more, r.bottom * high - top + more].map(|side| side.round() as i32);
        marked.iter().map(place).filter(|m| m[1] < (ROWS * self.size.cell.1) as i32 && m[3] > 0).collect()
    }
}

/// A frame of neon around each place, and a breath of it inside.
fn mark(pixels: &mut [u8], wide: i32, marks: &[[i32; 4]], thick: i32) {
    let (high, ink) = (pixels.len() as i32 / 4 / wide.max(1), neon(0));
    for [left, top, right, bottom] in marks {
        for y in (*top).max(0)..(*bottom).min(high) {
            for x in (*left).max(0)..(*right).min(wide) {
                let is_edge = x < left + thick || x >= right - thick || y < top + thick || y >= bottom - thick;
                let at = ((y * wide + x) * 4) as usize;
                for (part, ink) in pixels[at..at + 3].iter_mut().zip(ink) {
                    *part = if is_edge { ink } else { ((*part as u32 * 3 + ink as u32) / 4) as u8 };
                }
            }
        }
    }
}

impl Sheet for Picture<'_> {
    fn rows(&self) -> i64 {
        (self.scene.size.1 * self.scale / self.size.cell.1 as f64 - 0.001).ceil() as i64
    }

    fn links(&self) -> &[(NodeId, Rect)] {
        &self.links
    }

    fn row_of(&self, node: NodeId) -> Option<f64> {
        self.found[node.index()].as_ref().map(|found| self.cells(found.rect).top)
    }

    fn find(&self, needle: &str) -> Vec<Vec<Rect>> {
        let needle = folded(&needle.chars().collect::<Vec<_>>());
        let mut by_lines: HashMap<BoxId, Vec<(usize, usize)>> = HashMap::new();
        for (piece, cut, _) in &self.texts {
            if let Some(text) = self.scene.pieces[*piece].text {
                by_lines.entry(text.lines).or_default().push((*piece, *cut));
            }
        }
        let mut out: Vec<Vec<Rect>> = Vec::new();
        for (lines, pieces) in by_lines {
            let Some(content) = self.scene.boxes.inline.borrow().get(&lines).cloned() else { continue };
            for at in matches(&folded(&content.text), &needle) {
                let part = |(piece, cut): &(usize, usize)| {
                    let text = self.scene.pieces[*piece].text?;
                    let (from, to) = (at.max(text.from), (at + needle.len()).min(text.to));
                    let rect = if from < to { self.scene.span(*piece, from, to)? } else { return None };
                    Some(self.cells(self.scene.seen_part(*piece, *cut, rect))).filter(|rect| rect.width() > 0.0 && rect.height() > 0.0)
                };
                let mut parts: Vec<Rect> = pieces.iter().filter_map(part).collect();
                parts.sort_by(|a, b| (a.top, a.left).partial_cmp(&(b.top, b.left)).unwrap_or(std::cmp::Ordering::Equal));
                if !parts.is_empty() {
                    out.push(parts);
                }
            }
        }
        out.sort_by(|a, b| (a[0].top, a[0].left).partial_cmp(&(b[0].top, b[0].left)).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    fn anchor(&self, top: i64, high: i64) -> Anchor {
        let (top, end) = (top as f64, (top + high) as f64);
        let mut letters: Vec<(f64, f64, NodeId, usize)> = Vec::new();
        for (piece, _, rect) in self.texts.iter().filter(|(.., rect)| rect.top >= top && rect.top < end && top > 0.0) {
            let own = &self.scene.pieces[*piece];
            if let (Kind::Text(node), Some(text)) = (self.scene.boxes.boxes[own.id].kind, own.text) {
                letters.push((rect.top, rect.left, node, text.from));
            }
        }
        letters.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));
        Anchor { letters: letters.into_iter().map(|(row, _, node, from)| (node, from - self.first_letter(node), row - top)).collect(), row: top }
    }

    fn top_for(&self, anchor: &Anchor) -> f64 {
        let top = |(node, letter, below): &(NodeId, usize, f64)| {
            let at = self.first_letter(*node) + letter;
            let of_node = self.scene.pieces.iter().filter(|piece| self.scene.boxes.boxes[piece.id].kind == Kind::Text(*node));
            let piece = of_node.filter(|piece| piece.text.is_some_and(|text| text.from <= at)).last()?;
            Some(self.cells(piece.matrix.map_or(piece.flat, |matrix| matrix.rect(piece.flat))).top - below)
        };
        anchor.letters.iter().find_map(top).unwrap_or(anchor.row)
    }

    fn ready(&mut self, tty: &mut Tty, (from, to): (i64, i64), marked: &[Rect]) -> Result<(), String> {
        let (wide, high) = ((self.size.cols * self.size.cell.0) as i32, (ROWS * self.size.cell.1) as i32);
        for number in from.div_euclid(ROWS as i64)..=(to - 1).div_euclid(ROWS as i64) {
            let marks = self.marks(number, marked);
            if self.strips.get(&number).is_some_and(|strip| strip.marks == marks) {
                continue;
            }
            let pixels = match self.strips.remove(&number) {
                Some(strip) => {
                    self.gone.push(strip.id);
                    strip.pixels
                }
                None => {
                    let top = number as i32 * high;
                    self.scene.paint(Area { x0: 0, y0: top, x1: wide, y1: top + high }, self.scale).pixels.into_flattened()
                }
            };
            let words = self.words(number);
            let id = if marks.is_empty() {
                tty.send(&pixels, &words)?
            } else {
                let mut with = pixels.clone();
                mark(&mut with, wide, &marks, self.scale as i32);
                tty.send(&with, &words)?
            };
            self.strips.insert(number, Strip { id, pixels, marks });
        }
        Ok(())
    }

    fn row(&self, row: i64, _: &[Rect], labels: &[Label]) -> String {
        let (strip, line) = (row.div_euclid(ROWS as i64), row.rem_euclid(ROWS as i64) as usize);
        let Some(strip) = self.strips.get(&strip) else { return "\x1b[0m\x1b[K".into() };
        let (mut out, mut at) = (String::new(), 0);
        for (_, column, text) in labels {
            out += &place(strip.id, line, at, *column);
            out += &label(text, *column);
            at = column + text.len();
        }
        out + &place(strip.id, line, at, self.size.cols)
    }

    fn forget(&mut self, tty: &mut Tty, (from, to): (i64, i64)) {
        let shown = from.div_euclid(ROWS as i64)..=(to - 1).div_euclid(ROWS as i64);
        let gone = &mut self.gone;
        self.strips.retain(|number, strip| {
            let is_shown = shown.contains(number);
            gone.extend((!is_shown).then_some(strip.id));
            is_shown
        });
        gone.drain(..).for_each(|id| tty.forget(id));
    }

    fn leave(&mut self) -> Vec<u32> {
        self.gone.drain(..).chain(self.strips.drain().map(|(_, strip)| strip.id)).collect()
    }
}

impl Picture<'_> {
    /// Where a text begins among the letters of its box of lines.
    fn first_letter(&self, node: NodeId) -> usize {
        let of_node = self.scene.pieces.iter().filter(|piece| self.scene.boxes.boxes[piece.id].kind == Kind::Text(node));
        of_node.filter_map(|piece| Some(piece.text?.from)).min().unwrap_or(0)
    }
}

/// The page as text, for a terminal without pictures.
struct Text {
    text: Vec<char>,
    /// From which to which letter each row goes.
    lines: Vec<(usize, usize)>,
    /// The first letter of each element.
    places: HashMap<NodeId, usize>,
    links: Vec<(NodeId, Rect)>,
}

impl Text {
    fn new(tree: &Tree, text: &str, places: Vec<(NodeId, usize, usize)>, cols: usize) -> Text {
        // From bytes to letters.
        let mut letter = vec![0; text.len() + 1];
        let mut count = 0;
        for (at, _) in text.char_indices() {
            letter[at] = count;
            count += 1;
        }
        letter[text.len()] = count;
        let text: Vec<char> = text.chars().collect();
        let mut out = Text { lines: broken(&text, cols), text, places: HashMap::new(), links: Vec::new() };
        let around = links_around(tree);
        for (node, from, to) in places {
            let (mut from, to) = (letter[from], letter[to]);
            while out.text.get(from) == Some(&'\n') {
                from += 1;
            }
            if around[node.index()] == Some(node) {
                out.links.extend(out.parts(from, to).into_iter().map(|rect| (node, rect)));
            }
            out.places.insert(node, from);
        }
        out
    }

    fn line_of(&self, letter: usize) -> usize {
        self.lines.partition_point(|line| line.0 <= letter).saturating_sub(1)
    }

    /// Where some letters stand, row by row.
    fn parts(&self, from: usize, to: usize) -> Vec<Rect> {
        let part = |row: usize| {
            let (start, end) = self.lines[row];
            let column = |at: usize| columns(&self.text[start..at.clamp(start, end)]) as f64;
            Rect { left: column(from), right: column(to), top: row as f64, bottom: row as f64 + 1.0 }
        };
        if from >= to || self.lines.is_empty() {
            return Vec::new();
        }
        (self.line_of(from)..=self.line_of(to - 1)).map(part).filter(|rect| rect.width() > 0.0).collect()
    }
}

/// A tab goes on to the next eighth cell.
fn step(c: char, column: usize) -> usize {
    if c == '\t' { 8 - column % 8 } else { wide(c) }
}

fn columns(text: &[char]) -> usize {
    text.iter().fold(0, |column, c| column + step(*c, column))
}

/// Rows of at most so many cells, broken at spaces where there are any.
fn broken(text: &[char], cols: usize) -> Vec<(usize, usize)> {
    let (mut out, mut start, mut column, mut space) = (Vec::new(), 0, 0, None);
    for (i, c) in text.iter().enumerate() {
        if *c == '\n' {
            out.push((start, i));
            (start, column, space) = (i + 1, 0, None);
            continue;
        }
        if column + step(*c, column) > cols && i > start {
            if c.is_whitespace() {
                out.push((start, i));
                (start, column, space) = (i + 1, 0, None);
                continue;
            }
            out.push((start, space.unwrap_or(i)));
            start = space.map_or(i, |space: usize| space + 1);
            (column, space) = (columns(&text[start..i]), None);
        }
        if *c == ' ' || *c == '\t' {
            space = Some(i);
        }
        column += step(*c, column);
    }
    if start < text.len() {
        out.push((start, text.len()));
    }
    out
}

impl Sheet for Text {
    fn rows(&self) -> i64 {
        self.lines.len() as i64
    }

    fn links(&self) -> &[(NodeId, Rect)] {
        &self.links
    }

    fn row_of(&self, node: NodeId) -> Option<f64> {
        self.places.get(&node).map(|letter| self.line_of(*letter) as f64)
    }

    fn find(&self, needle: &str) -> Vec<Vec<Rect>> {
        let needle = folded(&needle.chars().collect::<Vec<_>>());
        let found = matches(&folded(&self.text), &needle);
        found.into_iter().map(|at| self.parts(at, at + needle.len())).filter(|parts| !parts.is_empty()).collect()
    }

    fn anchor(&self, top: i64, high: i64) -> Anchor {
        let first = |row: i64| self.lines.get(row as usize).map_or(self.text.len(), |line| line.0);
        let (at, end) = (first(top), first(top + high));
        // The element that the first row stands in or behind, and then those that begin in the window.
        let before = self.places.iter().filter(|(_, from)| top > 0 && **from <= at).max_by_key(|(_, from)| **from);
        let mut inside: Vec<_> = self.places.iter().filter(|(_, from)| top > 0 && **from > at && **from < end).collect();
        inside.sort_by_key(|(_, from)| **from);
        let below = |from: usize| (self.line_of(from) as i64 - top) as f64;
        let letters = before.map(|(node, from)| (*node, at - from, 0.0)).into_iter().chain(inside.into_iter().map(|(node, from)| (*node, 0, below(*from))));
        Anchor { letters: letters.collect(), row: top as f64 }
    }

    fn top_for(&self, anchor: &Anchor) -> f64 {
        let top = |(node, letter, below): &(NodeId, usize, f64)| Some(self.line_of(self.places.get(node)? + letter) as f64 - below);
        anchor.letters.iter().find_map(top).unwrap_or(anchor.row)
    }

    fn ready(&mut self, _: &mut Tty, _: (i64, i64), _: &[Rect]) -> Result<(), String> {
        Ok(())
    }

    fn row(&self, row: i64, marked: &[Rect], labels: &[Label]) -> String {
        let (from, to) = self.lines.get(row as usize).copied().unwrap_or((0, 0));
        let is_in = |rect: &Rect, column: usize| rect.top == row as f64 && (rect.left..rect.right).contains(&(column as f64));
        let links: Vec<Rect> = self.links.iter().map(|link| link.1).filter(|rect| rect.top == row as f64).collect();
        let (mut out, mut column) = (String::from("\x1b[0m"), 0);
        for c in &self.text[from..to] {
            let next = column + step(*c, column);
            if let Some((_, at, text)) = labels.iter().find(|(_, at, text)| (*at..at + text.len()).contains(&column)) {
                // A wide letter gives room for two, and a label may be longer than its link.
                let end = if next - column > 1 { at + text.len().min(next - at) } else { column + 1 };
                out += &label(&text[column - at..end - at], column);
                out += &" ".repeat(next.saturating_sub(end));
                column = next;
                continue;
            }
            let text: String = match c {
                '\t' => " ".repeat(next - column),
                _ if is_unseen(*c) => continue,
                c => c.to_string(),
            };
            if marked.iter().any(|rect| is_in(rect, column)) {
                out += &label(&text, column);
            } else if links.iter().any(|rect| is_in(rect, column)) {
                out += &format!("{}{text}\x1b[0m", ink(neon(column)));
            } else {
                out += &text;
            }
            column = next;
        }
        out += "\x1b[K";
        out
    }

    fn forget(&mut self, _: &mut Tty, _: (i64, i64)) {}

    fn leave(&mut self) -> Vec<u32> {
        Vec::new()
    }
}

fn ink([red, green, blue]: [u8; 3]) -> String {
    format!("\x1b[38;2;{red};{green};{blue}m")
}

/// Neon letters on the ground that glows.
fn label(text: &str, column: usize) -> String {
    let [red, green, blue] = DEEP;
    let letters: String = text.chars().enumerate().map(|(i, c)| format!("{}{c}", ink(neon(column + i)))).collect();
    format!("\x1b[48;2;{red};{green};{blue}m{letters}\x1b[0m")
}

/// Letters on the links, and what is typed of them so far.
struct Follow {
    typed: String,
    links: Vec<(NodeId, Label)>,
}

const KEYS: &str = "j k line, space b page, d u half, { } heading, g G ends, f links and folds, H back, / n N search, q quit";

struct View<'a, S: Sheet> {
    tty: &'a mut Tty,
    sheet: S,
    page: &'a Page,
    kept: &'a mut Kept,
    facts: Facts,
    /// The first row in the window now, where the movement began and when, and where it goes.
    at: i64,
    from: i64,
    since: Instant,
    to: i64,
    follow: Option<Follow>,
    /// A search or a command that is being typed, with its `/` or `:`.
    typed: Option<(char, String)>,
    /// What was typed before a key and belongs to it: a number, or the first Z of ZZ.
    before: String,
    found: Vec<Vec<Rect>>,
    current: Option<usize>,
}

impl<'a, S: Sheet> View<'a, S> {
    fn new(tty: &'a mut Tty, sheet: S, page: &'a Page, kept: &'a mut Kept, facts: Facts) -> View<'a, S> {
        View { tty, sheet, page, kept, facts, at: 0, from: 0, since: Instant::now(), to: 0, follow: None, typed: None, before: String::new(), found: Vec::new(), current: None }
    }

    fn high(&self) -> i64 {
        self.tty.size.rows as i64 - 1
    }

    fn most(&self) -> i64 {
        (self.sheet.rows() - self.high()).max(0)
    }

    fn run(mut self, anchor: Option<Anchor>) -> Result<Next, String> {
        let top = match (&anchor, &self.page.url.fragment) {
            (Some(anchor), _) => self.sheet.top_for(anchor),
            (None, Some(part)) => self.row_of_part(part).unwrap_or(0.0),
            (None, None) => 0.0,
        };
        self.to = (top.round() as i64).clamp(0, self.most());
        self.at = self.to;
        self.before = std::mem::take(&mut self.kept.before);
        if let Some((current, count, below)) = self.kept.current.take() {
            self.found = self.sheet.find(&self.kept.needle);
            // Where a style sheet hides some of them, the one nearest to the old place.
            let far = |i: &usize| (self.found[*i][0].top - self.to as f64 - below).abs();
            let nearest = (0..self.found.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
            self.current = if self.found.len() == count { Some(current) } else { nearest };
        }
        let shown = Instant::now();
        self.tty.write(&format!("\x1b]2;{}\x1b\\", self.facts.title));
        self.draw()?;
        let is_told_to_panic = std::env::var_os("PAGE_ENGINE_PANIC").is_some();
        let next = loop {
            let is_still = self.at == self.to;
            if !self.tty.wait(if !is_still { 12 } else if self.page.files.is_loading() { 20 } else { 100 }) {
                break Next::Quit;
            }
            self.tty.tidy();
            if mac::RESIZED.swap(false, Relaxed) {
                let old = self.tty.size;
                let anchor = self.sheet.anchor(self.to, self.high());
                self.tty.measure(Duration::from_millis(500));
                if self.tty.size != old {
                    self.page.files.renew();
                    self.keep();
                    break Next::Again(anchor);
                }
            }
            // Not while somebody types or something moves.
            if is_still && self.typed.is_none() && self.follow.is_none() && self.page.files.has_news(shown) {
                self.keep();
                break Next::Again(self.sheet.anchor(self.to, self.high()));
            }
            let mut is_new = false;
            let mut next = None;
            while let (None, Some(typed)) = (&next, self.tty.next()) {
                // Only the check of the panic sets this, since no page is known that causes one.
                assert!(!is_told_to_panic, "told to");
                self.kept.says = None;
                next = match typed {
                    In::Key(key) => self.key(&key)?,
                    In::Press(button, column, row) => self.press(button, column, row)?,
                };
                is_new = true;
            }
            if let Some(next) = next {
                break next;
            }
            if self.move_on() || is_new {
                self.draw()?;
            }
        };
        self.kept.gone.extend(self.sheet.leave());
        Ok(next)
    }

    /// What the next layout of this page goes on with.
    fn keep(&mut self) {
        self.kept.before = std::mem::take(&mut self.before);
        self.kept.current = self.current.map(|current| (current, self.found.len(), self.found[current][0].top - self.to as f64));
    }

    /// Fast, then settling. Returns whether the page stands elsewhere now.
    fn move_on(&mut self) -> bool {
        if self.at == self.to {
            return false;
        }
        let time = (self.since.elapsed().as_secs_f64() / MOVES.as_secs_f64()).min(1.0);
        let old = self.at;
        self.at = self.from + ((self.to - self.from) as f64 * (1.0 - (1.0 - time).powi(4))).round() as i64;
        self.at != old
    }

    fn go(&mut self, to: i64) -> Result<(), String> {
        let (high, to) = (self.high(), to.clamp(0, self.most()));
        // Nobody can follow more than a window in this time, and what lies between would have to be painted.
        if (to - self.at).abs() > high {
            self.at = to - high * (to - self.at).signum();
        }
        if (to - self.at).abs() <= 1 {
            self.at = to;
        }
        self.to = to;
        if self.at != to {
            // Painted before the clock starts, so that the movement does not wait for it.
            let marked = self.marked();
            self.sheet.ready(self.tty, (self.at.min(to), self.at.max(to) + high), &marked)?;
        }
        (self.from, self.since) = (self.at, Instant::now());
        Ok(())
    }

    fn marked(&self) -> Vec<Rect> {
        self.current.and_then(|current| self.found.get(current)).cloned().unwrap_or_default()
    }

    fn draw(&mut self) -> Result<(), String> {
        let (at, high, marked) = (self.at, self.high(), self.marked());
        self.sheet.ready(self.tty, (at, at + high), &marked)?;
        let mut out = String::from("\x1b[?2026h\x1b[0m");
        for y in 0..high {
            let on_row = |follow: &Follow| follow.links.iter().map(|(_, label)| label.clone()).filter(|label| label.0 == at + y).collect::<Vec<_>>();
            let labels = self.follow.as_ref().map(on_row).unwrap_or_default();
            out += &format!("\x1b[{};1H{}", y + 1, self.sheet.row(at + y, &marked, &labels));
        }
        self.tty.write(&(out + &self.status() + "\x1b[?2026l"));
        self.sheet.forget(self.tty, (at.min(self.to), at.max(self.to) + high));
        self.kept.gone.drain(..).for_each(|id| self.tty.forget(id));
        Ok(())
    }

    /// The last row: on the left what goes on, or the title, and on the right what there is to say of the page.
    fn status(&self) -> String {
        let cols = self.tty.size.cols;
        let mut parts = self.facts.parts.clone();
        if let Some(current) = self.current {
            parts.insert(0, format!("{} of {}", current + 1, self.found.len()));
        }
        let share = if self.most() == 0 { 100 } else { self.to * 100 / self.most() };
        parts.push(format!("{share}%"));
        let right = format!(" {} ", parts.join(" · "));
        let (left, colour) = match (&self.typed, &self.follow, &self.kept.says) {
            (Some((mark, typed)), ..) => (format!("{mark}{typed}"), None),
            (_, Some(follow), _) => (format!("open {}", follow.typed), None),
            (.., Some((says, is_error))) => (says.clone(), is_error.then_some(ERROR)),
            _ => (self.facts.title.clone(), None),
        };
        // What is said counts more than what the page has.
        let is_said = self.typed.is_some() || self.follow.is_none() && self.kept.says.is_some();
        let count = |text: &str| text.chars().map(wide).sum::<usize>();
        let right = if is_said && count(&left) + count(&right) + 1 > cols || count(&right) + 10 > cols { String::new() } else { right };
        let room = cols.saturating_sub(count(&right) + 1);
        let mut shown = fitting(&clean(&left), room, is_said);
        shown.extend(std::iter::repeat_n(' ', room.saturating_sub(count(&shown))));
        let [red, green, blue] = DEEP;
        let mut out = format!("\x1b[{};1H\x1b[48;2;{red};{green};{blue}m", self.tty.size.rows);
        let (mut column, mut last) = (0, None);
        for (text, colour) in [(" ", None), (&*shown, colour), (&*right, None)] {
            for c in text.chars() {
                let colour = colour.unwrap_or(neon(column));
                if last.replace(colour) != Some(colour) {
                    out += &ink(colour);
                }
                out.push(c);
                column += wide(c);
            }
        }
        out + "\x1b[K\x1b[0m"
    }

    fn fail(&mut self, why: impl Into<String>) {
        self.kept.says = Some((why.into(), true));
    }

    fn key(&mut self, key: &str) -> Result<Option<Next>, String> {
        if let Some((mark, mut typed)) = self.typed.take() {
            match key {
                "\x1b" => {}
                "\r" | "\n" if mark == ':' => return self.command(&typed),
                "\r" | "\n" => return self.search(typed).map(|()| None),
                "\x7f" | "\x08" if typed.pop().is_none() => {}
                "\x7f" | "\x08" => self.typed = Some((mark, typed)),
                _ => {
                    typed.extend(key.chars().filter(|c| key.chars().count() == 1 && !is_unseen(*c)));
                    self.typed = Some((mark, typed));
                }
            }
            return Ok(None);
        }
        if let Some(mut follow) = self.follow.take() {
            if !key.starts_with(|c: char| c.is_ascii_lowercase()) {
                return Ok(None);
            }
            follow.typed += key;
            if let Some((node, _)) = follow.links.iter().find(|(_, label)| label.2 == follow.typed) {
                return self.open(*node);
            }
            let is_start = follow.links.iter().any(|(_, label)| label.2.starts_with(&follow.typed));
            self.follow = is_start.then_some(follow);
            return Ok(None);
        }
        let before = std::mem::take(&mut self.before);
        let is_digit = key.len() == 1 && key.as_bytes()[0].is_ascii_digit() && (key != "0" || !before.is_empty());
        if key == "Z" && before != "Z" || is_digit {
            // A number longer than any page is as good as this one.
            let is_more = is_digit && before != "Z" && before.len() < 6;
            self.before = if is_more { before + key } else { key.into() };
            return Ok(None);
        }
        let count: Option<i64> = before.parse().ok();
        let (high, to, times) = (self.high(), self.to, count.unwrap_or(1));
        let (page, half) = (times * (high - 1).max(1), times * (high / 2).max(1));
        match key {
            "q" | "Z" => return Ok(Some(Next::Quit)),
            "j" | "\x1b[B" | "\r" | "\x05" => self.scroll(to + times)?,
            "k" | "\x1b[A" | "\x19" => self.scroll(to - times)?,
            " " | "\x06" | "\x1b[6~" => self.scroll(to + page)?,
            "b" | "\x02" | "\x1b[5~" => self.scroll(to - page)?,
            "d" | "\x04" => self.scroll(to + half)?,
            "u" | "\x15" => self.scroll(to - half)?,
            "}" => self.heading(true)?,
            "{" => self.heading(false)?,
            "%" if count.is_some() => self.scroll(self.most() * times.min(100) / 100)?,
            "g" | "G" if count.is_some() => self.scroll(times - 1)?,
            "g" | "\x1b[H" | "\x1b[1~" => self.scroll(0)?,
            "G" | "\x1b[F" | "\x1b[4~" => self.scroll(self.most())?,
            "/" | ":" => self.typed = Some((if key == "/" { '/' } else { ':' }, String::new())),
            "?" => self.kept.says = Some((KEYS.into(), false)),
            "n" => self.next_match(true)?,
            "N" => self.next_match(false)?,
            "f" => self.label_links(),
            "H" | "\x7f" | "\x08" | "\x0f" => return self.back(),
            "\x1b" => self.current = None,
            _ if key.chars().all(|c| !is_unseen(c)) => self.fail(format!("{key} does nothing here, ? names the keys")),
            _ => self.fail("this key does nothing here, ? names the keys"),
        }
        Ok(None)
    }

    /// Goes there for a key, and says why if nothing can move.
    fn scroll(&mut self, to: i64) -> Result<(), String> {
        if self.most() == 0 {
            self.kept.says = Some(("the whole page is on the screen".into(), false));
        }
        self.go(to)
    }

    fn heading(&mut self, is_down: bool) -> Result<(), String> {
        let tree = &self.page.tree;
        let is_heading = |node: &NodeId| tree.element(*node).is_some_and(|e| [n::H1, n::H2, n::H3, n::H4, n::H5, n::H6].contains(&e.name));
        let rows = tree.descendants(DOCUMENT).filter(is_heading).filter_map(|node| Some(self.sheet.row_of(node)?.floor() as i64));
        let next = if is_down { rows.filter(|row| *row > self.to).min() } else { rows.filter(|row| *row < self.to).max() };
        match next {
            Some(row) => self.scroll(row),
            None => {
                self.fail(if is_down { "no heading below" } else { "no heading above" });
                Ok(())
            }
        }
    }

    fn command(&mut self, typed: &str) -> Result<Option<Next>, String> {
        match (typed.trim(), typed.trim().parse::<u32>()) {
            ("", _) => {}
            ("q" | "q!" | "qa" | "qa!" | "quit" | "x" | "wq", _) => return Ok(Some(Next::Quit)),
            (_, Ok(row)) => self.scroll(row as i64 - 1)?,
            (other, _) => self.fail(format!("no command :{other}, only :q and a number")),
        }
        Ok(None)
    }

    fn press(&mut self, button: u32, column: usize, row: usize) -> Result<Option<Next>, String> {
        // Shift, alt and control do not matter.
        match button & !0b11100 {
            64 => self.go(self.to - 3)?,
            65 => self.go(self.to + 3)?,
            0 if (row as i64) < self.high() => {
                let (x, y) = (column as f64 + 0.5, (self.at + row as i64) as f64 + 0.5);
                let near = |by: f64| self.sheet.links().iter().rev().find(|(_, r)| x > r.left - by && x < r.right + by && y > r.top - by && y < r.bottom + by);
                // Its middle, or else any part of the cell.
                let node = near(0.0).or_else(|| near(0.5)).map(|link| link.0);
                self.follow = None;
                return node.map_or(Ok(None), |node| self.open(node));
            }
            _ => {}
        }
        Ok(None)
    }

    // Links.

    fn label_links(&mut self) {
        let (at, high) = (self.to, self.high());
        let mut seen = HashSet::new();
        let mut places: Vec<(i64, usize, NodeId)> = Vec::new();
        for (node, rect) in self.sheet.links() {
            // A link that begins above the window has its letters in the first row of it.
            let row = ((rect.top + rect.height().min(1.2) / 2.0).floor() as i64).max(if rect.bottom > at as f64 + 0.5 { at } else { 0 });
            let column = rect.left.max(0.0) as usize;
            if (at..at + high).contains(&row) && column < self.tty.size.cols && seen.insert(*node) {
                places.push((row, column, *node));
            }
        }
        if places.is_empty() {
            return self.fail("no link here");
        }
        places.sort_by_key(|(row, column, _)| (*row, *column));
        let length = (1..).find(|length| 26usize.pow(*length) >= places.len()).unwrap_or(1);
        let mut end = (0, 0);
        let mut links = Vec::new();
        for (i, (row, column, node)) in places.into_iter().enumerate() {
            let letters: String = (0..length).rev().map(|place| (b'a' + (i / 26usize.pow(place) % 26) as u8) as char).collect();
            // Two links in one cell stand side by side.
            let column = if end.0 == row { column.max(end.1) } else { column };
            if column + letters.len() <= self.tty.size.cols {
                end = (row, column + letters.len());
                links.push((node, (row, column, letters)));
            }
        }
        self.at = at;
        self.follow = Some(Follow { typed: String::new(), links });
    }

    fn row_of_part(&self, part: &str) -> Option<f64> {
        let (tree, decoded) = (&self.page.tree, String::from_utf8_lossy(&url::decode(part)).into_owned());
        let is_named = |node: &NodeId, name: &str| {
            let is_link = tree.element(*node).is_some_and(|e| e.name == n::A);
            tree.attr(*node, n::ID) == Some(name) || is_link && tree.attr(*node, n::NAME) == Some(name)
        };
        let find = |name: &str| tree.descendants(DOCUMENT).find(|node| is_named(node, name));
        match find(part).or_else(|| find(&decoded)) {
            Some(node) => self.sheet.row_of(node),
            None if part.is_empty() || part.eq_ignore_ascii_case("top") => Some(0.0),
            None => None,
        }
    }

    fn open(&mut self, link: NodeId) -> Result<Option<Next>, String> {
        if let Some(node) = folds(&self.page.tree, link) {
            return Ok(Some(Next::Fold(node, self.sheet.anchor(self.to, self.high()))));
        }
        let href = self.page.tree.attr(link, n::HREF).unwrap_or("");
        let Some(target) = url::parse(href, Some(&load::document_base(self.page))) else {
            self.fail(format!("not a valid address: {href}"));
            return Ok(None);
        };
        let shown = load::without_user(&target.to_string());
        let bare = |url: &url::Url| url::Url { fragment: None, ..url.clone() };
        let anchor = self.sheet.anchor(self.to, self.high());
        if let (Some(part), true) = (&target.fragment, bare(&target) == bare(&self.page.url)) {
            match self.row_of_part(part) {
                Some(row) => {
                    self.kept.history.push((None, anchor));
                    self.go(row.round() as i64)?;
                }
                None => self.fail(format!("no such part of this page: #{part}")),
            }
            return Ok(None);
        }
        match (target.scheme.as_str(), self.page.url.scheme.as_str()) {
            ("http" | "https", _) => self.kept.says = Some((format!("on the web: {shown}"), false)),
            ("file", "file") => {
                self.kept.says = Some((format!("opening {shown}"), false));
                self.draw()?;
                self.kept.says = None;
                match load::open_address(&target) {
                    Ok(page) => return Ok(Some(Next::Open(page, anchor))),
                    Err(why) => self.fail(why),
                }
            }
            ("file", _) => self.fail(format!("a page from the web may not open a file: {shown}")),
            _ => self.fail(format!("cannot open {shown}")),
        }
        Ok(None)
    }

    fn back(&mut self) -> Result<Option<Next>, String> {
        match self.kept.history.pop() {
            Some((Some(page), anchor)) => return Ok(Some(Next::Back(page, anchor))),
            Some((None, anchor)) => self.go(self.sheet.top_for(&anchor).round() as i64)?,
            None => self.fail("no page before this one"),
        }
        Ok(None)
    }

    // Search.

    fn search(&mut self, typed: String) -> Result<(), String> {
        // Nothing typed means the last word again, as in Vim.
        if !typed.is_empty() {
            self.kept.needle = typed;
        }
        (self.found, self.current) = (Vec::new(), None);
        self.next_match(true)
    }

    fn next_match(&mut self, is_down: bool) -> Result<(), String> {
        if self.kept.needle.is_empty() {
            self.fail("nothing to search for");
            return Ok(());
        }
        if self.found.is_empty() {
            self.found = self.sheet.find(&self.kept.needle);
        }
        let count = self.found.len();
        if count == 0 {
            self.fail(format!("not found: {}", self.kept.needle));
            return Ok(());
        }
        let below = self.found.partition_point(|parts| parts[0].top < self.to as f64);
        let next = match (self.current, is_down) {
            (Some(current), true) => (current + 1) % count,
            (Some(current), false) => (current + count - 1) % count,
            (None, true) => below % count,
            (None, false) => (below + count - 1) % count,
        };
        self.current = Some(next);
        let (top, bottom) = (self.found[next][0].top, self.found[next][0].bottom);
        if top < self.to as f64 || bottom > (self.to + self.high()) as f64 {
            // Some of what stands before it is seen too.
            self.go(top as i64 - self.high() / 3)?;
        }
        Ok(())
    }
}
