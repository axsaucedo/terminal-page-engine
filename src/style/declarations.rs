//! Declarations: which properties a name stands for, and what each of them gets.

use super::properties::{Computed, Direction, LONGHANDS, Prop, WritingMode};
use super::syntax::{Cursor, Token};
use super::values::Context;
use crate::parse::url::{self, Url};
use std::collections::HashMap;
use std::rc::Rc;

pub struct Declaration {
    pub target: Target,
    pub value: Value,
    pub important: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Prop(Prop),
    /// A line of LOGICAL. The writing mode of the element tells the property.
    Logical(usize),
    Custom(Rc<str>),
    All,
}

#[derive(Clone, Debug)]
pub enum Value {
    Wide(Wide),
    Tokens(Rc<[Token]>),
    /// Holds var(), so it is read when the element is known. A shorthand is only taken apart then.
    Var(Option<&'static str>, Rc<[Token]>),
}

/// The words that every property takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wide {
    Initial,
    Inherit,
    Unset,
    Revert,
    RevertLayer,
}

pub fn wide(tokens: &[Token]) -> Option<Wide> {
    let mut c = Cursor::new(tokens);
    let words = [
        ("initial", Wide::Initial),
        ("inherit", Wide::Inherit),
        ("unset", Wide::Unset),
        ("revert", Wide::Revert),
        ("revert-layer", Wide::RevertLayer),
    ];
    let found = words.into_iter().find(|(word, _)| c.keyword(word)).map(|(_, wide)| wide);
    found.filter(|_| c.is_done())
}

// Names.

type Four = [Prop; 4];

const MARGIN: Four = [Prop::MarginTop, Prop::MarginRight, Prop::MarginBottom, Prop::MarginLeft];
const PADDING: Four = [Prop::PaddingTop, Prop::PaddingRight, Prop::PaddingBottom, Prop::PaddingLeft];
const INSET: Four = [Prop::Top, Prop::Right, Prop::Bottom, Prop::Left];
const WIDTHS: Four = [Prop::BorderTopWidth, Prop::BorderRightWidth, Prop::BorderBottomWidth, Prop::BorderLeftWidth];
const STYLES: Four = [Prop::BorderTopStyle, Prop::BorderRightStyle, Prop::BorderBottomStyle, Prop::BorderLeftStyle];
const COLORS: Four = [Prop::BorderTopColor, Prop::BorderRightColor, Prop::BorderBottomColor, Prop::BorderLeftColor];
const RADII: Four = [
    Prop::BorderTopLeftRadius,
    Prop::BorderTopRightRadius,
    Prop::BorderBottomRightRadius,
    Prop::BorderBottomLeftRadius,
];
const SIZE: Four = [Prop::Width, Prop::Height, Prop::Width, Prop::Height];
const MIN_SIZE: Four = [Prop::MinWidth, Prop::MinHeight, Prop::MinWidth, Prop::MinHeight];
const MAX_SIZE: Four = [Prop::MaxWidth, Prop::MaxHeight, Prop::MaxWidth, Prop::MaxHeight];
const INTRINSIC: Four = [
    Prop::ContainIntrinsicWidth,
    Prop::ContainIntrinsicHeight,
    Prop::ContainIntrinsicWidth,
    Prop::ContainIntrinsicHeight,
];
const OVERFLOW: Four = [Prop::OverflowX, Prop::OverflowY, Prop::OverflowX, Prop::OverflowY];

#[derive(Clone, Copy, PartialEq)]
enum Part {
    BlockStart,
    BlockEnd,
    InlineStart,
    InlineEnd,
    /// Which side a corner lies on: at the end of the block, at the end of the line.
    Corner(bool, bool),
    Inline,
    Block,
}

const LOGICAL: &[(&str, Four, Part)] = &[
    ("margin-block-start", MARGIN, Part::BlockStart),
    ("margin-block-end", MARGIN, Part::BlockEnd),
    ("margin-inline-start", MARGIN, Part::InlineStart),
    ("margin-inline-end", MARGIN, Part::InlineEnd),
    ("padding-block-start", PADDING, Part::BlockStart),
    ("padding-block-end", PADDING, Part::BlockEnd),
    ("padding-inline-start", PADDING, Part::InlineStart),
    ("padding-inline-end", PADDING, Part::InlineEnd),
    ("inset-block-start", INSET, Part::BlockStart),
    ("inset-block-end", INSET, Part::BlockEnd),
    ("inset-inline-start", INSET, Part::InlineStart),
    ("inset-inline-end", INSET, Part::InlineEnd),
    ("border-block-start-width", WIDTHS, Part::BlockStart),
    ("border-block-end-width", WIDTHS, Part::BlockEnd),
    ("border-inline-start-width", WIDTHS, Part::InlineStart),
    ("border-inline-end-width", WIDTHS, Part::InlineEnd),
    ("border-block-start-style", STYLES, Part::BlockStart),
    ("border-block-end-style", STYLES, Part::BlockEnd),
    ("border-inline-start-style", STYLES, Part::InlineStart),
    ("border-inline-end-style", STYLES, Part::InlineEnd),
    ("border-block-start-color", COLORS, Part::BlockStart),
    ("border-block-end-color", COLORS, Part::BlockEnd),
    ("border-inline-start-color", COLORS, Part::InlineStart),
    ("border-inline-end-color", COLORS, Part::InlineEnd),
    ("border-start-start-radius", RADII, Part::Corner(false, false)),
    ("border-start-end-radius", RADII, Part::Corner(false, true)),
    ("border-end-start-radius", RADII, Part::Corner(true, false)),
    ("border-end-end-radius", RADII, Part::Corner(true, true)),
    ("inline-size", SIZE, Part::Inline),
    ("block-size", SIZE, Part::Block),
    ("min-inline-size", MIN_SIZE, Part::Inline),
    ("min-block-size", MIN_SIZE, Part::Block),
    ("max-inline-size", MAX_SIZE, Part::Inline),
    ("max-block-size", MAX_SIZE, Part::Block),
    ("contain-intrinsic-inline-size", INTRINSIC, Part::Inline),
    ("contain-intrinsic-block-size", INTRINSIC, Part::Block),
    ("overflow-inline", OVERFLOW, Part::Inline),
    ("overflow-block", OVERFLOW, Part::Block),
];

