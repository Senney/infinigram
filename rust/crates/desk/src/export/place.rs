//! Saves an exported page where an AI app asked, without a save window. Ported from `electron/place.ts`; the checks
//! of names are in `infinigram_core::place`.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

use infinigram_core::place::{EXPORT_HEAD, is_export, wanted_path};

use crate::files::write_safely;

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

/// Makes a file that is not there yet.
fn create(to: &Path, data: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    f.write_all(data)?;
    f.sync_all()
}

fn earlier_export(to: &Path) -> io::Result<bool> {
    // Never wait on a pipe or a device.
    if !fs::metadata(to)?.is_file() {
        return Ok(false);
    }
    let mut head = Vec::new();
    fs::File::open(to)?
        .take(EXPORT_HEAD as u64)
        .read_to_end(&mut head)?;
    Ok(is_export(&head))
}

/// What Node calls an error.
fn code(e: &io::Error) -> String {
    use io::ErrorKind as K;
    match e.kind() {
        K::PermissionDenied if cfg!(windows) => "EPERM".into(),
        K::PermissionDenied => "EACCES".into(),
        K::ReadOnlyFilesystem => "EROFS".into(),
        K::StorageFull => "ENOSPC".into(),
        K::IsADirectory => "EISDIR".into(),
        K::NotADirectory => "ENOTDIR".into(),
        K::InvalidFilename => "ENAMETOOLONG".into(),
        _ => e.to_string(),
    }
}

/// Returns the full path of the new file. Without a wanted path, picks a free name in `folder`, the Downloads one.
/// What an AI app asks for can be steered by text in a diagram, so this only ever writes a web page, on this
/// computer, and never over a file that is not an earlier export.
pub fn place_page(
    html: &str,
    name: &str,
    folder: &Path,
    wanted: &str,
    replace: bool,
) -> Result<PathBuf, String> {
    // Only a name, never a way elsewhere.
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    if wanted.is_empty() {
        for i in 1..1000 {
            let n = if i > 1 {
                format!(" ({i})")
            } else {
                String::new()
            };
            let to = folder.join(format!("{name}{n}.html"));
            match create(&to, html.as_bytes()) {
                Ok(()) => return Ok(to),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(format!(
                        "{} could not be written ({}).",
                        to.display(),
                        code(&e)
                    ));
                }
            }
        }
        return Err(format!(
            "There are too many files called {name} in {}.",
            folder.display()
        ));
    }
    let to = wanted_path(wanted)?;
    let shown = to.display();
    match create(&to, html.as_bytes()) {
        Ok(()) => return Ok(to),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let dir = to.parent().unwrap_or(&to);
            return Err(format!("There is no folder {}.", dir.display()));
        }
        Err(e) => return Err(format!("{shown} could not be written ({}).", code(&e))),
    }
    if !earlier_export(&to).unwrap_or(false) {
        return Err(format!(
            "{shown} already exists and is not an Infinigram export, so it was left alone. Choose another name."
        ));
    }
    if !replace {
        return Err(format!(
            "{shown} already exists. Set replace to true to export over it, or choose another name."
        ));
    }
    write_safely(&to, html.as_bytes())
        .map_err(|e| format!("{shown} could not be written ({}).", code(&e)))?;
    Ok(to)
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
