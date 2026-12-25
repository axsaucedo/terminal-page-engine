mod boxes;
mod json;
mod layout;
mod load;
mod mac;
mod parse;
mod serve;
mod style;
mod text;

use parse::names as n;
use parse::tree::{DOCUMENT, Data, NodeId, Tree};
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::exit;
use style::Styles;
use style::properties::{Display, WhiteSpaceCollapse};

const USAGE: &str = "usage: page-engine [text] PAGE | boxes PAGE SELECTOR | serve ROOT | --help";
const HELP: &str = "usage: page-engine COMMAND [OPTIONS]

  PAGE                  open a page in the pane, or print its text if the output is no terminal
  text PAGE             print the text of a page
  boxes PAGE SELECTOR   print position and size of every match as JSON
  serve ROOT            answer requests, one line of JSON each

  PAGE is a file, an http, https or file address, or - for HTML from standard input.

  --width N             the width of the page in pixels, 1000 if not given
  --height N            the height of the window in pixels, 800 if not given
  --                    what follows is no option
  --help, --version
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
        (None, [_]) => Err("the view in the pane comes later. Until then: page-engine text PAGE".into()),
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

/// The words of the page, until there are lines to lay them out in.
fn text(page: &OsString, size: (u32, u32)) -> Result<bool, String> {
    let mut page = load::open(page)?;
    let styles = style::compute(&mut page, size);
    for warning in &page.warnings {
        complain(warning, &glow);
    }
    let mut out = Words { text: String::new(), space: false };
    out.add(&page.tree, &styles, DOCUMENT);
    out.end_line();
    print(&out.text).map(|()| true)
}

fn boxes(page: &OsString, selector: &str, size: (u32, u32)) -> Result<bool, String> {
    let mut page = load::open(page)?;
    let styles = style::compute(&mut page, size);
    let (text, is_any) = boxes::chosen(&page.tree, &styles, size, selector)?;
    for warning in &page.warnings {
        complain(warning, &glow);
    }
    print(&text).map(|()| is_any)
}

struct Words {
    text: String,
    /// White space that counts only if a word follows on the same line.
    space: bool,
}

impl Words {
    fn at_line_start(&self) -> bool {
        self.text.is_empty() || self.text.ends_with('\n')
    }

    fn end_line(&mut self) {
        if !self.at_line_start() {
            self.text.push('\n');
        }
        self.space = false;
    }

    fn add(&mut self, tree: &Tree, styles: &Styles, parent: NodeId) {
        let is_pre =
            styles.get(parent).is_some_and(|style| style.text.white_space_collapse == WhiteSpaceCollapse::Preserve);
        for node in tree.children(parent) {
            match &tree[node].data {
                Data::Text(text) => text.chars().for_each(|c| self.add_char(c, is_pre)),
                Data::Element(element) if is_left_out(element.name) => {}
                Data::Element(element) if element.name == n::BR => {
                    self.text.push('\n');
                    self.space = false;
                }
                Data::Element(_) => {
                    use Display::*;
                    // What is not displayed is still a word of the page, and gets a line of its own.
                    let display = styles.get(node).map_or(Inline, |style| style.layout.display);
                    let is_block = !matches!(
                        display,
                        Inline
                            | InlineBlock
                            | InlineFlex
                            | InlineGrid
                            | InlineTable
                            | InlineListItem
                            | InlineBlockListItem
                            | WebkitInlineBox
                            | Contents
                            | TableCell
                            | Ruby
                            | RubyText
                            | Math
                    );
                    if is_block {
                        self.end_line();
                    }
                    if display == TableCell && !self.at_line_start() {
                        self.text.push('\t');
                        self.space = false;
                    }
                    self.add(tree, styles, node);
                    if is_block {
                        self.end_line();
                    }
                }
                _ => {}
            }
        }
    }

    fn add_char(&mut self, c: char, is_pre: bool) {
        if !is_pre && c.is_ascii_whitespace() {
            self.space = true;
        } else if !c.is_control() || c == '\n' || c == '\t' {
            // A page must not drive the terminal, so no other control character gets here.
            if self.space && !self.at_line_start() {
                self.text.push(' ');
            }
            self.space = false;
            self.text.push(c);
        }
    }
}

#[rustfmt::skip]
fn is_left_out(name: n::Name) -> bool {
    matches!(name, n::SCRIPT | n::STYLE | n::TITLE | n::TEMPLATE | n::DATALIST | n::IFRAME | n::NOEMBED | n::NOFRAMES)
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
    const STOPS: [[f32; 3]; 3] = [[168.0, 112.0, 255.0], [0.0, 176.0, 255.0], [255.0, 94.0, 135.0]];
    let colour = |i: usize| {
        let at = (i % 56) as f32 / 56.0 * 3.0;
        let (from, to) = (STOPS[at as usize], STOPS[(at as usize + 1) % 3]);
        let mix = |k: usize| (from[k] + (to[k] - from[k]) * at.fract()).round_ties_even();
        format!("\x1b[38;2;{};{};{}m", mix(0), mix(1), mix(2))
    };
    text.chars().enumerate().map(|(i, c)| format!("{}{c}", colour(i))).collect::<String>() + "\x1b[0m"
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
