//! The surface that the scene draws on. Calls are turned into instances as they come; `prepare` and `paint` then put
//! them on the graphics card.

use std::sync::Arc;

use cosmic_text::{Command as Outline, SwashContent};
use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Ruler, Seg, Shape, Size, Stroke, Surface, Text,
};
use rustc_hash::{FxHashMap, FxHasher};
use zeno::{Command, Vector};

use crate::atlas::{Atlas, Bitmap, Entry};
use crate::fonts::{Fonts, Glyph};
use crate::path::{self, Contour, Triangle, Vec2};
use crate::pictures::{Notify, Pictures};
use crate::recorder::{self, Pen, Piece, Recorder, flag, kind};
use crate::renderer::Renderer;

/// Text taller than this, in physical pixels, is drawn as outlines.
const OUTLINE_TEXT: f32 = 100.0;
/// Paths and icons larger than this are drawn as triangles and lines instead of being kept as pictures.
const MASK_LIMIT: f32 = 384.0;
/// Icons are lines this wide on a grid of 24.
const ICON_LINE: f32 = 1.75;
/// How far a line piece or a curve may stray from the true curve, in pixels.
const TOLERANCE: f32 = 0.1;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Key {
    /// The font, the glyph, the quarter pixel and the size, packed into one number.
    Glyph(u64),
    Icon {
        path: usize,
        size: u32,
        bins: u8,
    },
    Path(u64),
}

/// Whether the picture is on its way somewhere, which decides how letters and icons are made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pace {
    /// It stays as it is.
    AtRest,
    /// The view is moving or zooming.
    Moving,
}

/// Which of the two ways a glyph is kept: as a mask that takes the colour of the text, or with colours of its own.
#[derive(Clone, Copy)]
enum Ink {
    Mask,
    Color,
}

/// Which way a line of text is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Level,
    /// From bottom to top.
    Upward,
}

/// What the last frame was made of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Shapes, letters, pictures and triangles.
    pub instances: usize,
    /// Runs that bind one picture, or none.
    pub draw_calls: usize,
    /// Entries in both atlases: letters, icons and outlines.
    pub glyphs_cached: usize,
    /// Layers of both atlases.
    pub atlas_layers: usize,
}

/// A glyph's outline is kept for each step of sizes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct MeshKey {
    font: u16,
    glyph: u16,
    step: i32,
}

/// A glyph outline as triangles, in units of the font size.
#[derive(Debug)]
struct Mesh {
    triangles: Vec<Triangle>,
    /// The frame it was last used in.
    used: u64,
}

/// Where the path data of an icon is, which names it: it lives as long as the program.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct IconData {
    address: usize,
    length: usize,
}

/// Whether a line comes back to where it starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Closure {
    Open,
    Closed,
}

/// Draws frames for one target format. Between [`Canvas::begin`] and [`Canvas::finish`] it is the [`Surface`] that the
/// scene calls; then [`Canvas::prepare`] and [`Canvas::paint`] show the frame.
pub struct Canvas {
    recorder: Recorder,
    fonts: Fonts,
    masks: Atlas<Key>,
    colors: Atlas<Key>,
    pictures: Pictures,
    meshes: FxHashMap<MeshKey, Mesh>,
    icons: FxHashMap<IconData, Arc<[Command]>>,
    renderer: Renderer,
    scale: f32,
    moving: bool,
    size: (u32, u32),
    frame: u64,
    // Kept to be filled again rather than allocated.
    pieces: Vec<Piece>,
    points: Vec<Vec2>,
    commands: Vec<Command>,
}

impl Closure {
    fn of(part: &Contour) -> Self {
        if part.closed {
            Self::Closed
        } else {
            Self::Open
        }
    }
}

fn p32(p: Pt, scale: f64) -> Vec2 {
    [(p.x * scale) as f32, (p.y * scale) as f32]
}

/// Sizes that glyphs, icons and paths are kept at while the view moves: each about 1.19 times the one below.
fn step_of(size: f32) -> (i32, f32) {
    let k = (size.log2() * 4.0).round() as i32;
    (k, (k as f32 / 4.0).exp2())
}

/// The key of a glyph's pixels, packed: the size, the glyph, the font and the quarter pixel.
#[inline]
fn glyph_number(glyph: &Glyph, px: f32, bin: u8) -> u64 {
    u64::from(px.to_bits())
        | (u64::from(glyph.id) << 32)
        | (u64::from(glyph.font) << 48)
        | (u64::from(bin) << 62)
}

/// A position as a whole pixel and how many quarters past it.
fn quarters(v: f32) -> (f32, u8) {
    let q = path::nearest(v * 4.0);
    ((q >> 2) as f32, (q & 3) as u8)
}

/// A line with corners without the pieces shorter than `least`, if it has any. Those have no direction worth the name, and
/// the joints around them would stick out as spikes.
fn without_jogs(segs: &[Seg], least: f64) -> Option<Vec<Seg>> {
    let place = |seg: &Seg| match *seg {
        Seg::Move(p) | Seg::Line(p) | Seg::Corner { at: p, .. } => Some(p),
        _ => None,
    };
    let far = |a: Pt, b: Pt| (a.x - b.x).abs() + (a.y - b.y).abs() >= least;
    let short =
        |w: &[Seg]| matches!((place(&w[0]), place(&w[1])), (Some(a), Some(b)) if !far(a, b));
    if !segs.windows(2).any(short) {
        return None;
    }
    let mut out: Vec<Seg> = Vec::with_capacity(segs.len());
    for seg in segs {
        let Some(p) = place(seg) else { continue };
        match out.last().and_then(place) {
            Some(q) if !far(p, q) => {}
            _ => out.push(*seg),
        }
    }
    let ends: Vec<Pt> = out.iter().filter_map(place).collect();
    for (i, seg) in out.iter_mut().enumerate() {
        if let Seg::Corner {
            at,
            towards,
            radius,
        } = seg
        {
            let Some(&next) = ends.get(i + 1) else {
                *seg = Seg::Line(*at);
                continue;
            };
            let leg = |p: Pt| (p.x - at.x).hypot(p.y - at.y) / 2.0;
            *radius = radius.min(leg(next)).min(leg(ends[i - 1]));
            *towards = next;
        }
    }
    Some(out)
}

