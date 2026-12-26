//! The pure checks for saving an exported page where an AI app asked, and the name a file
//! gets. What an AI app asks for can be steered by text in a diagram, so only a web page on this computer is allowed.
//! Writing the file is done elsewhere.

use std::error::Error;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::{ask, sql};

/// What marks a page as an earlier export, which may be written over.
pub const EXPORT_MARK: &str = "<meta name=\"generator\" content=\"Infinigram\">";

/// How much of the start of a file is looked at for the mark.
pub const EXPORT_HEAD: usize = 2000;

/// Whether the start of a file says that it is an export.
#[must_use]
pub fn is_export(start: &[u8]) -> bool {
    let start = &start[..start.len().min(EXPORT_HEAD)];
    start
        .windows(EXPORT_MARK.len())
        .any(|w| w == EXPORT_MARK.as_bytes())
}

/// Why the path an AI app asked for is not written to. The message is for the AI app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathError {
    /// It is on another computer.
    Network,
    /// It does not start from a drive or a root.
    NotFull,
    /// It does not name a web page.
    NotAPage,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Network => "The file has to be on this computer, not on a network path.",
            Self::NotFull => "Give the full path of the file, starting from the drive or root.",
            Self::NotAPage => "The file name has to end in .html.",
        })
    }
}

impl Error for PathError {}

/// Checks the path an AI app asked for, and tidies it.
///
/// # Errors
///
/// When the path is on the network, is not a full path, or does not name a web page.
pub fn wanted_path(wanted: &str) -> Result<PathBuf, PathError> {
    if matches!(wanted.as_bytes(), [b'\\' | b'/', b'\\' | b'/', ..]) {
        return Err(PathError::Network);
    }
    let path = Path::new(wanted);
    if !(path.is_absolute() || path.has_root()) {
        return Err(PathError::NotFull);
    }
    let mut to = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                to.pop();
            }
            part => to.push(part),
        }
    }
    let name = to.to_string_lossy().to_ascii_lowercase();
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "the name was made small just above"
    )]
    let web_page = name.ends_with(".html") || name.ends_with(".htm");
    if !web_page {
        return Err(PathError::NotAPage);
    }
    Ok(to)
}

/// The diagram's name, without what a file name cannot hold.
#[must_use]
pub fn file_name(diagram: &str) -> String {
    let kept: String = diagram
        .chars()
        .filter(|&c| sql::is_letter(c) || sql::is_number(c) || matches!(c, '_' | '-' | ' '))
        .collect();
    match ask::js_trim(&kept) {
        "" => "Diagram".to_owned(),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_web_page_on_this_computer() {
        assert_eq!(
            wanted_path("/a/b/../c.HTML"),
            Ok(PathBuf::from("/a/c.HTML"))
        );
        for bad in [
            "//host/a.html",
            "\\\\host\\a.html",
            "a.html",
            "/a/b.txt",
            "/a/x.html/..",
        ] {
            assert!(wanted_path(bad).is_err(), "{bad}");
        }
        assert!(is_export(format!("<html>{EXPORT_MARK}").as_bytes()));
        assert!(!is_export(b"<html>"));
        assert_eq!(file_name(" Shop: 2/3 é! "), "Shop 23 é");
        assert_eq!(file_name("??"), "Diagram");
    }
}
