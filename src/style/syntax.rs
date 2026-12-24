//! From characters to tokens, declarations and rules, as CSS Syntax Level 3 has it.

use std::fmt::{self, Display, Write};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Ident(Rc<str>),
    /// Stands for its open parenthesis too. A Close(')') ends it.
    Function(Rc<str>),
    At(Rc<str>),
    /// True if what follows the # could be an identifier.
    Hash(Rc<str>, bool),
    Text(Rc<str>),
    Url(Rc<str>),
    /// A string or an address that broke off. Nothing accepts it.
    Bad,
    Delim(char),
    Number(Number),
    Percent(f64),
    Dimension(Number, Rc<str>),
    Space,
    Cdo,
    Cdc,
    Colon,
    Semicolon,
    Comma,
    Open(char),
    Close(char),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub value: f64,
    pub is_integer: bool,
    /// Written with + or -, which matters in an+b.
    pub has_sign: bool,
}

/// All tokens of a text, where each starts, and where each block ends.
pub struct Sheet {
    pub text: String,
    pub tokens: Vec<Token>,
    starts: Vec<usize>,
    ends: Vec<usize>,
}

pub type Range = std::ops::Range<usize>;

/// What stands in a block or at the top of a sheet. Whether it means anything is for others to say.
pub enum Item {
    Declaration { name: Rc<str>, value: Range, important: bool },
    Rule { prelude: Range, block: Range },
    At { name: Rc<str>, prelude: Range, block: Option<Range> },
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

fn is_name(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-'
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n')
}

impl Reader<'_> {
    fn peek(&self, n: usize) -> Option<char> {
        let mut rest = self.text[self.at..].chars();
        rest.nth(n)
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.text[self.at..].starts_with(text);
        self.at += if found { text.len() } else { 0 };
        found
    }

    fn skip_space(&mut self) -> bool {
        let start = self.at;
        while self.peek(0).is_some_and(is_space) {
            self.at += 1;
        }
        self.at > start
    }

    fn is_escape(&self, n: usize) -> bool {
        self.peek(n) == Some('\\') && self.peek(n + 1).is_some_and(|c| c != '\n')
    }

    fn starts_ident(&self, n: usize) -> bool {
        match self.peek(n) {
            Some('-') => self.peek(n + 1).is_some_and(|c| is_name_start(c) || c == '-') || self.is_escape(n + 1),
            Some(c) => is_name_start(c) || self.is_escape(n),
            None => false,
        }
    }

    fn starts_number(&self) -> bool {
        let digit = |n: usize| self.peek(n).is_some_and(|c| c.is_ascii_digit());
        let n = matches!(self.peek(0), Some('+' | '-')) as usize;
        digit(n) || (self.peek(n) == Some('.') && digit(n + 1))
    }

    /// What the backslash before this stands for.
    fn escape(&mut self) -> char {
        let (mut code, mut digits) = (0, 0);
        while digits < 6
            && let Some(digit) = self.peek(0).and_then(|c| c.to_digit(16))
        {
            (code, digits) = (code * 16 + digit, digits + 1);
            self.at += 1;
        }
        if digits == 0 {
            return self.next().unwrap_or(char::REPLACEMENT_CHARACTER);
        }
        if self.peek(0).is_some_and(is_space) {
            self.at += 1;
        }
        char::from_u32(code).filter(|&c| c != '\0').unwrap_or(char::REPLACEMENT_CHARACTER)
    }

    fn name(&mut self) -> Rc<str> {
        let rest = &self.text[self.at..];
        let run = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
        self.at += run;
        if !self.is_escape(0) {
            return rest[..run].into();
        }
        let mut out = rest[..run].to_string();
        loop {
            match self.peek(0) {
                Some(c) if is_name(c) => {
                    out.push(c);
                    self.next();
                }
                Some('\\') if self.is_escape(0) => {
                    self.at += 1;
                    out.push(self.escape());
                }
                _ => return out.into(),
            }
        }
    }

