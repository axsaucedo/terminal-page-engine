//! Every call into macOS stands here. No other file may hold `unsafe`.

use std::ffi::{CStr, CString, c_char, c_long, c_void};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

type Ref = *const c_void;
type CFString = Ref;

/// A number of CoreFoundation that holds an f64.
const DOUBLE: isize = 13;

/// Left, bottom, width and height.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect([f64; 4]);

#[repr(C)]
struct CFRange {
    location: isize,
    length: isize,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        encoding: u32,
        external: u8,
    ) -> CFString;
    fn CFStringGetLength(string: CFString) -> isize;
    fn CFStringGetCharacters(string: CFString, range: CFRange, buffer: *mut u16);
    fn CFRelease(object: *const c_void);
    fn CFRetain(object: Ref) -> Ref;
    fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> bool;
    fn CFDictionaryCreate(
        allocator: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: isize,
        key_calls: Ref,
        value_calls: Ref,
    ) -> Ref;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFDataGetBytes(data: Ref, range: CFRange, buffer: *mut u8);
    fn CFDataGetLength(data: Ref) -> isize;
    fn CFDataCreate(allocator: Ref, bytes: *const u8, length: isize) -> Ref;
    fn CFStringCreateWithCharacters(allocator: Ref, units: *const u16, length: isize) -> CFString;
    fn CFAttributedStringCreate(allocator: Ref, string: CFString, attributes: Ref) -> Ref;
    fn CFArrayCreate(allocator: Ref, values: *const Ref, count: isize, callbacks: *const c_void) -> Ref;
    static kCFTypeArrayCallBacks: c_void;
    static kCFBooleanTrue: Ref;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateWithName(name: CFString, size: f64, matrix: Ref) -> Ref;
    fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: CFString) -> Ref;
    fn CTFontCreateWithFontDescriptor(descriptor: Ref, size: f64, matrix: Ref) -> Ref;
    fn CTFontCreateCopyWithSymbolicTraits(font: Ref, size: f64, matrix: Ref, traits: u32, mask: u32) -> Ref;
    fn CTFontCopyFontDescriptor(font: Ref) -> Ref;
    fn CTFontCopyFamilyName(font: Ref) -> CFString;
    fn CTFontCopyFullName(font: Ref) -> CFString;
    fn CTFontCopyPostScriptName(font: Ref) -> CFString;
    fn CTFontCopyGraphicsFont(font: Ref, attributes: Ref) -> Ref;
    fn CTFontCopyTable(font: Ref, tag: u32, options: u32) -> Ref;
    fn CTFontGetAdvancesForGlyphs(
        font: Ref,
        way: u32,
        glyphs: *const u16,
        advances: *mut [f64; 2],
        count: isize,
    ) -> f64;
    fn CTFontGetAscent(font: Ref) -> f64;
    fn CTFontGetDescent(font: Ref) -> f64;
    fn CTFontGetLeading(font: Ref) -> f64;
    fn CTFontGetGlyphsForCharacters(font: Ref, units: *const u16, glyphs: *mut u16, count: isize) -> bool;
    fn CTFontGetCapHeight(font: Ref) -> f64;
    fn CTFontGetBoundingRectsForGlyphs(
        font: Ref,
        way: u32,
        glyphs: *const u16,
        boxes: *mut CGRect,
        count: isize,
    ) -> CGRect;
    fn CTFontManagerCopyAvailableFontFamilyNames() -> Ref;
    fn CTFontManagerCopyAvailablePostScriptNames() -> Ref;
    fn CTFontManagerCreateFontDescriptorsFromData(data: Ref) -> Ref;
    fn CTFontDescriptorCreateWithAttributes(attributes: Ref) -> Ref;
    fn CTFontDescriptorCreateCopyWithAttributes(descriptor: Ref, attributes: Ref) -> Ref;
    fn CTFontDescriptorCreateMatchingFontDescriptors(descriptor: Ref, mandatory: Ref) -> Ref;
    fn CTFontDescriptorCopyAttribute(descriptor: Ref, name: CFString) -> Ref;
    fn CTLineCreateWithAttributedString(string: Ref) -> Ref;
    fn CTLineGetGlyphRuns(line: Ref) -> Ref;
    fn CTRunGetGlyphCount(run: Ref) -> isize;
    fn CTRunGetGlyphs(run: Ref, range: CFRange, glyphs: *mut u16);
    fn CTRunGetAdvances(run: Ref, range: CFRange, advances: *mut [f64; 2]);
    fn CTRunGetStringIndices(run: Ref, range: CFRange, indices: *mut isize);
    fn CTRunGetAttributes(run: Ref) -> Ref;
    fn CTRunGetPositions(run: Ref, range: CFRange, positions: *mut [f64; 2]);
    fn CTFontGetSymbolicTraits(font: Ref) -> u32;
    fn CTFontGetUnderlinePosition(font: Ref) -> f64;
    fn CTFontGetSize(font: Ref) -> f64;
    fn CTFontGetUnderlineThickness(font: Ref) -> f64;
    fn CTFontDrawGlyphs(font: Ref, glyphs: *const u16, places: *const [f64; 2], count: usize, context: Ref);
    static kCTFontAttributeName: CFString;
    static kCTLigatureAttributeName: CFString;
    static kCTKernAttributeName: CFString;
    static kCTLanguageAttributeName: CFString;
    static kCTFontFamilyNameAttribute: CFString;
    static kCTFontTraitsAttribute: CFString;
    static kCTFontWeightTrait: CFString;
    static kCTFontWidthTrait: CFString;
    static kCTFontSlantTrait: CFString;
    static kCTFontVariationAttribute: CFString;
    static kCTFontFeatureSettingsAttribute: CFString;
    static kCTFontOpenTypeFeatureTag: CFString;
    static kCTFontOpenTypeFeatureValue: CFString;
    fn CTFontCreateCopyWithAttributes(font: Ref, size: f64, matrix: Ref, attributes: Ref) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGFontGetGlyphAdvances(font: Ref, glyphs: *const u16, count: usize, advances: *mut i32) -> bool;
    fn CGFontGetUnitsPerEm(font: Ref) -> i32;
    static kCGColorSpaceSRGB: CFString;
    fn CGColorSpaceCreateWithName(name: CFString) -> Ref;
    fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGContextConcatCTM(context: Ref, matrix: CGAffineTransform);
    fn CGContextSetTextDrawingMode(context: Ref, mode: i32);
    fn CGContextSetLineWidth(context: Ref, width: f64);
    fn CGContextSetLineJoin(context: Ref, join: i32);
    fn CGContextSetInterpolationQuality(context: Ref, quality: i32);
    fn CGContextDrawImage(context: Ref, rect: CGRect, image: Ref);
    fn CGImageGetWidth(image: Ref) -> usize;
    fn CGImageGetHeight(image: Ref) -> usize;
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImagePropertyPixelWidth: CFString;
    static kCGImagePropertyPixelHeight: CFString;
    static kCGImagePropertyOrientation: CFString;
    fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
    static kCGImageSourceCreateThumbnailFromImageAlways: CFString;
    static kCGImageSourceCreateThumbnailWithTransform: CFString;
    static kCGImageSourceThumbnailMaxPixelSize: CFString;
    fn CGImageSourceCreateThumbnailAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
}

