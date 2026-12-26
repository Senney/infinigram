//! The calls to Windows about mutexes and processes, each behind a safe function.

use crate::win32_text;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::PathBuf;
use std::ptr::null;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};

/// The right to wait for an object.
const SYNCHRONIZE: u32 = 0x0010_0000;

/// # Safety
///
/// `handle` must be null, or an open handle that `CloseHandle` closes and that nothing else owns.
unsafe fn owned(handle: HANDLE) -> Option<OwnedHandle> {
    // SAFETY: not null, so by the contract above it is open and ours alone.
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// Makes the mutex called `name`, or opens it if it is there. Nobody owns it: it only has to exist.
pub(super) fn create_mutex(name: &str) -> Option<OwnedHandle> {
    let name = win32_text::wide(name);
    // SAFETY: null stands for no attributes, and the name ends in a zero and lives through the call.
    let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    // SAFETY: a new handle from `CreateMutexW`, or null.
    unsafe { owned(handle) }
}

/// Opens the mutex called `name`, if some process holds one.
pub(super) fn open_mutex(name: &str) -> Option<OwnedHandle> {
    let name = win32_text::wide(name);
    // SAFETY: the name ends in a zero and lives through the call.
    let handle = unsafe { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) };
    // SAFETY: a new handle from `OpenMutexW`, or null.
    unsafe { owned(handle) }
}

/// Opens a process, to ask for its file, end it and wait for its end.
pub(super) fn open_process(id: u32) -> Option<OwnedHandle> {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZE;
    // SAFETY: no pointers are involved.
    let handle = unsafe { OpenProcess(access, 0, id) };
    // SAFETY: a new handle from `OpenProcess`, or null.
    unsafe { owned(handle) }
}

/// The file that a process from [`open_process`] runs.
pub(super) fn image_path(process: &OwnedHandle) -> Option<PathBuf> {
    let mut name = vec![0u16; 32768];
    let mut length = name.len() as u32;
    // SAFETY: the handle is open, and the buffer is as long as `length` says, which the call brings down to what it
    // wrote.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            0,
            name.as_mut_ptr(),
            &raw mut length,
        )
    };
    (ok != 0).then(|| OsString::from_wide(&name[..length as usize]).into())
}

/// The ids of the processes that run now. Empty if Windows does not say.
pub(super) fn process_ids() -> Vec<u32> {
    let mut ids = vec![0u32; 16384];
    let size = size_of_val(ids.as_slice()) as u32;
    let mut used = 0;
    // SAFETY: the pointer and the size in bytes are those of `ids`, and `used` is a place for one number.
    let ok = unsafe { K32EnumProcesses(ids.as_mut_ptr(), size, &raw mut used) };
    ids.truncate(if ok == 0 {
        0
    } else {
        used as usize / size_of::<u32>()
    });
    ids
}

/// Ends a process from [`open_process`], and waits up to 5 seconds for it to be gone.
pub(super) fn end(process: &OwnedHandle) -> bool {
    // SAFETY: the handle is open, with the right to end its process.
    if unsafe { TerminateProcess(process.as_raw_handle(), 0) } == 0 {
        return false;
    }
    // SAFETY: the handle is open, with the right to wait.
    unsafe { WaitForSingleObject(process.as_raw_handle(), 5000) };
    true
}
