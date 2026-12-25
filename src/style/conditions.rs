//! What @media, @supports and the attribute media ask, and the answers for a plain screen.

use super::declarations::{self, Names};
use super::selectors::{Facts, Namespaces, Parser};
use super::font::Fonts;
use super::properties::{Computed, Font};
use super::syntax::{Cursor, Sheet, Token};
use super::values::{Color, Context};
use std::cell::Cell;
use std::cmp::Ordering;

/// What does not exist is neither true nor false, and "not" does not change that.
type Answer = Option<bool>;

/// Reads "a and b", "a or b" and "not a", where each part goes through read.
fn condition(c: &mut Cursor, read: &dyn Fn(&mut Cursor) -> Option<Answer>) -> Option<Answer> {
    if c.keyword("not") {
        return Some(read(c)?.map(|answer| !answer)).filter(|_| c.is_done());
    }
    let mut answer = read(c)?;
    let is_and = matches!(c.peek(), Some(Token::Ident(word)) if word.eq_ignore_ascii_case("and"));
    while !c.is_done() {
        if !c.keyword(if is_and { "and" } else { "or" }) || c.tokens.first() != Some(&Token::Space) {
            return None;
        }
        let next = read(c)?;
        answer = match (answer, next) {
            (Some(a), Some(b)) => Some(if is_and { a && b } else { a || b }),
            (Some(known), None) | (None, Some(known)) if known != is_and => Some(known),
            _ => None,
        };
    }
    Some(answer)
}

/// The screen for what an attribute asks of it.
pub struct Screen {
    view: (f64, f64),
    fonts: Fonts,
    font: Font,
}

impl Screen {
    pub fn new((width, height): (u32, u32)) -> Screen {
        Screen { view: (width as f64, height as f64), fonts: Fonts::default(), font: (*Computed::first().font).clone() }
    }

    fn ask<T>(&self, text: &str, read: impl FnOnce(&[Token], &Context) -> T) -> T {
        let context = Context {
            fonts: &self.fonts,
            font: &self.font,
            root: &self.font,
            is_vertical: false,
            view: self.view,
            quirks: false,
            is_dark: false,
            color: Color::BLACK,
            parts: &[],
            is_own: Cell::new(false),
            attrs: &|_| None,
        };
        read(&Sheet::new(text).tokens, &context)
    }

    pub fn fits(&self, query: &str) -> bool {
        self.ask(query, media)
    }

    /// How wide a picture will be by its attribute sizes. Without one it is as wide as the window.
    pub fn source_size(&self, sizes: Option<&str>) -> f32 {
        let read = |tokens: &[Token], x: &Context| {
            let mut c = Cursor::new(tokens);
            while let Some(mut part) = c.part() {
                // The last thing is the width, and what stands before it says when it counts.
                let (whole, mut last) = (part.tokens, 0);
                while !part.is_done() {
                    last = whole.len() - part.tokens.len();
                    part.component();
                }
                let (mut when, mut width) = (Cursor::new(&whole[..last]), Cursor::new(&whole[last..]));
                let Some(width) = x.positive_px(&mut width) else { continue };
                if when.is_done() || condition(&mut when, &|c| media_part(c, x)) == Some(Some(true)) {
                    return Some(width);
                }
            }
            None
        };
        sizes.and_then(|sizes| self.ask(sizes, read)).unwrap_or(self.view.0 as f32)
    }
}

/// Whether a list of queries fits the screen. An empty list always does.
pub fn media(tokens: &[Token], x: &Context) -> bool {
    let mut c = Cursor::new(tokens);
    if c.is_done() {
        return true;
    }
    let mut fits = false;
    while let Some(part) = c.part() {
        fits |= query(part, x).unwrap_or(false);
    }
    fits
}

