//! Numbers, lengths, sums that wait for a percentage, and colours: read from tokens, and printed as Chromium prints them.

use super::font::{Fonts, Metrics};
use super::properties::{Font, LineHeight};
use super::syntax::{Cursor, Token, write_number};
use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;

/// What the meaning of a value depends on.
pub struct Context<'a> {
    pub fonts: &'a Fonts,
    /// The font that em, ex and lh speak of: the element's own, or the parent's for the font itself.
    pub font: &'a Font,
    pub root: &'a Font,
    pub is_vertical: bool,
    pub view: (f64, f64),
    /// Plain numbers are lengths and hex colours need no #, in the properties that quirks mode names.
    pub quirks: bool,
    pub is_dark: bool,
    /// The colour of the element, for what cannot wait for it.
    pub color: Color,
    /// The parts of the colour that a relative one starts from, by name.
    pub parts: &'a [(&'a str, f64)],
    /// Set when a value was read that depends on the element, so that no other element may share its style.
    pub is_own: Cell<bool>,
    pub attrs: &'a dyn Fn(&str) -> Option<String>,
}

/// Chromium holds no longer length.
const LONGEST: f64 = 33_554_428.0;

/// A length that may hold a share of a basis which only layout knows.
#[derive(Clone, Debug, PartialEq)]
pub enum Length {
    Px(f32),
    /// 50.0 is half of the basis.
    Percent(f32),
    Calc(Rc<Calc>),
}

/// A sum of pixels and percent, or a function around such sums that needs the basis.
#[derive(Clone, Debug, PartialEq)]
pub enum Calc {
    Sum { px: f64, percent: Option<f64> },
    Add(Vec<Calc>),
    Scale(f64, Box<Calc>),
    Call(Op, Vec<Calc>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Min,
    Max,
    Clamp,
    Round,
    RoundUp,
    RoundDown,
    RoundToZero,
    Mod,
    Rem,
    Abs,
    Hypot,
}

/// Lengths hold whole numbers of 1/64 pixels from here on. What falls between two is cut off towards zero, as in Chromium.
pub fn snap(value: f64) -> f32 {
    ((value * 64.0).trunc() / 64.0) as f32
}

impl Length {
    pub const ZERO: Length = Length::Px(0.0);

    /// The length in pixels, snapped, for the size that percentages are of.
    pub fn resolve(&self, basis: f32) -> f32 {
        snap(self.exact(basis))
    }

    /// The same without the cut, for transforms.
    pub fn exact(&self, basis: f32) -> f64 {
        match self {
            Length::Px(px) => *px as f64,
            Length::Percent(percent) => *percent as f64 * basis as f64 / 100.0,
            // A sum is worked out in single precision, which can cost it the last 1/64.
            Length::Calc(calc) => match **calc {
                Calc::Sum { px, percent: Some(percent) } => (percent as f32 / 100.0 * basis + px as f32) as f64,
                _ => finite(calc.resolve(basis as f64)),
            },
        }
    }

    fn from_calc(calc: Calc, is_positive: bool) -> Length {
        let least = if is_positive { 0.0 } else { -LONGEST };
        match calc {
            Calc::Sum { px, percent: None } => Length::Px(finite(px).max(least) as f32),
            Calc::Sum { px: 0.0, percent: Some(percent) } => Length::Percent(finite(percent).max(least) as f32),
            calc => Length::Calc(Rc::new(calc)),
        }
    }

    pub fn print(&self, out: &mut String) {
        match self {
            Length::Px(px) => print_px(out, *px),
            Length::Percent(percent) => print_percent(out, *percent),
            Length::Calc(calc) => {
                let is_function = matches!(**calc, Calc::Call(..));
                out.push_str(if is_function { "" } else { "calc(" });
                calc.print(out);
                out.push_str(if is_function { "" } else { ")" });
            }
        }
    }
}

fn finite(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value.clamp(-LONGEST, LONGEST) }
}

pub fn print_number(out: &mut String, value: f64) {
    let _ = write_number(out, value);
}

pub fn print_px(out: &mut String, px: f32) {
    print_number(out, px as f64);
    out.push_str("px");
}

pub fn print_percent(out: &mut String, percent: f32) {
    print_number(out, percent as f64);
    out.push('%');
}

impl Calc {
    fn is_sum(&self) -> bool {
        matches!(self, Calc::Sum { percent: None, .. })
    }

    fn resolve(&self, basis: f64) -> f64 {
        match self {
            Calc::Sum { px, percent } => px + percent.unwrap_or(0.0) / 100.0 * basis,
            Calc::Add(parts) => parts.iter().map(|part| part.resolve(basis)).sum(),
            Calc::Scale(factor, part) => factor * part.resolve(basis),
            Calc::Call(op, args) => op.apply(&args.iter().map(|arg| arg.resolve(basis)).collect::<Vec<_>>()),
        }
    }

    fn scale(self, factor: f64) -> Calc {
        match self {
            Calc::Sum { px, percent } => Calc::Sum { px: px * factor, percent: percent.map(|p| p * factor) },
            Calc::Add(parts) => Calc::Add(parts.into_iter().map(|part| part.scale(factor)).collect()),
            Calc::Scale(old, part) => Calc::Scale(old * factor, part),
            call if factor == 1.0 => call,
            call => Calc::Scale(factor, Box::new(call)),
        }
    }

    fn add(self, other: Calc) -> Calc {
        if let (Calc::Sum { px: a, percent: p }, Calc::Sum { px: b, percent: q }) = (&self, &other) {
            let percent = if p.is_some() || q.is_some() { Some(p.unwrap_or(0.0) + q.unwrap_or(0.0)) } else { None };
            return Calc::Sum { px: a + b, percent };
        }
        let list = |calc| if let Calc::Add(parts) = calc { parts } else { vec![calc] };
        let (mut sum, mut rest) = (None::<Calc>, Vec::new());
        for part in list(self).into_iter().chain(list(other)) {
            match part {
                Calc::Sum { .. } => sum = Some(sum.map_or(part.clone(), |sum| sum.add(part))),
                part => rest.push(part),
            }
        }
        Calc::Add(sum.into_iter().chain(rest).collect())
    }

    fn print(&self, out: &mut String) {
        match self {
            Calc::Sum { px, percent } => {
                if let Some(percent) = percent {
                    print_percent(out, *percent as f32);
                    if *px == 0.0 {
                        return;
                    }
                    out.push_str(if *px < 0.0 { " - " } else { " + " });
                    return print_px(out, px.abs() as f32);
                }
                print_px(out, *px as f32);
            }
            Calc::Add(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    match part {
                        Calc::Scale(factor, inside) if i > 0 && *factor < 0.0 => {
                            out.push_str(" - ");
                            (**inside).clone().scale(-factor).print(out);
                        }
                        part => {
                            out.push_str(if i > 0 { " + " } else { "" });
                            part.print(out);
                        }
                    }
                }
            }
            Calc::Scale(factor, part) => {
                print_number(out, *factor);
                out.push_str(" * ");
                part.print(out);
            }
            Calc::Call(op, args) => {
                out.push_str(match op {
                    Op::Min => "min(",
                    Op::Max => "max(",
                    Op::Clamp => "clamp(",
                    Op::Round => "round(",
                    Op::RoundUp => "round(up, ",
                    Op::RoundDown => "round(down, ",
                    Op::RoundToZero => "round(to-zero, ",
                    Op::Mod => "mod(",
                    Op::Rem => "rem(",
                    Op::Abs => "abs(",
                    Op::Hypot => "hypot(",
                });
                for (i, arg) in args.iter().enumerate() {
                    out.push_str(if i > 0 { ", " } else { "" });
                    arg.print(out);
                }
                out.push(')');
            }
        }
    }
}