/// The property that a line of LOGICAL means for an element.
pub fn physical(line: usize, mode: WritingMode, direction: Direction) -> Prop {
    let (_, props, part) = LOGICAL[line];
    // Sides count from the top on, with the clock.
    let block = match mode {
        WritingMode::HorizontalTb => 0,
        WritingMode::VerticalRl | WritingMode::SidewaysRl => 1,
        WritingMode::VerticalLr | WritingMode::SidewaysLr => 3,
    };
    let from_far_end = (direction == Direction::Rtl) != (mode == WritingMode::SidewaysLr);
    let inline = match (mode == WritingMode::HorizontalTb, from_far_end) {
        (true, false) => 3,
        (true, true) => 1,
        (false, false) => 0,
        (false, true) => 2,
    };
    let opposite = |side: usize| (side + 2) % 4;
    match part {
        Part::BlockStart => props[block],
        Part::BlockEnd => props[opposite(block)],
        Part::InlineStart => props[inline],
        Part::InlineEnd => props[opposite(inline)],
        Part::Inline => props[(mode != WritingMode::HorizontalTb) as usize],
        Part::Block => props[(mode == WritingMode::HorizontalTb) as usize],
        Part::Corner(block_end, inline_end) => {
            let block = if block_end { opposite(block) } else { block };
            let inline = if inline_end { opposite(inline) } else { inline };
            let has = |side: usize| block == side || inline == side;
            props[match (has(0), has(3)) {
                (true, true) => 0,
                (true, false) => 1,
                (false, false) => 2,
                (false, true) => 3,
            }]
        }
    }
}

/// Old names for the same thing. Others with -webkit- in front are found without it.
const ALIASES: &[(&str, &str)] = &[
    ("word-wrap", "overflow-wrap"),
    ("font-width", "font-stretch"),
    ("grid-gap", "gap"),
    ("grid-row-gap", "row-gap"),
    ("grid-column-gap", "column-gap"),
    ("-webkit-margin-start", "margin-inline-start"),
    ("-webkit-margin-end", "margin-inline-end"),
    ("-webkit-margin-before", "margin-block-start"),
    ("-webkit-margin-after", "margin-block-end"),
    ("-webkit-padding-start", "padding-inline-start"),
    ("-webkit-padding-end", "padding-inline-end"),
    ("-webkit-padding-before", "padding-block-start"),
    ("-webkit-padding-after", "padding-block-end"),
    ("-webkit-logical-width", "inline-size"),
    ("-webkit-logical-height", "block-size"),
    ("-webkit-min-logical-width", "min-inline-size"),
    ("-webkit-min-logical-height", "min-block-size"),
    ("-webkit-max-logical-width", "max-inline-size"),
    ("-webkit-max-logical-height", "max-block-size"),
];

const WITH_WEBKIT: &str = "animation animation-name align-content align-items align-self appearance background-clip background-origin background-size
    border-bottom-left-radius border-bottom-right-radius border-top-left-radius border-top-right-radius border-radius box-decoration-break box-shadow box-sizing
    clip-path column-count column-gap column-width columns filter flex flex-basis flex-direction flex-flow flex-grow flex-shrink flex-wrap
    font-feature-settings justify-content mask mask-composite mask-image opacity order perspective perspective-origin text-orientation transform
    transform-origin transform-style writing-mode";

const SHORTHANDS: &[&str] = &[
    "margin",
    "padding",
    "inset",
    "border-width",
    "border-style",
    "border-color",
    "margin-block",
    "margin-inline",
    "padding-block",
    "padding-inline",
    "inset-block",
    "inset-inline",
    "border-block-width",
    "border-inline-width",
    "border-block-style",
    "border-inline-style",
    "border-block-color",
    "border-inline-color",
    "border",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "border-block",
    "border-inline",
    "border-block-start",
    "border-block-end",
    "border-inline-start",
    "border-inline-end",
    "outline",
    "columns",
    "flex-flow",
    "list-style",
    "text-decoration",
    "border-radius",
    "gap",
    "overflow",
    "place-content",
    "place-items",
    "place-self",
    "contain-intrinsic-size",
    "container",
    "background",
    "background-position",
    "mask",
    "animation",
    "white-space",
    "text-wrap",
    "font",
    "font-variant",
    "flex",
    "grid-row",
    "grid-column",
    "grid-area",
    "grid-template",
    "grid",
];

