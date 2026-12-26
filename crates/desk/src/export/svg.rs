//! A view as SVG.

use infinigram_core::model::Diagram;
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Surface, svg};
use infinigram_scene::{Painter, Scene, Style};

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
    out.into_svg(&svg::font_css())
}