impl Op {
    fn apply(self, args: &[f64]) -> f64 {
        let (a, b) = (args[0], args.get(1).copied().unwrap_or(1.0));
        if args.iter().any(|arg| arg.is_nan()) {
            return f64::NAN;
        }
        match self {
            Op::Min => args.iter().copied().fold(f64::INFINITY, f64::min),
            Op::Max => args.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            Op::Clamp => a.max(b.min(args[2])),
            Op::Round => (a / b + 0.5).floor() * b,
            Op::RoundUp => (a / b).ceil() * b,
            Op::RoundDown => (a / b).floor() * b,
            Op::RoundToZero => (a / b).trunc() * b,
            Op::Mod => a - b * (a / b).floor(),
            Op::Rem => a % b,
            Op::Abs => a.abs(),
            Op::Hypot => args.iter().map(|arg| arg * arg).sum::<f64>().sqrt(),
        }
    }
}

/// How often length, angle, time, resolution and percent stand in a product. All zero is a plain number.
type Units = [i8; 5];
const NUMBER: Units = [0; 5];
const LENGTH: Units = [1, 0, 0, 0, 0];
const ANGLE: Units = [0, 1, 0, 0, 0];
const TIME: Units = [0, 0, 1, 0, 0];
const RESOLUTION: Units = [0, 0, 0, 1, 0];
const PERCENT: Units = [0, 0, 0, 0, 1];

/// What a percentage is inside a math function.
#[derive(Clone, Copy, PartialEq)]
enum Percent {
    Alone,
    OfLength,
}

struct Term {
    calc: Calc,
    units: Units,
}

impl Term {
    fn plain(value: f64, units: Units) -> Term {
        Term { calc: Calc::Sum { px: value, percent: None }, units }
    }

    /// The value, if no percentage of an unknown length is in it.
    fn value(&self) -> Option<f64> {
        match self.calc {
            Calc::Sum { px, percent: None } => Some(px),
            _ => None,
        }
    }
}

/// Deep enough for any page, and shallow enough for the stack.
const DEEPEST: usize = 64;

struct Math<'a, 'b> {
    context: &'a Context<'b>,
    percent: Percent,
    depth: usize,
}

impl Math<'_, '_> {
    fn sum(&mut self, c: &mut Cursor) -> Option<Term> {
        let mut left = self.product(c)?;
        loop {
            let has_space = c.space();
            let sign = match c.tokens.first() {
                Some(Token::Delim('+')) => 1.0,
                Some(Token::Delim('-')) => -1.0,
                _ => return Some(left),
            };
            c.next();
            if !has_space || !c.space() {
                return None;
            }
            let right = self.product(c)?;
            if left.units != right.units {
                return None;
            }
            left.calc = left.calc.add(right.calc.scale(sign));
        }
    }

    fn product(&mut self, c: &mut Cursor) -> Option<Term> {
        let mut left = self.value(c)?;
        loop {
            // The space before a sign counts, so looking for a mark must not eat it.
            if c.attempt(|c| c.eat(&Token::Delim('*')).then_some(())).is_some() {
                let right = self.value(c)?;
                let units = std::array::from_fn(|i| left.units[i] + right.units[i]);
                left = match (left.value(), right.value()) {
                    (_, Some(factor)) => Term { calc: left.calc.scale(factor), units },
                    (Some(factor), _) => Term { calc: right.calc.scale(factor), units },
                    _ => return None,
                };
            } else if c.attempt(|c| c.eat(&Token::Delim('/')).then_some(())).is_some() {
                let right = self.value(c)?;
                let units = std::array::from_fn(|i| left.units[i] - right.units[i]);
                left = Term { calc: left.calc.scale(1.0 / right.value()?), units };
            } else {
                return Some(left);
            }
        }
    }

    fn value(&mut self, c: &mut Cursor) -> Option<Term> {
        match c.peek()? {
            Token::Number(number) => {
                c.next();
                Some(Term::plain(number.value, NUMBER))
            }
            Token::Percent(value) => {
                c.next();
                Some(match self.percent {
                    Percent::Alone => Term::plain(*value, PERCENT),
                    Percent::OfLength => Term { calc: Calc::Sum { px: 0.0, percent: Some(*value) }, units: LENGTH },
                })
            }
            Token::Dimension(number, unit) => {
                c.next();
                let (factor, units) = self.context.unit(unit)?;
                Some(Term::plain(number.value * factor, units))
            }
            Token::Ident(name) => {
                c.next();
                let name = name.to_ascii_lowercase();
                let part = self.context.parts.iter().find(|(part, _)| *part == name).map(|(_, value)| *value);
                let value = part.or(match name.as_str() {
                    "e" => Some(std::f64::consts::E),
                    "pi" => Some(std::f64::consts::PI),
                    "infinity" => Some(f64::INFINITY),
                    "-infinity" => Some(f64::NEG_INFINITY),
                    "nan" => Some(f64::NAN),
                    _ => None,
                })?;
                Some(Term::plain(value, NUMBER))
            }
            Token::Function(_) | Token::Open('(') => {
                let (name, inside) = c.block()?;
                self.function(&name.to_ascii_lowercase(), inside)
            }
            _ => None,
        }
    }

