//! From what a person types to the tree of a page: files, addresses, the network, types and encodings.

use crate::parse::builder;
use crate::parse::names as n;
use crate::parse::tokenizer::{State, Token, Tokenizer, normalize};
use crate::parse::tree::{Attr, AttrNs, DOCUMENT, NodeId, Ns, Quirks, Tree};
use crate::mac::{self, Failed, Fetch};
use crate::parse::url::{self, Url};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const LIMIT: usize = 20_000_000;
/// For a page, and then once more for all of its files together. On a busy Mac a connection alone can take 10 seconds.
const TIME: Duration = Duration::from_secs(30);
/// How long the first picture of a page waits for its style sheets.
const FIRST: Duration = Duration::from_millis(600);
/// How many files are on their way at once.
const AT_ONCE: usize = 16;
const REDIRECTS: usize = 10;

/// In the pane a page from this Mac loads nothing from the web.
pub static IS_PANE: AtomicBool = AtomicBool::new(false);
pub const LEFT_OUT: &str = "left out, because it is on the web";
/// The pane shows a page without this file first, and again when it is there.
pub const LATER: &str = "still loading";
/// How the warning about an error page starts. The status follows.
pub const ANSWERED: &str = "the server answered ";

pub struct Page {
    pub tree: Tree,
    /// Where the page is, after all redirects. Its links and files start from `document_base`.
    pub url: Url,
    /// What a style sheet without a word about its own encoding is read in.
    pub encoding: Encoding,
    /// What went wrong without stopping the page, each on one line.
    pub warnings: Vec<String>,
    /// Where addresses that start with / begin, for a page from a folder that stands for a server.
    pub root: Option<PathBuf>,
    pub files: Arc<Files>,
    /// For the plain text no font is loaded, because no width matters.
    pub is_plain: bool,
    /// What the page hides until a script shows it is shown, because almost nothing is left without it.
    pub shows_hidden: bool,
    /// But not these, which would lie over the page.
    pub stays_hidden: HashSet<NodeId>,
    /// Unless they are all that there is to read. Then they stand one after the other.
    pub lays_down: bool,
}

/// Opens what a person typed: `-`, the name of a file or a pipe, or an address.
pub fn open(name: &OsStr) -> Result<Page, String> {
    let text = name.to_string_lossy();
    if name.is_empty() {
        return Err("the name of the page is empty".into());
    }
    if name == "-" {
        let bytes = read_all(io::stdin(), "standard input")?;
        return match signature(&bytes) {
            Some(word) => Err(not_a_page("standard input", word)),
            None => Ok(local_page(&bytes, folder_address(), true)),
        };
    }
    if let Some(page) = open_file(Path::new(name), None) {
        return page;
    }
    if has_scheme(&text, &["http:", "https:", "file:"]) {
        let url = url::parse(&text, None).ok_or_else(|| format!("not a valid address: {}", without_user(&text)))?;
        return open_address(&url);
    }
    // The last mark first, because the name of the file may hold others.
    for (at, _) in text.rmatch_indices('#') {
        if let Some(page) = open_file(Path::new(&text[..at]), url::parse(&text[at..], Some(&folder_address()))) {
            return page;
        }
    }
    if text.contains("://") {
        return Err(format!("only http, https and file addresses can be opened: {}", without_user(&text)));
    }
    match web_address(&text).and_then(|address| url::parse(&address, None)) {
        Some(url) => open_address(&url).map_err(|why| format!("no such file: {text}, and on the web: {why}")),
        None => Err(format!("no such file: {text}")),
    }
}

fn has_scheme(text: &str, schemes: &[&str]) -> bool {
    let small = text.trim_start().to_ascii_lowercase();
    schemes.iter().any(|scheme| small.starts_with(scheme))
}

/// Whether what a person typed is likely to come from the web, which can take a while.
pub fn is_on_web(name: &OsStr) -> bool {
    let text = name.to_string_lossy();
    !Path::new(name).exists() && (has_scheme(&text, &["http:", "https:"]) || web_address(&text).is_some())
}

pub fn open_address(url: &Url) -> Result<Page, String> {
    if url.scheme == "file" {
        let path = file_path(url)?;
        return open_file(&path, Some(url.clone())).unwrap_or_else(|| Err(format!("no such file: {}", path.display())));
    }
    let answer = get(url, Instant::now() + TIME)?;
    let name = answer.url.to_string();
    let is_html =
        is_html(&answer.body, answer.content_type.as_deref(), None).map_err(|word| not_a_page(&name, &word))?;
    let content_type = answer.content_type.as_deref().unwrap_or("");
    let guess = if essence(content_type).ends_with("json") { Encoding::Utf8 } else { Encoding::Windows1252 };
    let mut page = page(&answer.body, answer.url, charset(content_type), is_html, guess);
    if let Some(status) = answer.error {
        page.warnings.push(format!("{ANSWERED}{status}: {name}"));
    }
    Ok(page)
}