impl Canvas {
    /// `format` is the format of the render pass that [`Canvas::paint`] will be given. It should not be an sRGB one:
    /// colours are blended as a browser blends them. `samples` is that pass's sample count. `notify` is called, from
    /// another thread, when a picture or the system's fonts have arrived and another frame should be drawn.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let limits = device.limits();
        let side = limits.max_texture_dimension_2d.min(1024);
        let layers = limits.max_texture_array_layers.min(256) as usize;
        let notify: Notify = Arc::new(notify);
        Self {
            recorder: Recorder::default(),
            fonts: Fonts::new(Arc::clone(&notify)),
            masks: Atlas::new(side, wgpu::TextureFormat::R8Unorm, 8, layers),
            colors: Atlas::new(side.min(512), wgpu::TextureFormat::Rgba8Unorm, 4, layers),
            pictures: Pictures::new(notify, limits.max_texture_dimension_2d.min(4096)),
            meshes: FxHashMap::default(),
            icons: FxHashMap::default(),
            renderer: Renderer::new(device, format, samples.max(1)),
            scale: 1.0,
            moving: false,
            size: (1, 1),
            frame: 0,
            pieces: Vec::new(),
            points: Vec::new(),
            commands: Vec::new(),
        }
    }

    /// Starts a frame of `width` by `height` points at `scale` pixels per point. While [`Pace::Moving`], letters and
    /// icons are drawn from the nearest size already made and scaled; at rest they are made at their exact size.
    pub fn begin(&mut self, width: f64, height: f64, scale: f64, pace: Pace) {
        self.scale = scale as f32;
        self.moving = pace == Pace::Moving;
        self.size = (
            (width * scale).round().max(1.0) as u32,
            (height * scale).round().max(1.0) as u32,
        );
        self.frame += 1;
        self.recorder.begin(self.size.0 as f32, self.size.1 as f32);
        self.fonts.begin_frame();
        self.masks.begin_frame();
        self.colors.begin_frame();
        self.pictures.collect();
        if self.frame.is_multiple_of(128) && self.meshes.len() > 500 {
            let old = self.frame.saturating_sub(600);
            self.meshes.retain(|_, mesh| mesh.used >= old);
        }
    }

    /// Ends the frame's drawing calls.
    pub fn finish(&mut self) {
        while self.recorder.depth() > 0 {
            self.recorder.unclip();
        }
        // Only now, so that all the frame's missing characters are looked up before the fonts arrive.
        self.fonts.ask();
    }

    /// The size of the frame in physical pixels. The viewport given to [`Canvas::paint`] has to be this large.
    pub fn pixel_size(&self) -> (u32, u32) {
        self.size
    }

    /// Sends the frame to the graphics card. The encoder is not used at present.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _encoder: &mut wgpu::CommandEncoder,
    ) {
        self.pictures
            .upload(device, queue, self.renderer.picture_layout());
        let masks = self.masks.upload(device, queue);
        let colors = self.colors.upload(device, queue);
        if masks || colors || !self.renderer.is_bound() {
            let (Some(m), Some(c)) = (self.masks.view(), self.colors.view()) else {
                return;
            };
            self.renderer.bind(device, &m, &c);
        }
        self.renderer
            .upload(device, queue, self.size, &self.recorder.instances);
    }

    /// Draws the prepared frame into a pass whose viewport is [`Canvas::pixel_size`] large. Nothing is cleared.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.renderer
            .paint(pass, &self.recorder.batches, &self.pictures);
    }

    /// Counts of what the last frame was made of, for tests and benchmarks.
    #[must_use]
    pub fn stats(&self) -> Stats {
        Stats {
            instances: self.recorder.instances.len(),
            draw_calls: self.recorder.batches.len(),
            glyphs_cached: self.masks.len() + self.colors.len(),
            atlas_layers: self.masks.layers() + self.colors.layers(),
        }
    }

    /// Makes pictures and the system's fonts be read on the calling thread, for a picture that is wanted complete at
    /// once.
    pub fn set_blocking_pictures(&mut self, blocking: bool) {
        self.pictures.blocking = blocking;
        self.fonts.blocking = blocking;
    }

    /// Drops all pictures, as when another diagram is opened. Call between frames.
    pub fn forget_pictures(&mut self) {
        self.pictures.clear();
    }

    /// Whether the system's fonts are in use, which happens only once a character is in none of the bundled ones.
    pub fn has_system_fonts(&self) -> bool {
        self.fonts.has_system_fonts()
    }

    // ---------- shapes ----------

    fn pen(&self, stroke: Stroke) -> Option<Pen> {
        let color = recorder::rgba(stroke.color.r, stroke.color.g, stroke.color.b, stroke.alpha);
        let half = (stroke.width * f64::from(self.scale) / 2.0) as f32;
        (half > 0.0 && recorder::alpha_of(color) > 0).then(|| Pen {
            color,
            half,
            round: stroke.ends == Ends::Round,
            dash: stroke
                .dash
                .filter(|d| d[0] > 0.0 && d[1] > 0.0)
                .map(|d| [d[0] as f32 * self.scale, d[1] as f32 * self.scale]),
        })
    }

    fn rounded(&mut self, r: Rect, radius: f64, fill: u32, pen: Option<Pen>) {
        let scale = f64::from(self.scale);
        let (x0, x1) = (r.x.min(r.right()) * scale, r.x.max(r.right()) * scale);
        let (y0, y1) = (r.y.min(r.bottom()) * scale, r.y.max(r.bottom()) * scale);
        if x1 <= x0 && y1 <= y0 {
            return;
        }
        let radius = ((radius * scale) as f32)
            .min((x1 - x0) as f32 / 2.0)
            .min((y1 - y0) as f32 / 2.0)
            .max(0.0);
        self.recorder.boxed(
            kind::RECT,
            [x0 as f32, y0 as f32, x1 as f32, y1 as f32],
            radius,
            fill,
            pen,
        );
    }

    fn ellipse(&mut self, center: Vec2, radii: Vec2, fill: u32, pen: Option<Pen>) {
        use std::f32::consts::{PI, TAU};

        let radii = [radii[0].abs(), radii[1].abs()];
        if let Some(p) = pen.filter(|p| p.dash.is_some()) {
            if fill != 0 {
                self.ellipse(center, radii, fill, None);
            }
            let mut points = std::mem::take(&mut self.points);
            points.clear();
            let big = radii[0].max(radii[1]);
            let n = ((PI * (big / (2.0 * TOLERANCE)).sqrt()) as usize).clamp(12, 512);
            points.extend((0..n).map(|i| {
                let a = i as f32 / n as f32 * TAU;
                [
                    center[0] + radii[0] * a.cos(),
                    center[1] + radii[1] * a.sin(),
                ]
            }));
            self.polyline(&points, Closure::Closed, p);
            self.points = points;
            return;
        }
        self.recorder.boxed(
            kind::ELLIPSE,
            [
                center[0] - radii[0],
                center[1] - radii[1],
                center[0] + radii[0],
                center[1] + radii[1],
            ],
            0.0,
            fill,
            pen,
        );
    }

    fn polyline(&mut self, points: &[Vec2], closure: Closure, pen: Pen) {
        // A line that goes nowhere is a dot, if its ends are round.
        if let Some(&first) = points.first()
            && points.iter().all(|&p| p == first)
        {
            if pen.round {
                self.ellipse(first, [pen.half, pen.half], pen.color, None);
            }
            return;
        }
        let mut pieces = std::mem::take(&mut self.pieces);
        pieces.clear();
        pieces.extend(
            points
                .windows(2)
                .filter(|w| w[0] != w[1])
                .map(|w| Piece::Line {
                    from: w[0],
                    to: w[1],
                }),
        );
        let closed = closure == Closure::Closed;
        if closed && points.len() > 2 {
            pieces.push(Piece::Line {
                from: points[points.len() - 1],
                to: points[0],
            });
        }
        self.recorder.stroke(&pieces, closed, pen);
        self.pieces = pieces;
    }

    fn path(&mut self, segs: &[Seg], fill: u32, pen: Option<Pen>) {
        // A filled triangle is the head of most arrows.
        if let (&[Seg::Move(a), Seg::Line(b), Seg::Line(c), Seg::Close], None) = (segs, pen) {
            let scale = f64::from(self.scale);
            self.recorder.polygon(
                &[p32(a, scale), p32(b, scale), p32(c, scale)],
                0,
                fill,
                None,
            );
            return;
        }
        if self.cylinder(segs, fill, pen) || self.arc_alone(segs, fill, pen) {
            return;
        }
        let single = !segs.iter().skip(1).any(|seg| matches!(seg, Seg::Move(_)));
        let closure = if matches!(segs.last(), Some(Seg::Close)) {
            Closure::Closed
        } else {
            Closure::Open
        };
        let body = if closure == Closure::Closed {
            &segs[..segs.len() - 1]
        } else {
            segs
        };
        let straight = single
            && matches!(body.first(), Some(Seg::Move(_)))
            && body[1..]
                .iter()
                .all(|seg| matches!(seg, Seg::Line(_) | Seg::Corner { .. }));
        if !straight {
            return self.curves(segs, fill, pen);
        }
        if body.iter().any(|scale| matches!(scale, Seg::Corner { .. })) {
            if fill != 0 {
                self.curves(segs, fill, None);
            }
            if let Some(pen) = pen {
                self.cornered(body, closure, pen);
            }
            return;
        }
        let scale = f64::from(self.scale);
        let mut points = std::mem::take(&mut self.points);
        points.clear();
        for seg in body {
            if let Seg::Move(p) | Seg::Line(p) = *seg {
                let p = p32(p, scale);
                if points
                    .last()
                    .is_none_or(|&q| path::len(path::sub(p, q)) > 1e-3)
                {
                    points.push(p);
                }
            }
        }
        if points.len() > 2 && path::len(path::sub(points[0], points[points.len() - 1])) <= 1e-3 {
            points.pop();
        }
        self.polygon(&points, closure, fill, pen);
        self.points = points;
    }

    /// A shape made of straight edges only.
    fn polygon(&mut self, points: &[Vec2], closure: Closure, fill: u32, pen: Option<Pen>) {
        let n = points.len();
        let mut turns = (0..n).map(|i| {
            path::cross(
                path::sub(points[(i + 1) % n], points[i]),
                path::sub(points[(i + 2) % n], points[(i + 1) % n]),
            )
        });
        let convex = n >= 3 && {
            let (mut left, mut right) = (false, false);
            turns.all(|t| {
                left |= t < -1e-4;
                right |= t > 1e-4;
                !(left && right)
            })
        };
        let six = n == 6
            && (points[2][1] - points[5][1]).abs() < 1e-2
            && (points[0][1] - points[1][1]).abs() < 1e-2
            && (points[3][1] - points[4][1]).abs() < 1e-2;
        // An outline can go with the fill in one instance if it is a plain closed one.
        let joined = pen.filter(|p| closure == Closure::Closed && p.dash.is_none());
        if convex && n <= 4 && (fill != 0 || joined.is_some()) {
            self.recorder.polygon(points, 0, fill, joined);
        } else if convex && six && (fill != 0 || joined.is_some()) {
            // Two halves that meet along the line between the side corners.
            let q = points;
            self.recorder
                .polygon(&[q[5], q[0], q[1], q[2]], 0b1000, fill, joined);
            self.recorder
                .polygon(&[q[5], q[2], q[3], q[4]], 0b0001, fill, joined);
        } else {
            if fill != 0 && n >= 3 {
                let mut commands = std::mem::take(&mut self.commands);
                commands.clear();
                commands.extend(points.iter().enumerate().map(|(i, p)| {
                    let p = zeno::Point::new(p[0], p[1]);
                    if i == 0 {
                        Command::MoveTo(p)
                    } else {
                        Command::LineTo(p)
                    }
                }));
                commands.push(Command::Close);
                self.outline_path(&commands, fill, None);
                self.commands = commands;
            }
            if let Some(pen) = pen {
                self.polyline(points, closure, pen);
            }
            return;
        }
        if let Some(pen) = pen.filter(|_| joined.is_none()) {
            self.polyline(points, closure, pen);
        }
    }

    /// Straight lines with rounded right-angle corners: the arrows.
    fn cornered(&mut self, segs: &[Seg], closure: Closure, pen: Pen) {
        let scale = f64::from(self.scale);
        let tidy = without_jogs(segs, 0.1 / scale);
        let segs = tidy.as_deref().unwrap_or(segs);
        let mut pieces = std::mem::take(&mut self.pieces);
        pieces.clear();
        let mut start = [0.0f64; 2];
        let mut at = [0.0f64; 2];
        let f = |p: [f64; 2]| [p[0] as f32, p[1] as f32];
        let line = |pieces: &mut Vec<Piece>, from: &mut [f64; 2], to: [f64; 2]| {
            if (to[0] - from[0]).abs() + (to[1] - from[1]).abs() > 1e-2 {
                pieces.push(Piece::Line {
                    from: f(*from),
                    to: f(to),
                });
                *from = to;
            }
        };
        let toward = |from: [f64; 2], to: [f64; 2]| {
            let (x, y) = (to[0] - from[0], to[1] - from[1]);
            if y == 0.0 && x != 0.0 {
                return [1.0f64.copysign(x), 0.0];
            }
            if x == 0.0 && y != 0.0 {
                return [0.0, 1.0f64.copysign(y)];
            }
            let d = (x * x + y * y).sqrt().max(1e-9);
            [x / d, y / d]
        };
        for seg in segs {
            match *seg {
                Seg::Move(p) => {
                    start = [p.x * scale, p.y * scale];
                    at = start;
                }
                Seg::Line(p) => line(&mut pieces, &mut at, [p.x * scale, p.y * scale]),
                Seg::Corner {
                    at: c,
                    towards,
                    radius,
                } => {
                    let c = [c.x * scale, c.y * scale];
                    let din = toward(at, c);
                    let dout = toward(c, [towards.x * scale, towards.y * scale]);
                    let r = radius * scale;
                    let turn = din[0] * dout[1] - din[1] * dout[0];
                    if r <= 1e-2 || turn.abs() < 1e-6 {
                        line(&mut pieces, &mut at, c);
                        continue;
                    }
                    line(&mut pieces, &mut at, [c[0] - din[0] * r, c[1] - din[1] * r]);
                    let to = [c[0] + dout[0] * r, c[1] + dout[1] * r];
                    let center = [at[0] + dout[0] * r, at[1] + dout[1] * r];
                    pieces.push(Piece::Arc {
                        from: f(at),
                        to: f(to),
                        center: f(center),
                    });
                    at = to;
                }
                _ => {}
            }
        }
        let closed = closure == Closure::Closed;
        if closed {
            line(&mut pieces, &mut at, start);
        }
        self.recorder.stroke(&pieces, closed, pen);
        self.pieces = pieces;
    }

    /// The database shape: half an ellipse on top, a side, half an ellipse below, and the other side.
    fn cylinder(&mut self, segs: &[Seg], fill: u32, pen: Option<Pen>) -> bool {
        use std::f64::consts::{PI, TAU};
        let &[
            Seg::Arc {
                center: c1,
                radii: r1,
                from: f1,
                to: t1,
            },
            Seg::Line(side),
            Seg::Arc {
                center: c2,
                radii: r2,
                from: f2,
                to: t2,
            },
            Seg::Close,
        ] = segs
        else {
            return false;
        };
        let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
        if !(near(f1, PI)
            && near(t1, TAU)
            && near(f2, 0.0)
            && near(t2, PI)
            && near(c1.x, c2.x)
            && near(r1.x, r2.x)
            && near(r1.y, r2.y)
            && near(side.x, c1.x + r1.x)
            && near(side.y, c2.y)
            && c2.y >= c1.y
            && pen.is_none_or(|p| p.dash.is_none()))
        {
            return false;
        }
        let scale = f64::from(self.scale);
        self.recorder.boxed(
            kind::CYLINDER,
            [
                ((c1.x - r1.x) * scale) as f32,
                ((c1.y - r1.y) * scale) as f32,
                ((c1.x + r1.x) * scale) as f32,
                ((c2.y + r1.y) * scale) as f32,
            ],
            (r1.y * scale) as f32,
            fill,
            pen,
        );
        true
    }

    /// A whole ellipse, or the lower half of one (the lid of a cylinder), given as a path.
    fn arc_alone(&mut self, segs: &[Seg], fill: u32, pen: Option<Pen>) -> bool {
        use std::f64::consts::{PI, TAU};
        let (&[
            Seg::Arc {
                center,
                radii,
                from,
                to,
            },
        ]
        | &[
            Seg::Arc {
                center,
                radii,
                from,
                to,
            },
            Seg::Close,
        ]) = segs
        else {
            return false;
        };
        let scale = f64::from(self.scale);
        let (c, r) = (p32(center, scale), p32(radii, scale));
        if to - from >= TAU - 1e-6 {
            self.ellipse(c, r, fill, pen);
            return true;
        }
        let lid = from.abs() < 1e-6 && (to - PI).abs() < 1e-6 && segs.len() == 1;
        let Some(pen) = pen.filter(|p| lid && fill == 0 && p.dash.is_none() && !p.round) else {
            return false;
        };
        self.recorder.boxed(
            kind::LID,
            [c[0] - r[0], c[1] - r[1], c[0] + r[0], c[1] + r[1]],
            0.0,
            0,
            Some(pen),
        );
        true
    }

    /// Any other path, such as a pen drawing.
    fn curves(&mut self, segs: &[Seg], fill: u32, pen: Option<Pen>) {
        let mut commands = std::mem::take(&mut self.commands);
        to_commands(segs, f64::from(self.scale), &mut commands);
        self.outline_path(&commands, fill, pen);
        self.commands = commands;
    }

    /// Fills and outlines a path in physical pixels: small ones as a kept mask, large ones as triangles and lines.
    fn outline_path(&mut self, commands: &[Command], fill: u32, pen: Option<Pen>) {
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        let mut see = |p: zeno::Point| {
            min = [min[0].min(p.x), min[1].min(p.y)];
            max = [max[0].max(p.x), max[1].max(p.y)];
        };
        for c in commands {
            match *c {
                Command::MoveTo(a) | Command::LineTo(a) => see(a),
                Command::QuadTo(a, b) => {
                    see(a);
                    see(b);
                }
                Command::CurveTo(a, b, c) => {
                    see(a);
                    see(b);
                    see(c);
                }
                Command::Close => {}
            }
        }
        let half = pen.map_or(0.0, |p| p.half);
        // Sharp corners can reach out further than half the width.
        let pad =
            half * if pen.is_some_and(|p| !p.round) {
                4.0
            } else {
                1.0
            } + 1.0;
        if min[0] > max[0]
            || !self
                .recorder
                .shows(path::sub(min, [pad, pad]), path::add(max, [pad, pad]))
        {
            return;
        }
        let extent = (max[0] - min[0]).max(max[1] - min[1]);
        if extent + 2.0 * pad <= MASK_LIMIT {
            if fill != 0 {
                self.masked(commands, min, extent, fill, None, 1.0);
            }
            if let Some(pen) = pen {
                self.masked(commands, min, extent, pen.color, Some(pen), 1.0);
            }
            return;
        }
        // Drawn in pieces, a see-through line is darker where it crosses itself or turns sharply. As one mask it is
        // not: made smaller and scaled up if it has to be, with room for the step sizes to round up.
        let see_through = fill == 0 && pen.is_some_and(|p| recorder::alpha_of(p.color) < 255);
        if let Some(pen) = pen.filter(|_| see_through) {
            let room = self.masks.max_entry() as f32 * 0.88;
            let shrink = (room / (extent + 2.0 * pad)).min(1.0);
            self.masked(commands, min, extent, pen.color, Some(pen), shrink);
            return;
        }
        let parts = path::flatten(commands, TOLERANCE);
        if fill != 0 {
            for t in path::fill_triangles(&parts, 1.0) {
                self.recorder.triangle(t.p, t.cover, fill);
            }
        }
        if let Some(pen) = pen {
            for part in &parts {
                self.polyline(&part.points, Closure::of(part), pen);
            }
        }
    }

    /// Draws a path as coverage kept in the atlas, stroked if there is a pen. Below 1, `shrink` makes the coverage
    /// that much smaller than it is shown.
    fn masked(
        &mut self,
        commands: &[Command],
        min: Vec2,
        extent: f32,
        color: u32,
        pen: Option<Pen>,
        shrink: f32,
    ) {
        use std::hash::{Hash as _, Hasher as _};

        let extent = extent.max(1.0);
        let mut hasher = FxHasher::default();
        let quantized = |v: f32| (v * 8192.0).round() as i32;
        for c in commands {
            let mut put = |tag: u8, points: &[zeno::Point]| {
                tag.hash(&mut hasher);
                for p in points {
                    quantized((p.x - min[0]) / extent).hash(&mut hasher);
                    quantized((p.y - min[1]) / extent).hash(&mut hasher);
                }
            };
            match *c {
                Command::MoveTo(a) => put(0, &[a]),
                Command::LineTo(a) => put(1, &[a]),
                Command::QuadTo(a, b) => put(2, &[a, b]),
                Command::CurveTo(a, b, c) => put(3, &[a, b, c]),
                Command::Close => put(4, &[]),
            }
        }
        if let Some(p) = pen {
            (quantized(p.half / extent), p.round).hash(&mut hasher);
            if let Some(d) = p.dash {
                (quantized(d[0] / extent), quantized(d[1] / extent)).hash(&mut hasher);
            }
        } else {
            u8::MAX.hash(&mut hasher);
        }
        // Moving: made at a step size and scaled. At rest: made at this size, to the quarter pixel.
        let scaled = self.moving || shrink < 1.0;
        let (scale, origin, shift) = if scaled {
            let (k, step) = step_of(extent * shrink);
            (true, k).hash(&mut hasher);
            (step / extent, min, [0.0, 0.0])
        } else {
            let ((x, bx), (y, by)) = (quarters(min[0]), quarters(min[1]));
            (false, (extent * 8.0).round() as i32, bx, by).hash(&mut hasher);
            (1.0, [x, y], [f32::from(bx) / 4.0, f32::from(by) / 4.0])
        };
        let key = Key::Path(hasher.finish());
        let entry = self.masks.get(&key).or_else(|| {
            let move_to = |p: zeno::Point| {
                Vector::new(
                    (p.x - min[0]) * scale + shift[0],
                    (p.y - min[1]) * scale + shift[1],
                )
            };
            let local: Vec<Command> = commands
                .iter()
                .map(|c| match *c {
                    Command::MoveTo(a) => Command::MoveTo(move_to(a)),
                    Command::LineTo(a) => Command::LineTo(move_to(a)),
                    Command::QuadTo(a, b) => Command::QuadTo(move_to(a), move_to(b)),
                    Command::CurveTo(a, b, c) => {
                        Command::CurveTo(move_to(a), move_to(b), move_to(c))
                    }
                    Command::Close => Command::Close,
                })
                .collect();
            let bitmap = match pen {
                None => path::mask(&local, zeno::Fill::NonZero),
                Some(p) => {
                    let dashes = p.dash.map(|d| [d[0] * scale, d[1] * scale]);
                    let mut style = zeno::Stroke::new(p.half * 2.0 * scale);
                    style.miter_limit(10.0);
                    let (join, cap) = if p.round {
                        (zeno::Join::Round, zeno::Cap::Round)
                    } else {
                        (zeno::Join::Miter, zeno::Cap::Butt)
                    };
                    style.join(join).cap(cap);
                    if let Some(d) = &dashes {
                        style.dash(d, 0.0);
                    }
                    path::mask(&path::to_stroke(&local, TOLERANCE, cap), style)
                }
            };
            self.masks.insert(key, &bitmap)
        });
        if let Some(e) = entry {
            let at = [
                origin[0] + f32::from(e.left) / scale,
                origin[1] + f32::from(e.top) / scale,
            ];
            self.quad(
                kind::MASK,
                e,
                at,
                1.0 / scale,
                color,
                if scaled { flag::SCALED } else { 0 },
            );
        }
    }

    /// An atlas entry with its top left corner at `at`, `k` pixels for each of its own.
    #[inline]
    fn quad(&mut self, shape: u32, e: Entry, at: Vec2, k: f32, color: u32, flags: u32) {
        if e.w == 0 {
            return;
        }
        let max = [at[0] + f32::from(e.w) * k, at[1] + f32::from(e.h) * k];
        if !self.recorder.shows(at, max) {
            return;
        }
        self.recorder.push(
            shape | flags | (u32::from(e.layer) << 8),
            [at[0], at[1], max[0], max[1]],
            [
                f32::from(e.x),
                f32::from(e.y),
                f32::from(e.w),
                f32::from(e.h),
            ],
            color,
            0,
        );
    }

    // ---------- text ----------

    fn glyph_entry(&mut self, glyph: &Glyph, px: f32, bin: u8) -> Option<Entry> {
        let number = glyph_number(glyph, px, bin);
        let key = Key::Glyph(number);
        let atlas = if glyph.colored {
            &mut self.colors
        } else {
            &mut self.masks
        };
        if let Some(e) = atlas.get_recent(number, &key) {
            return Some(e);
        }
        let Some(mut image) = self.fonts.rasterize(glyph, px, bin) else {
            return Some(atlas.insert_empty(key));
        };
        let p = image.placement;
        match image.content {
            SwashContent::Mask if !glyph.colored => {}
            SwashContent::Color if glyph.colored => {
                for c in image.data.as_chunks_mut::<4>().0 {
                    let a = u32::from(c[3]);
                    for v in &mut c[..3] {
                        *v = ((u32::from(*v) * a + 127) / 255) as u8;
                    }
                }
            }
            SwashContent::Mask => {
                // A plain glyph in a colour font: white, so that it takes the text's alpha.
                image.data = image.data.iter().flat_map(|&a| [a; 4]).collect();
            }
            _ => return Some(atlas.insert_empty(key)),
        }
        let bitmap = Bitmap {
            width: p.width,
            height: p.height,
            left: p.left,
            top: -p.top,
            pixels: image.data,
        };
        atlas.insert(key, &bitmap)
    }

    /// The size letters are made at, for a size on screen, and how far to scale them.
    fn letter_size(&self, px: f32, ink: Ink) -> (f32, f32) {
        // Colour glyphs stay pictures at any size.
        let wanted = match ink {
            Ink::Color => px.min(160.0),
            Ink::Mask => px,
        };
        let size = if self.moving {
            step_of(wanted).1
        } else {
            wanted
        };
        (size, px / size)
    }

    /// One glyph whose pen is at `u` along the line and whose baseline is at `v` across it. For text read from bottom
    /// to top, `u` counts upward and `v` is an x position.
    #[inline]
    fn glyph(
        &mut self,
        glyph: &Glyph,
        (size, k): (f32, f32),
        u: f32,
        v: f32,
        way: Way,
        color: u32,
    ) {
        let (shape, tone) = if glyph.colored {
            (kind::COLOR, 0)
        } else {
            (kind::MASK, flag::TEXT)
        };
        let exact = !self.moving && k == 1.0;
        let (u, v, bin) = if exact {
            let (whole, bin) = quarters(u);
            (
                whole,
                path::nearest(v) as f32,
                if glyph.colored { 0 } else { bin },
            )
        } else {
            (u, v, 0)
        };
        let Some(e) = self.glyph_entry(glyph, size, bin) else {
            return;
        };
        if e.w == 0 {
            return;
        }
        let scaled = if exact { 0 } else { flag::SCALED };
        let (w, h) = (f32::from(e.w) * k, f32::from(e.h) * k);
        let (left, top) = (f32::from(e.left) * k, f32::from(e.top) * k);
        if way == Way::Level {
            self.quad(shape, e, [u + left, v + top], k, color, tone | scaled);
            return;
        }
        // Turned: the glyph's rows run to the right and its columns upward.
        let y1 = -u - left;
        let min = [v + top, y1 - w];
        let max = [min[0] + h, y1];
        if self.recorder.shows(min, max) {
            self.recorder.push(
                shape | flag::ROTATED | tone | scaled | (u32::from(e.layer) << 8),
                [min[0], min[1], max[0], max[1]],
                [
                    f32::from(e.x),
                    f32::from(e.y),
                    f32::from(e.w),
                    f32::from(e.h),
                ],
                color,
                0,
            );
        }
    }

    /// A glyph drawn from its outline, for large letters.
    fn outlined(&mut self, glyph: &Glyph, px: f32, origin: Vec2, up: bool, color: u32) {
        let (k, step) = step_of(px);
        let key = MeshKey {
            font: glyph.font,
            glyph: glyph.id,
            step: k,
        };
        let mesh = self.meshes.entry(key).or_insert_with(|| {
            let em = 1000.0;
            let commands = self.fonts.outline(glyph, em).unwrap_or_default();
            let flip = |p: Vector| Vector::new(p.x / em, -p.y / em);
            let commands: Vec<Command> = commands
                .iter()
                .map(|c| match *c {
                    Outline::MoveTo(a) => Command::MoveTo(flip(a)),
                    Outline::LineTo(a) => Command::LineTo(flip(a)),
                    Outline::QuadTo(a, b) => Command::QuadTo(flip(a), flip(b)),
                    Outline::CurveTo(a, b, c) => Command::CurveTo(flip(a), flip(b), flip(c)),
                    Outline::Close => Command::Close,
                })
                .collect();
            let mut parts: Vec<Contour> = path::flatten(&commands, TOLERANCE / step);
            for part in &mut parts {
                part.closed = true;
            }
            Mesh {
                triangles: path::fill_triangles(&parts, 1.0 / step),
                used: self.frame,
            }
        });
        mesh.used = self.frame;
        for t in &mesh.triangles {
            let p = t.p.map(|v| {
                let v = path::mul(v, px);
                if up {
                    path::add(origin, [v[1], -v[0]])
                } else {
                    path::add(origin, v)
                }
            });
            self.recorder.triangle(p, t.cover, color);
        }
    }

    fn draw_text(&mut self, t: Text<'_>) {
        let color = recorder::rgba(t.fill.color.r, t.fill.color.g, t.fill.color.b, t.fill.alpha);
        let px = (t.px * f64::from(self.scale)) as f32;
        if recorder::alpha_of(color) == 0 || !px.is_finite() || px < 0.5 || t.text.is_empty() {
            return;
        }
        let drop = (self.fonts.middle(t.face, t.px) * f64::from(self.scale)) as f32;
        let line = self.fonts.shaped(t.text, t.face);
        let width = line.width * px;
        let at = p32(t.at, f64::from(self.scale));
        let back = if t.up {
            0.5
        } else {
            match t.align {
                Align::Left => 0.0,
                Align::Center => 0.5,
                Align::Right => 1.0,
            }
        };
        // Where the line starts, and its baseline.
        let (start, base) = if t.up {
            (-at[1] - width * back, at[0] + drop)
        } else {
            (at[0] - width * back, at[1] + drop)
        };
        let (min, max) = if t.up {
            (
                [at[0] - 2.0 * px, at[1] - width - px],
                [at[0] + 2.0 * px, at[1] + width + px],
            )
        } else {
            (
                [start - px, at[1] - 2.0 * px],
                [start + width + px, at[1] + 2.0 * px],
            )
        };
        if !self.recorder.shows(min, max) {
            return;
        }
        let plain = self.letter_size(px, Ink::Mask);
        // Most text: level, small, and wholly in view.
        let simple = !t.up && px <= OUTLINE_TEXT && self.recorder.contains(min, max);
        for glyph in line.glyphs.iter() {
            let (u, v) = (start + glyph.x * px, base + glyph.y * px);
            if simple && !glyph.colored {
                self.letter(glyph, plain, u, v, color);
            } else if px > OUTLINE_TEXT && !glyph.colored {
                let origin = if t.up { [v, -u] } else { [u, v] };
                let reach = 2.0 * px;
                if self.recorder.shows(
                    path::sub(origin, [reach, reach]),
                    path::add(origin, [reach, reach]),
                ) {
                    self.outlined(glyph, px, origin, t.up, color);
                }
            } else {
                let size = if glyph.colored {
                    self.letter_size(px, Ink::Color)
                } else {
                    plain
                };
                let way = if t.up { Way::Upward } else { Way::Level };
                self.glyph(glyph, size, u, v, way, color);
            }
        }
    }

    /// [`Canvas::glyph`] for a level, plain letter that is in view.
    #[inline]
    fn letter(&mut self, glyph: &Glyph, (size, k): (f32, f32), u: f32, v: f32, color: u32) {
        if self.moving || k != 1.0 {
            return self.glyph(glyph, (size, k), u, v, Way::Level, color);
        }
        let (u, bin) = quarters(u);
        let number = glyph_number(glyph, size, bin);
        let key = Key::Glyph(number);
        let Some(e) = self
            .masks
            .get_recent(number, &key)
            .or_else(|| self.glyph_entry(glyph, size, bin))
        else {
            return;
        };
        if e.w == 0 {
            return;
        }
        let x = u + f32::from(e.left);
        let y = path::nearest(v) as f32 + f32::from(e.top);
        self.recorder.push(
            kind::MASK | flag::TEXT | (u32::from(e.layer) << 8),
            [x, y, x + f32::from(e.w), y + f32::from(e.h)],
            [
                f32::from(e.x),
                f32::from(e.y),
                f32::from(e.w),
                f32::from(e.h),
            ],
            color,
            0,
        );
    }

    // ---------- icons ----------

    fn draw_icon(&mut self, data: &'static str, at: Vec2, size: f32, color: u32) {
        if size <= 0.5
            || recorder::alpha_of(color) == 0
            || !self.recorder.shows(
                [at[0] - size * 0.1, at[1] - size * 0.1],
                [at[0] + size * 1.1, at[1] + size * 1.1],
            )
        {
            return;
        }
        let parsed = self
            .icons
            .entry(IconData {
                address: data.as_ptr() as usize,
                length: data.len(),
            })
            .or_insert_with(|| path::parse_svg(data).into());
        let commands = Arc::clone(parsed);
        let place = |p: zeno::Point, k: f32, o: Vec2| Vector::new(o[0] + p.x * k, o[1] + p.y * k);
        let moved = |k: f32, o: Vec2| -> Vec<Command> {
            commands
                .iter()
                .map(|c| match *c {
                    Command::MoveTo(a) => Command::MoveTo(place(a, k, o)),
                    Command::LineTo(a) => Command::LineTo(place(a, k, o)),
                    Command::QuadTo(a, b) => Command::QuadTo(place(a, k, o), place(b, k, o)),
                    Command::CurveTo(a, b, c) => {
                        Command::CurveTo(place(a, k, o), place(b, k, o), place(c, k, o))
                    }
                    Command::Close => Command::Close,
                })
                .collect()
        };
        if size * 1.2 > MASK_LIMIT {
            let k = size / 24.0;
            let pen = Pen {
                color,
                half: ICON_LINE * k / 2.0,
                round: true,
                dash: None,
            };
            for part in path::flatten(&moved(k, at), TOLERANCE) {
                self.polyline(&part.points, Closure::of(&part), pen);
            }
            return;
        }
        let (made, k, origin, bins) = if self.moving {
            let (_, step) = step_of(size);
            (step, size / step, at, 0)
        } else {
            let ((x, bx), (y, by)) = (quarters(at[0]), quarters(at[1]));
            let made = (size * 16.0).round() / 16.0;
            (made, 1.0, [x, y], bx | (by << 2) | 16)
        };
        let key = Key::Icon {
            path: data.as_ptr() as usize,
            size: made.to_bits(),
            bins,
        };
        let entry = self.masks.get(&key).or_else(|| {
            let shift = [f32::from(bins & 3) / 4.0, f32::from((bins >> 2) & 3) / 4.0];
            let unit = made / 24.0;
            let mut style = zeno::Stroke::new(ICON_LINE * unit);
            style.join(zeno::Join::Round).cap(zeno::Cap::Round);
            let outline = path::to_stroke(&moved(unit, shift), TOLERANCE, zeno::Cap::Round);
            self.masks.insert(key, &path::mask(&outline, style))
        });
        if let Some(e) = entry {
            let corner = [
                origin[0] + f32::from(e.left) * k,
                origin[1] + f32::from(e.top) * k,
            ];
            let scaled = if self.moving { flag::SCALED } else { 0 };
            self.quad(kind::MASK, e, corner, k, color, scaled);
        }
    }
}