/// Owns one reference and gives it back at the end.
struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: only own() makes one, from a reference that is ours and not null.
        unsafe { CFRelease(self.0) }
    }
}

fn own(object: Ref) -> Option<Owned> {
    (!object.is_null()).then(|| Owned(object))
}

fn string(text: &str) -> Option<Owned> {
    const UTF8: u32 = 0x0800_0100;
    // SAFETY: the bytes outlive the call, which copies them.
    own(unsafe { CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as isize, UTF8, 0) })
}

fn plain(string: &Owned) -> String {
    // SAFETY: the buffer is as long as the range that is asked for.
    unsafe {
        let length = CFStringGetLength(string.0);
        let mut units = vec![0; length as usize];
        CFStringGetCharacters(string.0, CFRange { location: 0, length }, units.as_mut_ptr());
        String::from_utf16_lossy(&units)
    }
}

fn number(value: f64) -> Option<Owned> {
    // SAFETY: the value outlives the call, which copies it.
    own(unsafe { CFNumberCreate(null(), DOUBLE, (&raw const value).cast()) })
}

fn dictionary(entries: &[(CFString, Ref)]) -> Option<Owned> {
    let (keys, values): (Vec<_>, Vec<_>) = entries.iter().copied().unzip();
    // SAFETY: both lists are as long as the count, and the dictionary retains what is in them.
    own(unsafe {
        CFDictionaryCreate(
            null(),
            keys.as_ptr(),
            values.as_ptr(),
            entries.len() as isize,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    })
}

/// An installed font of a family, of no size yet.
pub struct Member {
    descriptor: Owned,
    /// From 1 to 1000, as in a style sheet.
    pub weight: f64,
    /// From -1 to 1, as Core Text counts, with 0 for the usual one.
    pub width: f64,
    pub slant: f64,
}

/// The names of all families and of all fonts on this machine.
fn installed() -> &'static (Vec<String>, Vec<String>) {
    static NAMES: OnceLock<(Vec<String>, Vec<String>)> = OnceLock::new();
    // SAFETY: both lists are owned, and each string in them is retained before it is owned.
    let read = |names: Ref| unsafe {
        let Some(names) = own(names) else { return Vec::new() };
        let name = |i| own(CFRetain(CFArrayGetValueAtIndex(names.0, i))).map(|name| plain(&name));
        (0..CFArrayGetCount(names.0)).filter_map(name).collect()
    };
    // SAFETY: neither call takes anything.
    NAMES.get_or_init(|| unsafe {
        (read(CTFontManagerCopyAvailableFontFamilyNames()), read(CTFontManagerCopyAvailablePostScriptNames()))
    })
}

