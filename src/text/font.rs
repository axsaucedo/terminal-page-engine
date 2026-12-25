//! Which installed font a list of names means, and the measures of it that lengths and lines need.

use crate::mac::{self, Member};
use crate::style::properties::{Family, Font, FontStyle};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Everything is in pixels at the size that was asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub x_height: f64,
    pub cap_height: f64,
    pub zero_width: f64,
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
    /// Which characters it has, as far as anyone asked.
    known: RefCell<HashMap<char, bool>>,
}

impl Face {
    pub fn has(&self, c: char) -> bool {
        *self.known.borrow_mut().entry(c).or_insert_with(|| self.font.has(c))
    }
}

/// The installed fonts of a list of names, the first one first. Never empty, unless this machine has no font at all.
pub type Faces = Rc<Vec<Rc<Face>>>;

/// The names, the size, the weight, the width, and whether it leans.
type Key = (Rc<[Family]>, u32, u32, u32, bool);

/// Every font that was asked for before.
#[derive(Default)]
pub struct Fonts {
    chosen: RefCell<HashMap<Key, Faces>>,
    families: RefCell<HashMap<String, Rc<Vec<Member>>>>,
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
    pub fn metrics(&self, font: &Font) -> Metrics {
        let size = font.drawn_size() as f64;
        // Without any font at all these are the usual shares.
        self.faces(font).first().map_or(
            Metrics {
                x_height: size * 0.5,
                cap_height: size * 0.7,
                zero_width: size * 0.5,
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
        let key = (font.font_family.clone(), size.to_bits(), weight.to_bits(), width.to_bits(), is_italic);
        if let Some(known) = self.chosen.borrow().get(&key) {
            return known.clone();
        }
        // Chromium measures whole hundredths of a pixel, found in single precision. Core Text takes a size of nothing for "the usual size".
        let used = (size * 100.0).floor() as f64 / 100.0;
        let drawn = if used > 0.0 { used } else { 1.0 };
        let face = |name: &str| {
            let font = if matches!(name, "system-ui" | "BlinkMacSystemFont") {
                mac::Font::system(drawn, weight as f64, is_italic)?
            } else {
                let members = self.members(name);
                mac::Font::of(nearest(&members, weight as f64, width as f64, is_italic)?, drawn)?
            };
            let metrics = Metrics::of(&font, drawn, if used > 0.0 { 1.0 } else { 0.0 });
            Some(Rc::new(Face { name: font.name(), font, size: drawn, metrics, known: RefCell::default() }))
        };
        let faces: Faces = Rc::new(font.font_family.iter().map(installed).chain(["Times"]).filter_map(face).collect());
        self.chosen.borrow_mut().insert(key, faces.clone());
        faces
    }

    fn members(&self, name: &str) -> Rc<Vec<Member>> {
        let mut families = self.families.borrow_mut();
        families.entry(name.to_ascii_lowercase()).or_insert_with(|| Rc::new(mac::members(name))).clone()
    }
}

/// The weight of a style sheet for one of Core Text.
fn css_weight(weight: f64) -> f64 {
    const STEPS: [(f64, f64); 9] = [
        (-0.8, 100.0),
        (-0.6, 200.0),
        (-0.4, 300.0),
        (0.0, 400.0),
        (0.23, 500.0),
        (0.3, 600.0),
        (0.4, 700.0),
        (0.56, 800.0),
        (0.62, 900.0),
    ];
    let away = |step: &(f64, f64)| (step.0 - weight).abs();
    STEPS.into_iter().min_by(|a, b| away(a).total_cmp(&away(b))).map_or(400.0, |step| step.1)
}

/// The font of a family that comes nearest: first by width, then by slant, then by weight, as CSS Fonts 4 says.
fn nearest(members: &[Member], weight: f64, width: f64, is_italic: bool) -> Option<&Member> {
    let distance = |member: &Member| {
        let own = css_weight(member.weight);
        // Lighter ones come first for light fonts, and bolder ones for bold fonts. 500 stands in for 400 and back.
        let away = match () {
            _ if (400.0..=500.0).contains(&weight) && (weight..=500.0).contains(&own) => own - weight,
            _ if weight <= 500.0 && own <= weight => 1000.0 + weight - own,
            _ if weight <= 500.0 => 2000.0 + own - weight,
            _ if own >= weight => own - weight,
            _ => 1000.0 + weight - own,
        };
        // Core Text counts widths from -1 to 1.
        let wide = (member.width - (width - 100.0) / 100.0).abs();
        let leans = (member.slant > 0.0) != is_italic;
        (wide * 1000.0).round() * 100_000.0 + if leans { 10_000.0 } else { 0.0 } + away
    };
    members.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))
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
        Metrics {
            x_height: face.x_height * share,
            cap_height: face.cap_height * share,
            zero_width: face.zero_width * share,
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
