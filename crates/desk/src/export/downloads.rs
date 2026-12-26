//! Where the person's Downloads folder is.

#[cfg(not(windows))]
use std::fs;
#[cfg(not(windows))]
use std::path::Path;
use std::path::PathBuf;

/// The person's Downloads folder.
#[cfg(not(windows))]
pub fn downloads() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").filter(|h| !h.is_empty())?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Downloads"));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    let named = fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| user_dir(&text, "XDG_DOWNLOAD_DIR", &home));
    Some(named.unwrap_or_else(|| home.join("Downloads")))
}

/// A folder from `user-dirs.dirs`, whose lines look like `XDG_DOWNLOAD_DIR="$HOME/Downloads"`.
#[cfg(not(windows))]
fn user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let value = text.lines().rev().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"'))
    })?;
    match value.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => Some(PathBuf::from(value)).filter(|p| p.is_absolute()),
    }
}

/// The person's Downloads folder, wherever Windows has it.
#[cfg(windows)]
pub fn downloads() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt as _;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};

    let mut wide: *mut u16 = std::ptr::null_mut();
    // SAFETY: the call fills `wide` with a string that ends in zero, which is read and then freed once.
    unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut wide) >= 0;
        let path = (ok && !wide.is_null()).then(|| {
            let len = (0..).take_while(|&i| *wide.add(i) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
                wide, len,
            )))
        });
        CoTaskMemFree(wide.cast());
        path
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn the_downloads_folder_can_be_named() {
        let home = Path::new("/home/x");
        let text = "# c\nXDG_DOWNLOAD_DIR=\"$HOME/Loads\"\n";
        assert_eq!(
            user_dir(text, "XDG_DOWNLOAD_DIR", home),
            Some("/home/x/Loads".into())
        );
        assert_eq!(user_dir("", "XDG_DOWNLOAD_DIR", home), None);
    }
}
