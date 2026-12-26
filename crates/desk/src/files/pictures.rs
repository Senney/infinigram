//! Files dropped or pasted onto the canvas, and picture files made into icons. Ported from `src/convert.ts` and
//! `takeFiles`.

use super::session;
use infinigram_core::{convert, library, model, util};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader};
use infinigram_core::model::Asset;

/// The longest side of a kept picture, in pixels.
const LONGEST: u32 = 1024;
/// A picture that is small enough and shorter than this as a data address is kept as it came.
const KEEP_UNDER: usize = 400_000;
const UNREADABLE: &str = "That picture could not be read.";

/// What a file is, going by its name, as the app takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// `.izd` or `.json`.
    Diagram,
    /// `.sql` or `.ddl`.
    Sql,
    /// `.excalidrawlib`.
    Library,
    /// An SVG or another picture.
    Picture,
    /// Anything else, an exported page among them.
    Other,
}

fn extension(path: &Path) -> String {
    path.extension().map_or_else(String::new, |ending| {
        ending.to_string_lossy().to_ascii_lowercase()
    })
}

/// Sorts a file by its name.
#[must_use]
pub fn kind_of(path: &Path) -> FileKind {
    match extension(path).as_str() {
        "izd" | "json" => FileKind::Diagram,
        "sql" | "ddl" => FileKind::Sql,
        "excalidrawlib" => FileKind::Library,
        "png" | "apng" | "jpg" | "jpeg" | "jfif" | "gif" | "webp" | "bmp" | "svg" | "avif"
        | "ico" | "tif" | "tiff" => FileKind::Picture,
        _ => FileKind::Other,
    }
}

/// The file's name without its last extension.
fn stem(path: &Path) -> String {
    let name = session::base_name(path);
    match name.rsplit_once('.') {
        Some((stem, ending))
            if !ending.is_empty()
                && ending
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') =>
        {
            stem.to_owned()
        }
        _ => name,
    }
}

/// An icon to add to "Your icons", under its new id.
#[derive(Clone, Debug)]
pub struct Imported {
    /// The id it gets in the diagram's assets.
    pub id: String,
    /// The picture.
    pub asset: Asset,
}

/// How wide a box is made for a picture dropped on the canvas: height over width.
#[must_use]
pub fn placed_ratio(ratio: Option<f64>) -> f64 {
    util::clamp(ratio.unwrap_or(1.0) + 0.25, 0.5, 1.8)
}

/// What to say when icons were added without being placed.
#[must_use]
pub fn added(n: usize) -> String {
    format!("Added {n} {} to Your icons.", library::plural("icon", n))
}

/// What to do with files dropped on the window, or chosen to import.
#[derive(Debug)]
pub enum Taken {
    /// Ask about unsaved changes, then open it as a diagram of no file: [`super::Files::forget`] and
    /// [`super::Files::keep`].
    Diagram(PathBuf),
    /// Fill the SQL window with this.
    Sql {
        /// The script.
        text: String,
        /// The name offered for the database.
        name: String,
    },
    /// Add these to the diagram's assets, as one change, and place them if they were dropped on the canvas. Each
    /// error is to be shown.
    Icons {
        /// The pictures.
        added: Vec<Imported>,
        /// What could not be taken.
        errors: Vec<String>,
    },
}

/// Sorts dropped files out: a diagram comes first, then a database script, and otherwise all are icons. While a
/// suggestion waits, only the diagram may be taken.
#[must_use]
pub fn take(paths: &[PathBuf]) -> Taken {
    if let Some(path) = paths.iter().find(|path| kind_of(path) == FileKind::Diagram) {
        return Taken::Diagram(path.clone());
    }
    if let Some(path) = paths.iter().find(|path| kind_of(path) == FileKind::Sql) {
        return match fs::read(path) {
            Ok(bytes) => Taken::Sql {
                text: String::from_utf8_lossy(&bytes).into_owned(),
                name: stem(path),
            },
            Err(_) => Taken::Icons {
                added: Vec::new(),
                errors: vec![format!("{} could not be found.", session::base_name(path))],
            },
        };
    }
    let (mut added, mut errors) = (Vec::new(), Vec::new());
    for path in paths {
        match icons(path) {
            Ok(list) => added.extend(list.into_iter().map(|asset| Imported {
                id: model::uid(),
                asset,
            })),
            Err(error) => errors.push(error),
        }
    }
    Taken::Icons { added, errors }
}

