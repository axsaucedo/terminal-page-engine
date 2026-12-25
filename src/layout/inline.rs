//! What stands in the lines of a box as one row of characters: white space folded, letters transformed, each with its width and with the
//! places where a line may end.

use super::tree::{BoxId, BoxTree, Kind, is_away, is_out_of_flow};
use crate::parse::names as n;
use crate::parse::tree::{Data, NodeId, Tree};
use crate::style::properties::{Computed, DecorationBreak, Direction, Hyphens, LineBreak, TextTransform, TextWrapMode, UnicodeBidi, WhiteSpaceCollapse, WordBreak};
use crate::text::bidi::{Span, levels};
use crate::text::breaks::{class, opportunities};
use crate::text::font::{Fonts, Metrics};
use crate::text::shape::{is_cut, shape};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Text,
    /// An inline box begins or ends.
    Open,
    Close,
    /// A box that stands in the line like one big letter.
    Atomic,
    /// Absolute, so it only marks a place.
    Away,
    /// It leaves the line and makes the ones beside it shorter.
    Float,
    Break,
    /// wbr: a line may end here.
    Chance,
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub part: Part,
    pub id: BoxId,
    /// Its characters. An atomic box has U+FFFC, a break has a newline, and the others have none.
    pub from: usize,
    pub to: usize,
}

#[derive(Default)]
pub struct Content {
    pub items: Vec<Item>,
    pub text: Vec<char>,
    /// Where a space folded into one that does not wrap, although it does itself. A line may end there.
    chances: Vec<usize>,
    /// Whether a line may end before each character.
    pub breaks: Vec<bool>,
    /// Where each character ends, as if all stood on one line. Tabs and atomic boxes are 0 wide here.
    pub ends: Vec<f64>,
    /// What each is wider because of the one before it, and because of the one after it.
    pub pairs: Vec<[f32; 2]>,
    /// The fonts that stand in for others, from where to where.
    pub others: Vec<(usize, usize, Metrics)>,
    /// The way that each character runs, as an even or an odd level. Empty if all run as the box does and that is to the right.
    pub levels: Vec<u8>,
    /// Whether an inline box in it has all its edges on each of its lines.
    pub has_clone: bool,
}

/// Rounded up to 1/64 pixel. A sum of many widths may be a hair too large.
pub fn up(width: f64) -> f32 {
    ((width * 64.0 - 0.001).ceil() / 64.0) as f32
}

/// The characters of a text that a script or an address may hide in it but nobody sees.
fn is_dropped(c: char) -> bool {
    c == '\r' || c == '\0'
}

impl Content {
    /// Without widths, which is enough to print the text.
    pub fn of(tree: &Tree, boxes: &BoxTree, id: BoxId) -> Content {
        let mut out = Content::default();
        // Spaces that fold vanish at the start of the lines.
        let mut state = State { after_space: true, after_letter: false };
        out.add(tree, boxes, id, &mut state);
        out.trim(boxes);
        out
    }

    pub fn measured(tree: &Tree, boxes: &BoxTree, id: BoxId, fonts: &Fonts) -> Content {
        let mut out = Content::of(tree, boxes, id);
        let mut owners = vec![id; out.text.len()];
        let mut widths = Vec::with_capacity(out.text.len());
        let mut language = (None, None);
        let mut around = vec![id];
        for item in &out.items {
            match item.part {
                Part::Open => around.push(item.id),
                Part::Close => _ = around.pop(),
                _ => {}
            }
            // What stands beside a box in the line is up to the element around it.
            let owner = if item.part == Part::Text { item.id } else { around.last().copied().unwrap_or(id) };
            owners[item.from..item.to].fill(owner);
            let boxed = &boxes.boxes[item.id];
            if item.part == Part::Text {
                if let Kind::Text(node) = boxed.kind
                    && language.0 != tree[node].parent
                {
                    language = (tree[node].parent, language_of(tree, tree[node].parent));
                }
                let shaped = shape(fonts, &out.text[item.from..item.to], &boxed.style, language.1);
                widths.extend(shaped.widths);
                out.pairs.resize(item.from, [0.0; 2]);
                out.pairs.extend(shaped.pairs);
                out.others.extend(shaped.others.iter().map(|(from, to, other)| (from + item.from, to + item.from, *other)));
            } else {
                widths.resize(item.to, 0.0);
            }
        }
        let style = |i: usize| &boxes.boxes[owners[i]].style.text;
        out.breaks = opportunities(&out.text, |i| (style(i).word_break, style(i).line_break));
        for i in 1..out.text.len() {
            // The text before the place decides whether a line may end there.
            let before = style(i - 1);
            let is_hyphen = out.text[i - 1] == '\u{AD}' && before.hyphens == Hyphens::None;
            let is_kept = before.white_space_collapse == WhiteSpaceCollapse::BreakSpaces && out.text[i - 1] == ' ';
            // A space that wraps lets go of one that does not.
            let is_kept = is_kept || out.text[i - 1] == ' ' && out.text[i] == ' ' && style(i).text_wrap_mode == TextWrapMode::Nowrap;
            out.breaks[i] = (out.breaks[i] || is_kept) && before.text_wrap_mode == TextWrapMode::Wrap && !is_hyphen;
        }
        out.chances.extend(out.items.iter().filter(|item| item.part == Part::Chance).map(|item| item.to));
        for i in std::mem::take(&mut out.chances) {
            if i > 0 && out.text.get(i).is_some_and(|c| !c.is_whitespace()) {
                out.breaks[i] = true;
            }
        }
        out.levels = out.levels(boxes, id);
        out.has_clone = out.items.iter().any(|item| boxes.boxes[item.id].style.extra.box_decoration_break == DecorationBreak::Clone);
        let mut sum = 0.0;
        out.pairs.resize(out.text.len(), [0.0; 2]);
        out.ends = widths.into_iter().map(|width| {
            sum += width;
            sum
        }).collect();
        out
    }

