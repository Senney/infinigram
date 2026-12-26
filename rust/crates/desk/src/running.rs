//! What the Windows installer and uninstaller have to know about the running program. The window app holds a named
//! mutex from start to end, which the installer waits for. An MCP server, which an AI app may keep running for days,
//! holds one of its own, so that the uninstaller can end it and nothing else. Elsewhere these do nothing.

use std::path::Path;

use crate::files::settings::RELEASE;

/// The mutex of the window app, per person's session and per flavour. `rust/installer/flavour.mjs` names the same.
pub const APP_MUTEX: &str = if RELEASE {
    "Local\\InfinigramRunning"
} else {
    "Local\\InfinigramRustPreviewRunning"
};
/// The start of the mutex of an MCP server; its process id follows.
pub const MCP_MUTEX: &str = if RELEASE {
    "Local\\InfinigramMcp-"
} else {
    "Local\\InfinigramRustPreviewMcp-"
};
/// What follows the program's name in that of an old version, renamed aside while it still ran.
pub const ASIDE: &str = ".old-";

/// A named mutex that is held until this is dropped or the process ends.
pub struct Held(#[allow(dead_code, reason = "only kept")] imp::Handle);

/// Says that the window app is running.
pub fn hold_app() -> Option<Held> {
    imp::create(APP_MUTEX).map(Held)
}

/// Says that this process is an MCP server.
pub fn hold_mcp() -> Option<Held> {
    imp::create(&format!("{MCP_MUTEX}{}", std::process::id())).map(Held)
}

/// Whether `other` is `program`, or an old version of it that was renamed aside. Names are compared as Windows does,
/// without regard to case; the folders must already be in one form.
pub fn is_the_program(program: &Path, other: &Path) -> bool {
    let low = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().to_lowercase());
    let (Some(name), Some(found)) = (low(program.file_name()), low(other.file_name())) else {
        return false;
    };
    low(program.parent().map(Path::as_os_str)) == low(other.parent().map(Path::as_os_str))
        && found
            .strip_prefix(&name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(ASIDE))
}

/// Ends the MCP servers that run `program`, from its own file or from one renamed aside, and waits for them to be gone.
/// Other processes, and other programs, are left alone. Returns how many were ended.
pub fn stop_mcp(program: &Path) -> usize {
    imp::stop_mcp(program)
}

/// Deletes the old versions beside `program` that were renamed aside. One that still runs stays for next time.
pub fn clear_old(program: &Path) {
    let (Some(folder), Some(name)) = (program.parent(), program.file_name()) else {
        return;
    };
    let start = format!("{}{ASIDE}", name.to_string_lossy());
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&start) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
    use windows_sys::Win32::System::Threading::{
        CreateMutexW, OpenMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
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
        let ok =
            unsafe { QueryFullProcessImageNameW(process.0, 0, name.as_mut_ptr(), &mut length) };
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
            if id == std::process::id() || !exists(&format!("{}{id}", super::MCP_MUTEX)) {
                continue;
            }
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZE;
            // SAFETY: no pointers are involved.
            let handle = unsafe { OpenProcess(access, 0, id) };
            if handle.is_null() {
                continue;
            }
            let process = Handle(handle);
            if !image(&process).is_some_and(|i| super::is_the_program(&program, &settled(&i))) {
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
}

#[cfg(not(windows))]
mod imp {
    pub struct Handle;

    pub fn create(_: &str) -> Option<Handle> {
        None
    }

    pub fn stop_mcp(_: &std::path::Path) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_program_and_its_old_versions_count() {
        let program = Path::new("/p/Infinigram/Infinigram.exe");
        let is = |other: &str| is_the_program(program, Path::new(other));
        assert!(is("/p/Infinigram/Infinigram.exe"));
        assert!(is("/p/infinigram/INFINIGRAM.EXE"));
        assert!(is("/p/Infinigram/Infinigram.exe.old-0"));
        assert!(!is("/p/Infinigram/Infinigram.exe.saving"));
        assert!(!is("/p/Infinigram/Uninstall.exe"));
        assert!(!is("/p/Other/Infinigram.exe"));
    }

    #[test]
    fn old_versions_are_cleared_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("infinigram-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "Z.exe",
            "Z.exe.old-0",
            "Z.exe.old-12",
            "Z.exe.bak",
            "mine.old-1",
        ] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        clear_old(&dir.join("Z.exe"));
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["Z.exe", "Z.exe.bak", "mine.old-1"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_process_that_is_no_mcp_server_of_ours_is_left() {
        // This test program holds no mark, and is not this path anyway.
        assert_eq!(stop_mcp(Path::new("C:\\nowhere\\Infinigram.exe")), 0);
    }
}
