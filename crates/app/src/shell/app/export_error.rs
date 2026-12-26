//! Why the diagram on screen was not written out as a picture or a page.

use std::error::Error;
use std::fmt;

use infinigram_desk::export::{PictureError, PlaceError};

use crate::shell::page;

/// The text is what to tell the person, or the AI app that asked.
#[derive(Debug)]
pub(super) enum ExportError {
    Picture(PictureError),
    /// The build has no page to put the diagram in.
    NoPage,
    NoDownloads,
    Place(PlaceError),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Picture(error) => error.fmt(f),
            Self::NoPage => f.write_str(page::MISSING),
            Self::NoDownloads => f.write_str("The Downloads folder could not be found."),
            Self::Place(error) => error.fmt(f),
        }
    }
}

impl Error for ExportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        // The text of what is held is this one's, so the chain goes on from there.
        match self {
            Self::Picture(error) => error.source(),
            Self::Place(error) => error.source(),
            Self::NoPage | Self::NoDownloads => None,
        }
    }
}

impl From<PictureError> for ExportError {
    fn from(error: PictureError) -> Self {
        Self::Picture(error)
    }
}

impl From<PlaceError> for ExportError {
    fn from(error: PlaceError) -> Self {
        Self::Place(error)
    }
}