    fn function(&mut self, name: &str, mut c: Cursor) -> Option<Term> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let term = self.call(name, &mut c).filter(|_| c.is_done());
        self.depth -= 1;
        term
    }

    fn call(&mut self, name: &str, c: &mut Cursor) -> Option<Term> {
        if matches!(name, "" | "calc" | "-webkit-calc") {
            return self.sum(c);
        }
        let mut op = match name {
            "min" => Some(Op::Min),
            "max" => Some(Op::Max),
            "clamp" => Some(Op::Clamp),
            "round" => Some(Op::Round),
            "mod" => Some(Op::Mod),
            "rem" => Some(Op::Rem),
            "abs" => Some(Op::Abs),
            "hypot" => Some(Op::Hypot),
            _ => None,
        };
        if op == Some(Op::Round) {
            let ways =
                [("nearest", Op::Round), ("up", Op::RoundUp), ("down", Op::RoundDown), ("to-zero", Op::RoundToZero)];
            if let Some((_, way)) = ways.iter().find(|(word, _)| c.keyword(word)) {
                op = Some(*way);
                c.eat(&Token::Comma).then_some(())?;
            }
        }
        let is_clamp = op == Some(Op::Clamp);
        // "none" takes one end off a clamp.
        let mut args = c.list(|c| if is_clamp && c.keyword("none") { Some(None) } else { self.sum(c).map(Some) })?;
        if is_clamp && args.len() == 3 && args.iter().any(Option::is_none) {
            let (high, value, low) = (args.pop()?, args.pop()??, args.pop()?);
            let mut term = value;
            for (end, op) in [(high, Op::Min), (low, Op::Max)] {
                term = if let Some(end) = end { join(op, vec![term, end])? } else { term };
            }
            return Some(term);
        }
        let args: Vec<Term> = args.into_iter().collect::<Option<_>>()?;
        let count = args.len();
        if let Some(op) = op {
            let fits = match op {
                Op::Min | Op::Max | Op::Hypot => true,
                Op::Clamp => count == 3,
                Op::Abs => count == 1,
                Op::Mod | Op::Rem => count == 2,
                _ => count == 2 || (count == 1 && args[0].units == NUMBER),
            };
            return if fits { join(op, args) } else { None };
        }
        let values = args.iter().map(Term::value).collect::<Option<Vec<f64>>>()?;
        let is_plain = args.iter().all(|arg| arg.units == NUMBER);
        let degrees = |x: f64| Some(Term::plain(x.to_degrees(), ANGLE));
        let number = |x: f64| Some(Term::plain(x, NUMBER));
        // An angle is held in degrees, and a plain number is in radians.
        let radians = if args[0].units == ANGLE { values[0].to_radians() } else { values[0] };
        let is_angle = args[0].units == ANGLE || is_plain;
        match (name, &values[..]) {
            ("sin", [_]) if is_angle => number(radians.sin()),
            ("cos", [_]) if is_angle => number(radians.cos()),
            ("tan", [_]) if is_angle => number(radians.tan()),
            ("asin", [x]) if is_plain => degrees(x.asin()),
            ("acos", [x]) if is_plain => degrees(x.acos()),
            ("atan", [x]) if is_plain => degrees(x.atan()),
            ("atan2", [y, x]) if args[0].units == args[1].units => degrees(y.atan2(*x)),
            ("pow", [x, y]) if is_plain => number(x.powf(*y)),
            ("sqrt", [x]) if is_plain => number(x.sqrt()),
            ("exp", [x]) if is_plain => number(x.exp()),
            ("log", [x]) if is_plain => number(x.ln()),
            ("log", [x, base]) if is_plain => number(x.ln() / base.ln()),
            ("sign", [x]) => number(if *x == 0.0 || x.is_nan() { *x } else { x.signum() }),
            _ => None,
        }
    }
}

fn join(op: Op, args: Vec<Term>) -> Option<Term> {
    let units = args[0].units;
    if args.iter().any(|arg| arg.units != units) {
        return None;
    }
    let calcs: Vec<Calc> = args.into_iter().map(|arg| arg.calc).collect();
    let calc = if calcs.iter().all(Calc::is_sum) {
        Calc::Sum { px: op.apply(&calcs.iter().map(|calc| calc.resolve(0.0)).collect::<Vec<_>>()), percent: None }
    } else {
        Calc::Call(op, calcs)
    };
    Some(Term { calc, units })
}

fn is_math(token: &Token) -> bool {
    const NAMES: &str = " calc -webkit-calc min max clamp round mod rem abs hypot sin cos tan asin acos atan atan2 pow sqrt exp log sign ";
    matches!(token, Token::Function(name) if NAMES.contains(&format!(" {} ", name.to_ascii_lowercase())))
}