/// The path as commands in physical pixels, with arcs and corners as curves.
fn to_commands(segs: &[Seg], scale: f64, out: &mut Vec<Command>) {
    use std::f64::consts::FRAC_PI_2;

    out.clear();
    let v = |x: f64, y: f64| Vector::new((x * scale) as f32, (y * scale) as f32);
    // Where the pen is, in points.
    let mut at = Pt::default();
    let mut start = Pt::default();
    let mut drawing = false;
    let arc = |out: &mut Vec<Command>, c: Pt, r: Pt, from: f64, to: f64| {
        let n = ((to - from).abs() / FRAC_PI_2 - 1e-6).ceil().max(1.0);
        let d = (to - from) / n;
        let k = 4.0 / 3.0 * (d / 4.0).tan();
        for i in 0..n as usize {
            let (a, b) = (from + d * i as f64, from + d * (i + 1) as f64);
            out.push(Command::CurveTo(
                v(
                    c.x + r.x * (a.cos() - k * a.sin()),
                    c.y + r.y * (a.sin() + k * a.cos()),
                ),
                v(
                    c.x + r.x * (b.cos() + k * b.sin()),
                    c.y + r.y * (b.sin() - k * b.cos()),
                ),
                v(c.x + r.x * b.cos(), c.y + r.y * b.sin()),
            ));
        }
    };
    for seg in segs {
        match *seg {
            Seg::Move(p) => {
                out.push(Command::MoveTo(v(p.x, p.y)));
                at = p;
                start = p;
                drawing = true;
            }
            Seg::Line(p) => {
                if drawing {
                    out.push(Command::LineTo(v(p.x, p.y)));
                } else {
                    out.push(Command::MoveTo(v(p.x, p.y)));
                    start = p;
                    drawing = true;
                }
                at = p;
            }
            Seg::Quad { control: c, to: p } => {
                if !drawing {
                    out.push(Command::MoveTo(v(c.x, c.y)));
                    start = c;
                    drawing = true;
                }
                out.push(Command::QuadTo(v(c.x, c.y), v(p.x, p.y)));
                at = p;
            }
            Seg::Arc {
                center,
                radii,
                from,
                to,
            } => {
                let on = |a: f64| Pt {
                    x: center.x + radii.x * a.cos(),
                    y: center.y + radii.y * a.sin(),
                };
                let first = on(from);
                if drawing {
                    out.push(Command::LineTo(v(first.x, first.y)));
                } else {
                    out.push(Command::MoveTo(v(first.x, first.y)));
                    start = first;
                    drawing = true;
                }
                arc(out, center, radii, from, to);
                at = on(to);
            }
            Seg::Corner {
                at: c,
                towards,
                radius,
            } => {
                let toward = |a: Pt, b: Pt| {
                    let d = (b.x - a.x).hypot(b.y - a.y).max(1e-9);
                    ((b.x - a.x) / d, (b.y - a.y) / d)
                };
                let (din, dout) = (toward(at, c), toward(c, towards));
                let t0 = Pt {
                    x: c.x - din.0 * radius,
                    y: c.y - din.1 * radius,
                };
                let t1 = Pt {
                    x: c.x + dout.0 * radius,
                    y: c.y + dout.1 * radius,
                };
                // A quarter circle as one curve.
                let k = 0.552_284_8;
                out.push(Command::LineTo(v(t0.x, t0.y)));
                out.push(Command::CurveTo(
                    v(t0.x + din.0 * radius * k, t0.y + din.1 * radius * k),
                    v(t1.x - dout.0 * radius * k, t1.y - dout.1 * radius * k),
                    v(t1.x, t1.y),
                ));
                at = t1;
            }
            Seg::Close => {
                out.push(Command::Close);
                at = start;
                drawing = false;
            }
        }
    }
}

