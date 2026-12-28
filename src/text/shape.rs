//! How wide each character of a text is.

use super::breaks::{class, is_joined};
use crate::mac;
use super::font::{Faces, Fonts, Metrics};
use crate::style::values::Length;
use crate::style::properties::{Computed, Font, FontCaps, FontKerning, FontStyle, LineBreak, OverflowWrap, TextOrientation, WordBreak, WritingMode};

/// The widths of the characters, and the fonts that stand in for those that lack some.
#[derive(Default)]
pub struct Shaped {
    /// A letter that is drawn together with the one before it is 0 wide.
    pub widths: Vec<f64>,
    /// What each width has because of the character before it, and because of the one after it. At the end of a line that is gone.
    pub pairs: Vec<[f32; 2]>,
    /// From where to where, and the measures of the other font.
    pub others: Vec<(usize, usize, Metrics)>,
    /// What is drawn, from left to right in each piece of one font.
    pub glyphs: Vec<Glyph>,
}

pub struct Glyph {
    pub font: mac::Font,
    pub id: u16,
    /// The character that it stands for, or the first one of several.
    pub at: usize,
    /// From the place of the character, to the right and up.
    pub off: (f32, f32),
    pub is_emoji: bool,
    /// The page asks for a bold or a leaning font, and there is none.
    pub is_thicker: bool,
    pub leans: bool,
}

/// Characters without any width of their own, which nobody sees.
fn is_silent(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}') || c.is_control()
}

/// Small capitals that a font does not have are capitals of this size.
const SMALL: f32 = 0.7;

/// Neither these nor their neighbours are drawn together, and layout gives them their width.
pub fn is_cut(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{FFFC}')
}

/// 1 for a letter, 2 for one of East Asia, and 0 for all that goes with the letters before it.
pub fn script(c: char) -> u8 {
    match class(c) {
        b'i' | b'N' | b'J' | b'j' | b't' | b'v' if c.is_alphabetic() => 2,
        _ if c.is_alphabetic() => 1,
        _ => 0,
    }
}

pub fn shape(fonts: &Fonts, text: &[char], style: &Computed, language: Option<&str>) -> Shaped {
    let mut out = Shaped { widths: vec![0.0; text.len()], pairs: vec![[0.0; 2]; text.len()], ..Shaped::default() };
    let font = &*style.font;
    if font.font_size == 0.0 {
        return out;
    }
    let small = is_small(font).then(|| fonts.faces(&Font { font_size: (font.font_size * SMALL).round(), ..font.clone() }));
    let usual = fonts.faces(font);
    // One face at a time, and a space between small capitals alone, which Chromium does not kern with them. What no face of the list has goes to the first one, and Core Text finds another font.
    let face_of = |c: char| {
        let is_small = small.is_some() && is_made_small(font, c);
        let faces = if is_small { small.as_ref().unwrap_or(&usual) } else { &usual };
        (is_small, faces.iter().position(|face| face.has(c)).unwrap_or(0))
    };
    // Letters of Latin and of East Asia are not kerned with each other, and the spaces and signs go with what is before them.
    let mut from = 0;
    while from < text.len() {
        if is_cut(text[from]) {
            from += 1;
            continue;
        }
        let face = face_of(text[from]);
        let is_same = |c: char| !is_cut(c) && (matches!(class(c), b'M' | b'z' | b'm') || if face.0 { c != ' ' && text[from] != ' ' && face_of(c) == face } else { c == ' ' && face.1 == 0 || face_of(c) == face });
        let mut last = script(text[from]);
        let mut ends = |c: char| {
            let next = script(c);
            let is_other = next != 0 && last != 0 && next != last;
            last = if next != 0 { next } else { last };
            is_other || !is_same(c)
        };
        let to = from + 1 + text[from + 1..].iter().position(|c| ends(*c)).unwrap_or(text.len() - from - 1);
        let faces = if face.0 { small.as_ref().unwrap_or(&usual) } else { &usual };
        piece(fonts, faces, face.1, &text[from..to], from, style, language, face.0, &mut out);
        from = to;
    }
    // These are not snapped as other lengths are.
    let spacing = |length: &Length| if let Length::Px(px) = length { *px as f64 } else { length.resolve(font.font_size) as f64 };
    let (spaces, letters) = (spacing(&style.text.word_spacing.0), spacing(&style.text.letter_spacing.0));
    for (i, c) in text.iter().enumerate() {
        if is_cut(*c) || !(letters != 0.0 || spaces != 0.0) {
            continue;
        }
        if letters != 0.0 && !matches!(class(*c), b'M' | b'z' | b'm' | b'Z' | b'W') && *c != '\u{AD}' {
            out.widths[i] += letters;
        }
        if matches!(c, ' ' | '\u{A0}') {
            out.widths[i] += spaces;
        }
    }
    out
}