    fn number(&mut self) -> Number {
        let (start, mut is_integer) = (self.at, true);
        let has_sign = self.eat("+") || self.eat("-");
        let digits = |reader: &mut Self| {
            while reader.peek(0).is_some_and(|c| c.is_ascii_digit()) {
                reader.at += 1;
            }
        };
        digits(self);
        if self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
            is_integer = false;
            self.at += 1;
            digits(self);
        }
        if matches!(self.peek(0), Some('e' | 'E')) {
            let sign = matches!(self.peek(1), Some('+' | '-')) as usize;
            if self.peek(1 + sign).is_some_and(|c| c.is_ascii_digit()) {
                is_integer = false;
                self.at += 1 + sign;
                digits(self);
            }
        }
        let value = self.text[start..self.at].parse().unwrap_or(0.0);
        Number { value, is_integer, has_sign }
    }

    fn string(&mut self, quote: char) -> Token {
        let mut out = String::new();
        loop {
            match self.peek(0) {
                None => break,
                Some('\n') => return Token::Bad,
                Some(c) => {
                    self.at += c.len_utf8();
                    match c {
                        c if c == quote => break,
                        '\\' if self.peek(0) == Some('\n') => self.at += 1,
                        '\\' if self.peek(0).is_none() => {}
                        '\\' => out.push(self.escape()),
                        c => out.push(c),
                    }
                }
            }
        }
        Token::Text(out.into())
    }

    fn url(&mut self) -> Token {
        self.skip_space();
        let mut out = String::new();
        loop {
            match self.peek(0) {
                None => break,
                Some(')') => {
                    self.at += 1;
                    break;
                }
                Some('\\') if self.is_escape(0) => {
                    self.at += 1;
                    out.push(self.escape());
                }
                Some(c) if is_space(c) => {
                    self.skip_space();
                    if !matches!(self.peek(0), None | Some(')')) {
                        return self.bad_url();
                    }
                }
                Some('"' | '\'' | '(' | '\\' | '\x01'..='\x08' | '\x0B' | '\x0E'..='\x1F' | '\x7F') => return self.bad_url(),
                Some(c) => {
                    out.push(c);
                    self.next();
                }
            }
        }
        Token::Url(out.into())
    }

    fn bad_url(&mut self) -> Token {
        while let Some(c) = self.peek(0) {
            if self.is_escape(0) {
                self.at += 1;
            }
            self.next();
            if c == ')' {
                break;
            }
        }
        Token::Bad
    }

    fn token(&mut self) -> Option<Token> {
        while self.eat("/*") {
            let rest = &self.text[self.at..];
            self.at += rest.find("*/").map_or(rest.len(), |end| end + 2);
        }
        if self.skip_space() {
            return Some(Token::Space);
        }
        if self.starts_number() {
            let number = self.number();
            return Some(if self.eat("%") {
                Token::Percent(number.value)
            } else if self.starts_ident(0) {
                Token::Dimension(number, self.name())
            } else {
                Token::Number(number)
            });
        }
        if self.eat("-->") {
            return Some(Token::Cdc);
        }
        if self.starts_ident(0) {
            let name = self.name();
            if !self.eat("(") {
                return Some(Token::Ident(name));
            }
            if name.eq_ignore_ascii_case("url") {
                let rest = self.text[self.at..].trim_start_matches(is_space);
                if !rest.starts_with(['"', '\'']) {
                    return Some(self.url());
                }
            }
            return Some(Token::Function(name));
        }
        if self.eat("<!--") {
            return Some(Token::Cdo);
        }
        let c = self.next()?;
        Some(match c {
            '"' | '\'' => self.string(c),
            '#' if self.peek(0).is_some_and(is_name) || self.is_escape(0) => {
                let is_ident = self.starts_ident(0);
                Token::Hash(self.name(), is_ident)
            }
            '@' if self.starts_ident(0) => Token::At(self.name()),
            ':' => Token::Colon,
            ';' => Token::Semicolon,
            ',' => Token::Comma,
            '(' | '[' | '{' => Token::Open(c),
            ')' | ']' | '}' => Token::Close(c),
            c => Token::Delim(c),
        })
    }
}

/// What closes the block that this token opens.
fn closer(token: &Token) -> Option<char> {
    match token {
        Token::Function(_) | Token::Open('(') => Some(')'),
        Token::Open('[') => Some(']'),
        Token::Open(_) => Some('}'),
        _ => None,
    }
}