pub enum Named {
    One(Target),
    Shorthand(&'static str),
}

/// Every name that a page may write, in small letters.
pub struct Names(HashMap<&'static str, usize>);

const LOGICAL_FROM: usize = 1000;
const SHORT_FROM: usize = 2000;

impl Names {
    pub fn new() -> Names {
        let long = LONGHANDS.iter().enumerate().map(|(i, (name, ..))| (*name, i));
        let logical = LOGICAL.iter().enumerate().map(|(i, (name, ..))| (*name, LOGICAL_FROM + i));
        let short = SHORTHANDS.iter().enumerate().map(|(i, name)| (*name, SHORT_FROM + i));
        Names(long.chain(logical).chain(short).collect())
    }

    pub fn find(&self, name: &str) -> Option<Named> {
        if name.starts_with("--") {
            return Some(Named::One(Target::Custom(name.into())));
        }
        let small = name.to_ascii_lowercase();
        let plain = small
            .strip_prefix("-webkit-")
            .filter(|plain| WITH_WEBKIT.split_ascii_whitespace().any(|known| known == *plain));
        let real = ALIASES.iter().find(|(old, _)| *old == small).map(|(_, new)| *new).or(plain).unwrap_or(&small);
        if real == "all" {
            return Some(Named::One(Target::All));
        }
        Some(match *self.0.get(real)? {
            i if i >= SHORT_FROM => Named::Shorthand(SHORTHANDS[i - SHORT_FROM]),
            i if i >= LOGICAL_FROM => Named::One(Target::Logical(i - LOGICAL_FROM)),
            i => Named::One(Target::Prop(LONGHANDS[i].1)),
        })
    }

    /// The parts of a shorthand, or the one property.
    fn target(&self, name: &str) -> Target {
        match self.find(name) {
            Some(Named::One(target)) => target,
            _ => unreachable!("no property {name}"),
        }
    }
}

/// Where quirks mode reads numbers as pixels and colours without their #.
pub fn is_quirky(target: &Target) -> bool {
    use Prop::*;
    match target {
        Target::Prop(prop) => {
            MARGIN.contains(prop)
                || PADDING.contains(prop)
                || INSET.contains(prop)
                || WIDTHS.contains(prop)
                || COLORS.contains(prop)
                || matches!(
                    prop,
                    BackgroundColor
                        | Color
                        | BorderSpacing
                        | Clip
                        | FontSize
                        | Width
                        | Height
                        | MinWidth
                        | MinHeight
                        | MaxWidth
                        | MaxHeight
                        | LetterSpacing
                        | WordSpacing
                        | TextIndent
                        | VerticalAlign
                )
        }
        _ => false,
    }
}

pub fn has_var(tokens: &[Token]) -> bool {
    tokens.iter().any(|token| matches!(token, Token::Function(name) if name.eq_ignore_ascii_case("var") || name.eq_ignore_ascii_case("env")))
}

/// Copies the tokens, with whole addresses for those that start from the sheet.
pub fn with_whole_urls(tokens: &[Token], base: &Url) -> Vec<Token> {
    let whole = |text: &Rc<str>| {
        let is_kept = text.is_empty() || text.starts_with('#');
        Token::Url(if is_kept {
            text.clone()
        } else {
            url::parse(text, Some(base)).map_or(text.clone(), |url| url.to_string().into())
        })
    };
    let mut out = Vec::with_capacity(tokens.len());
    let mut c = Cursor::new(tokens);
    while let Some(token) = c.tokens.first() {
        match token {
            Token::Url(text) => out.push(whole(text)),
            Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                if let Some(text) = c.function("url").and_then(|mut inside| inside.text()) {
                    out.push(whole(text));
                    continue;
                }
                out.push(Token::Bad);
                continue;
            }
            token => out.push(token.clone()),
        }
        c.tokens = &c.tokens[1..];
    }
    out
}

// From one declaration to its parts.

/// Reads one declaration and adds what it sets, or nothing if it is not valid.
pub fn read(
    names: &Names,
    name: &str,
    tokens: Vec<Token>,
    important: bool,
    quirks: bool,
    x: &mut Context,
    out: &mut Vec<Declaration>,
) -> bool {
    let Some(named) = names.find(name) else { return false };
    if tokens.contains(&Token::Bad) {
        return false;
    }
    let mut add = |target: Target, value: Value| out.push(Declaration { target, value, important });
    let has_var = has_var(&tokens);
    if has_var && !super::cascade::is_var_valid(&tokens) {
        return false;
    }
    match named {
        Named::One(target @ Target::Custom(_)) => {
            let value = match wide(&tokens) {
                Some(wide) => Value::Wide(wide),
                None if has_var => Value::Var(None, tokens.into()),
                None => Value::Tokens(tokens.into()),
            };
            add(target, value);
        }
        Named::One(target) => {
            let value = if let Some(wide) = wide(&tokens) {
                Value::Wide(wide)
            } else if has_var {
                Value::Var(None, tokens.into())
            } else {
                x.quirks = quirks && is_quirky(&target);
                let is_valid = is_valid(&target, &tokens, x);
                x.quirks = false;
                if !is_valid {
                    return false;
                }
                Value::Tokens(tokens.into())
            };
            add(target, value);
        }
        Named::Shorthand(short) => {
            let whole = if let Some(wide) = wide(&tokens) {
                Some(Value::Wide(wide))
            } else {
                has_var.then(|| Value::Var(Some(short), tokens.clone().into()))
            };
            if let Some(value) = whole {
                for target in parts(names, short) {
                    add(target, value.clone());
                }
                return true;
            }
            x.quirks = quirks && matches!(short, "margin" | "padding" | "border-width" | "border-color");
            let found = expand(names, short, &tokens, x);
            x.quirks = false;
            let Some(found) = found else { return false };
            for (target, tokens) in found {
                add(target, tokens.map_or(Value::Wide(Wide::Initial), |tokens| Value::Tokens(tokens.into())));
            }
        }
    }
    true
}

fn is_valid(target: &Target, tokens: &[Token], x: &Context) -> bool {
    let prop = match target {
        Target::Prop(prop) => *prop,
        Target::Logical(line) => LOGICAL[*line].1[0],
        _ => return false,
    };
    Computed::read(prop, &mut Cursor::new(tokens), x, None)
}

type Parts = Vec<(Target, Option<Vec<Token>>)>;

const FONT_REST: [&str; 8] = [
    "font-variant-ligatures",
    "font-variant-numeric",
    "font-variant-east-asian",
    "font-variant-position",
    "font-kerning",
    "font-feature-settings",
    "font-variation-settings",
    "font-optical-sizing",
];
const BACKGROUND: [&str; 9] = [
    "background-image",
    "background-position-x",
    "background-position-y",
    "background-size",
    "background-repeat",
    "background-attachment",
    "background-origin",
    "background-clip",
    "background-color",
];
const AUTO_GRID: [&str; 3] = ["grid-auto-flow", "grid-auto-rows", "grid-auto-columns"];

/// All properties that a shorthand sets.
pub fn parts(names: &Names, short: &str) -> Vec<Target> {
    let sides = |props: Four| props.map(Target::Prop).to_vec();
    let list = |list: &[&str]| list.iter().map(|name| names.target(name)).collect::<Vec<_>>();
    match short {
        "margin" => sides(MARGIN),
        "padding" => sides(PADDING),
        "inset" => sides(INSET),
        "border-width" => sides(WIDTHS),
        "border-style" => sides(STYLES),
        "border-color" => sides(COLORS),
        "border-radius" => sides(RADII),
        "border" => [WIDTHS, STYLES, COLORS].into_iter().flat_map(sides).collect(),
        "border-block" | "border-inline" => {
            let both = ["start", "end"].map(|end| parts(names, &format!("{short}-{end}")));
            both.into_iter().flatten().collect()
        }
        "border-top"
        | "border-right"
        | "border-bottom"
        | "border-left"
        | "border-block-start"
        | "border-block-end"
        | "border-inline-start"
        | "border-inline-end"
        | "outline" => ["width", "style", "color"].map(|part| names.target(&format!("{short}-{part}"))).to_vec(),
        "margin-block" | "margin-inline" | "padding-block" | "padding-inline" | "inset-block" | "inset-inline" => {
            ["start", "end"].map(|end| names.target(&format!("{short}-{end}"))).to_vec()
        }
        _ if short.starts_with("border-") => {
            let (axis, part) = short.rsplit_once('-').unwrap_or((short, ""));
            ["start", "end"].map(|end| names.target(&format!("{axis}-{end}-{part}"))).to_vec()
        }
        "columns" => list(&["column-width", "column-count"]),
        "flex-flow" => list(&["flex-direction", "flex-wrap"]),
        "list-style" => list(&["list-style-position", "list-style-image", "list-style-type"]),
        "text-decoration" => list(&[
            "text-decoration-line",
            "text-decoration-thickness",
            "text-decoration-style",
            "text-decoration-color",
        ]),
        "gap" => list(&["row-gap", "column-gap"]),
        "overflow" => list(&["overflow-x", "overflow-y"]),
        "place-content" => list(&["align-content", "justify-content"]),
        "place-items" => list(&["align-items", "justify-items"]),
        "place-self" => list(&["align-self", "justify-self"]),
        "contain-intrinsic-size" => list(&["contain-intrinsic-width", "contain-intrinsic-height"]),
        "container" => list(&["container-type"]),
        "background-position" => list(&["background-position-x", "background-position-y"]),
        "background" => list(&BACKGROUND),
        "mask" => list(&["mask-image", "mask-composite"]),
        "animation" => list(&["animation-name"]),
        "white-space" => list(&["white-space-collapse", "text-wrap-mode"]),
        "text-wrap" => list(&["text-wrap-mode", "text-wrap-style"]),
        "font-variant" => list(&[
            "font-variant-ligatures",
            "font-variant-caps",
            "font-variant-numeric",
            "font-variant-east-asian",
            "font-variant-position",
        ]),
        "font" => {
            let mut out = list(&[
                "font-style",
                "font-variant-caps",
                "font-weight",
                "font-stretch",
                "font-size",
                "line-height",
                "font-family",
            ]);
            out.extend(list(&FONT_REST));
            out
        }
        "flex" => list(&["flex-grow", "flex-shrink", "flex-basis"]),
        "grid-row" => list(&["grid-row-start", "grid-row-end"]),
        "grid-column" => list(&["grid-column-start", "grid-column-end"]),
        "grid-area" => list(&["grid-row-start", "grid-column-start", "grid-row-end", "grid-column-end"]),
        "grid-template" => list(&["grid-template-rows", "grid-template-columns", "grid-template-areas"]),
        "grid" => {
            let mut out = parts(names, "grid-template");
            out.extend(list(&AUTO_GRID));
            out
        }
        _ => unreachable!("no shorthand {short}"),
    }
}

fn components(tokens: &[Token]) -> Vec<&[Token]> {
    let mut c = Cursor::new(tokens);
    std::iter::from_fn(|| c.component()).collect()
}

fn join(parts: &[&[Token]]) -> Vec<Token> {
    parts.join(&Token::Space)
}

fn is_word(part: &[Token], word: &str) -> bool {
    matches!(part, [Token::Ident(name)] if name.eq_ignore_ascii_case(word))
}

fn ident(word: &str) -> Vec<Token> {
    vec![Token::Ident(word.into())]
}

/// What stands on both sides of a slash.
fn at_slash(tokens: &[Token]) -> Option<(&[Token], Option<&[Token]>)> {
    let mut c = Cursor::new(tokens);
    while !matches!(c.peek(), None | Some(Token::Delim('/'))) {
        c.component();
    }
    let before = &tokens[..tokens.len() - c.tokens.len()];
    c.next();
    let has_slash = before.len() < tokens.len() && !Cursor::new(&tokens[before.len()..]).is_done();
    Some((before, has_slash.then_some(c.tokens)))
}

/// Gives each property at most one run of the tokens, in any order.
fn any_order(targets: &[Target], tokens: &[Token], x: &Context) -> Option<Parts> {
    let mut out: Parts = targets.iter().map(|target| (target.clone(), None)).collect();
    let mut rest = &components(tokens)[..];
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        // The longest run first, for properties that take several words.
        let (taken, slot, run) = (1..=rest.len().min(4)).rev().find_map(|n| {
            let run = join(&rest[..n]);
            let slot = out.iter().position(|(target, found)| found.is_none() && is_valid(target, &run, x))?;
            Some((n, slot, run))
        })?;
        out[slot].1 = Some(run);
        rest = &rest[taken..];
    }
    Some(out)
}