/// The fonts of a family, or the one font that has this name of its own.
pub fn members(name: &str) -> Vec<Member> {
    // SAFETY: every reference is owned or belongs to one that lives longer, and the numbers have room for what is written.
    unsafe {
        // Core Text waits for ever for a font that it could fetch from Apple, such as STHeiti, so only names that are here are asked for.
        let (families, fonts) = installed();
        let find = || {
            // These two are on every Mac, but macOS leaves them out of its list.
            let mut families = families.iter().map(String::as_str).chain(["Times", "Courier"]);
            if let Some(family) = families.find(|family| family.to_lowercase() == name.to_lowercase()) {
                let family = string(family)?;
                let asked = dictionary(&[(kCTFontFamilyNameAttribute, family.0)])?;
                let asked = own(CTFontDescriptorCreateWithAttributes(asked.0))?;
                let found = own(CTFontDescriptorCreateMatchingFontDescriptors(asked.0, null()))?;
                let all = (0..CFArrayGetCount(found.0)).map(|i| own(CFRetain(CFArrayGetValueAtIndex(found.0, i))));
                return Some(all.flatten().collect());
            }
            // Helvetica Neue Light is HelveticaNeue-Light.
            let bare = |name: &str| name.replace([' ', '-'], "").to_lowercase();
            let close = string(fonts.iter().find(|font| bare(font) == bare(name))?)?;
            let font = own(CTFontCreateWithName(close.0, 16.0, null()))?;
            let names = [CTFontCopyFullName(font.0), CTFontCopyPostScriptName(font.0)];
            let is_wanted = names.map(own).into_iter().flatten().any(|found| plain(&found).to_lowercase() == name.to_lowercase());
            is_wanted.then(|| own(CTFontCopyFontDescriptor(font.0))).flatten().map(|own| vec![own])
        };
        let measured = |descriptor: Owned| {
            let traits = own(CTFontDescriptorCopyAttribute(descriptor.0, kCTFontTraitsAttribute));
            let read = |key| {
                let mut value = 0.0f64;
                let found = traits.as_ref().map_or(null(), |traits| CFDictionaryGetValue(traits.0, key));
                if !found.is_null() {
                    CFNumberGetValue(found, DOUBLE, (&raw mut value).cast());
                }
                value
            };
            let (weight, width, slant) = (read(kCTFontWeightTrait), read(kCTFontWidthTrait), read(kCTFontSlantTrait));
            // Chromium goes by the number in the font itself, and a few fonts say there something else than to Core Text.
            let mut member = Member { descriptor, weight: 0.0, width, slant };
            let font = Font::of(&member, 16.0);
            // A script font slants by nature, and Chromium leans it further for italics unless the font calls itself italic.
            if font.as_ref().is_some_and(|font| CTFontGetSymbolicTraits(font.0.0) & 1 == 0) {
                member.slant = 0.0;
            }
            let said = font.and_then(|font| font.table(b"OS/2")).and_then(|os2| {
                let weight = u16::from_be_bytes([*os2.get(4)?, *os2.get(5)?]) as f64;
                (1.0..=1000.0).contains(&weight).then_some(weight)
            });
            member.weight = said.unwrap_or_else(|| css_weight(weight));
            member
        };
        find().unwrap_or_default().into_iter().map(measured).collect()
    }
}

/// The font in a file of a page. What the style sheet says about it counts, and not what it says itself.
pub fn read(bytes: &[u8], weight: f64, width: f64, slant: f64) -> Option<Member> {
    // SAFETY: the bytes are copied, both references are owned, and the first descriptor is retained before it is owned.
    let descriptor = unsafe {
        let data = own(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize))?;
        let found = own(CTFontManagerCreateFontDescriptorsFromData(data.0))?;
        (CFArrayGetCount(found.0) > 0).then(|| own(CFRetain(CFArrayGetValueAtIndex(found.0, 0)))).flatten()?
    };
    Some(Member { descriptor, weight, width, slant })
}

/// The weight of Core Text for one of a style sheet.
fn css_weight(weight: f64) -> f64 {
    const STEPS: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];
    let away = |step: f64| (step - weight).abs();
    let nearest = (0..STEPS.len()).min_by(|a, b| away(STEPS[*a]).total_cmp(&away(STEPS[*b])));
    (nearest.unwrap_or(3) + 1) as f64 * 100.0
}

/// A font at one size.
#[derive(Clone)]
pub struct Font(Rc<Owned>);

/// The measures of a font in pixels.
pub struct Face {
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
    pub x_height: f64,
    pub cap_height: f64,
    pub zero_width: f64,
    /// How far an x reaches.
    pub x_width: f64,
}

/// Six numbers in a struct, because C takes no array by value.
#[repr(C)]
struct CGAffineTransform([f64; 6]);

/// What stands beside each other in one font.
pub struct Run {
    pub font: Font,
    /// The place of the first UTF-16 unit in the text, how wide the glyph is here, and how wide it is alone.
    pub glyphs: Vec<(usize, f64, f64)>,
    /// The number of each glyph in the font, and how far it is drawn from its place on the line, to the right and up.
    pub drawn: Vec<(u16, [f64; 2])>,
}

/// A glyph as pixels. The place of its top left corner counts from the point where the pen stands, downwards.
pub struct Stamp {
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    /// How much of each pixel is covered.
    pub cover: Vec<u8>,
    /// Its own colours, for an emoji, multiplied by their alpha.
    pub colors: Option<Vec<[u8; 4]>>,
}

impl Font {
    pub fn of(member: &Member, size: f64) -> Option<Font> {
        // SAFETY: the descriptor lives as long as the member.
        own(unsafe { CTFontCreateWithFontDescriptor(member.descriptor.0, size, null()) }).map(|font| Font(Rc::new(font)))
    }

    /// The font of the system. It has every weight from 1 to 1000.
    pub fn system(size: f64, weight: f64, is_italic: bool) -> Option<Font> {
        // SAFETY: every reference is owned and lives as long as the call that takes it.
        unsafe {
            let mut font = own(CTFontCreateUIFontForLanguage(2, size, null()))?;
            if is_italic && let Some(italic) = own(CTFontCreateCopyWithSymbolicTraits(font.0, size, null(), 1, 1)) {
                font = italic;
            }
            let font = Font(Rc::new(font));
            if weight != 400.0 { Font::weighing(&own(CTFontCopyFontDescriptor(font.0.0))?, size, weight) } else { Some(font) }
        }
    }

    /// A font of a page in the weight that the page says it has, if it has an axis for that. The first instance in its file can have any.
    pub fn of_weight(member: &Member, size: f64, weight: f64) -> Option<Font> {
        Font::weighing(&member.descriptor, size, weight)
    }

    fn weighing(descriptor: &Owned, size: f64, weight: f64) -> Option<Font> {
        const WGHT: f64 = 0x7767_6874 as f64;
        // SAFETY: every reference is owned and lives as long as the call that takes it.
        unsafe {
            let (axis, value) = (number(WGHT)?, number(weight)?);
            let variation = dictionary(&[(axis.0, value.0)])?;
            let more = dictionary(&[(kCTFontVariationAttribute, variation.0)])?;
            let varied = own(CTFontDescriptorCreateCopyWithAttributes(descriptor.0, more.0))?;
            own(CTFontCreateWithFontDescriptor(varied.0, size, null())).map(|font| Font(Rc::new(font)))
        }
    }

