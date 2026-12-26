//! Saves an exported page where an AI app asked, without a save window. The checks
//! of names are in `infinigram_core::place`.

use crate::files::settings;
use infinigram_core::place;
use std::path::{Path, PathBuf};
use std::{fs, io};

use infinigram_core::place::EXPORT_HEAD;

/// Makes a file that is not there yet.
fn create(to: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write as _;

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    file.write_all(data)?;
    file.sync_all()
}

fn earlier_export(to: &Path) -> io::Result<bool> {
    use std::io::Read as _;

    // Never wait on a pipe or a device.
    if !fs::metadata(to)?.is_file() {
        return Ok(false);
    }
    let mut head = Vec::new();
    fs::File::open(to)?
        .take(EXPORT_HEAD as u64)
        .read_to_end(&mut head)?;
    Ok(place::is_export(&head))
}

/// What Node calls an error.
fn code(error: &io::Error) -> String {
    use io::ErrorKind as Kind;
    match error.kind() {
        Kind::PermissionDenied if cfg!(windows) => "EPERM".into(),
        Kind::PermissionDenied => "EACCES".into(),
        Kind::ReadOnlyFilesystem => "EROFS".into(),
        Kind::StorageFull => "ENOSPC".into(),
        Kind::IsADirectory => "EISDIR".into(),
        Kind::NotADirectory => "ENOTDIR".into(),
        Kind::InvalidFilename => "ENAMETOOLONG".into(),
        _ => error.to_string(),
    }
}

/// Returns the full path of the new file. Without a wanted path, picks a free name in `folder`, the Downloads one.
/// What an AI app asks for can be steered by text in a diagram, so this only ever writes a web page, on this
/// computer, and never over a file that is not an earlier export.
///
/// # Errors
///
/// What to tell the AI app: the path it wants cannot be used, something other than an export is there, `replace` was
/// needed, or writing did not work.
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
            let number = if i > 1 {
                format!(" ({i})")
            } else {
                String::new()
            };
            let to = folder.join(format!("{name}{number}.html"));
            match create(&to, html.as_bytes()) {
                Ok(()) => return Ok(to),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(format!(
                        "{} could not be written ({}).",
                        to.display(),
                        code(&error)
                    ));
                }
            }
        }
        return Err(format!(
            "There are too many files called {name} in {}.",
            folder.display()
        ));
    }
    let to = place::wanted_path(wanted)?;
    let shown = to.display();
    match create(&to, html.as_bytes()) {
        Ok(()) => return Ok(to),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let dir = to.parent().unwrap_or(&to);
            return Err(format!("There is no folder {}.", dir.display()));
        }
        Err(error) => return Err(format!("{shown} could not be written ({}).", code(&error))),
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
    settings::write_safely(&to, html.as_bytes())
        .map_err(|error| format!("{shown} could not be written ({}).", code(&error)))?;
    Ok(to)
}
