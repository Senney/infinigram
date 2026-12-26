//! Why the graphics card cannot draw.

use std::fmt;

/// Why nothing can be drawn.
#[derive(Debug)]
pub enum Error {
    /// No graphics adapter, not even a software one.
    NoAdapter(String),
    /// The adapter would not give a device.
    Device(String),
    /// The picture asked for is larger than the device can draw.
    TooLarge {
        /// The width asked for, in pixels.
        width: u32,
        /// The height asked for.
        height: u32,
        /// The longest side the device draws.
        max: u32,
    },
    /// The device stopped answering.
    Lost(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(e) => write!(f, "no usable graphics adapter was found: {e}"),
            Self::Device(e) => write!(f, "the graphics device could not be opened: {e}"),
            Self::TooLarge { width, height, max } => write!(
                f,
                "a {width} by {height} picture is larger than this device draws ({max} at most on a side)"
            ),
            Self::Lost(e) => write!(f, "the graphics device failed: {e}"),
        }
    }
}

impl std::error::Error for Error {}