pub fn expand(names: &Names, short: &str, tokens: &[Token], x: &Context) -> Option<Parts> {
    let targets = parts(names, short);
    let words = components(tokens);
    match short {
        "margin" | "padding" | "inset" | "border-width" | "border-style" | "border-color" => {
            let four = four(&words)?;
            let is_valid = words.iter().all(|word| is_valid(&targets[0], word, x));
            is_valid
                .then(|| targets.into_iter().zip(four).map(|(target, word)| (target, Some(word.to_vec()))).collect())
        }
        "border-radius" => {
            let (first, second) = at_slash(tokens)?;
            let first = components(first);
            let across = four(&first)?;
            let second = second.map(components);
            let down = match &second {
                Some(second) => four(second)?,
                None => across,
            };
            let corner = |i: usize| join(&[across[i], down[i]]);
            let is_valid = (0..4).all(|i| is_valid(&targets[0], &corner(i), x));
            is_valid.then(|| targets.into_iter().enumerate().map(|(i, target)| (target, Some(corner(i)))).collect())
        }
        "border" | "border-block" | "border-inline" => {
            let one =
                any_order(&[Target::Prop(WIDTHS[0]), Target::Prop(STYLES[0]), Target::Prop(COLORS[0])], tokens, x)?;
            let kind = |i: usize| if short == "border" { i / 4 } else { i % 3 };
            Some(targets.into_iter().enumerate().map(|(i, target)| (target, one[kind(i)].1.clone())).collect())
        }
        "border-top"
        | "border-right"
        | "border-bottom"
        | "border-left"
        | "border-block-start"
        | "border-block-end"
        | "border-inline-start"
        | "border-inline-end"
        | "outline" => any_order(&targets, tokens, x),
        "columns" | "flex-flow" | "text-decoration" => any_order(&targets, tokens, x),
        "font-variant" => {
            if words.len() == 1 && is_word(words[0], "none") {
                return Some(
                    targets
                        .into_iter()
                        .enumerate()
                        .map(|(i, target)| (target, (i == 0).then(|| ident("none"))))
                        .collect(),
                );
            }
            if words.len() == 1 && is_word(words[0], "normal") {
                return Some(targets.into_iter().map(|target| (target, None)).collect());
            }
            // Each word on its own, because the words of one property may stand apart.
            let mut found: Vec<Vec<&[Token]>> = vec![Vec::new(); targets.len()];
            for word in &words {
                let slot = targets.iter().position(|target| {
                    !is_word(word, "normal") && !is_word(word, "none") && is_valid(target, word, x)
                })?;
                found[slot].push(word);
            }
            let is_valid =
                targets.iter().zip(&found).all(|(target, words)| words.is_empty() || is_valid(target, &join(words), x));
            is_valid.then(|| {
                targets
                    .into_iter()
                    .zip(found)
                    .map(|(target, words)| (target, (!words.is_empty()).then(|| join(&words))))
                    .collect()
            })
        }
        "list-style" => {
            // none can mean the picture, the sign or both.
            let (nones, others): (Vec<&[Token]>, Vec<&[Token]>) = words.iter().partition(|word| is_word(word, "none"));
            let mut out = if others.is_empty() {
                targets.into_iter().map(|target| (target, None)).collect()
            } else {
                any_order(&targets, &join(&others), x)?
            };
            let free = out[1..].iter().filter(|(_, tokens)| tokens.is_none()).count();
            if nones.len() > free || words.is_empty() {
                return None;
            }
            if !nones.is_empty() && out[2].1.is_none() {
                out[2].1 = Some(ident("none"));
            }
            Some(out)
        }
        "gap"
        | "overflow"
        | "grid-row"
        | "grid-column"
        | "place-content"
        | "place-items"
        | "place-self"
        | "contain-intrinsic-size"
        | "margin-block"
        | "margin-inline"
        | "padding-block"
        | "padding-inline"
        | "inset-block"
        | "inset-inline"
        | "border-block-width"
        | "border-inline-width"
        | "border-block-style"
        | "border-inline-style"
        | "border-block-color"
        | "border-inline-color" => two(targets, tokens, &words, short, x),
        // The name counts only for @container, which is not in version 1.
        "container" => {
            let (names, kind) = at_slash(tokens)?;
            let is_fine = !names.is_empty() && names.iter().all(|t| matches!(t, Token::Ident(_) | Token::Space));
            let kind = kind.map_or(ident("normal"), |kind| join(&components(kind)));
            (is_fine && is_valid(&targets[0], &kind, x)).then(|| targets.into_iter().zip([Some(kind)]).collect())
        }
        "grid-area" => {
            let mut lines = vec![at_slash(tokens)?];
            while let Some(rest) = lines[lines.len() - 1].1 {
                lines.push(at_slash(rest)?);
            }
            let lines: Vec<Vec<Token>> = lines.into_iter().map(|(line, _)| join(&components(line))).collect();
            if lines.len() > 4 || !lines.iter().all(|line| is_valid(&targets[0], line, x)) {
                return None;
            }
            // Where a line is missing, a name counts for the opposite line too.
            let named = |line: &Vec<Token>| if is_name(line) { line.clone() } else { ident("auto") };
            let column = lines.get(1).cloned().unwrap_or_else(|| named(&lines[0]));
            let row_end = lines.get(2).cloned().unwrap_or_else(|| named(&lines[0]));
            let column_end = lines.get(3).cloned().unwrap_or_else(|| named(&column));
            Some(targets.into_iter().zip([lines[0].clone(), column, row_end, column_end].map(Some)).collect())
        }
        "background-position" => {
            let (mut across, mut down) = (Vec::new(), Vec::new());
            let mut c = Cursor::new(tokens);
            while let Some(part) = c.part() {
                let (x_part, y_part) = split_position(&components(part.tokens), x)?;
                across.push(x_part);
                down.push(y_part);
            }
            (!across.is_empty())
                .then(|| targets.into_iter().zip([Some(with_commas(across)), Some(with_commas(down))]).collect())
        }
        "background" => background(targets, tokens, x),
        // Its size and its place are not known here, so only the pictures count, and how they are put together.
        "mask" => {
            let (mut images, mut ways) = (Vec::new(), Vec::new());
            let mut c = Cursor::new(tokens);
            while let Some(part) = c.part() {
                let words = components(part.tokens);
                let pick = |target: &Target, usual| words.iter().find(|word| is_valid(target, word, x)).map_or(ident(usual), |word| word.to_vec());
                images.push(pick(&targets[0], "none"));
                ways.push(pick(&targets[1], "add"));
            }
            (!images.is_empty()).then(|| targets.into_iter().zip([Some(with_commas(images)), Some(with_commas(ways))]).collect())
        }
        // Nothing moves here, so only the names count, and whether it goes on for ever.
        "animation" => Some(vec![(targets.into_iter().next()?, Some(tokens.to_vec()))]),
        "white-space" => {
            let whole = [
                ("normal", "collapse", "wrap"),
                ("pre", "preserve", "nowrap"),
                ("nowrap", "collapse", "nowrap"),
                ("pre-wrap", "preserve", "wrap"),
                ("pre-line", "preserve-breaks", "wrap"),
            ];
            if let [word] = words[..]
                && let Some((_, collapse, wrap)) = whole.iter().find(|(name, ..)| is_word(word, name))
            {
                return Some(targets.into_iter().zip([Some(ident(collapse)), Some(ident(wrap))]).collect());
            }
            any_order(&targets, tokens, x)
        }
        "text-wrap" => any_order(&targets, tokens, x),
        "flex" => flex(targets, &words, x),
        "font" => font(targets, tokens, x),
        "grid-template" => grid_template(targets, tokens, x),
        "grid" => grid(targets, tokens, x),
        _ => None,
    }
}

