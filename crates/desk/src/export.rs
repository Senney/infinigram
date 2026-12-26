//! A diagram as SVG and PNG, pictures of one box for AI apps, and where an exported page is put. The page itself is
//! put together by `infinigram-page`.
//!
//! Each gives the contents of the file; [`crate::files::Files::export_to`] writes it where the person chose.

mod place;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder as _};
use infinigram_core::model::{BoxId, Diagram};
use infinigram_core::place::file_name;
use infinigram_draw::Surface;
use infinigram_draw::svg::{SvgSurface, font_css};
use infinigram_gpu::{Image, Offscreen};
use infinigram_scene::{Marks, Painter, Scene, Style, picture_camera};

pub use place::{downloads, place_page};

/// The size of [`picture_of`], unless another is wanted.
pub const PICTURE: (f64, f64) = (1200.0, 800.0);
/// How many pixels of an exported PNG a point of the window becomes.
pub const PNG_SCALE: f64 = 2.0;

/// The file name offered for an export or a new save: the diagram's name with this ending.
pub fn suggested_name(d: &Diagram, ending: &str) -> String {
    format!("{}.{ending}", file_name(&d[d.root()].name))
}

/// What the save window calls a file of this ending.
pub fn kind_name(ending: &str) -> String {
    match ending {
        "html" => "Web page".into(),
        "izd" => "Infinigram diagram".into(),
        _ => format!("{} picture", ending.to_uppercase()),
    }
}

/// The view as SVG, with the fonts inside and without selection. `measure` is the window's canvas, or one without a
/// window: it gives the widths of texts and the sizes of pictures.
pub fn svg<M: Surface>(scene: &Scene, style: &Style, measure: &mut M) -> String {
    let scene = scene.for_export();
    svg_with(scene.d, scene.w, scene.h, measure, |out| {
        Painter::default().paint(out, &scene, style);
    })
}

/// The same for whatever `paint` draws of the diagram `d`, `w` by `h`: the editor's view, say.
pub fn svg_with<M: Surface>(
    d: &Diagram,
    w: f64,
    h: f64,
    measure: &mut M,
    paint: impl FnOnce(&mut SvgSurface<&mut M>),
) -> String {
    let sizes: Vec<_> = d
        .assets()
        .iter()
        .filter_map(|(id, a)| Some((id.to_owned(), measure.picture_size(id, &a.src)?)))
        .collect();
    let mut out = SvgSurface::new(w.round(), h.round(), measure);
    for (id, (w, h)) in sizes {
        // A browser places a picture by whole numbers.
        out.set_picture_size(id, w.round(), h.round());
    }
    paint(&mut out);
    out.into_svg(&font_css())
}

/// A drawn picture as the contents of a PNG file.
pub fn encode_png(image: &Image) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(
            &image.rgba,
            image.width,
            image.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(|_| "The picture could not be made.")?;
    Ok(out)
}

fn render(scene: &Scene, style: &Style, on: &mut Offscreen, scale: f64) -> Result<Vec<u8>, String> {
    let image = on
        .render(scene.w, scene.h, scale, |canvas| {
            Painter::default().paint(canvas, scene, style);
        })
        .map_err(|e| format!("The picture could not be made: {e}"))?;
    encode_png(&image)
}

/// The view as PNG, without selection, at [`PNG_SCALE`] pixels to a point.
pub fn png(scene: &Scene, style: &Style, on: &mut Offscreen) -> Result<Vec<u8>, String> {
    render(&scene.for_export(), style, on, PNG_SCALE)
}

/// One box, framed, as PNG, whatever is on screen. While a suggestion waits, give its diagram and marks.
pub fn picture_of(
    d: &Diagram,
    n: BoxId,
    marks: Option<&Marks>,
    style: &Style,
    (w, h): (f64, f64),
    on: &mut Offscreen,
) -> Result<Vec<u8>, String> {
    let scene = Scene {
        marks,
        ..Scene::new(d, picture_camera(d, n, w, h), w, h)
    };
    render(&scene, style, on, 1.0)
}
