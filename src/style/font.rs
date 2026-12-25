//! Which installed font a list of names means, and the measures of it that lengths need.

use super::properties::{Family, Font, FontStyle};
use crate::mac::{self, Face};
use std::cell::RefCell;
use std::collections::HashMap;

/// Everything is in pixels at the size that was asked for.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub x_height: f64,
    pub cap_height: f64,
    pub zero_width: f64,
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
}

/// What was measured before, by the first name that is installed, size, and whether it is bold or italic.
#[derive(Default)]
pub struct Fonts {
    known: RefCell<HashMap<(String, u32, bool, bool), Option<Metrics>>>,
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
        let is_italic = font.font_style != FontStyle::Normal;
        let families = font.font_family.iter().map(installed).chain(["Times"]);
        let mut found =
            families.filter_map(|name| self.face(name, font.drawn_size(), font.font_weight >= 600.0, is_italic));
        // Without any font at all these are the usual shares.
        let size = font.drawn_size() as f64;
        found.next().unwrap_or(Metrics {
            x_height: size * 0.5,
            cap_height: size * 0.7,
            zero_width: size * 0.5,
            ascent: size * 0.8,
            descent: size * 0.2,
            leading: 0.0,
        })
    }

    fn face(&self, name: &str, size: f32, is_bold: bool, is_italic: bool) -> Option<Metrics> {
        let key = (name.to_ascii_lowercase(), size.to_bits(), is_bold, is_italic);
        if let Some(known) = self.known.borrow().get(&key) {
            return *known;
        }
        // Chromium measures whole hundredths of a pixel. Core Text takes a size of nothing for "the usual size".
        let used = (size as f64 * 100.0 + 0.001).floor() / 100.0;
        let metrics = mac::face(name, if used > 0.0 { used } else { 1.0 }, is_bold, is_italic).map(|face: Face| {
            let share = if used > 0.0 { 1.0 } else { 0.0 };
            // Three old fonts are made higher than they say, as measured from Chromium.
            let is_low = matches!(key.0.as_str(), "times" | "helvetica" | "courier");
            let (ascent, descent) = (face.ascent.round(), face.descent.round());
            Metrics {
                x_height: face.x_height * share,
                cap_height: face.cap_height * share,
                zero_width: face.zero_width * share,
                ascent: (ascent + if is_low { ((ascent + descent) * 0.15).round() } else { 0.0 }) * share,
                descent: descent * share,
                leading: face.leading * share,
            }
        });
        self.known.borrow_mut().insert(key, metrics);
        metrics
    }
}

impl Font {
    /// Chromium draws nothing smaller than 6 pixels, unless the page names a length for the font. An em stays what was asked for.
    pub fn drawn_size(&self) -> f32 {
        if self.is_absolute || self.font_size == 0.0 { self.font_size } else { self.font_size.max(6.0) }
    }
}

impl Metrics {
    /// The height of a line whose line-height is normal.
    pub fn line(&self) -> f32 {
        (self.ascent + self.descent + self.leading).round() as f32
    }
}