impl Context<'_> {
    pub fn metrics(&self, font: &Font) -> Metrics {
        self.fonts.metrics(font)
    }

    pub fn line_height(&self, font: &Font) -> f64 {
        match font.line_height {
            LineHeight::Normal => self.metrics(font).line() as f64,
            LineHeight::Number(factor) => factor as f64 * font.drawn_size() as f64,
            LineHeight::Px(px) => px as f64,
        }
    }

    /// How many pixels, degrees, seconds or dots per pixel one of this unit is.
    fn unit(&self, unit: &str) -> Option<(f64, Units)> {
        let mut small = [0; 8];
        let small = small.get_mut(..unit.len())?;
        small.copy_from_slice(unit.as_bytes());
        small.make_ascii_lowercase();
        let em = |font: &Font| font.font_size as f64;
        let of = |font: &Font, part: fn(&Metrics) -> f64| part(&self.metrics(font));
        let (width, height) = (self.view.0 / 100.0, self.view.1 / 100.0);
        let pixels = match &small[..] {
            b"px" => 1.0,
            b"em" => em(self.font),
            b"rem" => em(self.root),
            b"ex" => of(self.font, |m| m.x_height),
            b"rex" => of(self.root, |m| m.x_height),
            b"ch" => of(self.font, |m| m.zero_width),
            b"rch" => of(self.root, |m| m.zero_width),
            b"cap" => of(self.font, |m| m.cap_height),
            b"rcap" => of(self.root, |m| m.cap_height),
            b"ic" => em(self.font),
            b"ric" => em(self.root),
            b"lh" => self.line_height(self.font),
            b"rlh" => self.line_height(self.root),
            b"in" => 96.0,
            b"cm" => 96.0 / 2.54,
            b"mm" => 96.0 / 25.4,
            b"q" => 96.0 / 101.6,
            b"pt" => 96.0 / 72.0,
            b"pc" => 16.0,
            b"deg" => return Some((1.0, ANGLE)),
            b"grad" => return Some((0.9, ANGLE)),
            b"rad" => return Some((180.0 / std::f64::consts::PI, ANGLE)),
            b"turn" => return Some((360.0, ANGLE)),
            b"s" => return Some((1.0, TIME)),
            b"ms" => return Some((0.001, TIME)),
            b"dppx" | b"x" => return Some((1.0, RESOLUTION)),
            b"dpi" => return Some((1.0 / 96.0, RESOLUTION)),
            b"dpcm" => return Some((2.54 / 96.0, RESOLUTION)),
            // Small, large and dynamic viewports are one here, and without containers so are the units of a container.
            [b's' | b'l' | b'd', rest @ ..] | [b'c', b'q', rest @ ..] | rest => {
                let is_container = small.starts_with(b"cq");
                let rest = if is_container { rest } else { rest.strip_prefix(b"v")? };
                let (inline, block) = if self.is_vertical { (height, width) } else { (width, height) };
                match rest {
                    b"w" => width,
                    b"h" => height,
                    b"i" => inline,
                    b"b" => block,
                    b"min" => width.min(height),
                    b"max" => width.max(height),
                    _ => return None,
                }
            }
        };
        Some((pixels, LENGTH))
    }

    fn math(&self, c: &mut Cursor, percent: Percent) -> Option<Term> {
        c.attempt(|c| match c.peek()? {
            token @ Token::Function(_) if !is_math(token) => None,
            Token::Ident(_) if self.parts.is_empty() => None,
            Token::Open(_) => None,
            _ => Math { context: self, percent, depth: 0 }.value(c),
        })
    }

    fn plain(&self, c: &mut Cursor, units: Units) -> Option<f64> {
        c.attempt(|c| self.math(c, Percent::Alone).filter(|term| term.units == units)?.value())
    }

    pub fn number(&self, c: &mut Cursor) -> Option<f64> {
        self.plain(c, NUMBER).map(|value| if value.is_nan() { 0.0 } else { value })
    }

    /// A whole number. A math function is rounded to one.
    pub fn integer(&self, c: &mut Cursor) -> Option<i32> {
        match c.peek()? {
            Token::Number(number) if !number.is_integer => None,
            _ => self.number(c).map(|value| (value + 0.5).floor() as i32),
        }
    }

    pub fn percent(&self, c: &mut Cursor) -> Option<f64> {
        self.plain(c, PERCENT)
    }

    /// Where a number and a percentage mean the same: 0.5 and 50%.
    pub fn number_or_percent(&self, c: &mut Cursor) -> Option<f64> {
        self.number(c).or_else(|| self.percent(c).map(|percent| percent / 100.0))
    }

    /// In degrees. A plain 0 is an angle only in old places.
    pub fn angle(&self, c: &mut Cursor, with_zero: bool) -> Option<f64> {
        let zero = |c: &mut Cursor| c.attempt(|c| self.number(c).filter(|value| *value == 0.0 && with_zero));
        self.plain(c, ANGLE).or_else(|| zero(c))
    }

    pub fn resolution(&self, c: &mut Cursor) -> Option<f64> {
        self.plain(c, RESOLUTION)
    }

    fn unitless(&self, c: &mut Cursor) -> Option<f64> {
        match c.peek()? {
            Token::Number(number) if number.value == 0.0 || self.quirks => {
                c.next();
                Some(number.value)
            }
            _ => None,
        }
    }

    /// A length without a percentage, not snapped.
    pub fn px(&self, c: &mut Cursor) -> Option<f32> {
        let value = self.unitless(c).or_else(|| self.plain(c, LENGTH));
        value.map(|px| finite(px) as f32)
    }

    pub fn positive_px(&self, c: &mut Cursor) -> Option<f32> {
        self.positive(c, |c| self.px(c))
    }

    /// Refuses a negative value that is written out, and cuts one off that a function gives.
    pub fn positive(&self, c: &mut Cursor, read: impl FnOnce(&mut Cursor) -> Option<f32>) -> Option<f32> {
        let is_function = c.peek().is_some_and(is_math);
        c.attempt(read).filter(|value| *value >= 0.0 || is_function).map(|value| value.max(0.0))
    }

    pub fn length(&self, c: &mut Cursor) -> Option<Length> {
        self.length_or_percent(c, false)
    }

    pub fn positive_length(&self, c: &mut Cursor) -> Option<Length> {
        self.length_or_percent(c, true)
    }

    fn length_or_percent(&self, c: &mut Cursor, is_positive: bool) -> Option<Length> {
        if let Some(value) = self.unitless(c) {
            return (value >= 0.0 || !is_positive).then_some(Length::Px(value as f32));
        }
        let is_function = c.peek().is_some_and(is_math);
        let term = c.attempt(|c| self.math(c, Percent::OfLength).filter(|term| term.units == LENGTH))?;
        if let Calc::Sum { px, percent } = term.calc
            && (px < 0.0 || percent.is_some_and(|percent| percent < 0.0))
            && is_positive
            && !is_function
        {
            return None;
        }
        Some(Length::from_calc(term.calc, is_positive))
    }
}

// Colours.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Space {
    /// The old notations: whole numbers from 0 to 255.
    Rgb,
    Srgb,
    SrgbLinear,
    DisplayP3,
    DisplayP3Linear,
    A98,
    ProPhoto,
    Rec2020,
    XyzD50,
    XyzD65,
    Lab,
    Lch,
    Oklab,
    Oklch,
    Hsl,
    Hwb,
}

const SPACES: &[(&str, Space)] = &[
    ("srgb", Space::Srgb),
    ("srgb-linear", Space::SrgbLinear),
    ("display-p3", Space::DisplayP3),
    ("display-p3-linear", Space::DisplayP3Linear),
    ("a98-rgb", Space::A98),
    ("prophoto-rgb", Space::ProPhoto),
    ("rec2020", Space::Rec2020),
    ("xyz-d50", Space::XyzD50),
    ("xyz-d65", Space::XyzD65),
    ("xyz", Space::XyzD65),
    ("lab", Space::Lab),
    ("lch", Space::Lch),
    ("oklab", Space::Oklab),
    ("oklch", Space::Oklch),
    ("hsl", Space::Hsl),
    ("hwb", Space::Hwb),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub space: Space,
    pub parts: [f32; 3],
    pub alpha: f32,
    /// One bit for each part that was written as none, the fourth for the alpha.
    pub missing: u8,
}

/// A colour that may be the one of the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Current,
    Fixed(Color),
}

type Matrix = [[f64; 3]; 3];

