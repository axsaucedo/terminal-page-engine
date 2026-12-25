//! Which way each character runs: UAX 9, with the elements that say something about it in place of the marks for that.

use super::breaks::class;

/// A piece of the text in an element with a direction of its own.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub from: usize,
    pub to: usize,
    /// None if its first letter decides.
    pub is_rtl: Option<bool>,
    /// What is around it sees only a sign in its place, and no letter.
    pub is_isolated: bool,
    /// Every character in it runs as the element does.
    pub is_forced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Left,
    Right,
    Arabic,
    Number,
    ArabicNumber,
    /// Plus and minus, signs beside a number such as %, and what stands in a number.
    Sign,
    Unit,
    Comma,
    Mark,
    Other,
}

fn is_right(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8FF}' | '\u{200F}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}' | '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
}

fn way(c: char) -> Way {
    match c {
        '0'..='9' | '\u{6F0}'..='\u{6F9}' => Way::Number,
        '\u{660}'..='\u{669}' | '\u{66B}' | '\u{66C}' => Way::ArabicNumber,
        '+' | '-' | '\u{2212}' => Way::Sign,
        '#' | '$' | '%' | '\u{A2}'..='\u{A5}' | '\u{B0}' | '\u{B1}' | '\u{2030}'..='\u{2034}' | '\u{20A0}'..='\u{20CF}' => Way::Unit,
        ',' | '.' | '/' | ':' | '\u{A0}' => Way::Comma,
        '\u{200E}' => Way::Left,
        _ if class(c) == b'M' => Way::Mark,
        '\u{590}'..='\u{5FF}' | '\u{7C0}'..='\u{85F}' | '\u{200F}' | '\u{FB1D}'..='\u{FB4F}' => Way::Right,
        _ if is_right(c) && c.is_alphabetic() => Way::Arabic,
        _ if c.is_alphanumeric() => Way::Left,
        _ => Way::Other,
    }
}

/// The level of each character: even ones run to the right, and odd ones to the left. Empty if all have the level of the whole.
/// Then where each isolated span starts and ends, and the level of the signs that stand there, which keep what is in it apart from what is around it.
pub fn levels(text: &[char], spans: &[Span], is_rtl: bool) -> (Vec<u8>, Vec<(usize, usize, u8)>) {
    if !is_rtl && !text.iter().any(|c| is_right(*c)) && spans.iter().all(|span| span.is_rtl != Some(true)) {
        return Default::default();
    }
    let mut out = (vec![is_rtl as u8; text.len()], Vec::new());
    let (mut start, all) = (0, Span { from: 0, to: text.len(), is_rtl: Some(is_rtl), is_isolated: true, is_forced: false });
    for end in 0..=text.len() {
        if text.get(end).is_none_or(|c| *c == '\n') {
            run(text, spans, Span { from: start, to: end, ..all }, is_rtl as u8, &mut out);
            start = end + 1;
        }
    }
    out
}

/// One piece of a paragraph. The spans in it are worked out first and count as one character each. The spans stand in the order of their starts.
fn run(text: &[char], spans: &[Span], own: Span, level: u8, out: &mut (Vec<u8>, Vec<(usize, usize, u8)>)) {
    let base = if level % 2 == 1 { Way::Right } else { Way::Left };
    let (mut ways, mut places) = (Vec::new(), Vec::new());
    let (mut at, mut next) = (own.from, 0);
    while at < own.to {
        while spans.get(next).is_some_and(|span| span.from < at || span.from == span.to) {
            next += 1;
        }
        if let Some(span) = spans.get(next).filter(|span| span.from == at) {
            // An element that ends behind a break goes on after it.
            let span = Span { to: span.to.min(own.to), ..*span };
            let is_rtl = span.is_rtl.unwrap_or_else(|| {
                let first = text[span.from..span.to].iter().map(|c| way(*c)).find(|way| matches!(way, Way::Left | Way::Right | Way::Arabic));
                first.is_some_and(|way| way != Way::Left)
            });
            // The next level above this one that runs its way.
            let inner = level + if (level % 2 == 1) == is_rtl { 2 } else { 1 };
            run(text, &spans[next + 1..], span, inner, out);
            ways.push(if span.is_isolated { Way::Other } else if is_rtl { Way::Right } else { Way::Left });
            places.push(Err(span));
            at = span.to;
            next += 1;
            continue;
        }
        ways.push(if own.is_forced { base } else { way(text[at]) });
        places.push(Ok(at));
        at += 1;
    }
    let signs: Vec<char> = places.iter().map(|place| place.map_or('\u{FFFC}', |at: usize| text[at])).collect();
    resolve(&mut ways, &signs, base);
    for (way, place) in ways.iter().zip(places) {
        let own = level + match way {
            Way::Number | Way::ArabicNumber if base == Way::Left => 2,
            Way::Number | Way::ArabicNumber => 1,
            way => (*way != base) as u8,
        };
        match place {
            Ok(at) => out.0[at] = own,
            Err(span) if span.is_isolated => out.1.push((span.from, span.to, own)),
            Err(_) => {}
        }
    }
}