impl Ruler for Canvas {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        f64::from(self.fonts.shaped(text, face).width) * px
    }

    fn revision(&self) -> u64 {
        self.fonts.revision
    }
}

impl Surface for Canvas {
    fn shape(&mut self, shape: Shape<'_>, fill: Option<Fill>, stroke: Option<Stroke>) {
        let fill = fill.map_or(0, |f| {
            let c = recorder::rgba(f.color.r, f.color.g, f.color.b, f.alpha);
            if recorder::alpha_of(c) == 0 { 0 } else { c }
        });
        let pen = stroke.and_then(|scale| self.pen(scale));
        if fill == 0 && pen.is_none() {
            return;
        }
        let scale = f64::from(self.scale);
        match shape {
            Shape::Rect(r) => self.rounded(r, 0.0, fill, pen),
            Shape::Round { rect: r, radius } => self.rounded(r, radius, fill, pen),
            Shape::Ellipse {
                center: c,
                radii: r,
            } => self.ellipse(p32(c, scale), p32(r, scale), fill, pen),
            Shape::Path(segs) => self.path(segs, fill, pen),
        }
    }

    fn text(&mut self, text: Text<'_>) {
        self.draw_text(text);
    }

    fn icon(&mut self, path: &'static str, at: Pt, size: f64, color: Color, alpha: f64) {
        let scale = f64::from(self.scale);
        let color = recorder::rgba(color.r, color.g, color.b, alpha);
        self.draw_icon(path, p32(at, scale), (size * scale) as f32, color);
    }

