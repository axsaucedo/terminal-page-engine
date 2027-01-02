mod boxes;
mod json;
mod layout;
mod load;
mod paint;
mod mac;
mod pane;
mod parse;
mod pictures;
mod serve;
mod style;
mod term;
mod text;

use parse::names as n;
use parse::tree::{DOCUMENT, NodeId, Ns};
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::exit;

const USAGE: &str = "usage: page-engine [text] PAGE | boxes PAGE SELECTOR | serve ROOT | --help";
const HELP: &str = "usage: page-engine COMMAND [OPTIONS]

  PAGE                  show a page in the terminal, or print its text if the output is no terminal
  text PAGE             print the text of a page
  boxes PAGE SELECTOR   print position and size of every match as JSON
  serve ROOT            answer requests, one line of JSON each

  PAGE is a file, an http, https or file address, or - for HTML from standard input. A name such as example.com that is no file is opened with https.

  --width N             the width of the page in pixels, 1000 if not given
  --height N            the height of the window in pixels, 800 if not given
  --                    what follows is no option
  --help, --version

Keys in the terminal:

  j k, arrows           a line down or up, as the wheel of the mouse does by three
  space b               a page down or up, as control-F and control-B
  d u                   half a page down or up, as control-D and control-U
  { }                   to the heading before, or the next one
  g G                   to the start or the end
  f                     put letters on the links and on the titles of folded parts, and open the one whose letters are typed. A click opens one too
  H, Backspace          back to the page before
  / n N                 search, the next match, the one before
  Escape                leave the letters or the search
  ?                     name the keys in the last line
  q, :q, ZZ             quit

A number before a key counts, as in 10j. 50% goes to the middle.

A page from this Mac loads nothing from the web, and a link to the web only shows its address.
";

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // A page may nest deep, so it gets a large stack. A page that breaks the engine gets one line, like any other error.
    let work = move || {
        if args.first().is_none_or(|first| first != "serve") {
            std::panic::set_hook(Box::new(|_| {}));
        }
        run(args)
    };
    let done = std::thread::Builder::new().stack_size(serve::STACK).spawn(work).map(|thread| thread.join());
    match done {
        Ok(Ok(Ok(true))) => {}
        Ok(Ok(Ok(false))) => exit(1),
        Ok(Ok(Err(message))) => fail(&message),
        Ok(Err(_)) => fail("the engine broke on this page"),
        Err(error) => fail(&format!("no thread for the page: {error}")),
    }
}

/// False means that nothing is wrong, but that nothing was found.
fn run(args: Vec<OsString>) -> Result<bool, String> {
    let (mut command, mut words, mut ended) = (None, Vec::new(), false);
    let mut size = (1000, 800);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        if ended || text == "-" || !text.starts_with('-') {
            let is_command = matches!(text.as_str(), "text" | "boxes" | "serve") && !ended;
            if is_command && command.is_none() && words.is_empty() {
                command = Some(text);
            } else {
                words.push(arg);
            }
            continue;
        }
        let (name, value) =
            text.split_once('=').map_or((text.as_str(), None), |(name, value)| (name, Some(value.to_string())));
        match (name, &value) {
            ("--", None) => ended = true,
            ("--help" | "-h", None) => return print(&help()).map(|()| true),
            ("--version", None) => {
                return print(concat!("page-engine ", env!("CARGO_PKG_VERSION"), "\n")).map(|()| true);
            }
            ("--width" | "--height", _) => {
                let value = value.or_else(|| args.next().map(|value| value.to_string_lossy().into_owned()));
                let value = value.ok_or(format!("{name} needs a number of pixels"))?;
                let number = value.parse().ok().filter(|n| (1..=100_000).contains(n) && !value.starts_with('+'));
                let number: u32 =
                    number.ok_or(format!("{name} needs a number of pixels from 1 to 100000, not '{value}'"))?;
                *(if name == "--width" { &mut size.0 } else { &mut size.1 }) = number;
            }
            _ => return Err(format!("unknown option: {text}")),
        }
    }
    let shown: Vec<_> = words.iter().map(|word| word.to_string_lossy()).collect();
    match (command.as_deref(), &words[..]) {
        (None, [page]) if !io::stdout().is_terminal() => text(page, size),
        (None, [page]) => pane::run(page).map(|()| true),
        (None, [_, _, ..]) => Err(format!("two pages, or an unknown command: {}", shown.join(" "))),
        (Some("text"), [page]) => text(page, size),
        (Some("text"), [_, _, ..]) => Err(format!("text takes one page and not also: {}", shown[1..].join(" "))),
        (Some("boxes"), [page, selector]) => boxes(page, &selector.to_string_lossy(), size),
        (Some("boxes"), [_, _, _, ..]) => {
            Err(format!("boxes takes a page and a selector and not also: {}", shown[2..].join(" ")))
        }
        (Some("serve"), [root]) if !Path::new(root).is_dir() => Err(format!("not a folder: {}", shown[0])),
        (Some("serve"), [root]) => {
            serve::serve(Path::new(root)).map(|()| true).map_err(|error| format!("serve stopped: {error}"))
        }
        _ => Err(USAGE.into()),
    }
}