fn four<'a>(words: &[&'a [Token]]) -> Option<[&'a [Token]; 4]> {
    let pick = match words.len() {
        1 => [0, 0, 0, 0],
        2 => [0, 1, 0, 1],
        3 => [0, 1, 2, 1],
        4 => [0, 1, 2, 3],
        _ => return None,
    };
    Some(pick.map(|i| words[i]))
}

fn is_name(line: &[Token]) -> bool {
    matches!(line, [Token::Ident(name)] if !name.eq_ignore_ascii_case("auto"))
}

/// One value for two properties, or one for each. The two lines of a grid have a slash between them.
fn two(targets: Vec<Target>, tokens: &[Token], words: &[&[Token]], short: &str, x: &Context) -> Option<Parts> {
    let (first, second) = if short.starts_with("grid") {
        let (first, second) = at_slash(tokens)?;
        let first = join(&components(first));
        let second = second.map(|line| join(&components(line)));
        let usual = if is_name(&first) { first.clone() } else { ident("auto") };
        (first, second.unwrap_or(usual))
    } else if short.starts_with("place") || short == "contain-intrinsic-size" {
        // Each may have two words, so the first cut that both take is the one.
        if is_valid(&targets[0], tokens, x) && is_valid(&targets[1], tokens, x) {
            (tokens.to_vec(), tokens.to_vec())
        } else {
            let cut = (1..words.len()).find(|at| {
                is_valid(&targets[0], &join(&words[..*at]), x) && is_valid(&targets[1], &join(&words[*at..]), x)
            });
            match cut {
                Some(at) => (join(&words[..at]), join(&words[at..])),
                // A baseline has no meaning along the line, where it is the start.
                None if short == "place-content" && is_valid(&targets[0], tokens, x) => {
                    (tokens.to_vec(), ident("start"))
                }
                None => return None,
            }
        }
    } else {
        match words {
            [one] => (one.to_vec(), one.to_vec()),
            [one, other] => (one.to_vec(), other.to_vec()),
            _ => return None,
        }
    };
    let fits = is_valid(&targets[0], &first, x) && is_valid(&targets[1], &second, x);
    fits.then(|| targets.into_iter().zip([Some(first), Some(second)]).collect())
}

