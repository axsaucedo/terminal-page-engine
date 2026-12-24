//! Every call into macOS stands here. No other file may hold `unsafe`.

use std::ffi::c_void;

type CFString = *const c_void;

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
}

/// The text of these bytes in an encoding of CoreFoundation. None if they are not valid in it.
pub fn decode(bytes: &[u8], encoding: u32) -> Option<String> {
    // SAFETY: the bytes outlive the call, which copies them. The buffer is as long as the range that is asked for, and the
    // string is released once and not used after that.
    let units = unsafe {
        let string = CFStringCreateWithBytes(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, encoding, 0);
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
