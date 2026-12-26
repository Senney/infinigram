//! Why looking for a newer version, or fetching it, did not work.

use std::error::Error;
use std::{fmt, io};

use super::{NetError, SystemError, UnreadableRelease};

/// [`super::Updater::error`] gives the text of one, for a log.
#[derive(Debug)]
pub(super) enum UpdateError {
    Net(NetError),
    System(SystemError),
    Release(UnreadableRelease),
    Io(io::Error),
    /// The download is longer than the release says.
    TooLarge,
    /// The download is short, or its checksum is wrong.
    Damaged,
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Net(error) => error.fmt(f),
            Self::System(error) => error.fmt(f),
            Self::Release(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
            Self::TooLarge => f.write_str("The download is larger than it should be."),
            Self::Damaged => f.write_str("The download was damaged."),
        }
    }
}

impl Error for UpdateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Net(error) => error.source(),
            Self::System(error) => error.source(),
            Self::Io(error) => error.source(),
            Self::Release(_) | Self::TooLarge | Self::Damaged => None,
        }
    }
}

impl From<NetError> for UpdateError {
    fn from(error: NetError) -> Self {
        Self::Net(error)
    }
}

impl From<SystemError> for UpdateError {
    fn from(error: SystemError) -> Self {
        Self::System(error)
    }
}

impl From<UnreadableRelease> for UpdateError {
    fn from(error: UnreadableRelease) -> Self {
        Self::Release(error)
    }
}

impl From<io::Error> for UpdateError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