fn with_commas(parts: Vec<Vec<Token>>) -> Vec<Token> {
    parts.join(&Token::Comma)
}

/// The place across and the place down, from one to four words in many orders.
fn split_position(words: &[&[Token]], x: &Context) -> Option<(Vec<Token>, Vec<Token>)> {
    let is_x = |word: &[Token]| is_word(word, "left") || is_word(word, "right");
    let is_y = |word: &[Token]| is_word(word, "top") || is_word(word, "bottom");
    let is_center = |word: &[Token]| is_word(word, "center");
    let is_length = |word: &[Token]| x.length(&mut Cursor::new(word)).is_some() && !is_x(word) && !is_y(word);
    let center = || ident("center");
    match *words {
        [a] if is_y(a) => Some((center(), a.to_vec())),
        [a] if is_x(a) || is_center(a) || is_length(a) => Some((a.to_vec(), center())),
        [a, b] => {
            let fits = |a: &[Token], b: &[Token]| {
                (is_x(a) || is_center(a) || is_length(a)) && (is_y(b) || is_center(b) || is_length(b))
            };
            if fits(a, b) {
                return Some((a.to_vec(), b.to_vec()));
            }
            (fits(b, a) && !is_length(a) && !is_length(b)).then(|| (b.to_vec(), a.to_vec()))
        }
        [_, _, _] | [_, _, _, _] => {
            // Each side may have an offset behind it.
            let mut sides: Vec<Vec<&[Token]>> = Vec::new();
            for word in words {
                if is_length(word) {
                    let side = sides.last_mut().filter(|side| side.len() == 1 && !is_center(side[0]))?;
                    side.push(word);
                } else if is_x(word) || is_y(word) || is_center(word) {
                    sides.push(vec![word]);
                } else {
                    return None;
                }
            }
            let [a, b] = &sides[..] else { return None };
            let is_turned = is_y(a[0]) || is_x(b[0]);
            let (across, down) = if is_turned { (b, a) } else { (a, b) };
            (!is_y(across[0]) && !is_x(down[0])).then(|| (join(across), join(down)))
        }
        _ => None,
    }
}

