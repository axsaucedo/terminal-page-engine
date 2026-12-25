//! How wide each character of a text is.

use super::breaks::class;
use super::font::{Faces, Fonts, Metrics};
use crate::style::properties::{Computed, Font, FontCaps, FontKerning};

/// The widths of the characters, and the fonts that stand in for those that lack some.
#[derive(Default)]
pub struct Shaped {
    /// A letter that is drawn together with the one before it is 0 wide.
    pub widths: Vec<f64>,
    /// From where to where, and the measures of the other font.
    pub others: Vec<(usize, usize, Metrics)>,
}

/// Small capitals that a font does not have are capitals of this size.
const SMALL: f32 = 0.7;

/// Neither these nor their neighbours are drawn together, and layout gives them their width.
pub fn is_cut(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{FFFC}')
}

pub fn shape(fonts: &Fonts, text: &[char], style: &Computed, language: Option<&str>) -> Shaped {
    let mut out = Shaped { widths: vec![0.0; text.len()], others: Vec::new() };
    let font = &*style.font;
    if font.font_size == 0.0 {
        return out;
    }
    let small = is_small(font).then(|| fonts.faces(&Font { font_size: font.font_size * SMALL, ..font.clone() }));
    let usual = fonts.faces(font);
    // One face at a time. What no face of the list has goes to the first one, and Core Text finds another font.
    let face_of = |c: char| {
        let is_small = small.is_some() && is_made_small(font, c);
        let faces = if is_small { small.as_ref().unwrap_or(&usual) } else { &usual };
        (is_small, faces.iter().position(|face| face.has(c)).unwrap_or(0))
    };
    let mut from = 0;
    while from < text.len() {
        if is_cut(text[from]) {
            from += 1;
            continue;
        }
        let face = face_of(text[from]);
        let is_same = |c: char| !is_cut(c) && (matches!(class(c), b'M' | b'z' | b'm') || c == ' ' && !face.0 || face_of(c) == face);
        let to = from + 1 + text[from + 1..].iter().position(|c| !is_same(*c)).unwrap_or(text.len() - from - 1);
        let faces = if face.0 { small.as_ref().unwrap_or(&usual) } else { &usual };
        piece(faces, face.1, &text[from..to], from, style, language, face.0, &mut out);
        from = to;
    }
    let spaces = style.text.word_spacing.0.resolve(0.0) as f64;
    let letters = style.text.letter_spacing.0.resolve(0.0) as f64;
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

fn is_small(font: &Font) -> bool {
    !matches!(font.font_variant_caps, FontCaps::Normal | FontCaps::Unicase | FontCaps::TitlingCaps)
}

fn is_made_small(font: &Font, c: char) -> bool {
    match font.font_variant_caps {
        FontCaps::SmallCaps | FontCaps::PetiteCaps => c.is_lowercase(),
        _ => c.is_alphanumeric(),
    }
}

/// A piece of the text in one face.
#[allow(clippy::too_many_arguments)]
fn piece(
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
    let has_ligatures = style.text.letter_spacing.0.resolve(0.0) == 0.0 && *style.font.font_variant_ligatures.0 != *"none";
    let has_kerning = style.font.font_kerning != FontKerning::None;
    let mut others = Vec::new();
    for run in used.font.shape(&units, language, has_ligatures, has_kerning) {
        let name = run.font.name();
        let (low, high) = run.advances.iter().fold((usize::MAX, 0), |(low, high), (at, _)| (low.min(places[*at]), high.max(places[*at])));
        if low == usize::MAX {
            continue;
        }
        let is_other = name != used.name;
        let metrics = if is_other { Metrics::of(&run.font, used.size, 1.0) } else { used.metrics };
        // Chromium sets an emoji as wide as its font is high, and Core Text a bit wider.
        let emoji = name.contains("AppleColorEmoji").then(|| metrics.ascent.round());
        for (at, advance) in &run.advances {
            out.widths[places[*at]] += if *advance > 0.0 { emoji.unwrap_or(*advance) } else { *advance };
        }
        if is_other || face > 0 {
            others.push((low, high + 1, metrics));
        }
    }
    others.sort_by_key(|other| other.0);
    out.others.extend(others);
    for (i, c) in text.iter().enumerate() {
        if matches!(c, '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}') || c.is_control() {
            out.widths[from + i] = 0.0;
        }
    }
}
