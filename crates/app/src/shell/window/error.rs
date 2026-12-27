//! Why the window cannot be shown or drawn in.

use std::error;
use std::fmt::{self, Display, Formatter};

use winit::error::OsError;

/// What the window or the graphics card refused. It reads as the library that refused it says it.
#[derive(Debug)]
pub(super) enum Error {
    /// The system would not make the window.
    Window(OsError),
    /// The graphics were not opened beside the start.
    NotOpened,
    Surface(wgpu::CreateSurfaceError),
    Adapter(wgpu::RequestAdapterError),
    Device(wgpu::RequestDeviceError),
    /// There is no way to draw in the window.
    Undrawable,
    /// The picture of the window was not read back from the card.
    Poll(wgpu::PollError),
    Map(wgpu::MapRangeError),
    NoPixels,
    /// The picture could not be written.
    Save(image::ImageError),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window(e) => e.fmt(f),
            Self::NotOpened => f.write_str("the graphics could not be opened"),
            Self::Surface(e) => e.fmt(f),
            Self::Adapter(e) => e.fmt(f),
            Self::Device(e) => e.fmt(f),
            Self::Undrawable => f.write_str("the window cannot be drawn in"),
            Self::Poll(e) => e.fmt(f),
            Self::Map(e) => e.fmt(f),
            Self::NoPixels => f.write_str("no pixels"),
            Self::Save(e) => e.fmt(f),
        }
    }
}

impl error::Error for Error {}