    /// The same font with some of its features on or off, each with its four letters.
    pub fn with(&self, size: f64, features: &[(&str, f32)]) -> Option<Font> {
        // SAFETY: every reference is owned and lives as long as the call that takes it, and the array and the dictionaries retain what is in them.
        unsafe {
            let one = |(tag, value): &(&str, f32)| {
                let (tag, value) = (string(tag)?, number(*value as f64)?);
                dictionary(&[(kCTFontOpenTypeFeatureTag, tag.0), (kCTFontOpenTypeFeatureValue, value.0)])
            };
            let all: Vec<Owned> = features.iter().filter_map(one).collect();
            let list: Vec<Ref> = all.iter().map(|one| one.0).collect();
            let list = own(CFArrayCreate(null(), list.as_ptr(), list.len() as isize, &raw const kCFTypeArrayCallBacks))?;
            let more = own(CTFontDescriptorCreateWithAttributes(dictionary(&[(kCTFontFeatureSettingsAttribute, list.0)])?.0))?;
            own(CTFontCreateCopyWithAttributes(self.0.0, size, null(), more.0)).map(|font| Font(Rc::new(font)))
        }
    }

    pub fn family(&self) -> String {
        // SAFETY: the font is alive, and the name is owned.
        own(unsafe { CTFontCopyFamilyName(self.0.0) }).map_or(String::new(), |name| plain(&name))
    }

    /// A table of the font file.
    fn table(&self, tag: &[u8; 4]) -> Option<Vec<u8>> {
        // SAFETY: the font is alive, the table is owned, and the buffer is as long as the range that is asked for.
        unsafe {
            let data = own(CTFontCopyTable(self.0.0, u32::from_be_bytes(*tag), 0))?;
            let length = CFDataGetLength(data.0);
            let mut bytes = vec![0; length as usize];
            CFDataGetBytes(data.0, CFRange { location: 0, length }, bytes.as_mut_ptr());
            Some(bytes)
        }
    }

    /// Whether it has only the old table for pairs of letters.
    pub fn has_old_kerning(&self) -> bool {
        self.table(b"kern").is_some() && self.table(b"GPOS").is_none()
    }

    /// How much wider the font wants every letter at a size, by its table trak, for which Core Text only looks in the fonts of the system. Chromium passes over
    /// the table in a font with Apple's own rules for glyphs, morx, as measured in Apple Chancery, Hoefler Text and Skia.
    pub fn tracking(&self, size: f64) -> f64 {
        let read = || {
            let (table, head) = (self.table(b"trak")?, self.table(b"head")?);
            let word = |at: usize| Some(i16::from_be_bytes([*table.get(at)?, *table.get(at + 1)?]) as f64);
            let long = |at: usize| Some(i32::from_be_bytes(table.get(at..at + 4)?.try_into().ok()?));
            let em = u16::from_be_bytes([*head.get(18)?, *head.get(19)?]) as f64;
            let start = word(6)? as usize;
            let (tracks, sizes) = (word(start)? as usize, word(start + 2)? as usize);
            let size_at = |i: usize| Some(long(long(start + 4)? as usize + 4 * i)? as f64 / 65536.0);
            // The usual track is 0, and a table with only one has that.
            let usual = (0..tracks).find(|i| long(start + 8 + 8 * i) == Some(0)).unwrap_or(0);
            let values = word(start + 8 + 8 * usual + 6)? as usize;
            let next = (0..sizes).find(|i| size_at(*i).is_some_and(|found| found >= size)).unwrap_or(sizes.checked_sub(1)?);
            let before = next.saturating_sub(1);
            let ((low, high), (from, to)) = ((size_at(before)?, size_at(next)?), (word(values + 2 * before)?, word(values + 2 * next)?));
            let share = if high > low { ((size - low) / (high - low)).clamp(0.0, 1.0) } else { 0.0 };
            Some((from + (to - from) * share) / em * size)
        };
        if self.name().starts_with('.') || self.table(b"morx").is_some() { 0.0 } else { read().unwrap_or(0.0) }
    }

    /// What the font itself says is above and below its baseline and between two lines, as shares of its size. Core Text says for the
    /// stand-ins of the system font what that font has.
    pub fn heights(&self) -> Option<[f64; 3]> {
        let (table, head) = (self.table(b"hhea")?, self.table(b"head")?);
        let em = u16::from_be_bytes([*head.get(18)?, *head.get(19)?]) as f64;
        let word = |at: usize| Some(i16::from_be_bytes([*table.get(at)?, *table.get(at + 1)?]) as f64 / em);
        Some([word(4)?, -word(6)?, word(8)?])
    }

    /// The name that no other font has.
    pub fn name(&self) -> String {
        // SAFETY: the font is alive, and the name is owned.
        own(unsafe { CTFontCopyPostScriptName(self.0.0) }).map_or(String::new(), |name| plain(&name))
    }

    pub fn has(&self, c: char) -> bool {
        let (mut units, mut glyphs) = ([0; 2], [0; 2]);
        let count = c.encode_utf16(&mut units).len() as isize;
        // SAFETY: both buffers hold two, and the count is one or two.
        unsafe { CTFontGetGlyphsForCharacters(self.0.0, units.as_ptr(), glyphs.as_mut_ptr(), count) }
    }

