//! The calls to Windows.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};

use super::{MCP_MUTEX, is_the_program};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};

const SYNCHRONIZE: u32 = 0x0010_0000;

pub struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own, and closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn create(name: &str) -> Option<Handle> {
    let name = wide(name);
    // SAFETY: the name ends in a zero and lives through the call.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    (!handle.is_null()).then(|| Handle(handle))
}

fn exists(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: as in `create`.
    let handle = unsafe { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) };
    !handle.is_null() && {
        drop(Handle(handle));
        true
    }
}

fn image(process: &Handle) -> Option<PathBuf> {
    let mut name = vec![0u16; 32768];
    let mut length = name.len() as u32;
    // SAFETY: the buffer is as long as `length` says.
    let ok = unsafe { QueryFullProcessImageNameW(process.0, 0, name.as_mut_ptr(), &mut length) };
    (ok != 0).then(|| OsString::from_wide(&name[..length as usize]).into())
}

/// The folder in its long form, so that two ways of writing one path compare as equal.
fn settled(path: &Path) -> PathBuf {
    match (path.parent().map(std::fs::canonicalize), path.file_name()) {
        (Some(Ok(folder)), Some(name)) => folder.join(name),
        _ => path.to_owned(),
    }
}

fn processes() -> Vec<u32> {
    let mut ids = vec![0u32; 16384];
    let mut used = 0;
    // SAFETY: the size given is that of the buffer, in bytes.
    let ok = unsafe { K32EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut used) };
    ids.truncate(if ok == 0 { 0 } else { used as usize / 4 });
    ids
}

pub fn stop_mcp(program: &Path) -> usize {
    let program = settled(program);
    let mut ended = 0;
    for id in processes() {
        if id == std::process::id() || !exists(&format!("{}{id}", MCP_MUTEX)) {
            continue;
        }
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZE;
        // SAFETY: no pointers are involved.
        let handle = unsafe { OpenProcess(access, 0, id) };
        if handle.is_null() {
            continue;
        }
        let process = Handle(handle);
        if !image(&process).is_some_and(|i| is_the_program(&program, &settled(&i))) {
            continue;
        }
        // SAFETY: the handle is open, with the right to do both.
        unsafe {
            if TerminateProcess(process.0, 0) != 0 {
                WaitForSingleObject(process.0, 5000);
                ended += 1;
            }
        }
    }
    ended
}
