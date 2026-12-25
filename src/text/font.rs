//! Which installed font a list of names means, and the measures of it that lengths and lines need.

use crate::mac::{self, Member};
use crate::style::properties::{Family, Font, FontStyle};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Everything is in pixels at the size that was asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub x_height: f64,
    pub cap_height: f64,
    pub zero_width: f64,
    /// The usual width of a letter in a field of a form, and how much more there is for the widest.
    pub letter: (f64, f64),
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
}

/// A font at one size.
pub struct Face {
    pub font: mac::Font,
    pub name: String,
    pub size: f64,
    pub metrics: Metrics,
    pub has_old_kerning: bool,
    /// Whether it has to be drawn bolder than it is, or leaning.
    pub is_thicker: bool,
    pub leans: bool,
    /// Which characters it has, as far as anyone asked.
    known: RefCell<HashMap<char, bool>>,
    /// The characters that the page uses it for. None for all.
    ranges: Option<Rc<[(u32, u32)]>>,
}

impl Face {
    pub fn has(&self, c: char) -> bool {
        is_in(&self.ranges, c) && *self.known.borrow_mut().entry(c).or_insert_with(|| self.font.has(c))
    }
}

/// The installed fonts of a list of names, the first one first. Never empty, unless this machine has no font at all.
pub type Faces = Rc<Vec<Rc<Face>>>;

/// The names, the size, the weight, the width, whether it leans, and what is on or off in it.
type Key = (Rc<[Family]>, u32, u32, u32, bool, Vec<(Rc<str>, u32)>);

/// A font that comes with the page, as its @font-face says.
pub struct WebFont {
    /// In small letters.
    pub family: String,
    /// The lightest and the boldest that it can be.
    pub weights: (f64, f64),
    /// In percent.
    pub width: f64,
    pub is_italic: bool,
    pub ranges: Option<Rc<[(u32, u32)]>>,
    /// How much larger it is drawn than it is asked for.
    pub adjust: f64,
    /// What stands for its own ascent, descent and line gap, in shares of its size.
    pub overrides: [Option<f64>; 3],
    pub sources: Vec<Source>,
    /// Read when it is first needed. None inside if no source can be had.
    pub member: OnceCell<Option<Member>>,
}

pub enum Source {
    Installed(Rc<str>),
    File(Rc<str>),
}

/// The bytes at an address.
pub type Load = Box<dyn Fn(&str) -> Result<Vec<u8>, String>>;

/// Every font that was asked for before.
#[derive(Default)]
pub struct Fonts {
    /// Those of the page win over installed ones of the same name.
    pub web: Vec<WebFont>,
    pub load: Option<Load>,
    /// The characters of the page. A font for none of them is not loaded.
    pub letters: HashSet<char>,
    /// Why fonts of the page could not be had.
    pub failed: RefCell<Vec<String>>,
    chosen: RefCell<HashMap<Key, Faces>>,
    families: RefCell<HashMap<String, Rc<Vec<Member>>>>,
    /// Those that stood in for one that lacks some letters, by name and size.
    others: RefCell<HashMap<(String, u64), mac::Font>>,
}

/// The names that mean another font. Those that Chromium does not know on a Mac are not here and are passed over.
fn installed(family: &Family) -> &str {
    match family {
        Family::Name(name) => name,
        Family::Generic(name) => match &**name {
            "serif" => "Times",
            "sans-serif" => "Helvetica",
            "monospace" => "Courier",
            "cursive" => "Apple Chancery",
            "fantasy" => "Papyrus",
            other => other,
        },
    }
}

impl Fonts {
    pub fn new(load: Load, letters: HashSet<char>) -> Fonts {
        Fonts { load: Some(load), letters, ..Fonts::default() }
    }

    pub fn metrics(&self, font: &Font) -> Metrics {
        let size = font.drawn_size() as f64;
        // Without any font at all these are the usual shares.
        self.faces(font).first().map_or(
            Metrics {
                x_height: size * 0.5,
                cap_height: size * 0.7,
                zero_width: size * 0.5,
                letter: (size * 0.5, 0.0),
                ascent: size * 0.8,
                descent: size * 0.2,
                leading: 0.0,
            },
            |face| face.metrics,
        )
    }