/// None if there is no such file. The address is for a file that was named by one, or only for its fragment.
fn open_file(path: &Path, address: Option<Url>) -> Option<Result<Page, String>> {
    let name = path.display().to_string();
    let failed = |error: io::Error| Err(format!("cannot read {name}: {}", reason(&error)));
    let data = match fs::metadata(path) {
        Ok(data) if data.is_dir() => return Some(Err(format!("a folder and not a page: {name}"))),
        Ok(data) => data,
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return None,
        // A long address is not a file name.
        Err(error) if error.kind() == io::ErrorKind::InvalidFilename => return None,
        Err(error) => return Some(failed(error)),
    };
    // A pipe stands in no folder that means anything to its page.
    let mut url = if data.is_file() { path_address(path) } else { folder_address() };
    url.fragment = address.and_then(|address| address.fragment);
    let ending = path.extension().map(|ending| ending.to_string_lossy().to_ascii_lowercase());
    Some(match File::open(path) {
        Ok(file) => read_all(file, &name).and_then(|bytes| {
            let is_html = is_html(&bytes, None, ending.as_deref()).map_err(|word| not_a_page(&name, &word))?;
            Ok(local_page(&bytes, url, is_html))
        }),
        Err(error) => failed(error),
    })
}

fn local_page(bytes: &[u8], url: Url, is_html: bool) -> Page {
    let guess = if std::str::from_utf8(bytes).is_ok() { Encoding::Utf8 } else { Encoding::Windows1252 };
    page(bytes, url, None, is_html, guess)
}

fn page(bytes: &[u8], url: Url, header: Option<Encoding>, is_html: bool, guess: Encoding) -> Page {
    let meta = || if is_html { meta_encoding(bytes) } else { None };
    let encoding = mark(bytes).or(header).or_else(meta).unwrap_or(guess);
    let text = decode(bytes, encoding);
    let tree = if is_html { builder::parse(&text, false) } else { plain_text(&text) };
    Page { tree, url, encoding, warnings: Vec::new(), root: None, files: Arc::new(Files::new()), is_plain: false, shows_hidden: false, stays_hidden: HashSet::new(), lays_down: false }
}

/// Text without tags stands in one `pre`, as in Chromium.
fn plain_text(text: &str) -> Tree {
    let mut tree = Tree::new();
    let html = tree.add_element(Ns::Html, n::HTML, Vec::new());
    tree.insert(html, DOCUMENT, None);
    for name in [n::HEAD, n::BODY] {
        let node = tree.add_element(Ns::Html, name, Vec::new());
        tree.insert(node, html, None);
    }
    let style = "word-wrap: break-word; white-space: pre-wrap;".to_string();
    let pre = tree.add_element(Ns::Html, n::PRE, vec![Attr { ns: AttrNs::None, name: n::STYLE, value: style }]);
    let body = tree[html].last_child.unwrap_or(html);
    tree.insert(pre, body, None);
    if !text.is_empty() {
        tree.insert_text(&normalize(text).replace('\0', "\u{FFFD}"), pre, None);
    }
    tree
}

// Names and addresses.

fn folder_address() -> Url {
    path_address(&std::env::current_dir().unwrap_or(PathBuf::from("/")).join(""))
}

fn path_address(path: &Path) -> Url {
    url::from_path(std::path::absolute(path).unwrap_or(path.to_path_buf()).as_os_str().as_bytes())
}

fn file_path(url: &Url) -> Result<PathBuf, String> {
    match url.host.as_deref() {
        None | Some("") => Ok(PathBuf::from(std::ffi::OsString::from_vec(url::decode(&url.pathname())))),
        Some(host) => Err(format!("a file on another machine, {host}: {url}")),
    }
}

/// The whole address, if this looks like one without its scheme.
fn web_address(text: &str) -> Option<String> {
    if text.starts_with('[') && url::parse(&format!("http://{text}"), None).is_some() {
        return Some(format!("http://{text}"));
    }
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let (host, port) = text[..end].split_once(':').unwrap_or((&text[..end], ""));
    let is_name = host.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '-'));
    if !is_name || !port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let last = host.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let is_number = host.split('.').count() == 4 && host.split('.').all(|part| part.parse::<u8>().is_ok());
    let is_local = is_number || host.eq_ignore_ascii_case("localhost");
    let is_file = !text[end..].starts_with('/') && port.is_empty() && kind_of_ending(&last).is_some();
    let is_domain = host.contains('.') && last.len() > 1 && last.chars().all(char::is_alphabetic) && !is_file;
    (is_local || is_domain).then(|| format!("{}://{text}", if is_local { "http" } else { "https" }))
}

