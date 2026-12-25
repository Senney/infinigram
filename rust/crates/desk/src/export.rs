//! A diagram as SVG, PNG and an interactive HTML page, and pictures of one box for AI apps.
//!
//! Each gives the contents of the file; [`crate::files::Files::export_to`] writes it where the person chose.

mod place;

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder as _};
use infinigram_core::model::{BoxId, Diagram, Op};
use infinigram_core::place::{EXPORT_MARK, file_name};
use infinigram_draw::Surface;
use infinigram_draw::svg::{SvgSurface, font_css};
use infinigram_gpu::{Image, Offscreen};
use infinigram_scene::{Marks, Painter, Scene, Style, picture_camera};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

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
    let sizes: Vec<_> = scene
        .d
        .assets()
        .iter()
        .filter_map(|(id, a)| Some((id.to_owned(), measure.picture_size(id, &a.src)?)))
        .collect();
    let mut out = SvgSurface::new(scene.w.round(), scene.h.round(), measure);
    for (id, (w, h)) in sizes {
        // A browser places a picture by whole numbers.
        out.set_picture_size(id, w.round(), h.round());
    }
    Painter::default().paint(&mut out, &scene, style);
    out.into_svg(&font_css())
}

fn encode_png(image: &Image) -> Result<Vec<u8>, String> {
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

/// What an exported page is made of, besides the diagram. The page itself is `infinigram-page`, built for the web.
///
/// The page finds the diagram as JSON in `#diagram`, and the WebAssembly as base64 in `#wasm`.
#[derive(Clone, Copy, Debug)]
pub struct PageParts<'a> {
    /// The JavaScript that starts the WebAssembly and passes on input.
    pub script: &'a str,
    /// The WebAssembly.
    pub wasm: &'a [u8],
    /// The style sheet. The fonts are put before it.
    pub css: &'a str,
    /// The page's elements.
    pub body: &'a str,
    /// The notices every page carries, in a comment.
    pub licenses: &'a str,
}

impl PageParts<'_> {
    /// Whether no part would end the element it is put in. For the build and its tests.
    pub fn check(&self) -> Result<(), &'static str> {
        // A browser reads it with other line ends than these, and then its hash is not the one in the rules.
        if self.script.contains('\r') {
            return Err("The script has to have plain line ends.");
        }
        let script = self.script.to_ascii_lowercase();
        if script.contains("</script") || script.contains("<!--") {
            return Err("The script would end its own element.");
        }
        if self.css.to_ascii_lowercase().contains("</style") {
            return Err("The style would end its own element.");
        }
        if self.licenses.contains("-->") || self.licenses.contains("--!>") {
            return Err("The notices would end the comment they are in.");
        }
        Ok(())
    }
}

/// The diagram as a file with only the pictures that it shows. Pictures nobody placed stay private.
pub fn contents(d: &Diagram) -> String {
    let mut used = std::collections::HashSet::new();
    for n in d.walk(d.root()) {
        if let Some(img) = d[n].img.as_deref() {
            used.insert(img);
        }
    }
    let spare: Vec<Op> = d
        .assets()
        .iter()
        .filter(|(id, _)| !used.contains(id))
        .map(|(id, _)| Op::asset(id, None))
        .collect();
    if spare.is_empty() {
        return d.to_json();
    }
    let mut copy = d.clone();
    // Removing pictures cannot fail.
    let _ = copy.apply(spare);
    copy.to_json()
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' | '<' | '>' | '"' => {
                let _ = write!(out, "&#{};", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out
}

/// The whole diagram as one page that anyone can open and explore, but not change. `title` is the name of its
/// outermost box.
/// `view` is put in `#view` for the page, when there is something to say about how to show it; today's app says
/// nothing, and the page starts fitted.
pub fn export_html(d: &Diagram, title: &str, view: Option<&Value>, page: &PageParts) -> String {
    let hash = STANDARD.encode(Sha256::digest(page.script.as_bytes()));
    // The browser itself then refuses anything from the network, and any script but this one.
    let rules = format!(
        "default-src 'none'; script-src 'sha256-{hash}' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"
    );
    // Without any <, no text in the diagram can end the script element that holds it.
    let safe = |json: String| json.replace('<', "\\u003c");
    let view = view.map_or_else(String::new, |v| {
        format!(
            "<script type=\"application/json\" id=\"view\">{}</script>\n",
            safe(v.to_string())
        )
    });
    let title = escape(if title.is_empty() { "Diagram" } else { title });
    format!(
        "<!doctype html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta http-equiv=\"Content-Security-Policy\" content=\"{rules}\">
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">
{EXPORT_MARK}
<title>{title}</title>
<!--
{licenses}
-->
<style>{fonts}{css}</style>
</head>
<body>
{body}
<script type=\"application/json\" id=\"diagram\">{data}</script>
{view}<script type=\"application/wasm\" id=\"wasm\">{wasm}</script>
<script>{script}</script>
</body>
</html>
",
        licenses = page.licenses,
        fonts = font_css(),
        css = page.css,
        body = page.body,
        data = safe(contents(d)),
        wasm = STANDARD.encode(page.wasm),
        script = page.script,
    )
}
