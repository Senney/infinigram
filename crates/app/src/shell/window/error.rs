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
            Error::Window(e) => e.fmt(f),
            Error::NotOpened => f.write_str("the graphics could not be opened"),
            Error::Surface(e) => e.fmt(f),
            Error::Adapter(e) => e.fmt(f),
            Error::Device(e) => e.fmt(f),
            Error::Undrawable => f.write_str("the window cannot be drawn in"),
            Error::Poll(e) => e.fmt(f),
            Error::Map(e) => e.fmt(f),
            Error::NoPixels => f.write_str("no pixels"),
            Error::Save(e) => e.fmt(f),
        }
    }
}

impl error::Error for Error {}