/// The rules W1 to N2. What is left is only Left, Right and the two kinds of numbers.
fn resolve(ways: &mut [Way], text: &[char], base: Way) {
    use Way::*;
    let (mut before, mut strong) = (base, base);
    for way in ways.iter_mut() {
        *way = match *way {
            Mark => before,
            Number if strong == Arabic => ArabicNumber,
            way => way,
        };
        before = *way;
        if matches!(way, Left | Right | Arabic) {
            strong = *way;
        }
    }
    for way in ways.iter_mut().filter(|way| **way == Arabic) {
        *way = Right;
    }
    for i in 1..ways.len().saturating_sub(1) {
        let (a, b) = (ways[i - 1], ways[i + 1]);
        if a == b && (a == Number && matches!(ways[i], Sign | Comma) || a == ArabicNumber && ways[i] == Comma) {
            ways[i] = a;
        }
    }
    let mut i = 0;
    while i < ways.len() {
        let end = i + ways[i..].iter().take_while(|way| **way == Unit).count();
        if end == i {
            i += 1;
            continue;
        }
        let is_beside = i > 0 && ways[i - 1] == Number || ways.get(end) == Some(&Number);
        ways[i..end].fill(if is_beside { Number } else { Other });
        i = end;
    }
    let mut strong = base;
    for way in ways.iter_mut() {
        match *way {
            Sign | Comma | Unit => *way = Other,
            Left | Right => strong = *way,
            Number if strong == Left => *way = Left,
            _ => {}
        }
    }
    brackets(ways, text, base);
    let side = |way: Way| if way == Left { Left } else { Right };
    let mut i = 0;
    while i < ways.len() {
        let end = i + ways[i..].iter().take_while(|way| **way == Other).count();
        if end == i {
            i += 1;
            continue;
        }
        let first = if i > 0 { side(ways[i - 1]) } else { base };
        let last = ways.get(end).map_or(base, |way| side(*way));
        ways[i..end].fill(if first == last { first } else { base });
        i = end;
    }
}

/// N0: both brackets of a pair run the same way.
fn brackets(ways: &mut [Way], text: &[char], base: Way) {
    let (mut open, mut pairs): (Vec<(char, usize)>, Vec<(usize, usize)>) = (Vec::new(), Vec::new());
    for (i, c) in text.iter().enumerate().filter(|(i, _)| ways[*i] == Way::Other) {
        match c {
            '(' => open.push((')', i)),
            '[' => open.push((']', i)),
            '{' => open.push(('}', i)),
            ')' | ']' | '}' => {
                if let Some(at) = open.iter().rposition(|(end, _)| end == c) {
                    pairs.push((open[at].1, i));
                    open.truncate(at);
                }
            }
            _ => {}
        }
    }
    pairs.sort_unstable();
    let side = |way: Way| match way {
        Way::Other => None,
        Way::Left => Some(Way::Left),
        _ => Some(Way::Right),
    };
    for (from, to) in pairs {
        let inside = |wanted: bool| ways[from + 1..to].iter().filter_map(|way| side(*way)).any(|way| (way == base) == wanted);
        if inside(true) {
            (ways[from], ways[to]) = (base, base);
        } else if inside(false) {
            let before = ways[..from].iter().rev().find_map(|way| side(*way)).unwrap_or(base);
            (ways[from], ways[to]) = (before, before);
        }
    }
}