    fn levels(&self, boxes: &BoxTree, id: BoxId) -> Vec<u8> {
        let mut open = Vec::new();
        let mut spans = Vec::new();
        for item in self.items.iter().filter(|item| matches!(item.part, Part::Open | Part::Close)) {
            let style = &boxes.boxes[item.id].style;
            let bidi = style.layout.unicode_bidi;
            if bidi == UnicodeBidi::Normal {
                continue;
            }
            if item.part == Part::Open {
                open.push(spans.len());
                spans.push(Span {
                    from: item.from,
                    to: item.from,
                    is_rtl: (bidi != UnicodeBidi::Plaintext).then_some(style.text.direction == Direction::Rtl),
                    is_isolated: !matches!(bidi, UnicodeBidi::Embed | UnicodeBidi::BidiOverride),
                    is_forced: matches!(bidi, UnicodeBidi::BidiOverride | UnicodeBidi::IsolateOverride),
                });
            } else if let Some(span) = open.pop() {
                spans[span].to = item.from;
            }
        }
        levels(&self.text, &spans, boxes.boxes[id].style.text.direction == Direction::Rtl)
    }

    /// How far a character is from the start of a piece that goes from one place to another. What the first and the last letter have
    /// because of letters on other lines does not count, but Chromium keeps what the last one has because of a space.
    pub fn reach(&self, from: usize, to: usize, at: usize) -> f64 {
        if at == from {
            return 0.0;
        }
        let start = if from == 0 { 0.0 } else { self.ends[from - 1] };
        let lost = self.pairs[from][0] + if at == to && self.text.get(to) != Some(&' ') { self.pairs[to - 1][1] } else { 0.0 };
        self.ends[at - 1] - start - lost as f64
    }

    /// How wide a piece is.
    pub fn width(&self, from: usize, to: usize) -> f32 {
        up(self.reach(from, to, to))
    }

    /// Takes away a space that folds and is the last of a block or stands before a break.
    fn trim(&mut self, boxes: &BoxTree) {
        let end = self.text.len();
        let Some(last) = self.items.iter().rposition(|item| item.from < item.to) else { return };
        let item = self.items[last];
        if item.part == Part::Text && self.text[end - 1] == ' ' && vanishes(' ', &boxes.boxes[item.id].style) {
            self.text.pop();
            self.items[last].to -= 1;
            for item in &mut self.items[last + 1..] {
                (item.from, item.to) = (end - 1, end - 1);
            }
        }
    }

    fn add(&mut self, tree: &Tree, boxes: &BoxTree, parent: BoxId, state: &mut State) {
        for &id in &boxes.boxes[parent].children {
            let boxed = &boxes.boxes[id];
            let from = self.text.len();
            let item = |out: &mut Content, part| out.items.push(Item { part, id, from, to: out.text.len() });
            match boxed.kind {
                Kind::Text(node) => {
                    if let Data::Text(text) = &tree[node].data {
                        self.fold(text, &boxed.style, state);
                    }
                    item(self, Part::Text);
                }
                Kind::Generated => {
                    self.fold(&generated(&boxed.style), &boxed.style, state);
                    item(self, Part::Text);
                }
                Kind::Break => {
                    self.trim(boxes);
                    let from = self.text.len();
                    let item = |out: &mut Content, part| out.items.push(Item { part, id, from, to: out.text.len() });
                    self.text.push('\n');
                    item(self, Part::Break);
                    *state = State { after_space: true, after_letter: false };
                }
                Kind::Chance => {
                    self.text.push('\u{200B}');
                    item(self, Part::Chance);
                }
                Kind::Inline => {
                    item(self, Part::Open);
                    self.add(tree, boxes, id, state);
                    let end = self.text.len();
                    self.items.push(Item { part: Part::Close, id, from: end, to: end });
                }
                _ if is_away(&boxed.style) => item(self, Part::Away),
                _ if is_out_of_flow(&boxed.style) => item(self, Part::Float),
                _ => {
                    self.text.push('\u{FFFC}');
                    item(self, Part::Atomic);
                    *state = State { after_space: false, after_letter: false };
                }
            }
        }
    }

