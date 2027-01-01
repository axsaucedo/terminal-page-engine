//! Where a line may end: UAX 14, and Chromium's own rule between two ASCII characters.

use super::break_table::CLASSES;
use crate::style::properties::{LineBreak, WordBreak};
use std::sync::OnceLock;

/// The class of a character as a letter, as suite/linebreaks.py names them.
pub fn class(c: char) -> u8 {
    static TABLE: OnceLock<Vec<(u32, u8)>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let (mut out, mut at, mut count) = (Vec::new(), 0u32, 0u32);
        let mut letter = 0;
        for byte in CLASSES.bytes().chain([0]) {
            if byte.is_ascii_digit() {
                count = count * 10 + (byte - b'0') as u32;
                continue;
            }
            if letter != 0 {
                out.push((at, letter));
                at += count.max(1);
            }
            (letter, count) = (byte, 0);
        }
        out.push((at, b'A'));
        out
    });
    let after = table.partition_point(|(start, _)| *start <= c as u32);
    table[after.max(1) - 1].1
}

/// Between two ASCII characters that are no spaces, as measured in Chromium for all pairs. The bool says whether a letter or digit is before both.
fn ascii(a: u8, b: u8, after_word: bool) -> bool {
    match a {
        b'-' => (after_word || !b.is_ascii_digit()) && !b"!$),./:;?]}".contains(&b),
        b'?' => !b"!\"'),./:;?]}".contains(&b),
        b'!' | b'"' | b'#' | b'%' | b'&' | b')' | b'*' | b'+' | b',' | b'.' | b':' | b';' | b'=' | b'>' | b'\\' | b']' | b'|'
        | b'}' | b'~' => b"(<[{".contains(&b),
        _ => false,
    }
}

/// A mark that belongs to the character before it.
pub fn is_joined(before: char, c: char) -> bool {
    // An emoji that is joined, a colour of skin, and the marks.
    before == '\u{200D}' && class(c) != b'A' || matches!(class(c), b'M' | b'z' | b'm') && c != '\u{200B}'
}

/// For each character whether a line may end before it. The rules are those of the text that each character is in.
pub fn opportunities(text: &[char], rules: impl Fn(usize) -> (WordBreak, LineBreak)) -> Vec<bool> {
    let mut out = vec![false; text.len()];
    // The class before, past marks, and the class that was before that one.
    let (mut before, mut earlier) = (0u8, 0u8);
    let mut flags = 0;
    let mut in_number = false;
    for (i, &c) in text.iter().enumerate() {
        let (word_break, line_break) = rules(i);
        let mut now = class(c);
        now = match (now, line_break) {
            (b'J', LineBreak::Strict) => b'N',
            (b'J', _) => b'i',
            // Iteration marks and the like may begin a line only where the page is loose.
            (b'N', LineBreak::Loose) if matches!(c, '\u{3005}' | '\u{303B}' | '\u{309D}' | '\u{309E}' | '\u{30FD}' | '\u{30FE}' | '\u{301C}' | '\u{30A0}') => b'i',
            _ => now,
        };
        let is_mark = matches!(now, b'M' | b'z');
        if i == 0 {
            (before, flags) = (if is_mark { b'A' } else { now }, (now == b'r') as u32);
            in_number = now == b'U';
            continue;
        }
        let last = text[i - 1];
        let is_word = |class: u8| matches!(class, b'A' | b'H' | b'U');
        if last == '\u{FFFC}' || c == '\u{FFFC}' {
            // Chromium ends a line on both sides of a box, whatever stands there.
            out[i] = !is_space(now);
        } else if line_break == LineBreak::Anywhere {
            out[i] = !is_joined(last, c) && c != ' ' || last == ' ';
        } else if last == ' ' || last == '\t' {
            // Chromium ends a line after any space, whatever comes next.
            out[i] = !matches!(now, b'S' | b'K' | b'L' | b'R' | b'Z') && c != '\t';
        } else if last.is_ascii() && c.is_ascii() && word_break != WordBreak::BreakAll {
            out[i] = c != ' ' && ascii(last as u8, c as u8, is_word(earlier) && i > 1 && text[i - 2].is_ascii_alphanumeric());
        } else {
            let wide = |class: u8| if word_break == WordBreak::BreakAll && is_word(class) { b'i' } else { class };
            let next = text.get(i + 1).map_or(b'S', |c| class(*c));
            let (a, b) = (wide(before), wide(now));
            out[i] = !is_mark_on(is_mark, before) && last != '\u{200D}' && pair(a, b, earlier, next, flags, in_number);
            let is_letter = |class: u8| is_word(class) || matches!(class, b'i' | b'j' | b't' | b'v' | b'N');
            if word_break == WordBreak::KeepAll && is_letter(before) && is_letter(now) {
                out[i] = false;
            }
        }
        if is_mark && !is_space(before) {
            continue;
        }
        let now = if is_mark { b'A' } else { now };
        flags = if now == b'r' { flags + 1 } else { 0 };
        in_number = now == b'U' || in_number && matches!(now, b'Y' | b's' | b'c' | b'd');
        (earlier, before) = (before, now);
    }
    out
}