impl Sheet {
    pub fn new(text: &str) -> Sheet {
        let text = if text.contains(['\r', '\x0C', '\0']) {
            text.replace("\r\n", "\n").replace(['\r', '\x0C'], "\n").replace('\0', "\u{FFFD}")
        } else {
            text.to_string()
        };
        let mut reader = Reader { text: &text, at: 0 };
        let (mut tokens, mut starts, mut start) = (Vec::new(), Vec::new(), 0);
        while let Some(token) = reader.token() {
            tokens.push(token);
            starts.push(start);
            start = reader.at;
        }
        // A closing mark that fits no open block is a token like any other.
        let (mut ends, mut open): (Vec<usize>, Vec<(usize, char)>) = (vec![0; tokens.len()], Vec::new());
        for (i, token) in tokens.iter().enumerate() {
            if let Some(close) = closer(token) {
                open.push((i, close));
                ends[i] = tokens.len();
            } else if let Token::Close(c) = token
                && open.last().is_some_and(|(_, close)| close == c)
                && let Some((from, _)) = open.pop()
            {
                ends[from] = i;
            }
        }
        Sheet { text, tokens, starts, ends }
    }

    pub fn all(&self) -> Range {
        0..self.tokens.len()
    }

    /// The text of these tokens as it was written.
    pub fn source(&self, range: Range) -> &str {
        let end = self.starts.get(range.end).copied().unwrap_or(self.text.len());
        self.starts.get(range.start).map_or("", |&start| self.text[start..end].trim())
    }

    /// The place behind this token, or behind its block if it opens one.
    fn after(&self, i: usize) -> usize {
        if closer(&self.tokens[i]).is_some() { self.ends[i] + 1 } else { i + 1 }
    }

    /// The rules and declarations in a block. At the top of a sheet no declaration can stand.
    pub fn items(&self, range: Range, is_top: bool) -> Vec<Item> {
        let (mut out, mut i) = (Vec::new(), range.start);
        while i < range.end {
            match &self.tokens[i] {
                Token::Space | Token::Semicolon if !is_top => i += 1,
                Token::Space => i += 1,
                Token::Cdo | Token::Cdc if is_top => i += 1,
                Token::At(name) => {
                    let start = i + 1;
                    let mut end = start;
                    while end < range.end && !matches!(self.tokens[end], Token::Semicolon | Token::Open('{')) {
                        end = self.after(end);
                    }
                    let end = end.min(range.end);
                    let has_block = end < range.end && self.tokens[end] == Token::Open('{');
                    let block = has_block.then(|| end + 1..self.ends[end].min(range.end));
                    i = block.as_ref().map_or(end, |block| block.end) + 1;
                    out.push(Item::At { name: name.clone(), prelude: start..end, block });
                }
                _ => {
                    if !is_top && let Some((item, end)) = self.declaration(i, range.end) {
                        out.push(item);
                        i = end;
                        continue;
                    }
                    let start = i;
                    while i < range.end
                        && self.tokens[i] != Token::Open('{')
                        && (is_top || self.tokens[i] != Token::Semicolon)
                    {
                        i = self.after(i);
                    }
                    if i >= range.end || self.tokens[i] == Token::Semicolon {
                        i += 1;
                        continue;
                    }
                    let block = i + 1..self.ends[i].min(range.end);
                    let prelude = start..i;
                    i = block.end + 1;
                    let mut words = self.tokens[prelude.clone()].iter().filter(|t| **t != Token::Space);
                    let is_custom = matches!(words.next(), Some(Token::Ident(name)) if name.starts_with("--"))
                        && words.next() == Some(&Token::Colon);
                    if !is_custom {
                        out.push(Item::Rule { prelude, block });
                    }
                }
            }
        }
        out
    }