/// A password never goes to the screen.
pub fn without_user(address: &str) -> String {
    // Without slashes there is no user: the name in mailto belongs to the address.
    let Some(start) = address.find("//").map(|at| at + 2) else { return address.to_string() };
    let end = address[start..].find(['/', '?', '#']).map_or(address.len(), |at| start + at);
    match address[start..end].rfind('@') {
        Some(at) => format!("{}{}", &address[..start], &address[start + at + 1..]),
        None => address.to_string(),
    }
}

fn reason(error: &io::Error) -> String {
    let text = error.to_string();
    text.split(" (os error").next().unwrap_or(&text).to_string()
}

fn read_all(from: impl Read, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    match from.take(LIMIT as u64 + 1).read_to_end(&mut bytes) {
        Err(error) => Err(format!("cannot read {name}: {}", reason(&error))),
        Ok(_) if bytes.len() > LIMIT => Err(format!("larger than 20 MB: {name}")),
        Ok(_) => Ok(bytes),
    }
}

// The network.

struct Answer {
    url: Url,
    content_type: Option<String>,
    /// The status, if it says that something went wrong.
    error: Option<String>,
    body: Vec<u8>,
}

/// Fetches an address and follows its redirects. Our own parser reads each new address, so the rules hold for all of them.
fn get(url: &Url, deadline: Instant) -> Result<Answer, String> {
    let mut url = url.clone();
    if Instant::now() >= deadline {
        return Err(format!("the files of the page take longer than {} seconds: {url}", TIME.as_secs()));
    }
    for _ in 0..=REDIRECTS {
        if !matches!(url.scheme.as_str(), "http" | "https") {
            return Err(format!("a redirect to an address that is not http or https: {url}"));
        }
        if !url.username.is_empty() || !url.password.is_empty() {
            let shown = without_user(&url.to_string());
            return Err(format!("addresses with a name or a password in them are not supported: {shown}"));
        }
        let time = deadline.saturating_duration_since(Instant::now());
        let answer = fetch(&url, time).map_err(|why| format!("cannot load {url}: {why}"))?;
        let (head, body) = split_head(&answer);
        if body.len() > LIMIT {
            return Err(format!("larger than 20 MB: {url}"));
        }
        let mut lines = head.lines();
        let status = lines.next().and_then(|line| line.split_once(' ')).map_or("", |(_, status)| status.trim());
        let headers: Vec<(&str, &str)> = lines.filter_map(|line| line.split_once(':')).collect();
        let header =
            |name| headers.iter().rfind(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim());
        let code = status.get(..3).unwrap_or("");
        match header("location") {
            Some(target) if matches!(code, "301" | "302" | "303" | "307" | "308") => {
                let mut next = url::parse(target, Some(&url)).ok_or(format!("a redirect to a bad address: {url}"))?;
                next.fragment = next.fragment.or(url.fragment.take());
                url = next;
            }
            _ => {
                let error = (code >= "400").then(|| status.to_string());
                return Ok(Answer {
                    content_type: header("content-type").map(String::from),
                    error,
                    body: body.to_vec(),
                    url,
                });
            }
        }
    }
    Err(format!("more than {REDIRECTS} redirects: {url}"))
}

/// Headers and body as they come, for one address and without redirects.
fn fetch(url: &Url, time: Duration) -> Result<Vec<u8>, String> {
    let too_long = || format!("it takes longer than {} seconds", TIME.as_secs());
    if time.is_zero() {
        return Err(too_long());
    }
    let address = Url { fragment: None, ..url.clone() }.to_string();
    let agent = concat!("page-engine/", env!("CARGO_PKG_VERSION"));
    let accept = "Accept: text/html,application/xhtml+xml,text/css,*/*;q=0.8";
    // Headers have a limit of 300 KB in the library itself.
    mac::fetch(Fetch { address, agent, accept, time, most: LIMIT + 400_000 }).map_err(|failed| match failed {
        Failed::TooLong => too_long(),
        Failed::Short => "the answer is shorter than promised".into(),
        Failed::Other(why) => why,
    })
}

/// The last block of headers, because a server may send some with "100 Continue" first, and the body.
fn split_head(answer: &[u8]) -> (String, &[u8]) {
    let mut rest = answer;
    loop {
        let (mut end, mut at) = (rest.len(), 0);
        while let Some(length) = rest[at..].iter().position(|&b| b == b'\n') {
            let line = &rest[at..at + length];
            at += length + 1;
            if line.is_empty() || line == b"\r" {
                end = at;
                break;
            }
        }
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end..];
        let is_first_word = head.split(' ').nth(1).is_some_and(|code| code.starts_with('1'));
        if !is_first_word || rest.is_empty() {
            return (head, rest);
        }
    }
}

// Files that belong to a page.

