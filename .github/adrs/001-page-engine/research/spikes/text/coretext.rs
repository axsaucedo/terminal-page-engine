//! Core Text through extern declarations written by hand: glyphs, widths and font metrics only.
use std::{ffi::c_void, ptr::null, rc::Rc};

type Ref = *const c_void;
#[repr(C)] #[derive(Clone, Copy)] struct Range { at: isize, len: isize }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct Pair { pub x: f64, pub y: f64 } // CGPoint and CGSize

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(r: Ref);
    fn CFRetain(r: Ref) -> Ref;
    fn CFStringCreateWithBytes(a: Ref, p: *const u8, n: isize, enc: u32, bom: u8) -> Ref;
    fn CFStringGetCString(s: Ref, p: *mut u8, n: isize, enc: u32) -> u8;
    fn CFDataCreate(a: Ref, p: *const u8, n: isize) -> Ref;
    fn CFDictionaryCreate(a: Ref, k: *const Ref, v: *const Ref, n: isize, kc: Ref, vc: Ref) -> Ref;
    fn CFDictionaryGetValue(d: Ref, k: Ref) -> Ref;
    fn CFAttributedStringCreate(a: Ref, s: Ref, d: Ref) -> Ref;
    fn CFArrayGetCount(a: Ref) -> isize;
    fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDataProviderCreateWithCFData(d: Ref) -> Ref;
    fn CGFontCreateWithDataProvider(p: Ref) -> Ref;
    fn CGBitmapContextCreate(p: *mut u8, w: usize, h: usize, bits: usize, row: usize, cs: Ref, info: u32) -> Ref;
}
#[link(name = "CoreText", kind = "framework")]
extern "C" {
    fn CTFontCreateWithName(name: Ref, size: f64, m: Ref) -> Ref;
    fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, lang: Ref) -> Ref;
    fn CTFontCreateWithGraphicsFont(f: Ref, size: f64, m: Ref, d: Ref) -> Ref;
    fn CTFontGetAscent(f: Ref) -> f64;
    fn CTFontGetDescent(f: Ref) -> f64;
    fn CTFontGetLeading(f: Ref) -> f64;
    fn CTFontCopyPostScriptName(f: Ref) -> Ref;
    fn CTFontDrawGlyphs(f: Ref, g: *const u16, p: *const Pair, n: usize, ctx: Ref);
    fn CTLineCreateWithAttributedString(a: Ref) -> Ref;
    fn CTLineGetGlyphRuns(l: Ref) -> Ref;
    fn CTRunGetGlyphCount(r: Ref) -> isize;
    fn CTRunGetGlyphs(r: Ref, range: Range, out: *mut u16);
    fn CTRunGetPositions(r: Ref, range: Range, out: *mut Pair);
    fn CTRunGetAdvances(r: Ref, range: Range, out: *mut Pair);
    fn CTRunGetAttributes(r: Ref) -> Ref;
    static kCTFontAttributeName: Ref;
}
const UTF8: u32 = 0x0800_0100;

/// Owns one reference count, so that nothing else in this file calls CFRelease.
struct Cf(Ref);
impl Drop for Cf { fn drop(&mut self) { unsafe { CFRelease(self.0) } } }
fn own(r: Ref) -> Option<Cf> { (!r.is_null()).then_some(Cf(r)) }
fn string(s: &str) -> Cf { Cf(unsafe { CFStringCreateWithBytes(null(), s.as_ptr(), s.len() as isize, UTF8, 0) }) }

#[derive(Clone)] pub struct Font(Rc<Cf>);
pub struct Run { pub font: Font, pub glyphs: Vec<u16>, pub at: Vec<Pair>, pub width: f64 }

impl Font {
    pub fn named(name: &str, size: f64) -> Option<Font> { own(unsafe { CTFontCreateWithName(string(name).0, size, null()) }).map(|f| Font(Rc::new(f))) }
    pub fn system(size: f64) -> Option<Font> { own(unsafe { CTFontCreateUIFontForLanguage(2, size, null()) }).map(|f| Font(Rc::new(f))) }
    pub fn from_bytes(b: &[u8], size: f64) -> Option<Font> {
        unsafe {
            let data = own(CFDataCreate(null(), b.as_ptr(), b.len() as isize))?;
            let provider = own(CGDataProviderCreateWithCFData(data.0))?;
            let cg = own(CGFontCreateWithDataProvider(provider.0))?;
            own(CTFontCreateWithGraphicsFont(cg.0, size, null(), null())).map(|f| Font(Rc::new(f)))
        }
    }
    /// Ascent, descent and leading.
    pub fn metrics(&self) -> [f64; 3] { let f = self.0 .0; unsafe { [CTFontGetAscent(f), CTFontGetDescent(f), CTFontGetLeading(f)] } }
    pub fn name(&self) -> String {
        let mut b = [0u8; 256];
        unsafe { let s = Cf(CTFontCopyPostScriptName(self.0 .0)); CFStringGetCString(s.0, b.as_mut_ptr(), 256, UTF8); }
        String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap()).into_owned()
    }
    /// Glyphs of one line, in runs of one font each; Core Text picks the fallback fonts.
    pub fn shape(&self, text: &str) -> Vec<Run> {
        unsafe {
            let (k, v) = ([kCTFontAttributeName], [self.0 .0]);
            let attrs = Cf(CFDictionaryCreate(null(), k.as_ptr(), v.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks));
            let line = Cf(CTLineCreateWithAttributedString(Cf(CFAttributedStringCreate(null(), string(text).0, attrs.0)).0));
            let runs = CTLineGetGlyphRuns(line.0);
            (0..CFArrayGetCount(runs)).map(|i| {
                let r = CFArrayGetValueAtIndex(runs, i);
                let n = CTRunGetGlyphCount(r) as usize;
                let (mut glyphs, mut at, mut adv) = (vec![0; n], vec![Pair::default(); n], vec![Pair::default(); n]);
                let all = Range { at: 0, len: 0 };
                CTRunGetGlyphs(r, all, glyphs.as_mut_ptr());
                CTRunGetPositions(r, all, at.as_mut_ptr());
                CTRunGetAdvances(r, all, adv.as_mut_ptr());
                let f = CFRetain(CFDictionaryGetValue(CTRunGetAttributes(r), kCTFontAttributeName));
                Run { font: Font(Rc::new(Cf(f))), glyphs, at, width: adv.iter().map(|a| a.x).sum() }
            }).collect()
        }
    }
    /// Coverage of the text, one byte a pixel, top row first, baseline at y from the top.
    pub fn draw(&self, text: &str, buf: &mut [u8], w: usize, h: usize, x: f64, y: f64) {
        assert!(buf.len() >= w * h);
        let ctx = own(unsafe { CGBitmapContextCreate(buf.as_mut_ptr(), w, h, 8, w, null(), 7) }).expect("bitmap"); // 7: alpha only
        for r in self.shape(text) {
            let at: Vec<Pair> = r.at.iter().map(|p| Pair { x: p.x + x, y: h as f64 - y + p.y }).collect();
            unsafe { CTFontDrawGlyphs(r.font.0 .0, r.glyphs.as_ptr(), at.as_ptr(), at.len(), ctx.0) }
        }
    }
}
