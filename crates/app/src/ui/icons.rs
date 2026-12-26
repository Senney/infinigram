//! Icons and pictures for the panels: drawn once into pixels at the size they show, and kept.

use resvg::tiny_skia::Pixmap;
use resvg::usvg::{Resolvers, Tree};
use std::collections::HashMap;

use base64::engine::general_purpose::STANDARD;
use egui::{
    Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2,
};
use svgtypes::{SimplePathSegment as S, SimplifyingPathParser};
use zeno::{Cap, Command, Join, Mask, Point, Stroke};

/// SVG path data as `zeno` commands, scaled and moved. Stops at the first thing that does not parse.
pub(crate) fn commands(data: &str, scale: f64, dx: f64, dy: f64) -> Vec<Command> {
    let p = |x: f64, y: f64| Point::new((x * scale + dx) as f32, (y * scale + dy) as f32);
    SimplifyingPathParser::from(data)
        .map_while(Result::ok)
        .map(|s| match s {
            S::MoveTo { x, y } => Command::MoveTo(p(x, y)),
            S::LineTo { x, y } => Command::LineTo(p(x, y)),
            S::Quadratic { x1, y1, x, y } => Command::QuadTo(p(x1, y1), p(x, y)),
            S::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => Command::CurveTo(p(x1, y1), p(x2, y2), p(x, y)),
            S::ClosePath => Command::Close,
        })
        .collect()
}

/// The coverage of lines with round ends, `width` wide, in `w` by `h` pixels. A width of 0 fills.
pub(crate) fn coverage(path: &[Command], width: f32, w: u32, h: u32) -> Vec<u8> {
    let mut mask = Mask::new(path);
    mask.size(w, h);
    if width > 0.0 {
        let mut pen = Stroke::new(width);
        pen.join(Join::Round).cap(Cap::Round);
        mask.style(pen);
        mask.render().0
    } else {
        mask.render().0
    }
}

/// White pixels of this coverage, to be tinted.
pub(crate) fn white(mask: &[u8], w: usize, h: usize) -> ColorImage {
    ColorImage::new(
        [w, h],
        mask.iter().map(|&a| Color32::from_white_alpha(a)).collect(),
    )
}

/// The side of the texture that icons are kept in.
const SIDE: usize = 1024;

/// What has been drawn so far.
pub(crate) struct Icons {
    ctx: Context,
    atlas: Option<TextureHandle>,
    /// Where each icon of a size is, by the address of its path.
    places: HashMap<(usize, u32), Rect>,
    /// Where the next one goes, and how tall the row is.
    next: (usize, usize, usize),
    /// Pictures of "Your icons", by their id and size.
    pictures: HashMap<(String, u32), Option<TextureHandle>>,
}

impl Icons {
    pub(crate) fn new(ctx: &Context) -> Self {
        Self {
            ctx: ctx.clone(),
            atlas: None,
            places: HashMap::new(),
            next: (0, 0, 0),
            pictures: HashMap::new(),
        }
    }

    /// Draws a built-in icon to fill the square `at`.
    pub(crate) fn paint(&mut self, painter: &Painter, at: Rect, name: &str, color: Color32) {
        let Some(icon) = infinigram_core::icons::get(name) else {
            return;
        };
        let ppp = self.ctx.pixels_per_point();
        let px = (at.width() * ppp).round().clamp(1.0, 256.0) as u32;
        let key = (icon.path.as_ptr() as usize, px);
        let uv = match self.places.get(&key) {
            Some(&uv) => uv,
            None => self.draw(key, icon.path, px),
        };
        let Some(atlas) = &self.atlas else { return };
        let min = pos2(
            (at.left() * ppp).round() / ppp,
            (at.top() * ppp).round() / ppp,
        );
        let side = px as f32 / ppp;
        painter.image(
            atlas.id(),
            Rect::from_min_size(min, vec2(side, side)),
            uv,
            color,
        );
    }

    fn draw(&mut self, key: (usize, u32), path: &str, px: u32) -> Rect {
        let side = px as usize;
        let k = f64::from(px) / 24.0;
        // Icons are lines 1.75 wide on a grid of 24.
        let mask = coverage(&commands(path, k, 0.0, 0.0), (1.75 * k) as f32, px, px);
        let (mut x, mut y, mut row) = self.next;
        if x + side + 1 > SIDE {
            (x, y, row) = (0, y + row, 0);
        }
        if y + side + 1 > SIDE {
            // Full: start over. What is on screen is drawn again as it is met.
            (x, y, row) = (0, 0, 0);
            self.places.clear();
            self.atlas = None;
        }
        let atlas = self.atlas.get_or_insert_with(|| {
            self.ctx.load_texture(
                "icons",
                ColorImage::filled([SIDE, SIDE], Color32::TRANSPARENT),
                TextureOptions::LINEAR,
            )
        });
        atlas.set_partial([x, y], white(&mask, side, side), TextureOptions::LINEAR);
        self.next = (x + side + 1, y, row.max(side + 1));
        let f = |v: usize| v as f32 / SIDE as f32;
        let uv = Rect::from_min_max(pos2(f(x), f(y)), pos2(f(x + side), f(y + side)));
        self.places.insert(key, uv);
        uv
    }

    /// Draws an imported picture, given by its data address, inside `at` without bending it.
    pub(crate) fn picture(&mut self, painter: &Painter, at: Rect, id: &str, src: &str, alpha: f32) {
        let ppp = self.ctx.pixels_per_point();
        let px = (at.width().max(at.height()) * ppp).round().max(1.0) as u32;
        let ctx = &self.ctx;
        let texture = self.pictures.entry((id.to_owned(), px)).or_insert_with(|| {
            decode(src, px).map(|image| ctx.load_texture(id, image, TextureOptions::LINEAR))
        });
        let Some(texture) = texture else { return };
        let size = texture.resolution_vec2();
        let scale = (at.width() / size.x).min(at.height() / size.y);
        let r = Rect::from_center_size(at.center(), size * scale);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        painter.image(texture.id(), r, uv, Color32::WHITE.gamma_multiply(alpha));
    }
}

/// A picture from a data address, no larger than `px` either way.
fn decode(src: &str, px: u32) -> Option<ColorImage> {
    use base64::Engine as _;

    let (head, body) = src.strip_prefix("data:")?.split_once(',')?;
    let bytes = if head.ends_with(";base64") {
        STANDARD.decode(body.trim()).ok()?
    } else {
        percent(body)
    };
    if head.starts_with("image/svg") {
        let tree = Tree::from_data(
            &bytes,
            &resvg::usvg::Options::default(),
            &Resolvers::default(),
        )
        .ok()?;
        let size = tree.size();
        let k = px as f32 / size.width().max(size.height());
        let (w, h) = (
            (size.width() * k).round().max(1.0) as u32,
            (size.height() * k).round().max(1.0) as u32,
        );
        let mut pixmap = Pixmap::new(w, h)?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(k, k),
            &mut pixmap.as_mut(),
        );
        return Some(ColorImage::from_rgba_premultiplied(
            [w as usize, h as usize],
            pixmap.data(),
        ));
    }
    let image = image::load_from_memory(&bytes).ok()?;
    let image = image.thumbnail(px, px).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    ))
}

/// Takes `%xx` out of the text of a data address.
fn percent(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: &u8| (*c as char).to_digit(16);
        match (b[i], b.get(i + 1).and_then(hex), b.get(i + 2).and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}