    fn picture_size(&mut self, id: &str, src: &str) -> Option<Size> {
        let slot = self.pictures.slot(id, src);
        self.pictures.get(slot).size
    }

    fn picture(&mut self, id: &str, src: &str, at: Rect, alpha: f64) {
        let scale = f64::from(self.scale);
        let (w, h) = (at.w * scale, at.h * scale);
        if w <= 0.0 || h <= 0.0 || alpha <= 0.0 {
            return;
        }
        let slot = self.pictures.slot(id, src);
        let min = p32(Pt { x: at.x, y: at.y }, scale);
        let max = [min[0] + w as f32, min[1] + h as f32];
        if !self.recorder.shows(min, max) {
            return;
        }
        self.pictures.want(slot, id, w, h);
        if self.pictures.get(slot).raster.0 == 0 {
            return;
        }
        self.recorder.use_picture(slot);
        self.recorder.push(
            kind::IMAGE,
            [min[0], min[1], max[0], max[1]],
            [0.0, 0.0, 1.0, 1.0],
            recorder::rgba(255, 255, 255, alpha),
            0,
        );
    }

    fn clip(&mut self, to: Rect) {
        let scale = f64::from(self.scale);
        self.recorder.clip([
            (to.x * scale) as f32,
            (to.y * scale) as f32,
            (to.right() * scale) as f32,
            (to.bottom() * scale) as f32,
        ]);
    }

    fn unclip(&mut self) {
        self.recorder.unclip();
    }
}
