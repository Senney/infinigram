//! Views and single boxes as PNG.

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageError};
use infinigram_core::model::{BoxId, Diagram};
use infinigram_draw::Size;
use infinigram_gpu::{Image, Offscreen};
use infinigram_scene::{Marks, Painter, Scene, Style};
use std::error::Error;
use std::fmt;

/// The size of [`picture_of`], unless another is wanted.
pub const PICTURE: Size = Size {
    w: 1200.0,
    h: 800.0,
};

/// How many pixels of an exported PNG a point of the window becomes.
pub const PNG_SCALE: f64 = 2.0;

/// Why there is no picture. The text is what to tell the person.
#[derive(Debug)]
pub enum PictureError {
    /// The graphics card could not draw it, or there is none to draw with.
    Draw(infinigram_gpu::Error),
    /// The drawn pixels could not be written as PNG.
    Encode(ImageError),
}

impl fmt::Display for PictureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Draw(error) => write!(f, "The picture could not be made: {error}"),
            Self::Encode(_) => f.write_str("The picture could not be made."),
        }
    }
}

impl Error for PictureError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            // Its text is already part of this one.
            Self::Draw(error) => error.source(),
            Self::Encode(error) => Some(error),
        }
    }
}

impl From<infinigram_gpu::Error> for PictureError {
    fn from(error: infinigram_gpu::Error) -> Self {
        Self::Draw(error)
    }
}

/// A drawn picture as the contents of a PNG file.
///
/// # Errors
///
/// [`PictureError::Encode`], if the picture cannot be encoded.
pub fn encode_png(image: &Image) -> Result<Vec<u8>, PictureError> {
    use image::ImageEncoder as _;

    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            &image.rgba,
            image.width,
            image.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(PictureError::Encode)?;
    Ok(bytes)
}

fn render(
    scene: &Scene<'_>,
    style: &Style,
    on: &mut Offscreen,
    scale: f64,
) -> Result<Vec<u8>, PictureError> {
    let image = on.render(scene.w, scene.h, scale, |canvas| {
        Painter::default().paint(canvas, scene, style);
    })?;
    encode_png(&image)
}

/// The view as PNG, without selection, at [`PNG_SCALE`] pixels to a point.
///
/// # Errors
///
/// If the picture cannot be drawn or encoded, as when it is too large for the graphics card.
pub fn png(scene: &Scene<'_>, style: &Style, on: &mut Offscreen) -> Result<Vec<u8>, PictureError> {
    render(&scene.for_export(), style, on, PNG_SCALE)
}

/// One box, framed, as PNG, whatever is on screen. While a suggestion waits, give its diagram and marks.
///
/// # Errors
///
/// As [`png`].
pub fn picture_of(
    diagram: &Diagram,
    id: BoxId,
    marks: Option<&Marks>,
    style: &Style,
    Size { w, h }: Size,
    on: &mut Offscreen,
) -> Result<Vec<u8>, PictureError> {
    let scene = Scene {
        marks,
        ..Scene::new(
            diagram,
            infinigram_scene::picture_camera(diagram, id, w, h),
            w,
            h,
        )
    };
    render(&scene, style, on, 1.0)
}
