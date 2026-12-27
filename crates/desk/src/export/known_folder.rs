//! Asks Windows where one of the person's folders is.

use crate::win32_text;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::ptr;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};

pub(super) fn downloads_folder() -> Option<PathBuf> {
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: the id is a constant, 0 asks for nothing special, a null token stands for this person, and `text` is a
    // place for one pointer.
    let result =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, 0, ptr::null_mut(), &raw mut text) };
    let path = (result >= 0 && !text.is_null()).then(|| {
        // SAFETY: the call succeeded and `text` is not null, so it ends in a zero, and it stays until it is freed below.
        PathBuf::from(OsString::from_wide(unsafe { win32_text::until_zero(text) }))
    });
    // SAFETY: the call's memory, or null, both of which `CoTaskMemFree` takes. It is to be freed whether the call
    // succeeded or not, and nothing borrows it any more.
    unsafe { CoTaskMemFree(text.cast()) };
    path
}
