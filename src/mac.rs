//! Every call into macOS stands here. No other file may hold `unsafe`.

use std::ffi::c_void;
use std::ptr::null;

type Ref = *const c_void;
type CFString = Ref;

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
    fn CFStringCompare(a: CFString, b: CFString, options: usize) -> isize;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateWithName(name: CFString, size: f64, matrix: Ref) -> Ref;
    fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: CFString) -> Ref;
    fn CTFontCreateCopyWithSymbolicTraits(font: Ref, size: f64, matrix: Ref, traits: u32, mask: u32) -> Ref;
    fn CTFontCopyFamilyName(font: Ref) -> CFString;
    fn CTFontCopyFullName(font: Ref) -> CFString;
    fn CTFontCopyPostScriptName(font: Ref) -> CFString;
    fn CTFontGetAscent(font: Ref) -> f64;
    fn CTFontGetDescent(font: Ref) -> f64;
    fn CTFontGetLeading(font: Ref) -> f64;
    fn CTFontGetGlyphsForCharacters(font: Ref, units: *const u16, glyphs: *mut u16, count: isize) -> bool;
    fn CTFontGetAdvancesForGlyphs(
        font: Ref,
        way: u32,
        glyphs: *const u16,
        advances: *mut [f64; 2],
        count: isize,
    ) -> f64;
    fn CTFontGetCapHeight(font: Ref) -> f64;
    fn CTFontGetBoundingRectsForGlyphs(
        font: Ref,
        way: u32,
        glyphs: *const u16,
        boxes: *mut CGRect,
        count: isize,
    ) -> CGRect;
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

/// The measures of a font in pixels at one size.
pub struct Face {
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
    pub x_height: f64,
    pub cap_height: f64,
    pub zero_width: f64,
}

/// None if no font of this name is installed. The two names of the system font are known too.
pub fn face(name: &str, size: f64, is_bold: bool, is_italic: bool) -> Option<Face> {
    // SAFETY: every reference is owned or lives as long as the call, and the buffers are as long as their counts.
    unsafe {
        let font = if matches!(name, "system-ui" | "BlinkMacSystemFont") {
            own(CTFontCreateUIFontForLanguage(2, size, null()))?
        } else {
            // Core Text gives some other font for a name it does not know.
            let wanted = string(name)?;
            let font = own(CTFontCreateWithName(wanted.0, size, null()))?;
            let names = [CTFontCopyFamilyName(font.0), CTFontCopyFullName(font.0), CTFontCopyPostScriptName(font.0)];
            let is_wanted =
                |found: Option<Owned>| found.is_some_and(|found| CFStringCompare(found.0, wanted.0, 1) == 0);
            if !names.map(own).into_iter().any(is_wanted) {
                return None;
            }
            font
        };
        let traits = is_italic as u32 | (is_bold as u32) << 1;
        let styled =
            if traits == 0 { None } else { own(CTFontCreateCopyWithSymbolicTraits(font.0, size, null(), traits, 3)) };
        let font = styled.unwrap_or(font);
        // Small letters are as high as the x is drawn, which is not always what the font says. Chromium measures it too.
        let (mut glyphs, mut advances, mut boxes) = ([0; 2], [[0.0; 2]; 2], [CGRect::default(); 2]);
        let has_all = CTFontGetGlyphsForCharacters(font.0, [b'0' as u16, b'x' as u16].as_ptr(), glyphs.as_mut_ptr(), 2);
        if has_all {
            CTFontGetAdvancesForGlyphs(font.0, 0, glyphs.as_ptr(), advances.as_mut_ptr(), 2);
            CTFontGetBoundingRectsForGlyphs(font.0, 0, glyphs.as_ptr(), boxes.as_mut_ptr(), 2);
        }
        let top = |CGRect([_, y, _, height])| y + height;
        Some(Face {
            ascent: CTFontGetAscent(font.0),
            descent: CTFontGetDescent(font.0),
            leading: CTFontGetLeading(font.0),
            x_height: if has_all { top(boxes[1]) } else { size / 2.0 },
            cap_height: CTFontGetCapHeight(font.0),
            zero_width: if has_all { advances[0][0] } else { size / 2.0 },
        })
    }
}

/// The text of these bytes in an encoding of CoreFoundation. None if they are not valid in it.
pub fn decode(bytes: &[u8], encoding: u32) -> Option<String> {
    // SAFETY: the bytes outlive the call, which copies them. The buffer is as long as the range that is asked for, and the
    // string is released once and not used after that.
    let units = unsafe {
        let string = CFStringCreateWithBytes(null(), bytes.as_ptr(), bytes.len() as isize, encoding, 0);
        if string.is_null() {
            return None;
        }
        let length = CFStringGetLength(string);
        let mut units = vec![0; length as usize];
        CFStringGetCharacters(string, CFRange { location: 0, length }, units.as_mut_ptr());
        CFRelease(string);
        units
    };
    Some(String::from_utf16_lossy(&units))
}