fn is_upright(style: &Computed) -> bool {
    let text = &style.text;
    matches!(text.writing_mode, WritingMode::VerticalRl | WritingMode::VerticalLr) && text.text_orientation == TextOrientation::Upright
}

fn is_small(font: &Font) -> bool {
    !matches!(font.font_variant_caps, FontCaps::Normal | FontCaps::Unicase | FontCaps::TitlingCaps)
}

fn is_made_small(font: &Font, c: char) -> bool {
    match font.font_variant_caps {
        FontCaps::SmallCaps | FontCaps::PetiteCaps => c.is_lowercase(),
        _ => true,
    }
}

/// A piece of the text in one face.
#[allow(clippy::too_many_arguments)]
fn piece(
    fonts: &Fonts,
    faces: &Faces,
    face: usize,
    text: &[char],
    from: usize,
    style: &Computed,
    language: Option<&str>,
    is_small: bool,
    out: &mut Shaped,
) {
    let Some(used) = faces.get(face) else { return };
    // Core Text counts in UTF-16.
    let (mut units, mut places) = (Vec::with_capacity(text.len()), Vec::with_capacity(text.len()));
    for (i, c) in text.iter().enumerate() {
        let c = if is_small { c.to_uppercase().next().unwrap_or(*c) } else { *c };
        let mut buffer = [0; 2];
        for unit in c.encode_utf16(&mut buffer) {
            units.push(*unit);
            places.push(from + i);
        }
    }
    // Core Text does not turn these two off by their letters.
    let is_off = |feature: &str| style.font.font_feature_settings.0.iter().rfind(|(tag, _)| **tag == *feature).is_some_and(|(_, value)| *value == 0.0);
    let has_ligatures = style.text.letter_spacing.0.resolve(0.0) == 0.0 && *style.font.font_variant_ligatures.0 != *"none" && !is_off("liga");
    let has_kerning = style.font.font_kerning != FontKerning::None && !is_off("kern");
    let may_break = style.text.word_break != WordBreak::Normal || style.text.overflow_wrap != OverflowWrap::Normal || style.text.line_break == LineBreak::Anywhere;
    let space = || used.font.shape(&[32], None, false, false).iter().flat_map(|run| &run.glyphs).map(|glyph| glyph.1).sum::<f64>() + used.font.tracking(used.size);
    let mut others = Vec::new();
    for run in used.font.shape(&units, language, has_ligatures, has_kerning) {
        let name = run.font.name();
        let range = |(low, high): (usize, usize), glyph: &(usize, f64, f64)| (low.min(places[glyph.0]), high.max(places[glyph.0]));
        let (low, high) = run.glyphs.iter().fold((usize::MAX, 0), range);
        if low == usize::MAX {
            continue;
        }
        let is_other = name != used.name;
        let mut metrics = if is_other { Metrics::of(&run.font, used.size, 1.0) } else { used.metrics };
        if is_other
            && name.starts_with('.')
            && let Some(heights) = run.font.heights()
        {
            [metrics.ascent, metrics.descent, metrics.leading] = heights.map(|share| share * used.size);
            (metrics.ascent, metrics.descent) = (metrics.ascent.round(), metrics.descent.round());
        }
        // Chromium takes the emoji that are no part of the system font, and sets them as wide as that font is high.
        let emoji = name.contains("AppleColorEmoji").then(|| fonts.emoji(used.size)).flatten();
        let metrics = emoji.unwrap_or(metrics);
        let emoji = emoji.map(|metrics| metrics.ascent);
        // Below 20 pixels the system has a wider cut of its East Asian fonts. Chromium has it for kana too, and not for kanji where the text leans.
        let is_small = used.size < 20.0;
        let cut = match () {
            _ if is_small && name.starts_with(".CJKSymbolsFallback") => 0.0337,
            _ if is_small && style.font.font_style != FontStyle::Normal && name.starts_with(".PingFangUIText") => -0.0337,
            _ => 0.0,
        };
        let tracking = run.font.tracking(used.size) + cut * used.size;
        let upright = is_upright(style).then_some(metrics.ascent + metrics.descent);
        // Several glyphs of one character stand side by side from its place on.
        let mut pen = (usize::MAX, 0.0);
        let (first, mut shifts) = (out.glyphs.len(), vec![0.0; text.len()]);
        for ((at, advance, _), (id, off)) in run.glyphs.iter().zip(&run.drawn) {
            let at = places[*at];
            pen = if pen.0 == at { pen } else { (at, 0.0) };
            if !is_silent(text[at - from]) && text[at - from] != ' ' {
                let (off, is_emoji) = (((pen.1 + off[0]) as f32, off[1] as f32), emoji.is_some());
                let font = if is_other { fonts.other(&name, used.size, &run.font) } else { run.font.clone() };
                out.glyphs.push(Glyph { font, id: *id, at, off, is_emoji, is_thicker: used.is_thicker && !is_emoji, leans: used.leans && !is_emoji });
            }
            pen.1 += advance;
        }
        for (i, (at, advance, alone)) in run.glyphs.iter().enumerate() {
            let place = places[*at];
            // Core Text leaves a space beside an emoji in its font, and Chromium does not.
            let emoji = if text[place - from] == ' ' { emoji.map(|_| space()) } else { emoji };
            out.widths[place] += if *advance > 0.0 { emoji.unwrap_or(*advance + tracking) } else { *advance };
            // An upright letter is as long as its font is high. Those of East Asia are squares and stand upright anyway.
            if let Some(height) = upright.filter(|_| *advance > 0.0 && !matches!(class(text[place - from]), b'i' | b'N' | b'J' | b'c' | b'o' | b'D' | b'q')) {
                out.widths[place] = height;
                continue;
            }
            // Where a line may break the word, letters drawn as one come apart, and each then has its own width.
            let next = run.glyphs.get(i + 1).map_or(text.len(), |next| places[next.0] - from);
            if may_break && next == place - from + 2 && !is_joined(text[next - 2], text[next - 1]) {
                let own = |c: char| used.font.shape(&c.encode_utf16(&mut [0; 2]).to_vec(), None, false, false).iter().flat_map(|run| &run.glyphs).map(|glyph| glyph.1).sum::<f64>();
                out.pairs[place][1] += (advance - own(text[next - 2])) as f32;
                out.pairs[place + 1][0] -= own(text[next - 1]) as f32;
                continue;
            }
            let pair = advance - alone;
            if emoji.is_some() || *advance == 0.0 || pair.abs() < 0.001 {
                continue;
            }
            // A pair of letters from the old table moves both of them by half, and one from a newer table only the first.
            let next = run.glyphs.get(i + 1).map(|next| places[next.0]).filter(|next| *next > place);
            let half = if used.has_old_kerning && !is_other { pair / 2.0 } else { 0.0 };
            out.pairs[place][1] += (pair - half) as f32;
            if let Some(next) = next {
                (out.widths[place], out.widths[next]) = (out.widths[place] - half, out.widths[next] + half);
                out.pairs[next][0] += half as f32;
                shifts[next - from] += half as f32;
            }
        }
        // The second letter of a pair stands where the whole pair puts it, though its width takes only half.
        out.glyphs[first..].iter_mut().for_each(|glyph| glyph.off.0 += shifts[glyph.at - from]);
        if is_other || face > 0 {
            others.push((low, high + 1, metrics));
        }
    }
    others.sort_by_key(|other| other.0);
    out.others.extend(others);
    for (i, c) in text.iter().enumerate() {
        if is_silent(*c) {
            out.widths[from + i] = 0.0;
        }
    }
}