    pub fn measure(&self, size: f64) -> Face {
        let font = self.0.0;
        // SAFETY: the font is alive, and the buffers are as long as their counts.
        unsafe {
            // Small letters are as high as the x is drawn, which is not always what the font says. Chromium measures it too.
            let (mut glyphs, mut advances, mut boxes) = ([0; 2], [0; 2], [CGRect::default(); 2]);
            let units = [b'0' as u16, b'x' as u16];
            let has_all = CTFontGetGlyphsForCharacters(font, units.as_ptr(), glyphs.as_mut_ptr(), 2);
            let (mut zero_width, mut x_width) = (size / 2.0, size / 2.0);
            if has_all {
                CTFontGetBoundingRectsForGlyphs(font, 0, glyphs.as_ptr(), boxes.as_mut_ptr(), 2);
                // Core Text sets the letters of the system font closer or wider by size. Chromium does so in text, but not for ch.
                if let Some(drawn) = own(CTFontCopyGraphicsFont(font, null())) {
                    CGFontGetGlyphAdvances(drawn.0, glyphs.as_ptr(), 2, advances.as_mut_ptr());
                    [zero_width, x_width] = advances.map(|advance| advance as f64 / CGFontGetUnitsPerEm(drawn.0).max(1) as f64 * size);
                }
            }
            let top = |CGRect([_, y, _, height])| y + height;
            Face {
                ascent: CTFontGetAscent(font),
                descent: CTFontGetDescent(font),
                leading: CTFontGetLeading(font),
                x_height: if has_all { top(boxes[1]) } else { size / 2.0 },
                cap_height: CTFontGetCapHeight(font),
                zero_width,
                x_width,
            }
        }
    }

    /// The glyphs of a text on one endless line. Core Text finds other fonts for what this one lacks, with the help of the language.
    pub fn shape(&self, units: &[u16], language: Option<&str>, has_ligatures: bool, has_kerning: bool) -> Vec<Run> {
        // SAFETY: every reference is owned or belongs to one that lives longer, and every buffer is as long as the run.
        unsafe {
            let line = || {
                let text = own(CFStringCreateWithCharacters(null(), units.as_ptr(), units.len() as isize))?;
                let zero = number(0.0)?;
                let language = language.and_then(string);
                let mut attributes = vec![(kCTFontAttributeName, self.0.0)];
                attributes.extend((!has_ligatures).then_some((kCTLigatureAttributeName, zero.0)));
                attributes.extend((!has_kerning).then_some((kCTKernAttributeName, zero.0)));
                attributes.extend(language.as_ref().map(|language| (kCTLanguageAttributeName, language.0)));
                let attributed = own(CFAttributedStringCreate(null(), text.0, dictionary(&attributes)?.0))?;
                own(CTLineCreateWithAttributedString(attributed.0))
            };
            let Some(line) = line() else { return Vec::new() };
            let runs = CTLineGetGlyphRuns(line.0);
            let run = |i| {
                let run = CFArrayGetValueAtIndex(runs, i);
                let count = CTRunGetGlyphCount(run) as usize;
                let (mut advances, mut alone) = (vec![[0.0; 2]; count], vec![[0.0; 2]; count]);
                let (mut indices, mut glyphs) = (vec![0; count], vec![0; count]);
                let all = || CFRange { location: 0, length: 0 };
                CTRunGetAdvances(run, all(), advances.as_mut_ptr());
                CTRunGetStringIndices(run, all(), indices.as_mut_ptr());
                let font = own(CFRetain(CFDictionaryGetValue(CTRunGetAttributes(run), kCTFontAttributeName)));
                let font = font.map_or(self.clone(), |font| Font(Rc::new(font)));
                let mut positions = vec![[0.0; 2]; count];
                CTRunGetGlyphs(run, all(), glyphs.as_mut_ptr());
                CTRunGetPositions(run, all(), positions.as_mut_ptr());
                CTFontGetAdvancesForGlyphs(font.0.0, 0, glyphs.as_ptr(), alone.as_mut_ptr(), count as isize);
                let mut pen = positions.first().map_or(0.0, |first| first[0]);
                let drawn = (0..count).map(|i| {
                    let off = [positions[i][0] - pen, positions[i][1]];
                    pen += advances[i][0];
                    (glyphs[i], off)
                });
                let drawn = drawn.collect();
                let glyphs = (0..count).map(|i| (indices[i] as usize, advances[i][0], alone[i][0])).collect();
                Run { font, glyphs, drawn }
            };
            (0..CFArrayGetCount(runs)).map(run).collect()
        }
    }
}

/// What a glyph is drawn with besides its font.
#[derive(Clone, Copy, PartialEq)]
pub struct Pen {
    /// What becomes of a step to the right and of one downwards.
    pub right: [f64; 2],
    pub down: [f64; 2],
    /// How far right and below the corner of a pixel the pen stands.
    pub at: [f64; 2],
    /// How much thicker it is drawn, in pixels of the page, for a bold font that is not there.
    pub thicker: f64,
}

impl Font {
    /// Tells one font from another as long as both are alive.
    pub fn key(&self) -> usize {
        self.0.0 as usize
    }

    /// How far a glyph moves the pen.
    pub fn advance(&self, glyph: u16) -> f64 {
        let mut advance = [[0.0; 2]];
        // SAFETY: the font is alive, and both buffers hold the one glyph that is asked for.
        unsafe { CTFontGetAdvancesForGlyphs(self.0.0, 0, &glyph, advance.as_mut_ptr(), 1) };
        advance[0][0]
    }

    pub fn size(&self) -> f64 {
        unsafe { CTFontGetSize(self.0.0) }
    }

    /// How far the middle of an underline is below the baseline, and how thick it is, as the font wants it.
    pub fn underline(&self) -> (f64, f64) {
        // SAFETY: the font is alive.
        unsafe { (-CTFontGetUnderlinePosition(self.0.0), CTFontGetUnderlineThickness(self.0.0)) }
    }