    pub fn faces(&self, font: &Font) -> Faces {
        let is_italic = font.font_style != FontStyle::Normal;
        let (size, weight, width) = (font.drawn_size(), font.font_weight, font.font_stretch.0);
        let features = features(font);
        let key = (font.font_family.clone(), size.to_bits(), weight.to_bits(), width.to_bits(), is_italic, features.iter().map(|(tag, value)| ((*tag).into(), value.to_bits())).collect());
        if let Some(known) = self.chosen.borrow().get(&key) {
            return known.clone();
        }
        // Chromium measures whole hundredths of a pixel, found in single precision. Core Text takes a size of nothing for "the usual size".
        let used = (size * 100.0).floor() as f64 / 100.0;
        let drawn = if used > 0.0 { used } else { 1.0 };
        let (weight, width) = (weight as f64, width as f64);
        let face = |font: mac::Font, size, ranges, (own, is_leaning): (f64, bool)| {
            let font = if features.is_empty() { font } else { font.with(size, &features).unwrap_or(font) };
            let metrics = Metrics::of(&font, size, if used > 0.0 { 1.0 } else { 0.0 });
            let (name, has_old_kerning) = (font.name(), font.has_old_kerning());
            Rc::new(Face { name, font, size, metrics, has_old_kerning, is_thicker: weight >= 600.0 && own < 600.0, leans: is_italic && !is_leaning, known: RefCell::default(), ranges })
        };
        let mut faces = Vec::new();
        for family in font.font_family.iter().chain([&Family::Name("Times".into())]) {
            let name = installed(family);
            let web = if let Family::Name(name) = family { self.web(name, weight, width, is_italic) } else { Vec::new() };
            if !web.is_empty() {
                let of = |font: &&WebFont| {
                    let own = drawn * font.adjust;
                    let member = font.member.get()?.as_ref()?;
                    let is_file = matches!(font.sources.first(), Some(Source::File(_)));
                    let found = if is_file { mac::Font::of_weight(member, own, weight.clamp(font.weights.0, font.weights.1)) } else { mac::Font::of(member, own) }?;
                    let mut face = face(found, own, font.ranges.clone(), (font.weights.1, font.is_italic));
                    if let Some(face) = Rc::get_mut(&mut face) {
                        let metrics = &mut face.metrics;
                        for (own_share, value) in font.overrides.iter().zip([&mut metrics.ascent, &mut metrics.descent, &mut metrics.leading]) {
                            *value = own_share.map_or(*value, |share| (share * own).round());
                        }
                    }
                    Some(face)
                };
                faces.extend(web.iter().filter_map(of));
            } else if matches!(name, "system-ui" | "BlinkMacSystemFont") {
                faces.extend(mac::Font::system(drawn, weight, is_italic).map(|font| face(font, drawn, None, (weight, true))));
            } else {
                let members = self.members(name);
                let away = |m: &&Member| distance((m.weight, m.width, m.slant > 0.0), weight, width, is_italic);
                let nearest = members.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
                faces.extend(nearest.and_then(|member| Some(face(mac::Font::of(member, drawn)?, drawn, None, (member.weight, member.slant > 0.0)))));
            }
        }
        // The first one gives the line its height, and that is the first one with a space in its range.
        faces.sort_by_key(|face: &Rc<Face>| !is_in(&face.ranges, ' '));
        let faces: Faces = Rc::new(faces);
        self.chosen.borrow_mut().insert(key, faces.clone());
        faces
    }

    /// One and the same font for each name and size, though Core Text makes a new one each time.
    pub fn other(&self, name: &str, size: f64, font: &mac::Font) -> mac::Font {
        self.others.borrow_mut().entry((name.to_string(), size.to_bits())).or_insert_with(|| font.clone()).clone()
    }

    /// The measures of the font for emoji at a size.
    pub fn emoji(&self, size: f64) -> Option<Metrics> {
        let members = self.members("Apple Color Emoji");
        Some(Metrics::of(&mac::Font::of(members.first()?, size)?, size, 1.0))
    }

    /// The fonts of the page that come nearest. There are several if each is for other characters, and the last one counts most.
    fn web(&self, name: &str, weight: f64, width: f64, is_italic: bool) -> Vec<&WebFont> {
        let name = name.to_lowercase();
        let away = |font: &WebFont| {
            let own = (weight.clamp(font.weights.0, font.weights.1), (font.width - 100.0) / 100.0, font.is_italic);
            distance(own, weight, width, is_italic)
        };
        let is_needed = |font: &WebFont| {
            // A font for signs of its own is named by the content of a style, whose characters are not looked at.
            let has_own = |ranges: &[(u32, u32)]| ranges.iter().any(|(from, to)| *from <= 0xF8FF && *to >= 0xE000);
            font.ranges.as_ref().is_none_or(|ranges| has_own(ranges)) || self.letters.iter().any(|c| is_in(&font.ranges, *c))
        };
        let is_there = |font: &&WebFont| self.read(font).is_some();
        let mut found: Vec<&WebFont> = self.web.iter().filter(|font| font.family == name).collect();
        found.sort_by(|a, b| away(a).total_cmp(&away(b)));
        // One that cannot be had leaves its place to the next.
        let Some(first) = found.iter().find(|font| !is_needed(font) || is_there(font)).map(|font| away(font)) else { return Vec::new() };
        self.web.iter().rev().filter(|font| font.family == name && away(font) == first && is_needed(font)).filter(is_there).collect()
    }