fn text(page: &OsString, size: (u32, u32)) -> Result<bool, String> {
    let mut page = load::open(page)?;
    page.is_plain = true;
    // Whoever reads the words from a pipe has no key to open what folds.
    let is_closed = |node: &NodeId| page.tree.element(*node).is_some_and(|e| e.ns == Ns::Html && e.name == n::DETAILS) && page.tree.attr(*node, n::OPEN).is_none();
    let closed: Vec<NodeId> = page.tree.descendants(DOCUMENT).filter(is_closed).collect();
    closed.into_iter().for_each(|node| page.tree.fold(node));
    let styles = style::compute_to_read(&mut page, size);
    for warning in &page.warnings {
        complain(warning, &glow);
    }
    if page.shows_hidden {
        complain("almost blank without its scripts, so its hidden parts are shown", &glow);
    }
    print(&text::plain::plain(&page.tree, &styles)?.0).map(|()| true)
}

fn boxes(page: &OsString, selector: &str, size: (u32, u32)) -> Result<bool, String> {
    let mut page = load::open(page)?;
    let mut styles = style::compute(&mut page, size);
    pictures::load(&mut page, &mut styles, size, false);
    let (text, is_any) = boxes::chosen(&page.tree, &styles, size, selector)?;
    // Which fonts cannot be had shows only when a text wants them.
    for warning in page.warnings.iter().chain(styles.fonts.failed.borrow().iter()) {
        complain(warning, &glow);
    }
    print(&text).map(|()| is_any)
}

/// A reader that has seen enough, such as `head`, is no error.
fn print(text: &str) -> Result<(), String> {
    let mut out = io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(format!("cannot write: {error}")),
        _ => Ok(()),
    }
}

fn help() -> String {
    if !io::stdout().is_terminal() {
        return HELP.into();
    }
    let paint = |line: &str| match line.strip_prefix("  ").and_then(|rest| rest.split_once("   ")) {
        Some((name, rest)) => format!("  {}   {rest}\n", glow(name)),
        None => format!("{line}\n"),
    };
    HELP.lines().map(paint).collect()
}

/// The neon of phactory: one colour that its shader lights up, or purple, blue and hot pink where there is no shader.
fn glow(text: &str) -> String {
    if std::env::var_os("PH_PANE").is_some() {
        return format!("\x1b[38;2;184;44;255m{text}\x1b[0m");
    }
    let letter = |(i, c)| {
        let [red, green, blue] = neon(i);
        format!("\x1b[38;2;{red};{green};{blue}m{c}")
    };
    text.chars().enumerate().map(letter).collect::<String>() + "\x1b[0m"
}

/// The colour that glows at a place on a line.
fn neon(place: usize) -> [u8; 3] {
    const STOPS: [[f32; 3]; 3] = [[168.0, 112.0, 255.0], [0.0, 176.0, 255.0], [255.0, 94.0, 135.0]];
    if std::env::var_os("PH_PANE").is_some() {
        return [184, 44, 255];
    }
    let at = (place % 56) as f32 / 56.0 * 3.0;
    let (from, to) = (STOPS[at as usize], STOPS[(at as usize + 1) % 3]);
    std::array::from_fn(|k| (from[k] + (to[k] - from[k]) * at.fract()).round_ties_even() as u8)
}

/// One line on stderr. What a page or a file name puts into it must not break the line or drive the terminal.
fn complain(message: &str, ink: &dyn Fn(&str) -> String) {
    let line: String = message.chars().map(|c| if c.is_control() { '\u{FFFD}' } else { c }).collect();
    let name = if io::stderr().is_terminal() { ink("page-engine:") } else { "page-engine:".into() };
    // Nothing is left to do if stderr is closed.
    let _ = if message == USAGE { writeln!(io::stderr(), "{line}") } else { writeln!(io::stderr(), "{name} {line}") };
}

fn fail(message: &str) -> ! {
    complain(message, &|name| format!("\x1b[38;2;255;92;108m{name}\x1b[0m"));
    exit(2);
}