    /// None if nothing of the glyph can be seen, or if it is larger than any page needs.
    pub fn stamp(&self, glyph: u16, pen: &Pen) -> Option<Stamp> {
        const COLORED: u32 = 1 << 13;
        const MOST: f64 = 4000.0;
        // SAFETY: the font is alive, the buffers are as long as their counts, and the bitmap outlives the context that draws in it.
        unsafe {
            let mut bounds = CGRect::default();
            CTFontGetBoundingRectsForGlyphs(self.0.0, 0, &glyph, &mut bounds, 1);
            let CGRect([x, y, width, height]) = bounds;
            if width <= 0.0 || height <= 0.0 {
                return None;
            }
            let more = pen.thicker + 0.5;
            let (xs, ys) = ([x - more, x + width + more], [-y - height - more, more - y]);
            let corner = |i: usize| (xs[i % 2] * pen.right[0] + ys[i / 2] * pen.down[0], xs[i % 2] * pen.right[1] + ys[i / 2] * pen.down[1]);
            let least = |axis: fn((f64, f64)) -> f64, at: f64| (0..4).map(|i| axis(corner(i)) + at).fold(f64::MAX, f64::min).floor() - 1.0;
            let most = |axis: fn((f64, f64)) -> f64, at: f64| (0..4).map(|i| axis(corner(i)) + at).fold(f64::MIN, f64::max).ceil() + 1.0;
            let (left, right) = (least(|p| p.0, pen.at[0]), most(|p| p.0, pen.at[0]));
            let (top, bottom) = (least(|p| p.1, pen.at[1]), most(|p| p.1, pen.at[1]));
            if !(right - left <= MOST && bottom - top <= MOST) {
                return None;
            }
            let (wide, high) = ((right - left) as usize, (bottom - top) as usize);
            let is_colored = CTFontGetSymbolicTraits(self.0.0) & COLORED != 0;
            let mut out = Stamp { left: left as i32, top: top as i32, width: wide, height: high, cover: Vec::new(), colors: None };
            let context = if is_colored {
                let colors = out.colors.insert(vec![[0; 4]; wide * high]);
                let space = own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
                own(CGBitmapContextCreate(colors.as_mut_ptr().cast(), wide, high, 8, wide * 4, space.0, 1))?
            } else {
                out.cover = vec![0; wide * high];
                own(CGBitmapContextCreate(out.cover.as_mut_ptr().cast(), wide, high, 8, wide, null(), 7))?
            };
            // Its axis points up, and that of the page down.
            let (up, across) = (bottom - pen.at[1], pen.at[0] - left);
            CGContextConcatCTM(context.0, CGAffineTransform([pen.right[0], -pen.right[1], -pen.down[0], pen.down[1], across, up]));
            if pen.thicker > 0.0 {
                CGContextSetTextDrawingMode(context.0, 2);
                CGContextSetLineWidth(context.0, pen.thicker);
                CGContextSetLineJoin(context.0, 1);
            }
            CTFontDrawGlyphs(self.0.0, &glyph, &[0.0; 2], 1, context.0);
            drop(context);
            Some(out)
        }
    }
}

/// The first picture in a file as pixels in sRGB, multiplied by their alpha, turned as its camera says. One that is larger than the most
/// pixels comes smaller.
pub fn picture(bytes: &[u8], most: f64) -> Option<(usize, usize, Vec<[u8; 4]>)> {
    let (width, height) = picture_size(bytes)?;
    let largest = width.max(height) * (most / (width * height)).sqrt().min(1.0);
    // SAFETY: each object is ours until the end of the function, and the bitmap is as large as the context is told and outlives it.
    unsafe {
        let data = own(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize))?;
        let source = own(CGImageSourceCreateWithData(data.0, null()))?;
        let size = number(largest.floor().max(1.0))?;
        let options = dictionary(&[
            (kCGImageSourceCreateThumbnailFromImageAlways, kCFBooleanTrue),
            (kCGImageSourceCreateThumbnailWithTransform, kCFBooleanTrue),
            (kCGImageSourceThumbnailMaxPixelSize, size.0),
        ])?;
        let image = own(CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.0))?;
        let (wide, high) = (CGImageGetWidth(image.0), CGImageGetHeight(image.0));
        let mut out = vec![[0; 4]; wide * high];
        let space = own(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        let context = own(CGBitmapContextCreate(out.as_mut_ptr().cast(), wide, high, 8, wide * 4, space.0, 1))?;
        CGContextSetInterpolationQuality(context.0, 1);
        CGContextDrawImage(context.0, CGRect([0.0, 0.0, wide as f64, high as f64]), image.0);
        drop(context);
        Some((wide, high, out))
    }
}

/// The width and the height of a picture, turned as its camera says.
pub fn picture_size(bytes: &[u8]) -> Option<(f64, f64)> {
    // SAFETY: the data copies the bytes, and each object is ours until the end of the function. The numbers belong to the dictionary.
    unsafe {
        let data = own(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize))?;
        let source = own(CGImageSourceCreateWithData(data.0, null()))?;
        let facts = own(CGImageSourceCopyPropertiesAtIndex(source.0, 0, null()))?;
        let number = |key: CFString| {
            let (number, mut value) = (CFDictionaryGetValue(facts.0, key), 0.0f64);
            (!number.is_null() && CFNumberGetValue(number, DOUBLE, (&raw mut value).cast())).then_some(value)
        };
        let size = (number(kCGImagePropertyPixelWidth)?, number(kCGImagePropertyPixelHeight)?);
        let is_turned = number(kCGImagePropertyOrientation).is_some_and(|way| way >= 5.0);
        Some(if is_turned { (size.1, size.0) } else { size })
    }
}

// The network, by the curl library of the system. One thread has all connections, so that the files of a page share them: to open one can take seconds.

#[repr(C)]
struct Told {
    what: i32,
    transfer: *mut c_void,
    code: i32,
}

