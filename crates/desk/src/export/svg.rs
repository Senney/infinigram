//! A view as SVG.

use infinigram_core::model::Diagram;
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Size, Surface, svg};
use infinigram_scene::{Painter, Scene, Style};

/// The view as SVG, with the fonts inside and without selection. `measure` is the window's canvas, or one without a
/// window: it gives the widths of texts and the sizes of pictures.
pub fn svg<M: Surface>(scene: &Scene<'_>, style: &Style, measure: &mut M) -> String {
    let scene = scene.for_export();
    svg_with(scene.diagram, scene.w, scene.h, measure, |surface| {
        Painter::default().paint(surface, &scene, style);
    })
}

/// The same for whatever `paint` draws of the diagram `d`, `w` by `h`: the editor's view, say.
pub fn svg_with<M: Surface>(
    diagram: &Diagram,
    w: f64,
    h: f64,
    measure: &mut M,
    paint: impl FnOnce(&mut SvgSurface<&mut M>),
) -> String {
    let sizes: Vec<_> = diagram
        .assets()
        .iter()
        .filter_map(|(id, asset)| Some((id.to_owned(), measure.picture_size(id, &asset.src)?)))
        .collect();
    let mut surface = SvgSurface::new(w.round(), h.round(), measure);
    for (id, Size { w, h }) in sizes {
        // A browser places a picture by whole numbers.
        surface.set_picture_size(
            id,
            Size {
                w: w.round(),
                h: h.round(),
            },
        );
    }
    paint(&mut surface);
    surface.into_svg(&svg::font_css())
}