fn query(mut c: Cursor, x: &Context) -> Option<bool> {
    let whole = c;
    let is_not = c.keyword("not");
    if !is_not {
        c.keyword("only");
    }
    let Some(kind) = c.ident() else {
        c = whole;
        return condition(&mut c, &|c| media_part(c, x))?;
    };
    if ["and", "or", "not", "only", "layer"].iter().any(|word| kind.eq_ignore_ascii_case(word)) {
        return None;
    }
    let mut answer = Some(kind.eq_ignore_ascii_case("all") || kind.eq_ignore_ascii_case("screen"));
    if !c.is_done() {
        c.keyword("and").then_some(())?;
        // Behind a type no "or" can stand.
        let has_or =
            c.tokens.iter().any(|token| matches!(token, Token::Ident(word) if word.eq_ignore_ascii_case("or")));
        let rest = condition(&mut c, &|c| media_part(c, x)).filter(|_| !has_or)?;
        answer = match (answer, rest) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(a), Some(b)) => Some(a && b),
            _ => None,
        };
    }
    answer.map(|answer| answer != is_not)
}

fn media_part(c: &mut Cursor, x: &Context) -> Option<Answer> {
    let (name, mut inside) = c.block()?;
    if !name.is_empty() {
        return Some(None);
    }
    if matches!(inside.peek(), Some(Token::Open('(')))
        || matches!(inside.peek(), Some(Token::Ident(word)) if word.eq_ignore_ascii_case("not"))
    {
        return condition(&mut inside, &|c| media_part(c, x));
    }
    Some(feature(inside, x))
}

/// What a feature of the screen is: a number, which can be compared, or one word.
enum Is {
    Px(f64),
    Ratio(f64),
    Dppx(f64),
    Integer(f64),
    Number(f64),
    Word(&'static str, &'static str),
}

fn screen(name: &str, x: &Context) -> Option<Is> {
    let (width, height) = x.view;
    Some(match name {
        "width" | "device-width" => Is::Px(width),
        "height" | "device-height" => Is::Px(height),
        "aspect-ratio" | "device-aspect-ratio" => Is::Ratio(width / height),
        "resolution" => Is::Dppx(1.0),
        "-webkit-device-pixel-ratio" => Is::Number(1.0),
        "color" => Is::Integer(8.0),
        "color-index" | "monochrome" | "grid" => Is::Integer(0.0),
        "horizontal-viewport-segments" | "vertical-viewport-segments" => Is::Integer(1.0),
        "-webkit-transform-3d" => Is::Integer(1.0),
        "orientation" => Is::Word(if height >= width { "portrait" } else { "landscape" }, "portrait landscape"),
        "hover" | "any-hover" => Is::Word("hover", "hover none"),
        "pointer" | "any-pointer" => Is::Word("fine", "none coarse fine"),
        "prefers-color-scheme" => Is::Word("light", "light dark"),
        "prefers-reduced-motion" | "prefers-reduced-transparency" => Is::Word("no-preference", "no-preference reduce"),
        "prefers-contrast" => Is::Word("no-preference", "no-preference more less custom"),
        "forced-colors" => Is::Word("none", "none active"),
        "inverted-colors" => Is::Word("none", "none inverted"),
        "scripting" => Is::Word("none", "none initial-only enabled"),
        "update" => Is::Word("fast", "none slow fast"),
        "overflow-block" => Is::Word("scroll", "none scroll paged"),
        "overflow-inline" => Is::Word("scroll", "none scroll"),
        "color-gamut" => Is::Word("srgb", "srgb p3 rec2020"),
        "dynamic-range" | "video-dynamic-range" => Is::Word("standard", "standard high"),
        "display-mode" => Is::Word(
            "browser",
            "browser fullscreen standalone minimal-ui window-controls-overlay picture-in-picture tabbed borderless",
        ),
        "device-posture" => Is::Word("continuous", "continuous folded"),
        _ => return None,
    })
}