fn times(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn inverse(m: &Matrix) -> Matrix {
    let minor = |r: usize, c: usize| {
        let (a, b, x, y) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[a][x] * m[b][y] - m[a][y] * m[b][x]
    };
    let determinant = (0..3).map(|c| m[0][c] * minor(0, c)).sum::<f64>();
    std::array::from_fn(|i| std::array::from_fn(|j| minor(j, i) / determinant))
}

// To XYZ with the white of D50. The first two are those of the colour profiles, rounded as there: measured colour mixes in
// Chromium agree with them to the sixth digit, and with the unrounded ones of CSS Color 4 only to the fourth.
const SRGB_XYZ: Matrix = [
    [0.436065674, 0.385147095, 0.143066406],
    [0.222488403, 0.716873169, 0.060607910],
    [0.013916016, 0.097076416, 0.714096069],
];
const P3_XYZ: Matrix =
    [[0.515102, 0.291965, 0.157153], [0.241182, 0.692236, 0.0665819], [-0.00104941, 0.0418818, 0.784378]];
const PROPHOTO_XYZ: Matrix = [
    [0.7977666449006423, 0.13518129740053308, 0.0313477341283922],
    [0.2880748288194013, 0.711835234241873, 0.00008993693872564],
    [0.0, 0.0, 0.8251046025104602],
];
// These two and what follows are from CSS Color 4, to XYZ with the white of D65.
const A98_XYZ: Matrix = [
    [0.5766690429101305, 0.1855582379065463, 0.1882286462349947],
    [0.29734497525053605, 0.6273635662554661, 0.07529145849399788],
    [0.02703136138641234, 0.07068885253582723, 0.9913375368376388],
];
const REC2020_XYZ: Matrix = [
    [0.6369580483012914, 0.14461690358620832, 0.1688809751641721],
    [0.2627002120112671, 0.6779980715188708, 0.05930171646986196],
    [0.0, 0.028072693049087428, 1.060985057710791],
];
const D65_D50: Matrix = [
    [1.0478572906139, 0.0229074517570, -0.0501622841279],
    [0.0295704931362, 0.9904754998817, -0.0170614922266],
    [-0.0092404544730, 0.0150529681220, 0.7519708445480],
];
const XYZ_LMS: Matrix = [
    [0.819022437996703, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];
const LMS_OKLAB: Matrix = [
    [0.210454268309314, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.42859224204858, 0.450593709617411],
    [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
];
/// The white that Chromium's lab() is measured against.
const WHITE: [f64; 3] = [0.9642, 1.0, 0.8251];

fn curve(space: Space, value: f64, to_linear: bool) -> f64 {
    let (size, sign) = (value.abs(), value.signum());
    let power = |low: f64, scale: f64, high: f64| {
        if size <= low { size * scale } else { size.powf(high) }
    };
    sign * match (space, to_linear) {
        (Space::Srgb | Space::DisplayP3, true) if size <= 0.04045 => size / 12.92,
        (Space::Srgb | Space::DisplayP3, true) => ((size + 0.055) / 1.055).powf(2.4),
        (Space::Srgb | Space::DisplayP3, false) if size <= 0.0031308 => size * 12.92,
        (Space::Srgb | Space::DisplayP3, false) => 1.055 * size.powf(1.0 / 2.4) - 0.055,
        (Space::A98, true) => size.powf(563.0 / 256.0),
        (Space::A98, false) => size.powf(256.0 / 563.0),
        (Space::ProPhoto, true) => power(16.0 / 512.0, 1.0 / 16.0, 1.8),
        (Space::ProPhoto, false) => power(1.0 / 512.0, 16.0, 1.0 / 1.8),
        (Space::Rec2020, true) => size.powf(2.4),
        (Space::Rec2020, false) => size.powf(1.0 / 2.4),
        _ => size,
    }
}

fn polar(v: [f64; 3]) -> [f64; 3] {
    [v[0], v[1].hypot(v[2]), v[2].atan2(v[1]).to_degrees().rem_euclid(360.0)]
}

fn flat(v: [f64; 3]) -> [f64; 3] {
    [v[0], v[1] * v[2].to_radians().cos(), v[1] * v[2].to_radians().sin()]
}

fn hsl_to_srgb([h, s, l]: [f64; 3]) -> [f64; 3] {
    let (s, l) = (s / 100.0, l / 100.0);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

fn srgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2.0, max - min);
    if d == 0.0 {
        return [0.0, 0.0, l * 100.0];
    }
    let s = if l == 0.0 || l == 1.0 { 0.0 } else { (max - l) / l.min(1.0 - l) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h * 60.0, s * 100.0, l * 100.0]
}

/// The plane of the space that a space is a curve or a turn of, and its matrix to XYZ.
fn to_xyz(space: Space, v: [f64; 3]) -> [f64; 3] {
    let linear = || v.map(|part| curve(space, part, true));
    match space {
        Space::Rgb => to_xyz(Space::Srgb, v.map(|part| part / 255.0)),
        Space::Srgb | Space::SrgbLinear => times(&SRGB_XYZ, linear()),
        Space::DisplayP3 | Space::DisplayP3Linear => times(&P3_XYZ, linear()),
        Space::ProPhoto => times(&PROPHOTO_XYZ, linear()),
        Space::A98 => times(&D65_D50, times(&A98_XYZ, linear())),
        Space::Rec2020 => times(&D65_D50, times(&REC2020_XYZ, linear())),
        Space::XyzD50 => v,
        Space::XyzD65 => times(&D65_D50, v),
        Space::Lab => {
            let y = (v[0] + 16.0) / 116.0;
            let f = [y + v[1] / 500.0, y, y - v[2] / 200.0];
            let back = |f: f64| if f > 6.0 / 29.0 { f * f * f } else { (116.0 * f - 16.0) * 27.0 / 24389.0 };
            std::array::from_fn(|i| back(f[i]) * WHITE[i])
        }
        Space::Lch => to_xyz(Space::Lab, flat(v)),
        Space::Oklab => {
            let lms = times(&inverse(&LMS_OKLAB), v).map(|part| part * part * part);
            to_xyz(Space::XyzD65, times(&inverse(&XYZ_LMS), lms))
        }
        Space::Oklch => to_xyz(Space::Oklab, flat(v)),
        Space::Hsl | Space::Hwb => to_xyz(Space::Srgb, to_srgb(space, v)),
    }
}

fn from_xyz(space: Space, xyz: [f64; 3]) -> [f64; 3] {
    let curved = |linear: [f64; 3]| linear.map(|part| curve(space, part, false));
    let d65 = |xyz| times(&inverse(&D65_D50), xyz);
    match space {
        Space::Rgb => from_xyz(Space::Srgb, xyz).map(|part| part * 255.0),
        Space::Srgb | Space::SrgbLinear => curved(times(&inverse(&SRGB_XYZ), xyz)),
        Space::DisplayP3 | Space::DisplayP3Linear => curved(times(&inverse(&P3_XYZ), xyz)),
        Space::ProPhoto => curved(times(&inverse(&PROPHOTO_XYZ), xyz)),
        Space::A98 => curved(times(&inverse(&A98_XYZ), d65(xyz))),
        Space::Rec2020 => curved(times(&inverse(&REC2020_XYZ), d65(xyz))),
        Space::XyzD50 => xyz,
        Space::XyzD65 => d65(xyz),
        Space::Lab => {
            let f: [f64; 3] = std::array::from_fn(|i| {
                let part = xyz[i] / WHITE[i];
                if part > 216.0 / 24389.0 { part.cbrt() } else { (part * 24389.0 / 27.0 + 16.0) / 116.0 }
            });
            [116.0 * f[1] - 16.0, 500.0 * (f[0] - f[1]), 200.0 * (f[1] - f[2])]
        }
        Space::Lch => polar(from_xyz(Space::Lab, xyz)),
        Space::Oklab => times(&LMS_OKLAB, times(&XYZ_LMS, d65(xyz)).map(f64::cbrt)),
        Space::Oklch => polar(from_xyz(Space::Oklab, xyz)),
        Space::Hsl => srgb_to_hsl(from_xyz(Space::Srgb, xyz)),
        Space::Hwb => srgb_to_hwb(from_xyz(Space::Srgb, xyz)),
    }
}

fn srgb_to_hwb(v: [f64; 3]) -> [f64; 3] {
    let (max, min) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
    [srgb_to_hsl(v)[0], min * 100.0, (1.0 - max) * 100.0]
}

/// For the spaces that are only other names for sRGB.
fn to_srgb(space: Space, v: [f64; 3]) -> [f64; 3] {
    match space {
        Space::Rgb => v.map(|part| part / 255.0),
        Space::Hsl => hsl_to_srgb(v),
        Space::Hwb => {
            let (white, black) = (v[1] / 100.0, v[2] / 100.0);
            if white + black >= 1.0 {
                return [white / (white + black); 3];
            }
            hsl_to_srgb([v[0], 100.0, 50.0]).map(|part| part * (1.0 - white - black) + white)
        }
        _ => v,
    }
}

fn is_srgb(space: Space) -> bool {
    matches!(space, Space::Rgb | Space::Srgb | Space::Hsl | Space::Hwb)
}

/// Which part of a space is a hue, if it has one.
fn hue_of(space: Space) -> Option<usize> {
    match space {
        Space::Hsl | Space::Hwb => Some(0),
        Space::Lch | Space::Oklch => Some(2),
        _ => None,
    }
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0.0);
    pub const BLACK: Color = Color::rgba(0, 0, 0, 1.0);

    pub const fn rgba(r: u8, g: u8, b: u8, alpha: f32) -> Color {
        Color { space: Space::Rgb, parts: [r as f32, g as f32, b as f32], alpha, missing: 0 }
    }

    /// Red, green, blue and alpha from 0 to 1, for painting on an sRGB screen.
    #[allow(dead_code)] // Painting is the first to call it.
    pub fn to_screen(self) -> [f32; 4] {
        let [r, g, b] = self.to(Space::Srgb).parts.map(|part| part.clamp(0.0, 1.0));
        [r, g, b, self.alpha]
    }

    pub fn to(self, space: Space) -> Color {
        if space == self.space {
            return self;
        }
        let v = self.parts.map(|part| part as f64);
        let parts = if is_srgb(self.space) && is_srgb(space) {
            let srgb = to_srgb(self.space, v);
            match space {
                Space::Hsl => srgb_to_hsl(srgb),
                Space::Hwb => srgb_to_hwb(srgb),
                Space::Rgb => srgb.map(|part| part * 255.0),
                _ => srgb,
            }
        } else {
            from_xyz(space, to_xyz(self.space, v))
        };
        let mut missing = self.missing & 8;
        // A colour without any colour has no hue. What was missing stays so where the parts mean the same.
        if let Some(hue) = hue_of(space) {
            let is_grey = match space {
                Space::Hsl => parts[1] < 0.001,
                Space::Hwb => parts[1] + parts[2] > 99.999,
                Space::Lch => parts[1] < 0.0015,
                _ => parts[1] < 0.000004,
            };
            missing |= if is_grey { 1 << hue } else { 0 };
            if let Some(old) = hue_of(self.space)
                && self.missing & 1 << old != 0
            {
                missing |= 1 << hue;
            }
        }
        let same_kind = |a: Space, b: Space| {
            let kind = |space| match space {
                Space::Lab | Space::Oklab => 1,
                Space::Lch | Space::Oklch => 2,
                Space::Hsl => 3,
                Space::Hwb => 4,
                _ => 0,
            };
            kind(a) == kind(b)
        };
        if same_kind(space, self.space) {
            missing |= self.missing;
        } else if matches!(space, Space::Lab | Space::Oklab | Space::Lch | Space::Oklch)
            && matches!(self.space, Space::Lab | Space::Oklab | Space::Lch | Space::Oklch)
        {
            missing |= self.missing & 1;
        }
        let mut color = Color { space, parts: parts.map(|part| part as f32), alpha: self.alpha, missing };
        for i in 0..3 {
            if missing & 1 << i != 0 {
                color.parts[i] = 0.0;
            }
        }
        color
    }

    pub fn print(&self, out: &mut String) {
        let part = |i: usize| {
            let mut text = String::new();
            if self.missing & 1 << i != 0 {
                return "none".to_string();
            }
            print_number(&mut text, if i == 3 { self.alpha } else { self.parts[i] } as f64);
            text
        };
        if self.space == Space::Rgb {
            let [r, g, b] = self.parts;
            if self.alpha >= 1.0 {
                let _ = write!(out, "rgb({r}, {g}, {b})");
                return;
            }
            // Two digits if they stand for the same byte, else three.
            let byte = (self.alpha * 255.0).round();
            let short = (self.alpha as f64 * 100.0).round() / 100.0;
            let long = (self.alpha as f64 * 1000.0).round() / 1000.0;
            let alpha = if (short * 255.0).round() as f32 == byte { short } else { long };
            let _ = write!(out, "rgba({r}, {g}, {b}, {alpha})");
            return;
        }
        let name = SPACES.iter().find(|(_, space)| *space == self.space).map_or("", |(name, _)| name);
        let is_function = !matches!(
            self.space,
            Space::Srgb
                | Space::SrgbLinear
                | Space::DisplayP3
                | Space::DisplayP3Linear
                | Space::A98
                | Space::ProPhoto
                | Space::Rec2020
                | Space::XyzD50
                | Space::XyzD65
        );
        let _ = if is_function { write!(out, "{name}(") } else { write!(out, "color({name} ") };
        let percent = |i: usize| {
            if matches!(self.space, Space::Hsl | Space::Hwb) && i > 0 && part(i) != "none" { "%" } else { "" }
        };
        let _ = write!(out, "{} {}{} {}{}", part(0), part(1), percent(1), part(2), percent(2));
        if self.alpha != 1.0 || self.missing & 8 != 0 {
            let _ = write!(out, " / {}", part(3));
        }
        out.push(')');
    }

    /// The nearest whole numbers, in the form of the old notations.
    fn to_old(self) -> Color {
        let color = self.to(Space::Rgb);
        Color {
            parts: color.parts.map(|part| ((part as f64 + 1e-4).clamp(0.0, 255.0) + 0.5).floor().min(255.0) as f32),
            missing: 0,
            ..color
        }
    }
}

impl Ink {
    pub fn color(self, current: Color) -> Color {
        match self {
            Ink::Current => current,
            Ink::Fixed(color) => color,
        }
    }
}

fn hex(text: &str) -> Option<Color> {
    let digits: Vec<u8> = text.chars().map(|c| c.to_digit(16).map(|digit| digit as u8)).collect::<Option<_>>()?;
    let bytes: Vec<u8> = match digits.len() {
        3 | 4 => digits.iter().map(|digit| digit * 17).collect(),
        6 | 8 => digits.chunks(2).map(|pair| pair[0] * 16 + pair[1]).collect(),
        _ => return None,
    };
    Some(Color::rgba(bytes[0], bytes[1], bytes[2], bytes.get(3).map_or(1.0, |&alpha| alpha as f32 / 255.0)))
}

/// A colour by its name, in light or dark.
pub fn named(name: &str, is_dark: bool) -> Option<Color> {
    let name = name.to_ascii_lowercase();
    if name == "transparent" {
        return Some(Color::TRANSPARENT);
    }
    let find = |list: &str| {
        let mut words = list.split_ascii_whitespace();
        words.find(|word| *word == name).and_then(|_| words.next()).map(str::to_string)
    };
    let system = SYSTEM.iter().find(|(names, ..)| names.split(' ').any(|word| word == name));
    system
        .map(|(_, light, dark)| if is_dark { dark } else { light })
        .and_then(|text| hex(text))
        .or_else(|| hex(&find(NAMED)?))
}

/// The colours of the system by name, light and dark, measured from Chromium's computed values.
const SYSTEM: &[(&str, &str, &str)] = &[
    (
        "canvas activecaption appworkspace background inactivecaption infobackground menu scrollbar window",
        "ffffff",
        "121212",
    ),
    (
        "canvastext activeborder buttonborder buttontext captiontext fieldtext inactiveborder infotext menutext threeddarkshadow threedhighlight threedlightshadow threedshadow windowframe windowtext",
        "000000",
        "ffffff",
    ),
    ("linktext -webkit-link", "0000ee", "9e9eff"),
    ("visitedtext", "551a8b", "d0adf0"),
    ("activetext", "ff0000", "ff0000"),
    ("-webkit-activelink", "ff0000", "ff9e9e"),
    ("buttonface buttonhighlight buttonshadow threedface", "efefef", "6b6b6b"),
    ("field", "ffffff", "3b3b3b"),
    ("highlight", "80bcfe99", "b3d7ffcc"),
    ("highlighttext marktext", "000000", "000000"),
    ("selecteditem", "b3d7ff", "99c8ff"),
    ("selecteditemtext", "000000", "3b3b3b"),
    ("mark", "ffff00", "ffff00"),
    ("graytext inactivecaptiontext", "808080", "808080"),
    ("accentcolor", "0075ff", "0075ff"),
    ("accentcolortext", "ffffff", "ffffff"),
];

const NAMED: &str = "aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4
    black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00
    chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b
    darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f
    darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f darkslateblue 483d8b darkslategray 2f4f4f
    darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969
    dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700
    goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c indigo 4b0082
    ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080
    lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a
    lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00
    limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3
    mediumpurple 9370db mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585
    midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000
    olivedrab 6b8e23 orange ffa500 orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee
    palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080
    rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57
    seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa
    springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 violet ee82ee wheat f5deb3
    white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32";

/// A colour in an old attribute such as bgcolor, by the rules of the HTML standard: nearly every text is one.
pub fn old_color(text: &str) -> Option<Color> {
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
    if text.is_empty() || text.eq_ignore_ascii_case("transparent") {
        return None;
    }
    let is_system = SYSTEM.iter().any(|(names, ..)| names.split(' ').any(|word| word.eq_ignore_ascii_case(text)));
    if !is_system && let Some(color) = named(text, false) {
        return Some(color);
    }
    if text.len() == 4
        && let Some(color) = text.strip_prefix('#').and_then(hex)
    {
        return Some(color);
    }
    let mut digits: Vec<char> =
        text.chars().flat_map(|c| if c as u32 > 0xFFFF { vec!['0', '0'] } else { vec![c] }).take(128).collect();
    if digits.first() == Some(&'#') {
        digits.remove(0);
    }
    let mut digits: Vec<u32> = digits.into_iter().map(|c| c.to_digit(16).unwrap_or(0)).collect();
    while digits.is_empty() || !digits.len().is_multiple_of(3) {
        digits.push(0);
    }
    let size = digits.len() / 3;
    let mut parts: Vec<&[u32]> = digits.chunks(size).map(|part| &part[size.saturating_sub(8)..]).collect();
    while parts[0].len() > 2 && parts.iter().all(|part| part[0] == 0) {
        parts = parts.into_iter().map(|part| &part[1..]).collect();
    }
    let byte = |part: &[u32]| part.iter().take(2).fold(0, |sum, digit| sum * 16 + digit) as u8;
    Some(Color::rgba(byte(parts[0]), byte(parts[1]), byte(parts[2]), 1.0))
}

impl Context<'_> {
    pub fn ink(&self, c: &mut Cursor) -> Option<Ink> {
        if c.keyword("currentcolor") {
            return Some(Ink::Current);
        }
        self.color(c).map(Ink::Fixed)
    }

    pub fn color(&self, c: &mut Cursor) -> Option<Color> {
        c.attempt(|c| match c.peek()? {
            Token::Hash(text, _) => {
                c.next();
                hex(text)
            }
            Token::Ident(name) => {
                c.next();
                if name.eq_ignore_ascii_case("currentcolor") {
                    return Some(self.color);
                }
                named(name, self.is_dark)
                    .or_else(|| if self.quirks { hex(name).filter(|_| matches!(name.len(), 3 | 6)) } else { None })
            }
            token @ (Token::Number(number) | Token::Dimension(number, _))
                if self.quirks && number.is_integer && !number.has_sign =>
            {
                c.next();
                let text = format!("{:0>6}", token.to_string());
                hex(if text.len() == 6 { &text } else { "" })
            }
            Token::Function(name) => {
                let name = name.to_ascii_lowercase();
                let (_, mut inside) = c.block()?;
                self.color_function(&name, &mut inside).filter(|_| inside.is_done())
            }
            _ => None,
        })
    }

    fn color_function(&self, name: &str, c: &mut Cursor) -> Option<Color> {
        match name {
            "light-dark" => {
                let light = self.color(c)?;
                c.eat(&Token::Comma).then_some(())?;
                let dark = self.color(c)?;
                return Some(if self.is_dark { dark } else { light });
            }
            "color-mix" => return self.color_mix(c),
            "contrast-color" => {
                let [r, g, b, _] = self.color(c)?.to_screen().map(|part| curve(Space::Srgb, part as f64, true));
                let light = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                return Some(if 1.05 / (light + 0.05) > (light + 0.05) / 0.05 {
                    Color::rgba(255, 255, 255, 1.0)
                } else {
                    Color::BLACK
                });
            }
            _ => {}
        }
        let from = if c.keyword("from") { Some(self.color(c)?) } else { None };
        let space = match name {
            "rgb" | "rgba" => Space::Rgb,
            "hsl" | "hsla" => Space::Hsl,
            "hwb" => Space::Hwb,
            "lab" => Space::Lab,
            "lch" => Space::Lch,
            "oklab" => Space::Oklab,
            "oklch" => Space::Oklch,
            "alpha" => from?.space,
            "color" => {
                let word = c.ident()?;
                SPACES[..10].iter().find(|(name, _)| word.eq_ignore_ascii_case(name))?.1
            }
            _ => return None,
        };
        // A relative colour is always in the new notation.
        let new_space = if from.is_some() && is_srgb(space) { Space::Srgb } else { space };
        let base = from.map(|from| from.to(space));
        let names: [&str; 3] = match space {
            Space::Rgb
            | Space::Srgb
            | Space::SrgbLinear
            | Space::DisplayP3
            | Space::DisplayP3Linear
            | Space::A98
            | Space::ProPhoto
            | Space::Rec2020 => ["r", "g", "b"],
            Space::XyzD50 | Space::XyzD65 => ["x", "y", "z"],
            Space::Lab | Space::Oklab => ["l", "a", "b"],
            Space::Lch | Space::Oklch => ["l", "c", "h"],
            Space::Hsl => ["h", "s", "l"],
            Space::Hwb => ["h", "w", "b"],
        };
        let parts: Vec<(&str, f64)> = match &base {
            Some(base) => {
                (0..3).map(|i| (names[i], base.parts[i] as f64)).chain([("alpha", base.alpha as f64)]).collect()
            }
            None => Vec::new(),
        };
        let context = Context { parts: &parts, is_own: Cell::new(false), color: self.color, ..*self };
        if name == "alpha" {
            c.eat(&Token::Delim('/')).then_some(())?;
            let alpha = context.number_or_percent(c)?.clamp(0.0, 1.0) as f32;
            return base.map(|base| Color { alpha, ..if is_srgb(space) { base.to(Space::Srgb) } else { base } });
        }
        // What 100% stands for.
        let whole = match space {
            Space::Rgb => [255.0; 3],
            Space::Hsl | Space::Hwb => [100.0; 3],
            Space::Lab => [100.0, 125.0, 125.0],
            Space::Lch => [100.0, 150.0, 1.0],
            Space::Oklab => [1.0, 0.4, 0.4],
            Space::Oklch => [1.0, 0.4, 1.0],
            _ => [1.0; 3],
        };
        let is_old_name = matches!(space, Space::Rgb | Space::Hsl) && from.is_none();
        let (mut values, mut missing, mut has_commas, mut kinds) = ([0.0; 3], 0, false, [false; 3]);
        for i in 0..3 {
            if i == 1 && is_old_name {
                has_commas = c.eat(&Token::Comma);
            } else if i == 2 && has_commas {
                c.eat(&Token::Comma).then_some(())?;
            }
            if !has_commas && c.keyword("none") {
                missing |= 1 << i;
                continue;
            }
            values[i] = if hue_of(space) == Some(i) {
                context.angle(c, false).or_else(|| context.number(c))?
            } else if let Some(percent) = context.percent(c) {
                kinds[i] = true;
                percent / 100.0 * whole[i]
            } else {
                context.number(c)?
            };
        }
        if has_commas
            && (missing != 0
                || kinds[1] != kinds[2]
                || (space == Space::Rgb && kinds[0] != kinds[1])
                || (space == Space::Hsl && !kinds[1]))
        {
            return None;
        }
        let mut alpha = base.map_or(1.0, |base| base.alpha as f64);
        if if has_commas { c.eat(&Token::Comma) } else { c.eat(&Token::Delim('/')) } {
            if !has_commas && c.keyword("none") {
                (missing, alpha) = (missing | 8, 0.0);
            } else {
                alpha = context.number_or_percent(c)?.clamp(0.0, 1.0);
            }
        }
        let clean = |value: f64| if value.is_nan() { 0.0 } else { value.clamp(-1e9, 1e9) };
        values = values.map(clean);
        match space {
            Space::Hsl | Space::Hwb if from.is_none() => {
                (values[1], values[2]) = (values[1].clamp(0.0, 100.0), values[2].clamp(0.0, 100.0))
            }
            Space::Hsl => values[1] = values[1].max(0.0),
            Space::Lab | Space::Lch => values[0] = values[0].clamp(0.0, 100.0),
            Space::Oklab | Space::Oklch => values[0] = values[0].clamp(0.0, 1.0),
            _ => {}
        }
        if let Some(hue) = hue_of(space) {
            values[hue] = values[hue].rem_euclid(360.0);
        }
        if matches!(space, Space::Lch | Space::Oklch) {
            values[1] = values[1].max(0.0);
        }
        let color = Color { space, parts: values.map(|value| value as f32), alpha: clean(alpha) as f32, missing };
        Some(if new_space != space {
            color.to(new_space)
        } else if space == Space::Rgb && missing != 0 {
            Color { missing, ..color.to(Space::Srgb) }
        } else if matches!(space, Space::Rgb | Space::Hsl | Space::Hwb) && missing == 0 {
            color.to_old()
        } else {
            color
        })
    }

    fn color_mix(&self, c: &mut Cursor) -> Option<Color> {
        let (mut space, mut way) = (Space::Oklab, "shorter");
        if c.keyword("in") {
            let word = c.ident()?;
            space = SPACES.iter().find(|(name, _)| word.eq_ignore_ascii_case(name))?.1;
            if hue_of(space).is_some()
                && let Some(found) =
                    ["shorter", "longer", "increasing", "decreasing"].into_iter().find(|way| c.keyword(way))
            {
                way = found;
                c.keyword("hue").then_some(())?;
            }
            c.eat(&Token::Comma).then_some(())?;
        }
        let part = |c: &mut Cursor| {
            let before = self.percent(c);
            let color = self.color(c)?;
            Some((color, before.or_else(|| self.percent(c))))
        };
        let (a, p) = part(c)?;
        c.eat(&Token::Comma).then_some(())?;
        let (b, q) = part(c)?;
        if [p, q].iter().flatten().any(|percent| !(0.0..=100.0).contains(percent)) {
            return None;
        }
        let (p, q) = match (p, q) {
            (None, None) => (50.0, 50.0),
            (Some(p), None) => (p, 100.0 - p),
            (None, Some(q)) => (100.0 - q, q),
            (Some(p), Some(q)) => (p, q),
        };
        let (share, fade) = if p + q == 0.0 { (0.5, 0.0) } else { (q / (p + q), ((p + q) / 100.0).min(1.0)) };
        let (mut a, mut b) = (a.to(space), b.to(space));
        for i in 0..3 {
            let bit = 1 << i;
            if a.missing & bit != 0 && b.missing & bit == 0 {
                a.parts[i] = b.parts[i];
            } else if b.missing & bit != 0 && a.missing & bit == 0 {
                b.parts[i] = a.parts[i];
            }
        }
        if a.missing & 8 != 0 {
            a.alpha = b.alpha;
        } else if b.missing & 8 != 0 {
            b.alpha = a.alpha;
        }
        let hue = hue_of(space);
        if let Some(hue) = hue {
            let turn = b.parts[hue] - a.parts[hue];
            let (from, to) = (&mut a.parts[hue], &mut b.parts[hue]);
            match way {
                "shorter" if turn > 180.0 => *from += 360.0,
                "shorter" if turn < -180.0 => *to += 360.0,
                "longer" if turn > 0.0 && turn < 180.0 => *from += 360.0,
                "longer" if turn > -180.0 && turn <= 0.0 => *to += 360.0,
                "increasing" if turn < 0.0 => *to += 360.0,
                "decreasing" if turn > 0.0 => *from += 360.0,
                _ => {}
            }
        }
        let share = share as f32;
        let mix = |x: f32, y: f32| x * (1.0 - share) + y * share;
        let alpha = mix(a.alpha, b.alpha);
        let parts = std::array::from_fn(|i| {
            if hue == Some(i) {
                return mix(a.parts[i], b.parts[i]).rem_euclid(360.0);
            }
            if alpha == 0.0 {
                mix(a.parts[i], b.parts[i])
            } else {
                mix(a.parts[i] * a.alpha, b.parts[i] * b.alpha) / alpha
            }
        });
        let color = Color { space, parts, alpha: alpha * fade as f32, missing: a.missing & b.missing };
        Some(if is_srgb(space) { color.to(Space::Srgb) } else { color })
    }
}
