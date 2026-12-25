//! Counters, how their values are written, and quotes: https://drafts.csswg.org/css-lists/ and css-counter-styles.

use crate::parse::names as n;
use crate::parse::tree::{NodeId, Ns, Tree};
use crate::style::properties::{Computed, CounterStyle, Display, Quotes};
use std::rc::Rc;

struct Counter {
    name: Rc<str>,
    /// How deep the element stands that made it. It lives as long as the parent of that element is open.
    level: usize,
    value: i32,
    /// What a list item adds.
    step: i32,
}

/// The counters at one point of the page.
#[derive(Default)]
pub struct Counters {
    all: Vec<Counter>,
    level: usize,
    pub quotes: usize,
}

const ITEM: &str = "list-item";

impl Counters {
    /// Comes to an element, or to a part such as ::before, which has no node.
    pub fn enter(&mut self, tree: &Tree, node: Option<NodeId>, style: &Computed) {
        self.level += 1;
        let extra = &style.extra;
        let names = |counters: &[(Rc<str>, i32)]| counters.iter().any(|(name, _)| **name == *ITEM);
        let element = node.and_then(|node| tree.element(node).filter(|e| e.ns == Ns::Html).map(|e| (node, e.name)));
        let number = |node, name| tree.attr(node, name).and_then(|text| text.trim().parse::<i32>().ok());
        if let Some((node, name @ (n::OL | n::UL | n::MENU | n::DIR))) = element
            && !names(&extra.counter_reset.0)
        {
            let is_reversed = name == n::OL && tree.attr(node, n::REVERSED).is_some();
            let step = if is_reversed { -1 } else { 1 };
            let start = number(node, n::START).filter(|_| name == n::OL);
            let start = start.unwrap_or_else(|| if is_reversed { items_of(tree, node) } else { 1 });
            self.reset(&ITEM.into(), start.saturating_sub(step), step);
        }
        for (name, value) in &extra.counter_reset.0 {
            self.reset(name, *value, 1);
        }
        for (name, value) in &extra.counter_increment.0 {
            let counter = self.last(name);
            counter.value = counter.value.checked_add(*value).unwrap_or(counter.value);
        }
        if is_list_item(style.layout.display) && !names(&extra.counter_increment.0) {
            let counter = self.last(&ITEM.into());
            counter.value = counter.value.saturating_add(counter.step);
        }
        if let Some((node, n::LI)) = element
            && let Some(value) = number(node, n::VALUE)
        {
            self.last(&ITEM.into()).value = value;
        }
        for (name, value) in &extra.counter_set.0 {
            self.last(name).value = *value;
        }
    }

    pub fn leave(&mut self) {
        while self.all.last().is_some_and(|last| last.level > self.level) {
            self.all.pop();
        }
        self.level -= 1;
    }

    fn reset(&mut self, name: &Rc<str>, value: i32, step: i32) {
        match self.all.iter_mut().rfind(|counter| counter.name == *name).filter(|counter| counter.level == self.level) {
            Some(counter) => (counter.value, counter.step) = (value, step),
            None => self.all.push(Counter { name: name.clone(), level: self.level, value, step }),
        }
    }

    /// The innermost counter of this name, made here if there is none.
    fn last(&mut self, name: &Rc<str>) -> &mut Counter {
        let place = self.all.iter().rposition(|counter| counter.name == *name).unwrap_or_else(|| {
            self.all.push(Counter { name: name.clone(), level: self.level, value: 0, step: 1 });
            self.all.len() - 1
        });
        &mut self.all[place]
    }

    pub fn item(&self) -> i32 {
        self.all.iter().rfind(|counter| *counter.name == *ITEM).map_or(0, |counter| counter.value)
    }

    /// What counter() writes, or counters() with something between.
    pub fn write(&self, name: &str, between: Option<&str>, style: &CounterStyle) -> String {
        let mut values: Vec<i32> = self.all.iter().filter(|counter| *counter.name == *name).map(|counter| counter.value).collect();
        if values.is_empty() {
            values.push(0);
        }
        let first = if between.is_some() { 0 } else { values.len() - 1 };
        let texts: Vec<String> = values[first..].iter().map(|value| written(style, *value).0).collect();
        texts.join(between.unwrap_or(""))
    }

    /// The next quote of an element. A silent one only counts.
    pub fn quote(&mut self, is_open: bool, is_silent: bool, quotes: &Quotes, language: Option<&str>) -> String {
        if !is_open {
            if self.quotes == 0 {
                return String::new();
            }
            self.quotes -= 1;
        }
        let depth = self.quotes;
        self.quotes += is_open as usize;
        let pick = |open: &str, close: &str| if is_open { open.to_string() } else { close.to_string() };
        match quotes {
            _ if is_silent => String::new(),
            Quotes::None => String::new(),
            Quotes::Pairs(pairs) => pairs.get(depth.min(pairs.len() - 1)).map_or(String::new(), |(open, close)| pick(open, close)),
            Quotes::Auto => {
                let marks: Vec<char> = quotes_of(language.unwrap_or("")).chars().collect();
                let at = depth.min(1) * 2;
                pick(&marks[at].to_string(), &marks[at + 1].to_string())
            }
        }
    }
}