fn background(targets: Vec<Target>, tokens: &[Token], x: &Context) -> Option<Parts> {
    let usual = ["none", "", "", "auto", "repeat", "scroll", "padding-box", "border-box"];
    let mut lists: Vec<Vec<Vec<Token>>> = vec![Vec::new(); 8];
    let mut color = None;
    let mut c = Cursor::new(tokens);
    let mut is_last = false;
    while let Some(part) = c.part() {
        if is_last {
            return None;
        }
        let words = components(part.tokens);
        let (mut found, mut at): (Vec<Option<Vec<Token>>>, usize) = (vec![None; 8], 0);
        let try_run = |slot: usize, at: usize, n: usize| {
            let run = join(words.get(at..at + n)?);
            is_valid(&targets[slot], &run, x).then_some(run)
        };
        while at < words.len() {
            if found[0].is_none()
                && let Some(run) = try_run(0, at, 1)
            {
                found[0] = Some(run);
                at += 1;
            } else if let Some(n) = [2, 1].into_iter().find(|n| found[4].is_none() && try_run(4, at, *n).is_some()) {
                found[4] = try_run(4, at, n);
                at += n;
            } else if found[5].is_none()
                && let Some(run) = try_run(5, at, 1)
            {
                found[5] = Some(run);
                at += 1;
            } else if found[6].is_none()
                && let Some(run) = try_run(6, at, 1)
            {
                // One box is for both, and a second one is for the clip.
                found[7] = Some(run.clone());
                found[6] = Some(run);
                at += 1;
            } else if (found[7].is_none() || found[7] == found[6])
                && let Some(run) = try_run(7, at, 1)
            {
                found[7] = Some(run);
                at += 1;
            } else if found[1].is_none()
                && let Some((n, (across, down))) =
                    (1..=4).rev().find_map(|n| Some((n, split_position(words.get(at..at + n)?, x)?)))
            {
                (found[1], found[2]) = (Some(across), Some(down));
                at += n;
                if words.get(at).is_some_and(|word| **word == [Token::Delim('/')]) {
                    let n = [2, 1].into_iter().find(|n| try_run(3, at + 1, *n).is_some())?;
                    found[3] = try_run(3, at + 1, n);
                    at += 1 + n;
                }
            } else if color.is_none() && try_run(8, at, 1).is_some() {
                color = try_run(8, at, 1);
                is_last = true;
                at += 1;
            } else {
                return None;
            }
        }
        if words.is_empty() {
            return None;
        }
        for (slot, value) in found.into_iter().enumerate() {
            lists[slot].push(value.unwrap_or_else(|| {
                if usual[slot].is_empty() { vec![Token::Percent(0.0)] } else { ident(usual[slot]) }
            }));
        }
    }
    if lists[0].is_empty() {
        return None;
    }
    let mut values: Vec<Option<Vec<Token>>> = lists.into_iter().map(|list| Some(with_commas(list))).collect();
    values.push(color);
    Some(targets.into_iter().zip(values).collect())
}

fn flex(targets: Vec<Target>, words: &[&[Token]], x: &Context) -> Option<Parts> {
    let number = |value: f64| vec![Token::Number(super::syntax::Number { value, is_integer: true, has_sign: false })];
    let give = |grow: Vec<Token>, shrink: Vec<Token>, basis: Vec<Token>| Some([grow, shrink, basis].map(Some));
    let values = match words {
        [word] if is_word(word, "none") => give(number(0.0), number(0.0), ident("auto")),
        _ => {
            let is_number = |word: &[Token]| is_valid(&targets[0], word, x);
            let (mut numbers, mut basis, mut was_number): (Vec<&[Token]>, Option<&[Token]>, bool) =
                (Vec::new(), None, false);
            for &word in words {
                // The two numbers stand side by side.
                if is_number(word) && numbers.len() < 2 && (numbers.is_empty() || was_number) {
                    numbers.push(word);
                    was_number = true;
                } else if basis.is_none() && is_valid(&targets[2], word, x) {
                    (basis, was_number) = (Some(word), false);
                } else {
                    return None;
                }
            }
            if words.is_empty() {
                return None;
            }
            let grow = numbers.first().map_or(number(1.0), |word| word.to_vec());
            let shrink = numbers.get(1).map_or(number(1.0), |word| word.to_vec());
            give(grow, shrink, basis.map_or(vec![Token::Percent(0.0)], |word| word.to_vec()))
        }
    }?;
    Some(targets.into_iter().zip(values).collect())
}