fn feature(mut c: Cursor, x: &Context) -> Answer {
    let order = |is: &Is, c: &mut Cursor| -> Option<Ordering> {
        let (is, wanted) = match is {
            Is::Px(px) => (*px, x.px(c)? as f64),
            Is::Ratio(ratio) => (*ratio, {
                let first = x.number(c).filter(|n| *n >= 0.0)?;
                if c.eat(&Token::Delim('/')) { first / x.number(c).filter(|n| *n >= 0.0)? } else { first }
            }),
            Is::Dppx(dppx) => (*dppx, x.resolution(c)?),
            Is::Integer(value) => (*value, x.integer(c)? as f64),
            Is::Number(value) => (*value, x.number(c)?),
            Is::Word(..) => return None,
        };
        // Lengths in em are not exact, so a hair does not count.
        Some(if (is - wanted).abs() < 1e-4 { Ordering::Equal } else { is.total_cmp(&wanted) })
    };
    if let Some(name) = c.attempt(|c| c.ident()) {
        let name = name.to_ascii_lowercase();
        if c.is_done() {
            return Some(match screen(&name, x)? {
                Is::Px(value) | Is::Ratio(value) | Is::Dppx(value) | Is::Integer(value) | Is::Number(value) => {
                    value != 0.0
                }
                Is::Word(word, _) => !matches!(word, "none" | "no-preference"),
            });
        }
        if c.eat(&Token::Colon) {
            for (part, allowed) in [("min-", Ordering::Greater), ("max-", Ordering::Less)] {
                let plain = match name.strip_prefix("-webkit-") {
                    Some(rest) => rest.strip_prefix(part).map(|rest| format!("-webkit-{rest}")),
                    None => name.strip_prefix(part).map(String::from),
                };
                if let Some(plain) = plain {
                    let order = order(&screen(&plain, x)?, &mut c).filter(|_| c.is_done())?;
                    return Some(order == Ordering::Equal || order == allowed);
                }
            }
            let is = screen(&name, x)?;
            if let Is::Word(word, all) = is {
                let wanted = c.ident().filter(|_| c.is_done())?.to_ascii_lowercase();
                all.split(' ').any(|known| known == wanted).then_some(())?;
                return Some(wanted == word);
            }
            return order(&is, &mut c).filter(|_| c.is_done()).map(|order| order == Ordering::Equal);
        }
        return compare(&mut c).and_then(|allowed| {
            let order = order(&screen(&name, x)?, &mut c).filter(|_| c.is_done())?;
            Some(allowed(order))
        });
    }
    // 100px < width <= 200px
    let first = c;
    while !matches!(c.peek()?, Token::Delim('<' | '>' | '=')) {
        c.component();
    }
    let allowed = compare(&mut c)?;
    let is = screen(&c.ident()?.to_ascii_lowercase(), x)?;
    let mut answer = allowed(order(&is, &mut { first })?.reverse());
    if !c.is_done() {
        let allowed = compare(&mut c)?;
        answer &= allowed(order(&is, &mut c).filter(|_| c.is_done())?);
    }
    Some(answer)
}

fn compare(c: &mut Cursor) -> Option<fn(Ordering) -> bool> {
    let Token::Delim(mark) = c.next()? else { return None };
    let has_equal = *mark != '=' && c.tokens.first() == Some(&Token::Delim('='));
    if has_equal {
        c.next();
    }
    Some(match (mark, has_equal) {
        ('<', false) => Ordering::is_lt,
        ('<', true) => Ordering::is_le,
        ('>', false) => Ordering::is_gt,
        ('>', true) => Ordering::is_ge,
        ('=', _) => Ordering::is_eq,
        _ => return None,
    })
}

/// What @supports needs beside its own words.
pub struct Support<'a, 'b> {
    pub names: &'a Names,
    pub facts: &'a Facts<'a>,
    pub namespaces: &'a Namespaces,
    pub context: &'a dyn Fn() -> Context<'b>,
}

impl Support<'_, '_> {
    pub fn fits(&self, tokens: &[Token]) -> bool {
        condition(&mut Cursor::new(tokens), &|c| self.part(c)).flatten().unwrap_or(false)
    }

