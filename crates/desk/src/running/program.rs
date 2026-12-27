//! Which files and processes are this program.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use super::sys;

/// What follows the program's name in that of an old version, renamed aside while it still ran.
pub const ASIDE: &str = ".old-";

/// Whether `other` is `program`, or an old version of it that was renamed aside. Names are compared as Windows does,
/// without regard to case; the folders must already be in one form.
pub fn is_the_program(program: &Path, other: &Path) -> bool {
    let lower_case = |part: Option<&OsStr>| part.map(|text| text.to_string_lossy().to_lowercase());
    let (Some(name), Some(found)) = (
        lower_case(program.file_name()),
        lower_case(other.file_name()),
    ) else {
        return false;
    };
    lower_case(program.parent().map(Path::as_os_str))
        == lower_case(other.parent().map(Path::as_os_str))
        && found
            .strip_prefix(&name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(ASIDE))
}

/// Ends the MCP servers that run `program`, from its own file or from one renamed aside, and waits for them to be gone.
/// Other processes, and other programs, are left alone. Returns how many were ended.
#[expect(
    clippy::must_use_candidate,
    reason = "called to stop them; the count may be dropped"
)]
pub fn stop_mcp(program: &Path) -> usize {
    sys::stop_mcp(program)
}

/// Deletes the old versions beside `program` that were renamed aside. One that still runs stays for next time.
pub fn clear_old(program: &Path) {
    let (Some(folder), Some(name)) = (program.parent(), program.file_name()) else {
        return;
    };
    let start = format!("{}{ASIDE}", name.to_string_lossy());
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    for entry in entries {
        if entry.file_name().to_string_lossy().starts_with(&start) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, process};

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
        let dir = env::temp_dir().join(format!("infinigram-old-{}", process::id()));
        fs::create_dir_all(&dir).expect("a folder is made");
        for name in [
            "Z.exe",
            "Z.exe.old-0",
            "Z.exe.old-12",
            "Z.exe.bak",
            "mine.old-1",
        ] {
            fs::write(dir.join(name), "").expect("the file is written");
        }
        clear_old(&dir.join("Z.exe"));
        let mut left: Vec<String> = fs::read_dir(&dir)
            .expect("the folder is listed")
            .map(|e| {
                e.expect("the entry is read")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        left.sort();
        assert_eq!(left, ["Z.exe", "Z.exe.bak", "mine.old-1"]);
        fs::remove_dir_all(dir).expect("the folder is removed");
    }

    #[cfg(windows)]
    #[test]
    fn a_process_that_is_no_mcp_server_of_ours_is_left() {
        // This test program holds no mark, and is not this path anyway.
        assert_eq!(stop_mcp(Path::new("C:\\nowhere\\Infinigram.exe")), 0);
    }
}