#[link(name = "curl")]
unsafe extern "C" {
    fn curl_easy_init() -> *mut c_void;
    fn curl_easy_setopt(transfer: *mut c_void, option: i32, ...) -> i32;
    fn curl_easy_getinfo(transfer: *mut c_void, what: i32, ...) -> i32;
    fn curl_easy_cleanup(transfer: *mut c_void);
    fn curl_easy_strerror(code: i32) -> *const c_char;
    fn curl_slist_append(list: *mut c_void, text: *const c_char) -> *mut c_void;
    fn curl_slist_free_all(list: *mut c_void);
    fn curl_multi_init() -> *mut c_void;
    fn curl_multi_setopt(all: *mut c_void, option: i32, ...) -> i32;
    fn curl_multi_add_handle(all: *mut c_void, transfer: *mut c_void) -> i32;
    fn curl_multi_remove_handle(all: *mut c_void, transfer: *mut c_void) -> i32;
    fn curl_multi_perform(all: *mut c_void, running: *mut i32) -> i32;
    fn curl_multi_poll(all: *mut c_void, more: *mut c_void, count: u32, millis: i32, ready: *mut i32) -> i32;
    fn curl_multi_wakeup(all: *mut c_void) -> i32;
    fn curl_multi_info_read(all: *mut c_void, left: *mut i32) -> *const Told;
}

/// A file to fetch, without following a redirect.
pub struct Fetch {
    pub address: String,
    pub agent: &'static str,
    pub accept: &'static str,
    pub time: Duration,
    /// No more bytes than these are taken, after unpacking and with the headers.
    pub most: usize,
}

/// How a transfer ended that gave no answer.
pub enum Failed {
    TooLong,
    Short,
    Other(String),
}

struct Transfer {
    answer: Vec<u8>,
    most: usize,
    has_body: bool,
    error: [c_char; 256],
    list: *mut c_void,
    done: Sender<Result<Vec<u8>, Failed>>,
}

struct Net {
    asks: Sender<(Fetch, Sender<Result<Vec<u8>, Failed>>)>,
    /// The address of the handle for all transfers.
    all: usize,
}

static NET: Mutex<Option<Net>> = Mutex::new(None);

/// Headers and body as they come. It waits, and many threads may ask at once.
pub fn fetch(file: Fetch) -> Result<Vec<u8>, Failed> {
    let (done, answer) = channel();
    {
        let mut net = NET.lock().unwrap_or_else(PoisonError::into_inner);
        if net.is_none() {
            // SAFETY: the first call into the library, under the lock. The handle lives as long as the program.
            let all = unsafe { curl_multi_init() } as usize;
            if all == 0 {
                return Err(Failed::Other("the network library does not start".into()));
            }
            let (asks, asked) = channel();
            std::thread::spawn(move || transfer_all(all as *mut c_void, asked));
            *net = Some(Net { asks, all });
        }
        if let Some(net) = &*net {
            let _ = net.asks.send((file, done));
            // SAFETY: the one call that the library allows from another thread.
            unsafe { curl_multi_wakeup(net.all as *mut c_void) };
        }
    }
    answer.recv().unwrap_or(Err(Failed::Other("the network broke".into())))
}

fn transfer_all(all: *mut c_void, asked: Receiver<(Fetch, Sender<Result<Vec<u8>, Failed>>)>) {
    const MAX_HOST_CONNECTIONS: i32 = 7;
    const DONE: i32 = 1;
    const PRIVATE: i32 = 0x10_0015;
    let mut count = 0;
    // SAFETY: only this thread uses the handle, but for the wakeup. Each transfer is a box that start gives away and that comes back here once.
    unsafe {
        curl_multi_setopt(all, MAX_HOST_CONNECTIONS, 6 as c_long);
        loop {
            let first = if count == 0 { asked.recv().ok() } else { None };
            for (file, done) in first.into_iter().chain(asked.try_iter()) {
                count += start(all, file, done) as usize;
            }
            let (mut running, mut left) = (0, 0);
            curl_multi_perform(all, &mut running);
            while let Some(told) = curl_multi_info_read(all, &mut left).as_ref() {
                if told.what != DONE {
                    continue;
                }
                // What was told is gone once its transfer is.
                let (transfer, code) = (told.transfer, told.code);
                let mut own: *mut Transfer = null_mut();
                curl_easy_getinfo(transfer, PRIVATE, &raw mut own);
                curl_multi_remove_handle(all, transfer);
                curl_easy_cleanup(transfer);
                count -= 1;
                let own = Box::from_raw(own);
                curl_slist_free_all(own.list);
                let why = if own.error[0] == 0 { curl_easy_strerror(code) } else { own.error.as_ptr() };
                let _ = own.done.send(match code {
                    0 => Ok(own.answer),
                    23 if own.answer.len() > own.most => Ok(own.answer),
                    28 => Err(Failed::TooLong),
                    18 => Err(Failed::Short),
                    _ => Err(Failed::Other(CStr::from_ptr(why).to_string_lossy().into_owned())),
                });
            }
            if count > 0 {
                curl_multi_poll(all, null_mut(), 0, 1000, null_mut());
            }
        }
    }
}