    /// A declaration that starts here, and the place behind it. None if a rule starts here instead, or nothing that is valid.
    fn declaration(&self, start: usize, end: usize) -> Option<(Item, usize)> {
        let Token::Ident(name) = &self.tokens[start] else { return None };
        let mut i = start + 1;
        while i < end && self.tokens[i] == Token::Space {
            i += 1;
        }
        if i >= end || self.tokens[i] != Token::Colon {
            return None;
        }
        let (from, mut has_block, mut words) = (i + 1, false, 0);
        i += 1;
        let mut last = [start; 2];
        while i < end && self.tokens[i] != Token::Semicolon {
            if self.tokens[i] != Token::Space {
                has_block |= self.tokens[i] == Token::Open('{');
                words += 1;
                last = [last[1], i];
            }
            i = self.after(i);
        }
        if has_block && words > 1 && !name.starts_with("--") {
            return None;
        }
        let is_word = |i: usize| matches!(&self.tokens[i], Token::Ident(word) if word.eq_ignore_ascii_case("important"));
        let important = words > 1 && self.tokens[last[0]] == Token::Delim('!') && is_word(last[1]);
        let value = from..if important { last[0] } else { i.min(end) };
        Some((Item::Declaration { name: name.clone(), value: self.trim(value), important }, i + 1))
    }

    pub fn trim(&self, range: Range) -> Range {
        let (mut start, mut end) = (range.start, range.end);
        while start < end && self.tokens[start] == Token::Space {
            start += 1;
        }
        while start < end && self.tokens[end - 1] == Token::Space {
            end -= 1;
        }
        start..end
    }

    /// The parts between commas that stand in no block.
    pub fn split(&self, range: Range) -> Vec<Range> {
        let (mut out, mut start, mut i) = (Vec::new(), range.start, range.start);
        while i < range.end {
            if self.tokens[i] == Token::Comma {
                out.push(self.trim(start..i));
                start = i + 1;
            }
            i = self.after(i);
        }
        out.push(self.trim(start..range.end));
        out
    }
}

/// Reads the tokens of a value or a prelude from left to right.
#[derive(Clone, Copy)]
pub struct Cursor<'a> {
    pub tokens: &'a [Token],
}

impl<'a> Cursor<'a> {
    pub fn new(tokens: &'a [Token]) -> Self {
        Cursor { tokens }
    }

    pub fn space(&mut self) -> bool {
        let found = self.tokens.first() == Some(&Token::Space);
        while let [Token::Space, rest @ ..] = self.tokens {
            self.tokens = rest;
        }
        found
    }

    /// The next token that is not white space.
    pub fn peek(&mut self) -> Option<&'a Token> {
        self.space();
        self.tokens.first()
    }

    pub fn next(&mut self) -> Option<&'a Token> {
        let token = self.peek()?;
        self.tokens = &self.tokens[1..];
        Some(token)
    }

    pub fn is_done(&mut self) -> bool {
        self.peek().is_none()
    }

    pub fn eat(&mut self, token: &Token) -> bool {
        let found = self.peek() == Some(token);
        if found {
            self.next();
        }
        found
    }

    /// Tries to read something, and stays where it was if that is not there.
    pub fn attempt<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let before = *self;
        let value = read(self);
        if value.is_none() {
            *self = before;
        }
        value
    }

    pub fn ident(&mut self) -> Option<&'a Rc<str>> {
        match self.peek()? {
            Token::Ident(name) => {
                self.next();
                Some(name)
            }
            _ => None,
        }
    }

    pub fn keyword(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Ident(name)) if name.eq_ignore_ascii_case(word));
        if found {
            self.next();
        }
        found
    }

    pub fn text(&mut self) -> Option<&'a Rc<str>> {
        match self.peek()? {
            Token::Text(text) => {
                self.next();
                Some(text)
            }
            _ => None,
        }
    }

    /// A function or a block in brackets: its name, empty for a bracket, and what stands in it.
    pub fn block(&mut self) -> Option<(&'a str, Cursor<'a>)> {
        let first = self.peek()?;
        closer(first)?;
        let inside = self.tokens;
        self.component();
        let used = inside.len() - self.tokens.len();
        let is_closed = used > 1 && matches!((closer(first), &inside[used - 1]), (Some(c), Token::Close(d)) if c == *d);
        let inside = Cursor::new(&inside[1..if is_closed { used - 1 } else { used }]);
        Some((if let Token::Function(name) = first { name } else { "" }, inside))
    }

    pub fn function(&mut self, name: &str) -> Option<Cursor<'a>> {
        match self.peek()? {
            Token::Function(found) if found.eq_ignore_ascii_case(name) => self.block().map(|(_, inside)| inside),
            _ => None,
        }
    }

    /// One token, or a whole block with everything in it.
    pub fn component(&mut self) -> Option<&'a [Token]> {
        self.peek()?;
        let (all, mut open, mut used) = (self.tokens, Vec::new(), 0);
        while let Some(token) = all.get(used) {
            used += 1;
            if let Some(close) = closer(token) {
                open.push(close);
            } else if matches!(token, Token::Close(c) if open.last() == Some(c)) {
                open.pop();
            }
            if open.is_empty() {
                break;
            }
        }
        self.tokens = &all[used..];
        Some(&all[..used])
    }

    /// Everything up to the next comma outside of blocks, which is eaten. None at the end.
    pub fn part(&mut self) -> Option<Cursor<'a>> {
        self.peek()?;
        let all = self.tokens;
        while !matches!(self.peek(), None | Some(Token::Comma)) {
            self.component();
        }
        let part = &all[..all.len() - self.tokens.len()];
        self.next();
        Some(Cursor::new(part))
    }

    /// A list with commas, read whole or not at all.
    pub fn list<T>(&mut self, mut read: impl FnMut(&mut Cursor<'a>) -> Option<T>) -> Option<Vec<T>> {
        let mut out = vec![read(self)?];
        while self.eat(&Token::Comma) {
            out.push(read(self)?);
        }
        Some(out)
    }
}