/// The files of a page that come from the web. Each is fetched once, however often the page is laid out.
pub struct Files {
    /// Until then the pane waits for style sheets.
    first: Instant,
    state: Mutex<Known>,
    news: Condvar,
}

struct Known {
    /// Nothing is waited for any longer.
    deadline: Instant,
    /// None is on its way.
    files: HashMap<String, Option<Result<Arc<Answer>, String>>>,
    queue: VecDeque<(String, Url)>,
    workers: usize,
    /// Something came since the page was laid out.
    is_new: bool,
}

impl Files {
    fn new() -> Files {
        let now = Instant::now();
        let state = Known { deadline: now + TIME, files: HashMap::new(), queue: VecDeque::new(), workers: 0, is_new: false };
        Files { first: now + FIRST, state: Mutex::new(state), news: Condvar::new() }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(self: &Arc<Self>, url: &Url) {
        let (name, mut known) = (url.to_string(), self.known());
        if known.files.contains_key(&name) {
            return;
        }
        known.files.insert(name.clone(), None);
        known.queue.push_back((name, url.clone()));
        if known.workers < AT_ONCE {
            known.workers += 1;
            let files = self.clone();
            std::thread::spawn(move || files.work());
        }
    }

    fn work(&self) {
        loop {
            let mut known = self.known();
            let Some((name, url)) = known.queue.pop_front() else {
                known.workers -= 1;
                return;
            };
            let deadline = known.deadline;
            drop(known);
            // One that breaks keeps nobody waiting.
            let answer = catch_unwind(|| get(&url, deadline)).unwrap_or(Err(format!("the engine broke on this file: {url}")));
            let mut known = self.known();
            known.files.insert(name, Some(answer.map(Arc::new)));
            known.is_new = true;
            self.news.notify_all();
        }
    }

    /// The pane waits for a style sheet only at first, and for no other file.
    fn get(self: &Arc<Self>, url: &Url, is_sheet: bool) -> Result<Arc<Answer>, String> {
        self.ask(url);
        let (name, mut known) = (url.to_string(), self.known());
        loop {
            if let Some(Some(answer)) = known.files.get(&name) {
                return answer.clone();
            }
            let time = if !IS_PANE.load(Relaxed) { TIME } else if is_sheet { self.first.saturating_duration_since(Instant::now()) } else { Duration::ZERO };
            if time.is_zero() {
                return Err(format!("{LATER}: {url}"));
            }
            known = self.news.wait_timeout(known, time).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// What came until now is seen by the layout that begins.
    pub fn take_news(&self) {
        self.known().is_new = false;
    }

    /// A window of another size may need other files, and these get their own time. Not for each layout, since style sheets that import one more each would
    /// never end.
    pub fn renew(&self) {
        self.known().deadline = Instant::now() + TIME;
    }

    /// Whether the page is worth another layout: all is there, or some of it and the last layout is a while ago.
    pub fn has_news(&self, shown: Instant) -> bool {
        let known = self.known();
        known.is_new && (known.workers == 0 || shown.elapsed() > Duration::from_millis(500))
    }

    pub fn is_loading(&self) -> bool {
        self.known().workers > 0
    }
}

/// Fetches these in the background, all at once. Whoever needs one waits for it in load_part.
pub fn ask(urls: impl Iterator<Item = Url>, page: &Page) {
    let is_wanted = |url: &Url| matches!(url.scheme.as_str(), "http" | "https") && may_load(url, &page.url).is_ok();
    urls.filter(is_wanted).for_each(|url| page.files.ask(&url));
}

/// A style sheet of the page, from a file or from a `style` element.
pub struct Sheet {
    /// The addresses in it start here.
    pub url: Url,
    pub css: String,
    /// The attribute `media`, which says for what kind of screen it is.
    pub media: String,
}

/// Where relative addresses in the page start: its `base` element, or the page itself.
pub fn document_base(page: &Page) -> Url {
    let is_base = |&node: &NodeId| page.tree.element(node).is_some_and(|e| e.ns == Ns::Html && e.name == n::BASE);
    let mut bases = page.tree.descendants(DOCUMENT).filter(is_base);
    let href = bases.find_map(|node| page.tree.attr(node, n::HREF));
    href.and_then(|href| url::parse(href, Some(&page.url))).unwrap_or(page.url.clone())
}

/// The style sheets in the order of the page. One that cannot be had becomes a warning of the page.
pub fn style_sheets(page: &mut Page) -> Vec<Sheet> {
    let (base, tree) = (document_base(page), &page.tree);
    let title = |node: NodeId| tree.attr(node, n::TITLE).unwrap_or("");
    // The first title names the set that counts. Sheets with another title are for a person to choose, and nobody does.
    let is_alternate = |node: NodeId| {
        let is_link = tree.element(node).is_some_and(|e| e.name == n::LINK);
        is_link
            && tree
                .attr(node, n::REL)
                .unwrap_or("")
                .split_ascii_whitespace()
                .any(|w| w.eq_ignore_ascii_case("alternate"))
    };
    let mut wanted: Vec<NodeId> = Vec::new();
    for node in tree.descendants(DOCUMENT) {
        let Some(element) = tree.element(node) else { continue };
        let kind = tree.attr(node, n::TYPE).map_or("", essence);
        let is_css = kind.is_empty() || kind.eq_ignore_ascii_case("text/css");
        let word = |word: &str| {
            tree.attr(node, n::REL).unwrap_or("").split_ascii_whitespace().any(|w| w.eq_ignore_ascii_case(word))
        };
        let is_link = element.ns == Ns::Html
            && element.name == n::LINK
            && word("stylesheet")
            && tree.attr(node, n::DISABLED).is_none()
            && tree.attr(node, n::HREF).is_some_and(|href| !href.is_empty());
        let is_style = element.name == n::STYLE && element.ns != Ns::Math;
        if !is_css || !(is_link || is_style) {
            continue;
        }
        wanted.push(node);
    }
    let preferred =
        wanted.iter().filter(|node| !is_alternate(**node)).map(|node| title(*node)).find(|title| !title.is_empty());
    wanted.retain(|node| if title(*node).is_empty() { !is_alternate(*node) } else { Some(title(*node)) == preferred });
    let href = |node: NodeId| tree.attr(node, n::HREF).filter(|_| tree.element(node).is_some_and(|e| e.name == n::LINK));
    ask(wanted.iter().filter_map(|node| url::parse(href(*node)?, Some(&base))), page);
    let load = |node: &NodeId| match href(*node) {
        Some(href) => {
            let url = url::parse(href, Some(&base)).ok_or(format!("not a valid address: {href}"))?;
            style_sheet(&url, &page.url, page)
        }
        None => Ok((base.clone(), tree.text(*node))),
    };
    let loaded: Vec<Result<(Url, String), String>> = wanted.iter().map(load).collect();
    let mut sheets = Vec::new();
    let mut warnings = Vec::new();
    for (node, result) in wanted.into_iter().zip(loaded) {
        match result {
            Ok((url, css)) => {
                sheets.push(Sheet { url, css, media: tree.attr(node, n::MEDIA).unwrap_or("").to_string() });
            }
            Err(why) => warnings.push(format!("no style sheet: {why}")),
        }
    }
    page.warnings.extend(warnings);
    sheets
}

/// One style sheet, for a link or an `@import`, with its address after redirects. `from` is the page or the sheet that names it.
pub fn style_sheet(url: &Url, from: &Url, page: &Page) -> Result<(Url, String), String> {
    // A page can name any address as its base, and then the sheets in it seem to come from there.
    may_load(url, &page.url)?;
    let (url, header, bytes) = load_part(url, from, page.root.as_deref(), &page.files, true)?;
    let kind = essence(header.as_deref().unwrap_or("")).to_ascii_lowercase();
    if !kind.is_empty() && kind != "text/css" && page.tree.quirks != Quirks::Yes {
        return Err(format!("the server says it is {kind}: {url}"));
    }
    let named =
        || bytes.strip_prefix(b"@charset \"").and_then(|rest| rest.split(|&b| b == b'"').next()).and_then(in_ascii);
    let encoding = mark(&bytes).or(charset(header.as_deref().unwrap_or(""))).or_else(named).unwrap_or(page.encoding);
    Ok((url, decode(&bytes, encoding)))
}

/// A page from the web reads no file of this Mac, and in the pane a page from this Mac loads nothing from the web.
fn may_load(url: &Url, from: &Url) -> Result<(), String> {
    match url.scheme.as_str() {
        "http" | "https" if from.scheme == "file" && IS_PANE.load(Relaxed) => Err(format!("{LEFT_OUT}: {url}")),
        "file" if from.scheme != "file" => Err(format!("a page from the network may not load a local file: {url}")),
        _ => Ok(()),
    }
}

/// A file that a page or a style sheet names: its address after redirects, its type and its bytes.
pub fn load_part(url: &Url, from: &Url, root: Option<&Path>, files: &Arc<Files>, is_sheet: bool) -> Result<(Url, Option<String>, Vec<u8>), String> {
    may_load(url, from)?;
    match url.scheme.as_str() {
        "http" | "https" => {
            let answer = files.get(url, is_sheet)?;
            match &answer.error {
                Some(status) => Err(format!("the server answered {status}: {}", answer.url)),
                None => Ok((answer.url.clone(), answer.content_type.clone(), answer.body.clone())),
            }
        }
        "data" => data_address(url).ok_or_else(|| "a data address that is not valid".into()),
        "file" => {
            let mut path = file_path(url)?;
            if let Some(root) = root.filter(|root| !path.starts_with(root)) {
                path = root.join(path.strip_prefix("/").unwrap_or(&path));
            }
            // Reading a pipe or a device could take for ever.
            if !path.is_file() {
                return Err(format!("no such file: {}", path.display()));
            }
            let name = path.display().to_string();
            let file = File::open(&path).map_err(|error| format!("cannot read {name}: {}", reason(&error)))?;
            Ok((url.clone(), None, read_all(file, &name)?))
        }
        scheme => Err(format!("{scheme} addresses are not supported")),
    }
}

/// What an address holds that starts with data: its type and its bytes.
fn data_address(url: &Url) -> Option<(Url, Option<String>, Vec<u8>)> {
    let text = Url { fragment: None, ..url.clone() }.to_string();
    let (kind, body) = text.strip_prefix("data:")?.split_once(',')?;
    let body = url::decode(body);
    let kind = String::from_utf8_lossy(&url::decode(kind)).trim().to_string();
    let last = kind.rsplit(';').next().unwrap_or("").trim();
    let (kind, body) = if kind.contains(';') && last.eq_ignore_ascii_case("base64") {
        (kind[..kind.rfind(';').unwrap_or(0)].trim().to_string(), base64(&body)?)
    } else {
        (kind, body)
    };
    // Without a type it is plain text, and then it is no style sheet.
    let kind = if kind.is_empty() || kind.starts_with(';') { format!("text/plain{kind}") } else { kind };
    Some((url.clone(), Some(kind), body))
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let mut text: Vec<u8> = text.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    if text.len().is_multiple_of(4) {
        let end = text.len() - text.iter().rev().take(2).take_while(|b| **b == b'=').count();
        text.truncate(end);
    }
    let (mut out, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for b in &text {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    (text.len() % 4 != 1).then_some(out)
}

// Types.

fn not_a_page(name: &str, word: &str) -> String {
    format!("not a page but {word}: {name}")
}

fn essence(content_type: &str) -> &str {
    content_type.split(';').next().unwrap_or("").trim()
}

/// Whether to read it as HTML or as plain text, or a word for what it is if it is neither.
fn is_html(bytes: &[u8], content_type: Option<&str>, ending: Option<&str>) -> Result<bool, String> {
    if let Some(word) = signature(bytes) {
        return Err(word.into());
    }
    let kind = essence(content_type.unwrap_or("")).to_ascii_lowercase();
    let (group, name) = kind.split_once('/').unwrap_or(("", ""));
    match (group, name) {
        ("text", "html") | ("application", "xhtml+xml") => return Ok(true),
        ("image" | "audio" | "video" | "font" | "model", _) => {
            return Err(name.split('+').next().unwrap_or(name).into());
        }
        ("application", "octet-stream") => return Err("binary data".into()),
        ("application", _) if matches!(kind_of_ending(name.trim_start_matches("x-")), Some(Kind::Binary)) => {
            return Err(name.trim_start_matches("x-").into());
        }
        _ => {}
    }
    let known = ending.and_then(kind_of_ending);
    match known {
        Some(Kind::Html) => return Ok(true),
        Some(Kind::Binary) if !bytes.is_empty() => return Err(ending.unwrap_or("binary data").into()),
        _ => {}
    }
    let has_charset = content_type.is_some_and(|content_type| charset(content_type).is_some());
    if mark(bytes).is_none() && !has_charset && has_binary(bytes) {
        return Err("binary data".into());
    }
    let is_unknown =
        matches!(kind.as_str(), "" | "*/*" | "unknown/unknown" | "application/unknown") || group.is_empty();
    Ok(is_unknown && known.is_none() && starts_like_html(bytes))
}

enum Kind {
    Html,
    Text,
    Binary,
}

fn kind_of_ending(ending: &str) -> Option<Kind> {
    match ending {
        "html" | "htm" | "xhtml" | "xht" | "shtml" => Some(Kind::Html),
        // Only these can start like HTML and are not meant as it.
        "txt" | "text" | "md" | "markdown" | "css" | "js" | "mjs" | "json" | "xml" | "csv" | "tsv" | "log" | "yaml"
        | "yml" | "toml" | "rst" | "tex" | "rs" | "py" | "sh" | "c" | "h" => Some(Kind::Text),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "heic" | "bmp" | "ico" | "tif" | "tiff" | "svg" | "pdf"
        | "zip" | "gz" | "gzip" | "tgz" | "tar" | "bz2" | "bzip2" | "xz" | "7z" | "7z-compressed" | "rar" | "zst"
        | "dmg" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "epub" | "msword" | "java-archive" | "jar"
        | "wasm" | "mp3" | "m4a" | "wav" | "ogg" | "flac" | "mp4" | "mov" | "webm" | "mkv" | "avi" | "woff"
        | "woff2" | "ttf" | "otf" | "sqlite" | "postscript" | "exe" | "dylib" | "o" => Some(Kind::Binary),
        _ => None,
    }
}

/// The control characters that no text has, at the start of the file, as in the MIME Sniffing standard.
fn has_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(1445).any(|b| matches!(b, 0..=8 | 0x0B | 0x0E..=0x1A | 0x1C..=0x1F))
}

/// What a file is by its first bytes. These win over every name and header, because nobody can read such a page.
pub fn signature(bytes: &[u8]) -> Option<&'static str> {
    const SURE: &[(&[u8], &str)] = &[
        (b"\x89PNG", "png"),
        (b"\xFF\xD8\xFF", "jpeg"),
        (b"GIF87a", "gif"),
        (b"GIF89a", "gif"),
        (b"%PDF-", "pdf"),
        (b"PK\x03\x04", "zip"),
        (b"PK\x05\x06", "zip"),
        (b"\x1F\x8B", "gzip"),
        (b"\xFD7zXZ", "xz"),
        (b"7z\xBC\xAF", "7z"),
        (b"\x28\xB5\x2F\xFD", "zstd"),
        (b"\x1A\x45\xDF\xA3", "webm"),
        (b"\xD0\xCF\x11\xE0", "office document"),
        (b"\x7FELF", "program"),
        (b"\xCF\xFA\xED\xFE", "program"),
        (b"\xCA\xFE\xBA\xBE", "program"),
    ];
    // These could also be the first words of a text.
    const WITH_BINARY: &[(&[u8], &str)] = &[
        (b"BM", "bmp"),
        (b"\0\0\x01\0", "ico"),
        (b"II*\0", "tiff"),
        (b"MM\0*", "tiff"),
        (b"BZh", "bzip2"),
        (b"Rar!", "rar"),
        (b"ID3", "mp3"),
        (b"OggS", "ogg"),
        (b"fLaC", "flac"),
        (b"wOFF", "woff"),
        (b"wOF2", "woff2"),
        (b"OTTO", "otf"),
        (b"\0\x01\0\0", "ttf"),
        (b"SQLite format 3\0", "sqlite"),
        (b"\0asm", "wasm"),
    ];
    let find =
        |list: &[(&[u8], &'static str)]| list.iter().find(|(start, _)| bytes.starts_with(start)).map(|(_, word)| *word);
    let at = |from: usize, to: usize| bytes.get(from..to).unwrap_or(b"");
    let inside = || match (at(0, 4), at(4, 8), at(8, 12), at(257, 262)) {
        (b"RIFF", _, b"WEBP", _) => Some("webp"),
        (b"RIFF", _, b"WAVE", _) => Some("wav"),
        (b"RIFF", _, b"AVI ", _) => Some("avi"),
        (_, b"ftyp", b"avif", _) => Some("avif"),
        (_, b"ftyp", b"heic", _) => Some("heic"),
        (_, b"ftyp", ..) => Some("mp4"),
        (.., b"ustar") => Some("tar"),
        _ => None,
    };
    find(SURE).or_else(|| if has_binary(bytes) { find(WITH_BINARY).or_else(inside) } else { None })
}

/// A page starts with a DOCTYPE or a tag of HTML, after comments and an XML declaration.
fn starts_like_html(bytes: &[u8]) -> bool {
    let text = match mark(bytes) {
        Some(encoding) => decode(bytes, encoding),
        None => bytes.iter().map(|&b| b as char).collect(),
    };
    let mut rest = text.trim_start();
    loop {
        let end = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<?xml") {
            "?>"
        } else {
            break;
        };
        match rest.split_once(end) {
            Some((_, after)) => rest = after.trim_start(),
            None => return end == "-->",
        }
    }
    let Some(tag) = rest.strip_prefix('<') else { return false };
    let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '!').collect();
    let ends = tag[name.len()..].starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/');
    const TAGS: &str = "!doctype html head body title meta link base style script noscript template div span p a b i u em strong \
        small font center h1 h2 h3 h4 h5 h6 ul ol li dl dt dd table caption tr td th hr br img pre code blockquote article \
        section main nav header footer aside figure form button input label select textarea iframe details summary";
    ends && TAGS.split_ascii_whitespace().any(|tag| name.eq_ignore_ascii_case(tag))
}

// Encodings.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

/// The labels of the Encoding standard, https://encoding.spec.whatwg.org/#names-and-labels.
#[rustfmt::skip]
const LABELS: &[(Encoding, &str)] = { use Encoding::*; &[
    (Utf8, "unicode-1-1-utf-8 unicode11utf8 unicode20utf8 utf-8 utf8 x-unicode20utf8"),
    (Windows1252, "ansi_x3.4-1968 ascii cp1252 cp819 csisolatin1 ibm819 iso-8859-1 iso-ir-100 iso8859-1 \
        iso88591 iso_8859-1 iso_8859-1:1987 l1 latin1 us-ascii windows-1252 x-cp1252"),
    (Utf16Be, "unicodefffe utf-16be"),
    (Utf16Le, "csunicode iso-10646-ucs-2 ucs-2 unicode unicodefeff utf-16 utf-16le"),
]};

fn label(text: &str) -> Option<Encoding> {
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace()).to_ascii_lowercase();
    LABELS
        .iter()
        .find(|(_, labels)| labels.split_ascii_whitespace().any(|label| label == text))
        .map(|(encoding, _)| *encoding)
}

/// A label that stands in the bytes themselves. Whoever could read it reads ASCII, so it cannot be UTF-16.
fn in_ascii(text: &[u8]) -> Option<Encoding> {
    label(&String::from_utf8_lossy(text)).map(|encoding| match encoding {
        Encoding::Utf16Le | Encoding::Utf16Be => Encoding::Utf8,
        other => other,
    })
}

fn charset(content_type: &str) -> Option<Encoding> {
    let mut parts = content_type.split(';').skip(1).filter_map(|part| part.split_once('='));
    let (_, value) = parts.find(|(name, _)| name.trim().eq_ignore_ascii_case("charset"))?;
    label(value.trim().trim_matches(['"', '\'']))
}

fn mark(bytes: &[u8]) -> Option<Encoding> {
    match bytes {
        [0xEF, 0xBB, 0xBF, ..] => Some(Encoding::Utf8),
        [0xFE, 0xFF, ..] => Some(Encoding::Utf16Be),
        [0xFF, 0xFE, ..] => Some(Encoding::Utf16Le),
        _ => None,
    }
}

/// What a `meta` says. Like Chromium, this looks through the whole head and at least through the first 1024 bytes.
fn meta_encoding(bytes: &[u8]) -> Option<Encoding> {
    let text = decode(bytes, Encoding::Windows1252);
    let mut tokens = Tokenizer::new(&text, State::Data);
    let mut in_head = true;
    while in_head || tokens.position() < 1024 {
        let (name, attrs) = match tokens.next() {
            Token::Start(tag) => {
                tokens.state = match tag.name.as_str() {
                    "title" | "textarea" => State::Rcdata,
                    "style" | "xmp" | "iframe" | "noembed" | "noframes" => State::Rawtext,
                    "script" => State::ScriptData,
                    _ => State::Data,
                };
                (tag.name, tag.attrs)
            }
            Token::End(tag) => (tag.name, Vec::new()),
            Token::Eof => break,
            _ => continue,
        };
        if name == "meta" {
            let get = |name: &str| attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
            let is_type = get("http-equiv").is_some_and(|value| value.eq_ignore_ascii_case("content-type"));
            let found = get("charset").or_else(|| get("content").filter(|_| is_type).and_then(charset_in));
            if let Some(encoding) = found.and_then(|label| in_ascii(label.as_bytes())) {
                return Some(encoding);
            }
        }
        in_head &= matches!(
            name.as_str(),
            "html" | "head" | "meta" | "title" | "base" | "link" | "style" | "script" | "noscript" | "object"
        );
    }
    let xml =
        text.strip_prefix("<?xml")?.split('>').next()?.split_once("encoding")?.1.trim_start().strip_prefix('=')?;
    let quote = xml.trim_start().chars().next().filter(|c| matches!(c, '"' | '\''))?;
    in_ascii(xml.trim_start()[1..].split(quote).next()?.as_bytes())
}

/// The standard's own way to find `charset=x` in the text of a `meta`, which is not the way of a header.
fn charset_in(content: &str) -> Option<&str> {
    let small = content.to_ascii_lowercase();
    small.match_indices("charset").find_map(|(at, word)| {
        let value = content[at + word.len()..].trim_start().strip_prefix('=')?.trim_start();
        match value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            Some(quote) => value[1..].split_once(quote).map(|(value, _)| value),
            None => value.split(|c: char| c.is_ascii_whitespace() || c == ';').next(),
        }
    })
}

/// The characters, without a byte order mark. What is not valid becomes U+FFFD.
fn decode(bytes: &[u8], encoding: Encoding) -> String {
    let bytes =
        if mark(bytes) == Some(encoding) { &bytes[if encoding == Encoding::Utf8 { 3 } else { 2 }..] } else { bytes };
    let utf16 = |unit: fn([u8; 2]) -> u16| {
        let units = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]]));
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match encoding {
        Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Encoding::Utf16Le => utf16(u16::from_le_bytes),
        Encoding::Utf16Be => utf16(u16::from_be_bytes),
        Encoding::Windows1252 => bytes.iter().map(|&b| windows_1252(b)).collect(),
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&byte) { HIGH[byte as usize - 0x80] } else { byte as char }
}