    fn read<'a>(&self, font: &'a WebFont) -> Option<&'a Member> {
        let (width, slant) = ((font.width - 100.0) / 100.0, if font.is_italic { 1.0 } else { 0.0 });
        let source = |source: &Source| match source {
            Source::Installed(name) => mac::members(name).into_iter().next(),
            Source::File(url) => {
                let bytes = self.load.as_ref()?(url);
                let read = |bytes: Vec<u8>| mac::read(&bytes, font.weights.0, width, slant).ok_or_else(|| format!("not a font: {}", crate::pictures::short(url)));
                bytes.and_then(read).map_err(|why| self.failed.borrow_mut().push(format!("no font: {why}"))).ok()
            }
        };
        font.member.get_or_init(|| font.sources.iter().find_map(source)).as_ref()
    }

    fn members(&self, name: &str) -> Rc<Vec<Member>> {
        let mut families = self.families.borrow_mut();
        families.entry(name.to_ascii_lowercase()).or_insert_with(|| Rc::new(mac::members(name))).clone()
    }
}

/// What the style turns on or off in a font, by the four letters of OpenType. The page's own list comes last and wins.
fn features(font: &Font) -> Vec<(&str, f32)> {
    let words = [
        ("lining-nums", "lnum"),
        ("oldstyle-nums", "onum"),
        ("proportional-nums", "pnum"),
        ("tabular-nums", "tnum"),
        ("diagonal-fractions", "frac"),
        ("stacked-fractions", "afrc"),
        ("ordinal", "ordn"),
        ("slashed-zero", "zero"),
    ];
    let of_words = words.into_iter().filter(|(word, _)| font.font_variant_numeric.has(word)).map(|(_, tag)| (tag, 1.0));
    of_words.chain(font.font_feature_settings.0.iter().map(|(tag, value)| (&**tag, *value))).collect()
}

fn is_in(ranges: &Option<Rc<[(u32, u32)]>>, c: char) -> bool {
    ranges.as_ref().is_none_or(|ranges| ranges.iter().any(|(from, to)| (*from..=*to).contains(&(c as u32))))
}

/// How far a font is from the one that is asked for: first by width, then by slant, then by weight, as CSS Fonts 4 says.
fn distance((own, wide, leans): (f64, f64, bool), weight: f64, width: f64, is_italic: bool) -> f64 {
    // Lighter ones come first for light fonts, and bolder ones for bold fonts. 500 stands in for 400 and back.
    let away = match () {
        _ if (400.0..=500.0).contains(&weight) && (weight..=500.0).contains(&own) => own - weight,
        _ if weight <= 500.0 && own <= weight => 1000.0 + weight - own,
        _ if weight <= 500.0 => 2000.0 + own - weight,
        _ if own >= weight => own - weight,
        _ => 1000.0 + weight - own,
    };
    // Core Text counts widths from -1 to 1.
    let wide = (wide - (width - 100.0) / 100.0).abs();
    (wide * 1000.0).round() * 100_000.0 + if leans != is_italic { 10_000.0 } else { 0.0 } + away
}

impl Font {
    /// Chromium draws nothing smaller than 6 pixels, unless the page names a length for the font. An em stays what was asked for.
    pub fn drawn_size(&self) -> f32 {
        if self.is_absolute || self.font_size == 0.0 { self.font_size } else { self.font_size.max(6.0) }
    }
}

impl Metrics {
    /// The share is 0 for a font of no size.
    pub fn of(font: &mac::Font, size: f64, share: f64) -> Metrics {
        let face = font.measure(size);
        // Three old fonts are made higher than they say, as measured from Chromium.
        let is_low = matches!(&*font.family(), "Times" | "Helvetica" | "Courier");
        let (ascent, descent) = (face.ascent.round(), face.descent.round());
        let letter = face.x_width.max(face.x_width.round());
        Metrics {
            x_height: face.x_height * share,
            cap_height: face.cap_height * share,
            zero_width: face.zero_width * share,
            // Measured from Chromium with nine fonts: the x counts, and the widest letter is as wide as the font is high.
            letter: if is_low { (face.zero_width * share, 0.0) } else { (letter * share, (ascent - letter).max(0.0) * share) },
            ascent: (ascent + if is_low { ((ascent + descent) * 0.15).round() } else { 0.0 }) * share,
            descent: descent * share,
            leading: face.leading * share,
        }
    }

    /// The height of a line whose line-height is normal.
    pub fn line(&self) -> f32 {
        (self.ascent + self.descent + self.leading).round() as f32
    }
}
