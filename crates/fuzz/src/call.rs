//! Drawing calls as data, so that they can be compared, saved, and given to more than one surface.

use infinigram_core::icons;
use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Ruler, Seg, Shape, Stroke, Surface, Text, pt, rect,
};
use serde::{Deserialize, Serialize};

pub type Point = [f64; 2];
/// Left, top, width and height.
pub type Area = [f64; 4];
/// A colour and how strong it shows. Saved as `[red, green, blue, alpha]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedPaint", into = "SavedPaint")]
pub struct Paint {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// From 0 to 1.
    pub alpha: f64,
}

#[derive(Serialize, Deserialize)]
struct SavedPaint(u8, u8, u8, f64);

impl From<SavedPaint> for Paint {
    fn from(SavedPaint(red, green, blue, alpha): SavedPaint) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }
}

impl From<Paint> for SavedPaint {
    fn from(p: Paint) -> Self {
        Self(p.red, p.green, p.blue, p.alpha)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Form {
    Rect(Area),
    Round(Area, f64),
    Ellipse(Point, Point),
    Path(Vec<Step>),
}

/// A piece of a path. See [`Seg`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Arc(Point, Point, f64, f64),
    Corner(Point, Point, f64),
    Close,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    pub paint: Paint,
    pub width: f64,
    #[serde(default)]
    pub round: bool,
    #[serde(default)]
    pub dash: Option<Point>,
}

/// One call to a [`Surface`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Call {
    Shape {
        form: Form,
        fill: Option<Paint>,
        pen: Option<Pen>,
    },
    Text {
        text: String,
        /// The place of the font among [`FACES`].
        face: usize,
        px: f64,
        at: Point,
        /// 0 left, 1 centre, 2 right.
        align: u8,
        up: bool,
        paint: Paint,
    },
    Icon {
        name: String,
        at: Point,
        size: f64,
        paint: Paint,
    },
    Picture {
        id: String,
        src: String,
        at: Area,
        alpha: f64,
    },
    Clip(Area),
    Unclip,
}

pub const FACES: [Face; 5] = [
    Face::Sans,
    Face::SansMedium,
    Face::SansBold,
    Face::Mono,
    Face::MonoSemi,
];

fn from_pt(v: Pt) -> Point {
    [v.x, v.y]
}
fn from_rect(v: Rect) -> Area {
    [v.x, v.y, v.w, v.h]
}
fn to_pt(v: Point) -> Pt {
    pt(v[0], v[1])
}
fn to_rect(v: Area) -> Rect {
    rect(v[0], v[1], v[2], v[3])
}
fn paint(c: Color, alpha: f64) -> Paint {
    Paint {
        red: c.0,
        green: c.1,
        blue: c.2,
        alpha,
    }
}
fn color(p: Paint) -> Color {
    Color(p.red, p.green, p.blue)
}