pub fn is_list_item(display: Display) -> bool {
    use Display::*;
    matches!(display, ListItem | FlowRootListItem | InlineListItem | InlineBlockListItem)
}

/// How many items a list has itself, and not a list in it.
fn items_of(tree: &Tree, list: NodeId) -> i32 {
    let mut count = 0;
    let mut open: Vec<NodeId> = tree.children(list).collect();
    while let Some(node) = open.pop() {
        match tree.element(node).map(|e| e.name) {
            Some(n::OL | n::UL | n::MENU | n::DIR) => continue,
            Some(n::LI) => count += 1,
            _ => {}
        }
        open.extend(tree.children(node));
    }
    count
}

/// The quotes of a language, outer and inner. Their widths are those that Chromium shows.
fn quotes_of(language: &str) -> &'static str {
    let language = language.to_ascii_lowercase();
    match language.split('-').next().unwrap_or("") {
        "fr" if language != "fr-ca" => "«»«»",
        "pt" if language != "pt-pt" => "“”‘’",
        "de" | "cs" | "sk" | "sl" | "is" | "et" => "„“‚‘",
        "fr" | "it" | "pt" | "el" | "ca" | "fa" => "«»“”",
        "ru" | "uk" => "«»„“",
        "nb" | "no" | "nn" => "«»‘’",
        "pl" | "ro" => "„”«»",
        "hu" => "„”»«",
        "bg" | "lt" => "„“„“",
        "hr" => "„”‚’",
        "sr" => "„”’’",
        "sv" | "fi" | "he" => "””’’",
        "nl" => "‘’’’",
        "ja" => "「」『』",
        _ => "“”‘’",
    }
}