/// Whether it runs. The library reads no settings of the owner, neither .curlrc nor .netrc.
unsafe fn start(all: *mut c_void, file: Fetch, done: Sender<Result<Vec<u8>, Failed>>) -> bool {
    const TEXT: i32 = 10_000;
    const CALL: i32 = 20_000;
    let texts = [&*file.address, file.agent, file.accept].map(|text| CString::new(text).unwrap_or_default());
    let most = file.most;
    // SAFETY: the options and the types of their values are those of curl.h. The library copies each text but the list, which the box keeps.
    unsafe {
        let transfer = curl_easy_init();
        if transfer.is_null() {
            return false;
        }
        let list = curl_slist_append(null_mut(), texts[2].as_ptr());
        let own = Box::into_raw(Box::new(Transfer { answer: Vec::new(), most, has_body: false, error: [0; 256], list, done }));
        for (option, text) in [(2, &texts[0]), (18, &texts[1]), (102, &CString::default()), (318, &c"http,https".to_owned())] {
            curl_easy_setopt(transfer, TEXT + option, text.as_ptr());
        }
        // The list, where errors go, and what is handed to the two calls and back at the end.
        for (option, value) in [(23, list), (10, (&raw mut (*own).error).cast()), (1, own.cast()), (29, own.cast()), (103, own.cast())] {
            curl_easy_setopt(transfer, TEXT + option, value);
        }
        curl_easy_setopt(transfer, CALL + 11, on_body as extern "C" fn(*const u8, usize, usize, *mut Transfer) -> usize);
        curl_easy_setopt(transfer, CALL + 79, on_head as extern "C" fn(*const u8, usize, usize, *mut Transfer) -> usize);
        // No signals, the time for all of it, wait for a connection that others can share, no headers of a proxy, and never wait for the thread of a slow name.
        for (option, value) in [(99, 1), (155, file.time.as_millis().max(1) as c_long), (237, 1), (265, 1), (322, 1)] {
            curl_easy_setopt(transfer, option, value);
        }
        curl_multi_add_handle(all, transfer);
    }
    true
}

extern "C" fn on_head(bytes: *const u8, size: usize, count: usize, own: *mut Transfer) -> usize {
    // SAFETY: the library hands over what it has, and the box that start gave it.
    let (bytes, own) = unsafe { (std::slice::from_raw_parts(bytes, size * count), &mut *own) };
    // Some servers send more headers after the body.
    if !own.has_body {
        own.answer.extend_from_slice(bytes);
    }
    bytes.len()
}

extern "C" fn on_body(bytes: *const u8, size: usize, count: usize, own: *mut Transfer) -> usize {
    // SAFETY: as in on_head.
    let (bytes, own) = unsafe { (std::slice::from_raw_parts(bytes, size * count), &mut *own) };
    own.has_body = true;
    own.answer.extend_from_slice(bytes);
    // Another number than it gave ends the transfer.
    if own.answer.len() > own.most { 0 } else { bytes.len() }
}

// The terminal and the signals.

/// What a terminal does with its keys. The form is that of termios.h.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Keys {
    flags: [u64; 4],
    marks: [u8; 20],
    speeds: [u64; 2],
}

#[repr(C)]
struct Time {
    seconds: i64,
    micros: i32,
}

unsafe extern "C" {
    fn tcgetattr(terminal: i32, keys: *mut Keys) -> i32;
    fn tcsetattr(terminal: i32, when: i32, keys: *const Keys) -> i32;
    fn cfmakeraw(keys: *mut Keys);
    fn ioctl(file: i32, request: u64, ...) -> i32;
    fn select(count: i32, read: *mut [u32; 32], write: *mut c_void, except: *mut c_void, time: *mut Time) -> i32;
    fn signal(number: i32, handler: usize) -> usize;
}

/// The number of the signal that asks the program to end, or 0.
pub static STOP: AtomicI32 = AtomicI32::new(0);
/// The window has another size.
pub static RESIZED: AtomicBool = AtomicBool::new(false);

const SIGWINCH: i32 = 28;

extern "C" fn on_signal(number: i32) {
    if number == SIGWINCH {
        RESIZED.store(true, Relaxed);
        return;
    }
    STOP.store(number, Relaxed);
    // SAFETY: signal may be called in a handler. The next one ends the program at once, should the terminal take nothing any more.
    unsafe { signal(number, 0) };
}

/// SIGHUP, SIGINT and SIGTERM are only noted from now on, and so is a change of size.
pub fn note_signals() {
    for number in [1, 2, 15, SIGWINCH] {
        // SAFETY: the handler only stores numbers.
        unsafe { signal(number, on_signal as *const () as usize) };
    }
}

/// Each key comes at once and unseen from now on. Returns how it was. Control-C still sends its signal, so that it also ends a page that loads.
pub fn raw_keys(terminal: i32) -> Option<Keys> {
    const ISIG: u64 = 0x80;
    let mut old = Keys::default();
    // SAFETY: both are as large as the calls want them.
    unsafe {
        if tcgetattr(terminal, &mut old) != 0 {
            return None;
        }
        let mut new = old;
        cfmakeraw(&mut new);
        new.flags[3] |= ISIG;
        // No key for quit or suspend: they would leave the screen as it is.
        new.marks[9..12].fill(0xFF);
        (tcsetattr(terminal, 0, &new) == 0).then_some(old)
    }
}

pub fn set_keys(terminal: i32, keys: &Keys) {
    // SAFETY: the keys were read from a terminal.
    unsafe { tcsetattr(terminal, 0, keys) };
}

/// Rows, columns, and the width and the height in pixels, which are 0 where the terminal does not say.
pub fn window(terminal: i32) -> [u16; 4] {
    let mut size = [0u16; 4];
    // SAFETY: TIOCGWINSZ fills four numbers.
    unsafe { ioctl(terminal, 0x4008_7468, &raw mut size) };
    size
}

/// Whether something can be read within this time. Not by poll, which on a Mac always says so of /dev/tty.
pub fn is_ready(file: i32, millis: u64) -> bool {
    let (mut set, at) = ([0u32; 32], file as usize);
    if at >= 1024 {
        return true;
    }
    set[at / 32] = 1 << (at % 32);
    let mut time = Time { seconds: (millis / 1000) as i64, micros: (millis % 1000 * 1000) as i32 };
    // SAFETY: the set has room for 1024 files, and the number is below that.
    unsafe { select(file + 1, &mut set, std::ptr::null_mut(), std::ptr::null_mut(), &mut time) > 0 }
}