/// Makes the calls on a surface.
pub fn replay<S: Surface + ?Sized>(calls: &[Call], surface: &mut S) {
    for call in calls {
        match call {
            Call::Shape { form, fill, pen } => {
                let fill = fill.map(|f| Fill {
                    color: color(f),
                    alpha: f.alpha,
                });
                let stroke = pen.as_ref().map(|s| Stroke {
                    color: color(s.paint),
                    alpha: s.paint.alpha,
                    width: s.width,
                    ends: if s.round { Ends::Round } else { Ends::Butt },
                    dash: s.dash,
                });
                let segs: Vec<Seg>;
                let shape = match form {
                    Form::Rect(at) => Shape::Rect(to_rect(*at)),
                    Form::Round(at, radius) => Shape::Round(to_rect(*at), *radius),
                    Form::Ellipse(c, radii) => Shape::Ellipse(to_pt(*c), to_pt(*radii)),
                    Form::Path(steps) => {
                        segs = steps
                            .iter()
                            .map(|s| match *s {
                                Step::Move(a) => Seg::Move(to_pt(a)),
                                Step::Line(a) => Seg::Line(to_pt(a)),
                                Step::Quad(a, b) => Seg::Quad(to_pt(a), to_pt(b)),
                                Step::Arc(center, radii, from, to) => Seg::Arc {
                                    center: to_pt(center),
                                    radii: to_pt(radii),
                                    from,
                                    to,
                                },
                                Step::Corner(at, towards, radius) => Seg::Corner {
                                    at: to_pt(at),
                                    towards: to_pt(towards),
                                    radius,
                                },
                                Step::Close => Seg::Close,
                            })
                            .collect();
                        Shape::Path(&segs)
                    }
                };
                surface.shape(shape, fill, stroke);
            }
            Call::Text {
                text,
                face,
                px,
                at,
                align,
                up,
                paint,
            } => surface.text(Text {
                text,
                face: FACES[*face % FACES.len()],
                px: *px,
                at: to_pt(*at),
                align: [Align::Left, Align::Center, Align::Right][usize::from(*align % 3)],
                up: *up,
                fill: Fill {
                    color: color(*paint),
                    alpha: paint.alpha,
                },
            }),
            Call::Icon {
                name,
                at,
                size,
                paint,
            } => {
                if let Some(icon) = icons::get(name) {
                    surface.icon(icon.path, to_pt(*at), *size, color(*paint), paint.alpha);
                }
            }
            Call::Picture { id, src, at, alpha } => {
                // Asked first, as the scene does.
                if surface.picture_size(id, src).is_some() {
                    surface.picture(id, src, to_rect(*at), *alpha);
                }
            }
            Call::Clip(at) => surface.clip(to_rect(*at)),
            Call::Unclip => surface.unclip(),
        }
    }
}

/// A surface that writes down what is drawn on it, and leaves measuring to another.
pub struct Notes<'a, S: Surface> {
    pub calls: Vec<Call>,
    pub measure: &'a mut S,
}

impl<S: Surface> Ruler for Notes<'_, S> {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        self.measure.width(text, face, px)
    }
    fn revision(&self) -> u64 {
        self.measure.revision()
    }
}

impl<S: Surface> Surface for Notes<'_, S> {
    fn shape(&mut self, shape: Shape, fill: Option<Fill>, stroke: Option<Stroke>) {
        let form = match shape {
            Shape::Rect(at) => Form::Rect(from_rect(at)),
            Shape::Round(at, radius) => Form::Round(from_rect(at), radius),
            Shape::Ellipse(c, radii) => Form::Ellipse(from_pt(c), from_pt(radii)),
            Shape::Path(segs) => Form::Path(
                segs.iter()
                    .map(|s| match *s {
                        Seg::Move(a) => Step::Move(from_pt(a)),
                        Seg::Line(a) => Step::Line(from_pt(a)),
                        Seg::Quad(a, b) => Step::Quad(from_pt(a), from_pt(b)),
                        Seg::Arc {
                            center,
                            radii,
                            from,
                            to,
                        } => Step::Arc(from_pt(center), from_pt(radii), from, to),
                        Seg::Corner {
                            at,
                            towards,
                            radius,
                        } => Step::Corner(from_pt(at), from_pt(towards), radius),
                        Seg::Close => Step::Close,
                    })
                    .collect(),
            ),
        };
        self.calls.push(Call::Shape {
            form,
            fill: fill.map(|f| paint(f.color, f.alpha)),
            pen: stroke.map(|s| Pen {
                paint: paint(s.color, s.alpha),
                width: s.width,
                round: s.ends == Ends::Round,
                dash: s.dash,
            }),
        });
    }

    fn text(&mut self, t: Text) {
        self.calls.push(Call::Text {
            text: t.text.into(),
            face: FACES.iter().position(|&f| f == t.face).unwrap_or(0),
            px: t.px,
            at: from_pt(t.at),
            align: match t.align {
                Align::Left => 0,
                Align::Center => 1,
                Align::Right => 2,
            },
            up: t.up,
            paint: paint(t.fill.color, t.fill.alpha),
        });
    }

    fn icon(&mut self, path: &'static str, at: Pt, size: f64, color: Color, alpha: f64) {
        let icon = icons::all().iter().find(|i| i.path == path);
        self.calls.push(Call::Icon {
            name: icon.map_or("", |i| i.name).into(),
            at: from_pt(at),
            size,
            paint: paint(color, alpha),
        });
    }

    fn picture_size(&mut self, id: &str, src: &str) -> Option<(f64, f64)> {
        self.measure.picture_size(id, src)
    }

    fn picture(&mut self, id: &str, src: &str, at: Rect, alpha: f64) {
        self.calls.push(Call::Picture {
            id: id.into(),
            src: src.into(),
            at: from_rect(at),
            alpha,
        });
    }

    fn clip(&mut self, to: Rect) {
        self.calls.push(Call::Clip(from_rect(to)));
    }

    fn unclip(&mut self) {
        self.calls.push(Call::Unclip);
    }
}