/// An identifier as CSSOM writes it.
pub fn write_ident(out: &mut impl Write, name: &str) -> fmt::Result {
    for (i, c) in name.chars().enumerate() {
        let is_digit_first = c.is_ascii_digit() && (i == 0 || (i == 1 && name.starts_with('-')));
        if c == '\0' {
            out.write_char(char::REPLACEMENT_CHARACTER)?;
        } else if c.is_ascii_control() || is_digit_first {
            write!(out, "\\{:x} ", c as u32)?;
        } else if !is_name(c) || name == "-" {
            write!(out, "\\{c}")?;
        } else {
            out.write_char(c)?;
        }
    }
    Ok(())
}

pub fn write_text(out: &mut impl Write, text: &str) -> fmt::Result {
    out.write_char('"')?;
    for c in text.chars() {
        match c {
            '"' | '\\' => write!(out, "\\{c}")?,
            c if c.is_ascii_control() => write!(out, "\\{:x} ", c as u32)?,
            c => out.write_char(c)?,
        }
    }
    out.write_char('"')
}

/// Six digits that count, as Chromium prints every number.
pub fn write_number(out: &mut impl Write, value: f64) -> fmt::Result {
    if value == 0.0 || !value.is_finite() {
        return out.write_char('0');
    }
    let rounded = format!("{value:.5e}");
    let (digits, exponent) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let short = |text: &str| if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text.to_string() };
    if (-4..6).contains(&exponent) {
        out.write_str(&short(&format!("{value:.*}", (5 - exponent) as usize)))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        write!(out, "{}e{sign}{:02}", short(digits), exponent.abs())
    }
}

impl Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Token::Ident(name) => write_ident(f, name),
            Token::Function(name) => write_ident(f, name).and_then(|()| f.write_char('(')),
            Token::At(name) => f.write_char('@').and_then(|()| write_ident(f, name)),
            Token::Hash(name, _) => write!(f, "#{name}"),
            Token::Text(text) => write_text(f, text),
            Token::Url(url) => f.write_str("url(").and_then(|()| write_text(f, url)).and_then(|()| f.write_char(')')),
            Token::Bad => Ok(()),
            Token::Delim(c) | Token::Open(c) | Token::Close(c) => f.write_char(*c),
            Token::Number(number) => write_number(f, number.value),
            Token::Percent(value) => write_number(f, *value).and_then(|()| f.write_char('%')),
            Token::Dimension(number, unit) => write_number(f, number.value).and_then(|()| write_ident(f, unit)),
            Token::Space => f.write_char(' '),
            Token::Cdo => f.write_str("<!--"),
            Token::Cdc => f.write_str("-->"),
            Token::Colon => f.write_char(':'),
            Token::Semicolon => f.write_char(';'),
            Token::Comma => f.write_char(','),
        }
    }
}
