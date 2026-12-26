//! Where the person's Downloads folder is.

#[cfg(not(windows))]
use std::env;
#[cfg(not(windows))]
use std::fs;
#[cfg(not(windows))]
use std::path::Path;
use std::path::PathBuf;

/// The person's Downloads folder.
#[cfg(not(windows))]
pub fn downloads() -> Option<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").filter(|home| !home.is_empty())?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Downloads"));
    }
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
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
        let (name, value) = line.trim().split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"'))
    })?;
    match value.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => Some(PathBuf::from(value)).filter(|path| path.is_absolute()),
    }
}

/// The person's Downloads folder, wherever Windows has it.
#[cfg(windows)]
#[must_use]
pub fn downloads() -> Option<PathBuf> {
    super::known_folder::downloads_folder()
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