    fn part(&self, c: &mut Cursor) -> Option<Answer> {
        let (name, mut inside) = c.block()?;
        match name.to_ascii_lowercase().as_str() {
            "" => {
                if let Some(answer) = self.declaration(inside.tokens) {
                    return Some(Some(answer));
                }
                let whole = inside;
                // What means nothing is false here, and "not" makes it true.
                Some(condition(&mut inside, &|c| self.part(c)).unwrap_or((!whole.tokens.is_empty()).then_some(false)))
            }
            "selector" => {
                let parser = Parser {
                    facts: self.facts,
                    namespaces: self.namespaces,
                    parent: None,
                    is_strict: true,
                    has_parent: Cell::new(false),
                    in_has: Cell::new(false),
                };
                Some(Some(parser.complex(&mut inside, false, true).is_some()))
            }
            "font-format" => {
                let known = ["opentype", "truetype", "woff", "woff2", "collection"];
                Some(Some(
                    inside.ident().is_some_and(|name| known.iter().any(|known| name.eq_ignore_ascii_case(known)))
                        && inside.is_done(),
                ))
            }
            "font-tech" => {
                let known = [
                    "features-opentype",
                    "features-aat",
                    "variations",
                    "color-colrv0",
                    "color-colrv1",
                    "color-sbix",
                    "color-cbdt",
                    "palettes",
                ];
                Some(Some(
                    inside.ident().is_some_and(|name| known.iter().any(|known| name.eq_ignore_ascii_case(known)))
                        && inside.is_done(),
                ))
            }
            _ => Some(Some(false)),
        }
    }

    /// None if this is no declaration at all.
    pub fn declaration(&self, tokens: &[Token]) -> Option<bool> {
        let mut c = Cursor::new(tokens);
        let name = c.ident()?.clone();
        c.eat(&Token::Colon).then_some(())?;
        c.space();
        let mut value = c.tokens.to_vec();
        while value.last() == Some(&Token::Space) {
            value.pop();
        }
        if let [.., Token::Delim('!'), Token::Ident(word)] = &value[..]
            && word.eq_ignore_ascii_case("important")
        {
            value.truncate(value.len() - 2);
        }
        while value.last() == Some(&Token::Space) {
            value.pop();
        }
        if value.is_empty() && !name.starts_with("--") {
            return Some(false);
        }
        if self.names.find(&name).is_none() {
            return Some(is_known_elsewhere(&name, &value, &(self.context)()));
        }
        Some(declarations::read(self.names, &name, value, false, false, &mut (self.context)(), &mut Vec::new()))
    }
}

/// The properties that Chromium takes and this program does not, with the words each one takes. Measured in Chromium itself.
/// A page asks for them to choose between two styles, so the answer must be the same.
const ELSEWHERE: &str = include_str!("elsewhere.txt");

fn is_known_elsewhere(name: &str, value: &[Token], x: &Context) -> bool {
    let name = name.to_ascii_lowercase();
    let Some(line) = ELSEWHERE.lines().find(|line| line.split(' ').next() == Some(&name)) else { return false };
    if declarations::wide(value).is_some() || declarations::has_var(value) {
        return true;
    }
    let takes = |word: &str| line.split(' ').skip(1).any(|known| known == word);
    let mut c = Cursor::new(value);
    if takes("<color>") && x.color(&mut c).is_some() && c.is_done() {
        return true;
    }
    match value {
        [Token::Ident(word)] => {
            takes(&word.to_ascii_lowercase()) || takes(if word.starts_with("--") { "<dashed>" } else { "<name>" })
        }
        [Token::Function(name), ..] => {
            let name = name.to_ascii_lowercase();
            takes(&format!("{name}()"))
                || (matches!(name.as_str(), "calc" | "min" | "max" | "clamp") && takes("<length>"))
        }
        [Token::Number(number)] => {
            takes("<number>")
                || (number.value == 0.0 && (takes("<length>") || takes("<zero>")))
                || (number.is_integer && takes("<integer>"))
        }
        [Token::Dimension(_, unit)] => match unit.to_ascii_lowercase().as_str() {
            "s" | "ms" => takes("<time>"),
            "deg" | "rad" | "turn" | "grad" => takes("<angle>"),
            _ => takes("<length>"),
        },
        [Token::Percent(_)] => takes("<percent>"),
        [Token::Text(_)] => takes("<text>"),
        [Token::Url(_)] => takes("<url>"),
        // Several words are too many ways to list. If the first one fits, the rest most likely does.
        [first, rest @ ..] if !rest.is_empty() => is_known_elsewhere(&name, std::slice::from_ref(first), x),
        _ => false,
    }
}