fn font(targets: Vec<Target>, tokens: &[Token], x: &Context) -> Option<Parts> {
    let mut c = Cursor::new(tokens);
    let mut values: Vec<Option<Vec<Token>>> = vec![None; targets.len()];
    if ["caption", "icon", "menu", "message-box", "small-caption", "status-bar"].iter().any(|word| c.keyword(word)) {
        c.is_done().then_some(())?;
        // What Chromium answers on a Mac without a window.
        values[6] = Some(ident("Arial"));
        return Some(targets.into_iter().zip(values).collect());
    }
    // Style, small capitals, weight and width in any order, and each may say that it is normal.
    let mut normals = 0;
    for _ in 0..5 {
        if c.keyword("normal") {
            normals += 1;
            continue;
        }
        let before = c;
        let word = c.component()?;
        // Only the style has two words: oblique and its angle.
        let mut with_angle = c;
        if is_word(word, "oblique")
            && let Some(angle) = with_angle.component()
            && let run = join(&[word, angle])
            && is_valid(&targets[0], &run, x)
        {
            values[0] = Some(run);
            c = with_angle;
            continue;
        }
        let is_width = |i: usize| i != 3 || matches!(word, [Token::Ident(_)]);
        let is_caps = |i: usize| i != 1 || is_word(word, "small-caps");
        match (0..4).find(|&i| values[i].is_none() && is_width(i) && is_caps(i) && is_valid(&targets[i], word, x)) {
            Some(slot) => values[slot] = Some(word.to_vec()),
            None => {
                c = before;
                break;
            }
        }
    }
    let count = values[..4].iter().flatten().count();
    let size = c.component()?.to_vec();
    if count + normals > 4 || !is_valid(&targets[4], &size, x) {
        return None;
    }
    values[4] = Some(size);
    if c.eat(&Token::Delim('/')) {
        let height = c.component()?.to_vec();
        is_valid(&targets[5], &height, x).then_some(())?;
        values[5] = Some(height);
    }
    c.space();
    is_valid(&targets[6], c.tokens, x).then_some(())?;
    values[6] = Some(c.tokens.to_vec());
    Some(targets.into_iter().zip(values).collect())
}

fn grid_template(targets: Vec<Target>, tokens: &[Token], x: &Context) -> Option<Parts> {
    let give = |values: [Option<Vec<Token>>; 3]| Some(targets.iter().cloned().zip(values).collect::<Parts>());
    if is_word(tokens, "none") {
        return give([None, None, None]);
    }
    let (rows, columns) = at_slash(tokens)?;
    let columns = match columns {
        Some(columns) => {
            let columns = join(&components(columns));
            is_valid(&targets[1], &columns, x).then_some(())?;
            Some(columns)
        }
        None => None,
    };
    let words = components(rows);
    if !words.iter().any(|word| matches!(word, [Token::Text(_)])) {
        let rows = join(&words);
        return if columns.is_some() && is_valid(&targets[0], &rows, x) {
            give([Some(rows), columns, None])
        } else {
            None
        };
    }
    // Each row has its areas as text, then its size, and names of lines before and after.
    let (mut areas, mut sizes, mut names): (Vec<&[Token]>, Vec<Vec<Token>>, Vec<Token>) =
        (Vec::new(), Vec::new(), Vec::new());
    let mut needs_size = false;
    let close_names = |names: &mut Vec<Token>, sizes: &mut Vec<Vec<Token>>| {
        if !names.is_empty() {
            let mut all = vec![Token::Open('[')];
            all.append(names);
            all.push(Token::Close(']'));
            sizes.push(all);
        }
    };
    for word in &words {
        match word {
            [Token::Text(_)] => {
                if needs_size {
                    sizes.push(ident("auto"));
                }
                close_names(&mut names, &mut sizes);
                areas.push(word);
                needs_size = true;
            }
            [Token::Open('['), inside @ .., Token::Close(']')] => {
                if needs_size {
                    sizes.push(ident("auto"));
                    needs_size = false;
                }
                names.extend(names.last().map(|_| Token::Space));
                names.extend(inside.iter().cloned());
            }
            size if needs_size => {
                sizes.push(size.to_vec());
                needs_size = false;
            }
            _ => return None,
        }
    }
    if needs_size {
        sizes.push(ident("auto"));
    }
    close_names(&mut names, &mut sizes);
    let rows = sizes.join(&Token::Space);
    let areas = join(&areas);
    let has_repeat = |tokens: &[Token]| {
        tokens.iter().any(|token| matches!(token, Token::Function(name) if name.eq_ignore_ascii_case("repeat")))
    };
    let fits = is_valid(&targets[2], &areas, x)
        && is_valid(&targets[0], &rows, x)
        && !has_repeat(&rows)
        && !columns.as_deref().is_some_and(has_repeat);
    if fits { give([Some(rows), columns, Some(areas)]) } else { None }
}

fn grid(targets: Vec<Target>, tokens: &[Token], x: &Context) -> Option<Parts> {
    if let Some(mut out) = grid_template(targets[..3].to_vec(), tokens, x) {
        out.extend(targets[3..].iter().map(|target| (target.clone(), None)));
        return Some(out);
    }
    let (rows, columns) = at_slash(tokens)?;
    let (rows, columns) = (components(rows), components(columns?));
    let is_flow = |words: &[&[Token]]| words.iter().any(|word| is_word(word, "auto-flow"));
    let (is_row, flow, fixed) = match (is_flow(&rows), is_flow(&columns)) {
        (true, false) => (true, &rows, join(&columns)),
        (false, true) => (false, &columns, join(&rows)),
        _ => return None,
    };
    let is_dense = flow.iter().take(2).any(|word| is_word(word, "dense"));
    let sizes: Vec<&[Token]> =
        flow.iter().filter(|word| !is_word(word, "auto-flow") && !is_word(word, "dense")).copied().collect();
    let has_right_start = flow.len() - sizes.len() == 1 + is_dense as usize
        && !flow.iter().take(1 + is_dense as usize).any(|word| sizes.contains(word));
    let sizes = (!sizes.is_empty()).then(|| join(&sizes));
    // Rows, columns, areas, flow, automatic rows, automatic columns.
    let (fixed_slot, size_slot) = if is_row { (1, 4) } else { (0, 5) };
    let fits = has_right_start
        && is_valid(&targets[fixed_slot], &fixed, x)
        && sizes.as_ref().is_none_or(|sizes| is_valid(&targets[size_slot], sizes, x));
    fits.then_some(())?;
    let mut values: [Option<Vec<Token>>; 6] = Default::default();
    values[fixed_slot] = Some(fixed);
    values[size_slot] = sizes;
    let way = if is_row { "row" } else { "column" };
    values[3] = Some(if is_dense { join(&[&ident(way), &ident("dense")]) } else { ident(way) });
    Some(targets.into_iter().zip(values).collect())
}
