//! Saves an exported page where an AI app asked, without a save window. The checks
//! of names are in `infinigram_core::place`.

use crate::files::settings;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use infinigram_core::place::{self, EXPORT_HEAD, PathError};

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

/// What to do about an earlier export at the wanted path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Existing {
    /// Leave it, and say that it is there.
    Keep,
    /// Export over it.
    Replace,
}

/// Why an exported page was not saved. The text is what to tell the AI app.
#[derive(Debug)]
pub enum PlaceError {
    /// The file system refused.
    Write {
        /// The file that was to be written.
        to: PathBuf,
        /// What it said.
        error: io::Error,
    },
    /// Every numbered name is taken.
    TooMany {
        /// The name the numbers were added to.
        name: String,
        /// Where they were tried.
        folder: PathBuf,
    },
    /// The wanted path is not one that may be written.
    Wanted(PathError),
    /// The wanted path is in this folder, which is not there.
    NoFolder(PathBuf),
    /// Something other than an earlier export is at this path.
    NotAnExport(PathBuf),
    /// An earlier export is at this path, and was not to be replaced.
    Exists(PathBuf),
}

impl fmt::Display for PlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write { to, error } => write!(
                f,
                "{} could not be written ({}).",
                to.display(),
                code(error)
            ),
            Self::TooMany { name, folder } => write!(
                f,
                "There are too many files called {name} in {}.",
                folder.display()
            ),
            Self::Wanted(error) => error.fmt(f),
            Self::NoFolder(folder) => write!(f, "There is no folder {}.", folder.display()),
            Self::NotAnExport(to) => write!(
                f,
                "{} already exists and is not an Infinigram export, so it was left alone. Choose another name.",
                to.display()
            ),
            Self::Exists(to) => write!(
                f,
                "{} already exists. Set replace to true to export over it, or choose another name.",
                to.display()
            ),
        }
    }
}

impl Error for PlaceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Write { error, .. } => Some(error),
            // Its text is this one's.
            Self::Wanted(error) => error.source(),
            _ => None,
        }
    }
}

/// Returns the full path of the new file. Without a wanted path, picks a free name in `folder`, the Downloads one.
/// What an AI app asks for can be steered by text in a diagram, so this only ever writes a web page, on this
/// computer, and never over a file that is not an earlier export.
///
/// # Errors
///
/// The path it wants cannot be used, something other than an export is there, [`Existing::Replace`] was needed, or
/// writing did not work.
pub fn place_page(
    html: &str,
    name: &str,
    folder: &Path,
    wanted: &str,
    existing: Existing,
) -> Result<PathBuf, PlaceError> {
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
                    return Err(PlaceError::Write { to, error });
                }
            }
        }
        return Err(PlaceError::TooMany {
            name: name.to_owned(),
            folder: folder.to_owned(),
        });
    }
    let to = place::wanted_path(wanted).map_err(PlaceError::Wanted)?;
    match create(&to, html.as_bytes()) {
        Ok(()) => return Ok(to),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let dir = to.parent().unwrap_or(&to);
            return Err(PlaceError::NoFolder(dir.to_owned()));
        }
        Err(error) => return Err(PlaceError::Write { to, error }),
    }
    if !earlier_export(&to).unwrap_or(false) {
        return Err(PlaceError::NotAnExport(to));
    }
    if existing == Existing::Keep {
        return Err(PlaceError::Exists(to));
    }
    match settings::write_safely(&to, html.as_bytes()) {
        Ok(()) => Ok(to),
        Err(error) => Err(PlaceError::Write { to, error }),
    }
}
