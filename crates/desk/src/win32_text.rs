//! Text as Windows takes and gives it: UTF-16 that ends in a zero.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt as _;
use std::slice;

pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The text at `start`, without its zero.
///
/// # Safety
///
/// `start` must not be null, and must point to UTF-16 units that end in a zero. They must stay readable and unchanged
/// for as long as the slice is used.
pub(crate) unsafe fn until_zero<'text>(start: *const u16) -> &'text [u16] {
    let mut len = 0;
    loop {
        // SAFETY: no unit before `len` was the zero that ends the text, so this one is still part of it.
        let unit = unsafe { start.add(len) };
        // SAFETY: a unit of the text, which the caller keeps readable.
        if unsafe { *unit } == 0 {
            break;
        }
        len += 1;
    }
    // SAFETY: the loop has read these `len` units, and the caller keeps them there.
    unsafe { slice::from_raw_parts(start, len) }
}
