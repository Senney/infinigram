//! Why looking for a newer version, or fetching it, did not work.

use std::error::Error;
use std::{fmt, io};

/// [`super::Updater::error`] gives the text of one, for a log.
#[derive(Debug)]
pub(super) enum UpdateError {
    /// What [`super::Net`], [`super::System`] or the reading of a release said.
    Reported(String),
    Io(io::Error),
    /// The download is longer than the release says.
    TooLarge,
    /// The download is short, or its checksum is wrong.
    Damaged,
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reported(why) => f.write_str(why),
            Self::Io(error) => error.fmt(f),
            Self::TooLarge => f.write_str("The download is larger than it should be."),
            Self::Damaged => f.write_str("The download was damaged."),
        }
    }
}

impl Error for UpdateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => error.source(),
            _ => None,
        }
    }
}

impl From<String> for UpdateError {
    fn from(why: String) -> Self {
        Self::Reported(why)
    }
}

impl From<io::Error> for UpdateError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
