//! Views and single boxes as PNG.

use image::ExtendedColorType;
use image::codecs::png::PngEncoder;
use infinigram_core::model::{BoxId, Diagram};
use infinigram_gpu::{Image, Offscreen};
use infinigram_scene::{Marks, Painter, Scene, Style};

/// The size of [`picture_of`], unless another is wanted.
pub const PICTURE: (f64, f64) = (1200.0, 800.0);

/// How many pixels of an exported PNG a point of the window becomes.
pub const PNG_SCALE: f64 = 2.0;

/// A drawn picture as the contents of a PNG file.
///
/// # Errors
///
/// What to tell the person, if the picture cannot be encoded.
pub fn encode_png(image: &Image) -> Result<Vec<u8>, String> {
    use image::ImageEncoder as _;

    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            &image.rgba,
            image.width,
            image.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(|_| "The picture could not be made.")?;
    Ok(bytes)
}

fn render(
    scene: &Scene<'_>,
    style: &Style,
    on: &mut Offscreen,
    scale: f64,
) -> Result<Vec<u8>, String> {
    let image = on
        .render(scene.w, scene.h, scale, |canvas| {
            Painter::default().paint(canvas, scene, style);
        })
        .map_err(|error| format!("The picture could not be made: {error}"))?;
    encode_png(&image)
}

/// The view as PNG, without selection, at [`PNG_SCALE`] pixels to a point.
///
/// # Errors
///
/// What to tell the person, if the picture cannot be drawn or encoded, as when it is too large for the graphics card.
pub fn png(scene: &Scene<'_>, style: &Style, on: &mut Offscreen) -> Result<Vec<u8>, String> {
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
    (w, h): (f64, f64),
    on: &mut Offscreen,
) -> Result<Vec<u8>, String> {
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