fn icons(path: &Path) -> Result<Vec<Asset>, String> {
    let kind = kind_of(path);
    if !matches!(kind, FileKind::Library | FileKind::Picture) {
        return Err(format!(
            "{} is not a picture, an icon library, a database schema or a diagram.",
            session::base_name(path)
        ));
    }
    let bytes =
        fs::read(path).map_err(|_| format!("{} could not be found.", session::base_name(path)))?;
    if kind == FileKind::Library {
        convert::excalidraw_icons(&String::from_utf8_lossy(&bytes))
    } else {
        Ok(vec![picture_asset(path, &bytes)?])
    }
}

/// A picture file as an asset: an SVG made safe, or a pixel picture no longer than 1024 on a side.
///
/// # Errors
///
/// What to say, if the bytes are not a picture that can be read, or an SVG that cannot be made safe.
pub fn picture_asset(path: &Path, bytes: &[u8]) -> Result<Asset, String> {
    use image::ImageDecoder as _;

    let name = match stem(path) {
        text if text.is_empty() => "Picture".to_owned(),
        text => text,
    };
    if extension(path) == "svg" {
        let svg = convert::clean_svg(&String::from_utf8_lossy(bytes))?;
        return Ok(Asset::new(name, svg.src, Some(svg.ratio)));
    }
    let unreadable = |_| UNREADABLE.to_owned();
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| UNREADABLE.to_owned())?;
    let format = reader.format().ok_or(UNREADABLE)?;
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    // Photos say which way up they are, and browsers listen.
    let turned = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    if let Some(orientation) = turned {
        image.apply_orientation(orientation);
    }
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 {
        return Err(UNREADABLE.into());
    }
    let shrink = (f64::from(LONGEST) / f64::from(w.max(h))).min(1.0);
    // The canvas cannot show a BMP, so that is always written anew.
    if shrink == 1.0 && format != ImageFormat::Bmp {
        let src = data_address(format.to_mime_type(), bytes);
        if src.len() < KEEP_UNDER {
            return Ok(Asset::new(name, src, Some(f64::from(h) / f64::from(w))));
        }
    }
    let side = |length: u32| ((f64::from(length) * shrink).round() as u32).max(1);
    let (w, h) = (side(w), side(h));
    let image = if (w, h) == (image.width(), image.height()) {
        image
    } else {
        image.resize_exact(w, h, FilterType::Triangle)
    };
    let (mime, data) = encode(&image).ok_or("The picture could not be made.")?;
    Ok(Asset::new(
        name,
        data_address(mime, &data),
        Some(f64::from(h) / f64::from(w)),
    ))
}

fn data_address(mime: &str, bytes: &[u8]) -> String {
    use base64::Engine as _;

    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

/// The Electron app writes lossy WebP, which only a C library can. This writes WebP without loss, or JPEG when
/// nothing is see-through and that is smaller.
fn encode(image: &DynamicImage) -> Option<(&'static str, Vec<u8>)> {
    let rgba = image.to_rgba8();
    let see_through = rgba.pixels().any(|pixel| pixel[3] < 255);
    let mut webp = Vec::new();
    rgba.write_with_encoder(WebPEncoder::new_lossless(&mut webp))
        .ok()?;
    if !see_through {
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgba8(rgba)
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 90))
            .ok()?;
        if jpeg.len() < webp.len() {
            return Some(("image/jpeg", jpeg));
        }
    }
    Some(("image/webp", webp))
}