/// Every number in the calls with what it is, for checks that look at all of them.
pub fn numbers(call: &Call, mut f: impl FnMut(&'static str, f64)) {
    let point = |f: &mut dyn FnMut(&'static str, f64), v: Point| {
        f("place", v[0]);
        f("place", v[1]);
    };
    let area = |f: &mut dyn FnMut(&'static str, f64), v: Area| {
        f("place", v[0]);
        f("place", v[1]);
        f("size", v[2]);
        f("size", v[3]);
    };
    match call {
        Call::Shape { form, fill, pen } => {
            match form {
                Form::Rect(at) => area(&mut f, *at),
                Form::Round(at, radius) => {
                    area(&mut f, *at);
                    f("size", *radius);
                }
                Form::Ellipse(c, radii) => {
                    point(&mut f, *c);
                    for &v in radii {
                        f("size", v);
                    }
                }
                Form::Path(steps) => {
                    for s in steps {
                        match *s {
                            Step::Move(a) | Step::Line(a) => point(&mut f, a),
                            Step::Quad(a, b) => {
                                point(&mut f, a);
                                point(&mut f, b);
                            }
                            Step::Arc(c, radii, from, to) => {
                                point(&mut f, c);
                                for v in radii {
                                    f("size", v);
                                }
                                f("place", from);
                                f("place", to);
                            }
                            Step::Corner(a, b, radius) => {
                                point(&mut f, a);
                                point(&mut f, b);
                                f("size", radius);
                            }
                            Step::Close => {}
                        }
                    }
                }
            }
            if let Some(fill) = fill {
                f("alpha", fill.alpha);
            }
            if let Some(pen) = pen {
                f("alpha", pen.paint.alpha);
                f("size", pen.width);
                for &v in pen.dash.iter().flatten() {
                    f("size", v);
                }
            }
        }
        Call::Text { px, at, paint, .. } => {
            f("size", *px);
            point(&mut f, *at);
            f("alpha", paint.alpha);
        }
        Call::Icon {
            at, size, paint, ..
        } => {
            point(&mut f, *at);
            f("size", *size);
            f("alpha", paint.alpha);
        }
        Call::Picture { at, alpha, .. } => {
            area(&mut f, *at);
            f("alpha", *alpha);
        }
        Call::Clip(at) => area(&mut f, *at),
        Call::Unclip => {}
    }
}

/// The same call apart from its numbers, which are at most `by` apart.
pub fn alike(a: &Call, b: &Call, by: f64) -> bool {
    if a == b {
        return true;
    }
    let (mut p, mut q) = (Vec::new(), Vec::new());
    numbers(a, |_, v| p.push(v));
    numbers(b, |_, v| q.push(v));
    let kind = |c: &Call| match c {
        Call::Text {
            text,
            face,
            align,
            up,
            paint,
            ..
        } => format!("{text} {face} {align} {up} {:?}", color(*paint)),
        Call::Shape { form, fill, pen } => format!(
            "{:?} {:?} {:?}",
            std::mem::discriminant(form),
            fill.map(color),
            pen.as_ref().map(|p| (color(p.paint), p.round))
        ),
        Call::Icon { name, .. } => name.clone(),
        Call::Picture { id, .. } => id.clone(),
        Call::Clip(_) | Call::Unclip => String::new(),
    };
    std::mem::discriminant(a) == std::mem::discriminant(b)
        && p.len() == q.len()
        && p.iter().zip(&q).all(|(a, b)| (a - b).abs() <= by)
        && kind(a) == kind(b)
}