fn is_space(class: u8) -> bool {
    matches!(class, b'S' | b'K' | b'L' | b'R' | b'Z' | 0)
}

fn is_mark_on(is_mark: bool, before: u8) -> bool {
    is_mark && !is_space(before)
}

/// The numbers are those of the rules in UAX 14. Flags counts the regional letters up to the first class.
fn pair(a: u8, b: u8, earlier: u8, next: u8, flags: u32, in_number: bool) -> bool {
    let is_word = |class: u8| matches!(class, b'A' | b'H');
    let is_wide = |class: u8| matches!(class, b'i' | b'N' | b'j' | b't' | b'v' | b'E' | b'm' | b'o' | b'D' | b'c');
    let is_picture = |class: u8| matches!(class, b'i' | b'E' | b'm');
    let is_hangul = |class: u8| matches!(class, b'j' | b't' | b'v');
    match (a, b) {
        (b'K' | b'L' | b'R', _) => true,                                            // 4, 5
        (_, b'K' | b'L' | b'R' | b'S' | b'Z') => false,                             // 6, 7
        (b'Z', _) => true,                                                          // 8
        (_, b'W') | (b'W', _) | (b'G', _) => false,                                 // 11, 12
        (a, b'G') => matches!(a, b'S' | b'B' | b'h'),                               // 12a
        (_, b'c' | b'd' | b'D' | b'X' | b'Y') => false,                             // 13
        (b'O' | b'o' | b'q', _) => false,                                           // 14, 15a
        (_, b'f') if is_space(next) || matches!(next, b'G' | b'W' | b'c' | b'd' | b'D' | b'Q' | b'f' | b'X' | b's' | b'Y') => false, // 15b
        (_, b's') => false,                                                         // 15d
        (b'c' | b'd' | b'D', b'N') => false,                                        // 16
        (b'T', b'T') => false,                                                      // 17
        (_, b'Q' | b'f') | (b'Q', _) => false,                                      // 19
        (a, b'q') if !is_wide(a) || !is_wide(next) => false,                        // 19a
        (b'f', b) if !is_wide(b) || !is_wide(earlier) => false,                     // 19a
        (b'C', _) | (_, b'C') => true,                                              // 20
        (_, b'B' | b'h' | b'N') | (b'b', _) => false,                               // 21
        (b'h' | b'B', b) if earlier == b'H' && b != b'H' => false,                  // 21a
        (b'Y', b'H') => false,                                                      // 21b
        (_, b'n') => false,                                                         // 22
        (a, b'U') if is_word(a) => false,                                           // 23
        (b'U', b) if is_word(b) => false,                                           // 23
        (b'p', b) if is_picture(b) => false,                                        // 23a
        (a, b'P') if is_picture(a) => false,                                        // 23a
        (b'p' | b'P', b) if is_word(b) => false,                                    // 24
        (a, b'p' | b'P') if is_word(a) => false,                                    // 24
        (_, b'p' | b'P') if in_number => false,                                     // 25
        (b'p' | b'P', b'O') if next == b'U' => false,                               // 25
        (b'p' | b'P' | b'h' | b's', b'U') => false,                                 // 25
        (b'Y' | b'U', b'U') if in_number => false,                                  // 25
        (b'j', b'j' | b'v' | b't') | (b'v' | b't', b'v' | b't') => false,           // 26
        (a, b'P') if is_hangul(a) => false,                                         // 27
        (b'p', b) if is_hangul(b) => false,                                         // 27
        (a, b) if is_word(a) && is_word(b) => false,                                // 28
        (b's', b) if is_word(b) => false,                                           // 29
        (a, b'O') if is_word(a) || a == b'U' => false,                              // 30
        (b'd', b) if is_word(b) || b == b'U' => false,                              // 30
        (b'r', b'r') => flags.is_multiple_of(2),                                     // 30a
        (b'E', b'm') => false,                                                      // 30b
        _ => true,                                                                  // 31
    }
}