    /// White space as CSS Text 4 says, and the transformed letters.
    fn fold(&mut self, text: &str, style: &Computed, state: &mut State) {
        use WhiteSpaceCollapse::*;
        let collapse = style.text.white_space_collapse;
        let mut chars = text.chars().filter(|c| !is_dropped(*c)).peekable();
        while let Some(c) = chars.next() {
            let is_white = matches!(c, ' ' | '\t' | '\n' | '\x0C');
            if !is_white {
                self.transform(c, style.text.text_transform, state);
                state.after_space = false;
                continue;
            }
            state.after_letter = false;
            if matches!(collapse, Preserve | BreakSpaces) {
                self.text.push(if c == '\x0C' { ' ' } else { c });
                // What folds after it still sees a space, but one that is kept.
                state.after_space = c == '\n';
                continue;
            }
            let mut has_newline = c == '\n';
            while let Some(next) = chars.next_if(|c| matches!(c, ' ' | '\t' | '\n' | '\x0C')) {
                has_newline |= next == '\n';
                if next == '\n' && collapse == PreserveBreaks {
                    self.text.push('\n');
                }
            }
            if collapse == PreserveBreaks && has_newline {
                if c == '\n' {
                    self.text.push('\n');
                }
                state.after_space = true;
                continue;
            }
            // A line break in the source after a place without width is no space. Chromium keeps the one between Chinese letters.
            let is_dropped = has_newline && self.text.last() == Some(&'\u{200B}');
            if !state.after_space && !is_dropped {
                self.text.push(' ');
                state.after_space = true;
            } else if style.text.text_wrap_mode == TextWrapMode::Wrap {
                self.chances.push(self.text.len());
            }
        }
    }

    fn transform(&mut self, c: char, how: TextTransform, state: &mut State) {
        let is_first = !state.after_letter;
        // An apostrophe is in a word.
        state.after_letter = c.is_alphanumeric() && !is_east(c) || state.after_letter && (matches!(c, '\'' | '\u{2019}' | '\u{AD}') || class(c) == b'M');
        match how {
            TextTransform::Uppercase => self.text.extend(c.to_uppercase()),
            TextTransform::Lowercase => self.text.extend(c.to_lowercase()),
            TextTransform::Capitalize if is_first => {
                let mut upper = c.to_uppercase();
                self.text.extend(upper.next());
                self.text.extend(upper.flat_map(char::to_lowercase));
            }
            _ => self.text.push(c),
        }
    }
}

struct State {
    /// Another space that folds would vanish.
    after_space: bool,
    after_letter: bool,
}

/// The text of ::before or ::after.
pub fn generated(style: &Computed) -> String {
    use crate::style::properties::{Content, ContentPart};
    let Content::Parts(parts, _) = &style.extra.content else { return String::new() };
    parts.iter().filter_map(|part| if let ContentPart::Text(text) = part { Some(&**text) } else { None }).collect()
}

fn language_of(tree: &Tree, node: Option<NodeId>) -> Option<&str> {
    let mut at = node;
    while let Some(node) = at {
        if let Some(language) = tree.attr(node, n::LANG) {
            return Some(language).filter(|language| !language.is_empty());
        }
        at = tree[node].parent;
    }
    None
}

/// Whether a line may end within the characters of a word if nothing else fits.
pub fn may_split(style: &Computed, for_width: bool) -> bool {
    use crate::style::properties::OverflowWrap;
    let text = &style.text;
    text.text_wrap_mode == TextWrapMode::Wrap
        && (text.overflow_wrap == OverflowWrap::Anywhere
            || text.word_break == WordBreak::BreakWord
            || text.line_break == LineBreak::Anywhere
            || !for_width && text.overflow_wrap == OverflowWrap::BreakWord)
}

/// Whether a character of a text folds or hangs at the end of a line.
pub fn hangs(c: char, style: &Computed) -> bool {
    c == ' ' && style.text.white_space_collapse != WhiteSpaceCollapse::BreakSpaces
        || c == '\t' && style.text.white_space_collapse == WhiteSpaceCollapse::Preserve
}

/// Whether a space at the end of a line goes away.
pub fn vanishes(c: char, style: &Computed) -> bool {
    c == ' ' && matches!(style.text.white_space_collapse, WhiteSpaceCollapse::Collapse | WhiteSpaceCollapse::PreserveBreaks)
}

/// Whether a character is of the kind that Chinese and Japanese set without spaces.
fn is_east(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{A4CF}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FFEF}' | '\u{20000}'..='\u{3FFFF}')
}

/// How many places at a character a justified line makes wider: at a space, and on both sides of a Chinese letter.
pub fn gaps(text: &[char], i: usize) -> usize {
    let is_space = |c: char| matches!(c, ' ' | '\u{A0}');
    if !is_east(text[i]) {
        return is_space(text[i]) as usize;
    }
    let is_alone = i > 0 && !is_east(text[i - 1]) && !is_space(text[i - 1]) && !text[i - 1].is_control();
    1 + is_alone as usize
}

pub fn is_tab(c: char) -> bool {
    is_cut(c) && c == '\t'
}