const NUMERIC: &[(&str, u32)] = &[
    ("arabic-indic", 0x660), ("persian", 0x6F0), ("devanagari", 0x966), ("bengali", 0x9E6), ("gurmukhi", 0xA66), ("gujarati", 0xAE6),
    ("oriya", 0xB66), ("tamil", 0xBE6), ("telugu", 0xC66), ("kannada", 0xCE6), ("malayalam", 0xD66), ("thai", 0xE50), ("lao", 0xED0),
    ("tibetan", 0xF20), ("myanmar", 0x1040), ("khmer", 0x17E0), ("cambodian", 0x17E0), ("mongolian", 0x1810),
];
const ROMAN: &[(i32, &str)] = &[
    (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"),
    (1, "i"),
];
const HIRAGANA: &str = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわゐゑをん";
const IROHA: &str = "いろはにほへとちりぬるをわかよたれそつねならむうゐのおくやまけふこえてあさきゆめみしゑひもせす";
const GEORGIAN: &str = "აბგდევზჱთიკლმნჲოპჟრსტჳფქღყშჩცძწჭხჴჯჰჵ";
const HEBREW: &str = "אבגדהוזחטיכלמנסעפצ";

/// A value in a counter style, and what stands after it in a marker.
pub fn written(style: &CounterStyle, value: i32) -> (String, &'static str) {
    let name = match style {
        CounterStyle::None => return (String::new(), ""),
        CounterStyle::Text(text) => return (text.to_string(), ""),
        CounterStyle::Symbols(symbols) => return (symbolic(symbols, value).unwrap_or(value.to_string()), " "),
        CounterStyle::Name(name) => &**name,
    };
    let east = |text: Option<String>| (text.unwrap_or_else(|| numeric(&"〇一二三四五六七八九".chars().collect::<Vec<_>>(), value)), "、");
    let letters = |letters: &str| alphabetic(&letters.chars().collect::<Vec<_>>(), value);
    let katakana = |text: &str| text.chars().filter_map(|c| char::from_u32(c as u32 + 0x60)).collect::<String>();
    let text = match name {
        "disc" => return ("•".into(), " "),
        "circle" => return ("◦".into(), " "),
        "square" => return ("▪".into(), " "),
        "disclosure-open" => return ("▾".into(), " "),
        "disclosure-closed" => return ("▸".into(), " "),
        "cjk-decimal" => return if value < 0 { (value.to_string(), "、") } else { east(None) },
        "hiragana" => return east(letters(HIRAGANA)),
        "hiragana-iroha" => return east(letters(IROHA)),
        "katakana" => return east(letters(&katakana(HIRAGANA))),
        "katakana-iroha" => return east(letters(&katakana(IROHA))),
        "cjk-earthly-branch" => return east(fixed("子丑寅卯辰巳午未申酉戌亥", value)),
        "cjk-heavenly-stem" => return east(fixed("甲乙丙丁戊己庚辛壬癸", value)),
        "decimal-leading-zero" => Some(format!("{}{:02}", if value < 0 { "-" } else { "" }, value.unsigned_abs())),
        "lower-alpha" | "lower-latin" => letters("abcdefghijklmnopqrstuvwxyz"),
        "upper-alpha" | "upper-latin" => letters("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        "lower-greek" => letters("αβγδεζηθικλμνξοπρστυφχψω"),
        "lower-roman" => roman(value),
        "upper-roman" => roman(value).map(|text| text.to_uppercase()),
        "armenian" | "upper-armenian" => by_place(value, 9999, |i| char::from_u32(0x531 + i)),
        "lower-armenian" => by_place(value, 9999, |i| char::from_u32(0x561 + i)),
        "georgian" => by_place(value, 19999, |i| GEORGIAN.chars().nth(i as usize)),
        "hebrew" => hebrew(value),
        _ => NUMERIC.iter().find(|(known, _)| *known == name).map(|(_, zero)| {
            let digits: Vec<char> = (0..10).filter_map(|i| char::from_u32(zero + i)).collect();
            numeric(&digits, value)
        }),
    };
    (text.unwrap_or_else(|| value.to_string()), ". ")
}

fn numeric(digits: &[char], value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let (mut rest, mut out) = (value.unsigned_abs() as usize, Vec::new());
    while rest > 0 || out.is_empty() {
        out.push(digits[rest % digits.len()]);
        rest /= digits.len();
    }
    sign.chars().chain(out.into_iter().rev()).collect()
}

fn alphabetic(letters: &[char], value: i32) -> Option<String> {
    let (mut rest, mut out) = (usize::try_from(value).ok().filter(|value| *value > 0)?, Vec::new());
    while rest > 0 {
        out.push(letters[(rest - 1) % letters.len()]);
        rest = (rest - 1) / letters.len();
    }
    Some(out.into_iter().rev().collect())
}

fn fixed(letters: &str, value: i32) -> Option<String> {
    letters.chars().nth(usize::try_from(value).ok()?.checked_sub(1)?).map(String::from)
}

fn roman(value: i32) -> Option<String> {
    let (mut rest, mut out) = (Some(value).filter(|value| (1..4000).contains(value))?, String::new());
    for (weight, text) in ROMAN {
        while rest >= *weight {
            out.push_str(text);
            rest -= weight;
        }
    }
    Some(out)
}

/// One letter for each of the digits, nine for the ones, nine for the tens and so on.
fn by_place(value: i32, most: i32, letter: impl Fn(u32) -> Option<char>) -> Option<String> {
    let value = Some(value).filter(|value| (1..=most).contains(value))? as u32;
    let digit = |place: u32| (value / 10u32.pow(place) % 10).checked_sub(1).and_then(|digit| letter(place * 9 + digit));
    // Only Georgian has a letter for ten thousand.
    let first = if value >= 10000 { letter(36) } else { None };
    Some(first.into_iter().chain((0..4).rev().filter_map(digit)).collect())
}

fn hebrew(value: i32) -> Option<String> {
    let value = Some(value).filter(|value| (1..=10999).contains(value))?;
    let letter = |i: i32| HEBREW.chars().nth(i as usize);
    let mut out = String::new();
    if value >= 1000 {
        out.extend(if value >= 10000 { letter(9) } else { letter(value / 1000 - 1) });
        out.push('׳');
    }
    let mut rest = value % 1000;
    for (weight, c) in [(400, 'ת'), (300, 'ש'), (200, 'ר'), (100, 'ק')] {
        while rest >= weight {
            out.push(c);
            rest -= weight;
        }
    }
    // 15 and 16 would spell the name of God.
    if matches!(rest, 15 | 16) {
        out.push('ט');
        rest -= 9;
    } else if rest >= 10 {
        out.extend(letter(rest / 10 + 8));
        rest %= 10;
    }
    out.extend((rest > 0).then(|| letter(rest - 1)).flatten());
    Some(out)
}

/// symbols(), written as a kind and the texts in quotes.
fn symbolic(written: &str, value: i32) -> Option<String> {
    let texts: Vec<&str> = written.split('"').skip(1).step_by(2).collect();
    let (kind, count) = (written.split(' ').next().unwrap_or(""), texts.len() as i32);
    let digits: Vec<char> = (0..count as u32).filter_map(char::from_u32).collect();
    let spelled = |text: String| text.chars().map(|c| texts.get(c as usize).copied().unwrap_or("-")).collect::<String>();
    match kind {
        _ if count == 0 => None,
        "cyclic" => Some(texts[(value - 1).rem_euclid(count) as usize].into()),
        "fixed" => texts.get(usize::try_from(value).ok()?.checked_sub(1)?).map(|text| text.to_string()),
        "numeric" if count > 1 => Some(spelled(numeric(&digits, value))),
        "alphabetic" if count > 1 => alphabetic(&digits, value).map(spelled),
        _ if (1..=1000).contains(&value) => Some(texts[((value - 1) % count) as usize].repeat(((value - 1) / count + 1) as usize)),
        _ => None,
    }
}
