//! Makes cases by chance.

use infinigram_core::icons;
use infinigram_core::model::{Color, End, Kind, Shape};
use serde_json::{Value, json};
use std::f64::consts::{PI, TAU};

use crate::call::{Call, Form, P, Paint, Pen, R, Step};
use crate::case::{Act, Case};
use crate::dice::Dice;

/// Diagrams that people might draw, to start from.
const REAL: [&str; 8] = [
    include_str!("../../../recordings/corpus/arrows-to-shapes.izd"),
    include_str!("../../../recordings/corpus/busy-arrows.izd"),
    include_str!("../../../recordings/corpus/database.izd"),
    include_str!("../../../recordings/corpus/deep-nesting.izd"),
    include_str!("../../../recordings/corpus/every-box.izd"),
    include_str!("../../../recordings/corpus/every-shape.izd"),
    include_str!("../../../recordings/corpus/notes-and-pictures.izd"),
    include_str!("../../../recordings/corpus/system-overview.izd"),
];

const WORDS: [&str; 18] = [
    "",
    " ",
    "a",
    "Orders",
    "Orders service",
    "id",
    "uuid not null",
    "Checks the cart, takes the payment and tells the warehouse what to send",
    "https://example.com/a/very/long/address/that/has/no/spaces/in/it/anywhere?and=goes&on=1",
    "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
    "two\nlines",
    "  spaces   in   between  ",
    "tab\tand\r\nreturn",
    "<b>&amp;</b> \"quoted\" ]]>",
    "Zürich – naïve façade №5",
    "東京 注文サービス",
    "👩‍👩‍👧 🙂 🇨🇦",
    "طلبات עברית",
];

const RED_DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGP4z8DwH4QZYAwAR8oH+WdZbrcAAAAASUVORK5CYII=";
const FLAG: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='30' height='20'%3E%3Crect width='30' height='20' fill='%230000ff'/%3E%3Crect x='10' width='8' height='20' fill='%23ffcc00'/%3E%3C/svg%3E";
const BROKEN: &str = "data:image/png;base64,AAAA";

pub fn case(seed: u64) -> Case {
    let mut dice = Dice::new(seed);
    if dice.chance(3) {
        drawing(&mut dice)
    } else {
        scene(&mut dice)
    }
}

// ---------- drawings ----------

fn paint(d: &mut Dice) -> Paint {
    let (red, green, blue) = d.of(&[
        (0, 0, 0),
        (255, 255, 255),
        (200, 55, 30),
        (18, 68, 77),
        (26, 95, 196),
        (255, 224, 138),
    ]);
    let alpha = if d.chance(3) {
        d.between(0.0, 1.0)
    } else {
        1.0
    };
    Paint {
        red,
        green,
        blue,
        alpha,
    }
}

fn pen(d: &mut Dice, dashes: bool) -> Pen {
    let width = d.of(&[0.4, 0.5, 1.25, 1.6, 2.5, 6.0, 20.0]);
    Pen {
        paint: paint(d),
        width,
        round: d.chance(4),
        dash: (dashes && d.chance(3)).then(|| d.of(&[[6.0, 4.0], [8.0, 5.0], [7.0, 5.0]])),
    }
}

/// Somewhere on or near the picture.
fn spot(d: &mut Dice, w: f64, h: f64) -> P {
    let v = [d.between(-0.2 * w, 1.2 * w), d.between(-0.2 * h, 1.2 * h)];
    if d.chance(3) { v.map(f64::round) } else { v }
}

fn area(d: &mut Dice, w: f64, h: f64) -> R {
    let (rw, rh) = match d.below(6) {
        0 => (d.size(0.05, 4.0), d.size(0.05, 4.0)),
        1 => (d.size(500.0, 9000.0), d.size(500.0, 9000.0)),
        _ => (d.size(4.0, 500.0), d.size(4.0, 400.0)),
    };
    let [x, y] = spot(d, w, h);
    if d.chance(2) {
        [x, y, rw, rh]
    } else {
        [x - rw / 2.0, y - rh / 2.0, rw, rh]
    }
}

/// The path of an arrow: level and upright by turns.
fn arrow(d: &mut Dice, w: f64, h: f64) -> Vec<Step> {
    let mut pts = vec![spot(d, w, h)];
    let mut level = d.chance(2);
    for _ in 0..1 + d.below(5) {
        let last = pts[pts.len() - 1];
        let to = if d.chance(4) {
            let by = d.of(&[0.3, 1.0, 3.0, 9.0, -0.3, -3.0, -9.0]);
            [last[0] + by, last[1] + by]
        } else {
            spot(d, w, h)
        };
        pts.push(if level {
            [to[0], last[1]]
        } else {
            [last[0], to[1]]
        });
        level = !level;
    }
    let half = |a: P, b: P| (a[0] - b[0]).hypot(a[1] - b[1]) / 2.0;
    let size: f64 = d.of(&[0.25, 0.6, 1.0]);
    let mut out = vec![Step::Move(pts[0])];
    for i in 1..pts.len() - 1 {
        let radius = (10.0 * size)
            .min(half(pts[i], pts[i + 1]))
            .min(half(pts[i], pts[i - 1]));
        out.push(Step::Corner(pts[i], pts[i + 1], radius));
    }
    out.push(Step::Line(pts[pts.len() - 1]));
    out
}

fn call(d: &mut Dice, w: f64, h: f64) -> Call {
    let shape = |form, fill, pen| Call::Shape { form, fill, pen };
    // A fill, an outline or both.
    let look = |d: &mut Dice, dashes| {
        let both = d.below(3);
        (
            (both != 0).then(|| paint(d)),
            (both != 1).then(|| pen(d, dashes)),
        )
    };
    match d.below(14) {
        0 => shape(Form::Rect(area(d, w, h)), Some(paint(d)), None),
        1..=3 => {
            let (at, (fill, pen)) = (area(d, w, h), look(d, true));
            let radius = match d.below(4) {
                0 => at[2].min(at[3]) / 2.0,
                1 => d.of(&[0.0, 0.2, 3.0]),
                _ => 10f64.min(at[2] * 0.03),
            };
            shape(Form::Round(at, radius), fill, pen)
        }
        4 => {
            let ([x, y, rw, rh], (fill, pen)) = (area(d, w, h), look(d, false));
            shape(
                Form::Ellipse([x + rw / 2.0, y + rh / 2.0], [rw / 2.0, rh / 2.0]),
                fill,
                pen,
            )
        }
        5 => {
            // The slanted outlines.
            let ([x, y, rw, rh], (fill, pen)) = (area(d, w, h), look(d, true));
            let s = (rw * 0.16).min(rh * 0.4);
            let pts: Vec<P> = match d.below(3) {
                0 => vec![
                    [x + rw / 2.0, y],
                    [x + rw, y + rh / 2.0],
                    [x + rw / 2.0, y + rh],
                    [x, y + rh / 2.0],
                ],
                1 => vec![[x + s, y], [x + rw, y], [x + rw - s, y + rh], [x, y + rh]],
                _ => vec![
                    [x + s, y],
                    [x + rw - s, y],
                    [x + rw, y + rh / 2.0],
                    [x + rw - s, y + rh],
                    [x + s, y + rh],
                    [x, y + rh / 2.0],
                ],
            };
            let mut steps: Vec<Step> = pts.into_iter().map(Step::Line).collect();
            if let Step::Line(p) = steps[0] {
                steps[0] = Step::Move(p);
            }
            steps.push(Step::Close);
            shape(Form::Path(steps), fill, pen)
        }
        6 => {
            // A cylinder, or only its lid.
            let ([x, y, rw, rh], (fill, pen)) = (area(d, w, h), look(d, true));
            let (c, radii) = ([x + rw / 2.0, y + rh * 0.09], [rw / 2.0, rh * 0.09]);
            if d.chance(3) {
                let steps = vec![Step::Arc(c, radii, 0.0, PI)];
                return shape(Form::Path(steps), None, pen.or(Some(self::pen(d, false))));
            }
            let below = [c[0], y + rh * 0.91];
            let steps = vec![
                Step::Arc(c, radii, PI, TAU),
                Step::Line([x + rw, below[1]]),
                Step::Arc(below, radii, 0.0, PI),
                Step::Close,
            ];
            shape(Form::Path(steps), fill, pen)
        }
        7 | 8 => {
            let mut pen = pen(d, true);
            pen.width = d.of(&[0.4, 1.6, 2.5]);
            shape(Form::Path(arrow(d, w, h)), None, Some(pen))
        }
        9 => {
            // A freehand line.
            let far = d.of(&[10.0, 60.0, 300.0]);
            let mut at = spot(d, w, h);
            let mut steps = vec![Step::Move(at)];
            for _ in 0..d.below(12) {
                let next = [at[0] + d.between(-far, far), at[1] + d.between(-far, far)];
                steps.push(Step::Quad(
                    at,
                    [(at[0] + next[0]) / 2.0, (at[1] + next[1]) / 2.0],
                ));
                at = next;
            }
            steps.push(Step::Line(at));
            let mut pen = pen(d, false);
            pen.round = true;
            shape(Form::Path(steps), None, Some(pen))
        }
        10 => {
            // The ends of arrows, at any angle.
            let (z, a, size) = (spot(d, w, h), d.between(0.0, TAU), d.of(&[0.25, 1.0, 4.0]));
            let at = |back: f64, side: f64| {
                let (sin, cos) = a.sin_cos();
                [
                    z[0] - back * size * cos - side * size * sin,
                    z[1] - back * size * sin + side * size * cos,
                ]
            };
            let steps = match d.below(3) {
                0 => vec![
                    Step::Move(z),
                    Step::Line(at(13.0, 7.0)),
                    Step::Line(at(13.0, -7.0)),
                    Step::Close,
                ],
                1 => vec![
                    Step::Move(at(9.0, 5.0)),
                    Step::Line(z),
                    Step::Line(at(9.0, -5.0)),
                ],
                _ => vec![
                    Step::Arc(at(15.0, 0.0), [3.8 * size; 2], 0.0, TAU),
                    Step::Close,
                ],
            };
            let open = !matches!(steps.last(), Some(Step::Close));
            let mut pen = pen(d, false);
            pen.width = 1.6 * size;
            let fill = (!open && d.chance(2)).then(|| paint(d));
            shape(Form::Path(steps), fill, Some(pen))
        }
        11 => Call::Text {
            text: d.of(&WORDS).into(),
            face: d.below(5),
            px: d.size(1.0, 400.0),
            at: spot(d, w, h),
            align: d.below(3) as u8,
            up: d.chance(4),
            paint: paint(d),
        },
        12 => {
            let icon = icons::all()[d.below(icons::all().len())];
            Call::Icon {
                name: icon.name.into(),
                at: spot(d, w, h),
                size: d.size(1.0, 900.0),
                paint: paint(d),
            }
        }
        _ => {
            let (id, src) = d.of(&[("dot", RED_DOT), ("flag", FLAG)]);
            Call::Picture {
                id: id.into(),
                src: src.into(),
                at: area(d, w, h),
                alpha: d.of(&[1.0, 0.5]),
            }
        }
    }
}

fn drawing(d: &mut Dice) -> Case {
    let (w, h) = d.of(&[(400.0, 300.0), (640.0, 400.0), (90.0, 60.0)]);
    let mut calls = Vec::new();
    let mut deep = 0;
    for _ in 0..1 + d.below(14) {
        if d.chance(8) {
            calls.push(Call::Clip(area(d, w, h)));
            deep += 1;
        } else if deep > 0 && d.chance(4) {
            calls.push(Call::Unclip);
            deep -= 1;
        }
        calls.push(call(d, w, h));
    }
    calls.extend((0..deep).map(|_| Call::Unclip));
    Case::Drawing {
        w,
        h,
        scale: d.of(&[1.0, 1.0, 1.25, 1.5, 2.0]),
        calls,
    }
}

// ---------- diagrams ----------

struct Maker<'a> {
    d: &'a mut Dice,
    ids: Vec<String>,
    /// Sizes and places as nobody would draw them, but a file or an AI app could hold.
    wild: bool,
}

impl Maker<'_> {
    fn one_box(&mut self, depth: usize, max: usize) -> Value {
        let id = format!("b{}", self.ids.len());
        self.ids.push(id.clone());
        let d = &mut *self.d;
        let mut kind = match d.below(8) {
            0 => d.of(Kind::ALL),
            1 => d.of(&[Kind::Class, Kind::Table]),
            2 => Kind::Group,
            _ => d.of(&[Kind::Service, Kind::Component, Kind::Database, Kind::System]),
        };
        if depth > 0 && d.chance(6) {
            kind = d.of(&[Kind::Column, Kind::Field, Kind::Note, Kind::Text, Kind::Ink]);
        }
        let (w, h) = match kind {
            Kind::Column | Kind::Field | Kind::Method => (900.0, d.between(30.0, 90.0)),
            _ if self.wild && d.chance(3) => (d.size(1e-3, 1e6), d.size(1e-3, 1e6)),
            _ => (d.between(60.0, 420.0), d.between(40.0, 300.0)),
        };
        let mut place = || {
            if self.wild && d.chance(4) {
                d.between(-1.0, 1.0) * d.size(1.0, 1e7)
            } else {
                d.between(0.0, 760.0)
            }
        };
        let (x, y) = (place(), place());
        let mut b = json!({"id": id, "kind": kind.as_str(), "name": d.of(&WORDS), "x": x, "y": y, "w": w, "h": h});
        if d.chance(3) {
            b["desc"] = d.of(&WORDS).into();
        }
        if d.chance(4) {
            b["shape"] = d.of(Shape::ALL).as_str().into();
        }
        if d.chance(4) {
            b["icon"] = icons::all()[d.below(icons::all().len())].name.into();
        }
        if d.chance(10) {
            b["img"] = d.of(&["dot", "flag", "broken", "nothing"]).into();
        }
        if d.chance(4) {
            b["color"] = d.of(Color::ALL).as_str().into();
        }
        match kind {
            Kind::Text => b["fs"] = d.between(8.0, 60.0).into(),
            Kind::Ink => {
                b["sw"] = d.between(1.0, 12.0).into();
                // Points go from 0 to 1000 across, and as far down as the box is high.
                let tall = 1000.0 * h / w;
                let n = d.below(9);
                b["pts"] = (0..n)
                    .flat_map(|_| [d.between(0.0, 1000.0), d.between(0.0, tall)])
                    .collect();
            }
            _ => {}
        }
        let mut kids = Vec::new();
        if !matches!(kind, Kind::Text | Kind::Ink | Kind::Note) && depth < max {
            for _ in 0..d.below(4) {
                kids.push(self.one_box(depth + 1, max));
            }
        }
        if kids.is_empty() && self.d.chance(5) {
            let lines = 1 + self.d.below(12);
            let code: Vec<&str> = (0..lines).map(|_| self.d.of(&WORDS)).collect();
            b["code"] = code.join("\n").into();
        }
        b["kids"] = kids.into();
        b
    }

    fn diagram(&mut self) -> Value {
        let max = self.d.below(6);
        let many = 1 + self.d.below(7);
        let kids: Vec<Value> = (0..many).map(|_| self.one_box(1, max)).collect();
        let mut edges = Vec::new();
        let arrows = if self.d.chance(4) {
            0
        } else {
            self.d.below(self.ids.len() * 2)
        };
        for i in 0..arrows {
            let d = &mut *self.d;
            let mut e =
                json!({"id": format!("e{i}"), "from": d.of(&self.ids), "to": d.of(&self.ids)});
            if d.chance(2) {
                e["label"] = d.of(&WORDS).into();
            }
            if d.chance(4) {
                e["dash"] = 1.into();
            }
            if d.chance(3) {
                e["tail"] = d.of(End::ALL).as_str().into();
                e["head"] = d.of(End::ALL).as_str().into();
            }
            if d.chance(5) {
                e["color"] = d.of(Color::ALL).as_str().into();
            }
            if d.chance(5) {
                let n = 1 + d.below(4);
                e["via"] = (0..n)
                    .map(|_| json!([d.between(-100.0, 1100.0), d.between(-100.0, 1100.0)]))
                    .collect();
            }
            edges.push(e);
        }
        json!({
            "version": 3,
            "root": {"id": "root", "kind": "system", "name": "Made by chance", "x": 0, "y": 0, "w": 1000, "h": 640, "kids": kids},
            "edges": edges,
            "assets": {
                "dot": {"name": "dot", "src": RED_DOT, "ratio": 1},
                "flag": {"name": "flag", "src": FLAG, "ratio": 0.6667},
                "broken": {"name": "broken", "src": BROKEN, "ratio": 1},
            },
        })
    }
}

fn ids_in(v: &Value, out: &mut Vec<String>) {
    out.extend(v["id"].as_str().map(str::to_owned));
    for kid in v["kids"].as_array().into_iter().flatten() {
        ids_in(kid, out);
    }
}

fn scene(d: &mut Dice) -> Case {
    let diagram = if d.chance(5) {
        serde_json::from_str(d.of(&REAL)).expect("a recorded diagram")
    } else {
        let wild = d.chance(6);
        Maker {
            d,
            ids: Vec::new(),
            wild,
        }
        .diagram()
    };
    let mut boxes = Vec::new();
    ids_in(&diagram["root"], &mut boxes);
    let edges: Vec<String> = diagram["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e["id"].as_str()?.to_owned()))
        .collect();
    let steps = (0..d.below(9)).map(|_| act(d, &boxes, &edges)).collect();
    let (w, h) = d.of(&[
        (640.0, 400.0),
        (800.0, 500.0),
        (420.0, 560.0),
        (100.0, 80.0),
    ]);
    Case::Scene {
        w,
        h,
        scale: d.of(&[1.0, 1.0, 1.25, 2.0]),
        dark: d.chance(3),
        diagram,
        steps,
    }
}

fn act(d: &mut Dice, boxes: &[String], edges: &[String]) -> Act {
    let part = |d: &mut Dice| d.between(0.0, 1.0);
    match d.below(24) {
        0..=5 => {
            let by = if d.chance(4) {
                d.size(0.01, 100.0)
            } else {
                d.size(0.7, 1.5)
            };
            Act::Zoom(part(d), part(d), by)
        }
        6..=8 => Act::Pan(d.between(-300.0, 300.0), d.between(-200.0, 200.0)),
        9..=12 => Act::Frame(d.of(boxes), d.size(0.2, 5.0)),
        13 => Act::Fly(d.of(boxes), part(d)),
        14 => Act::Resize(d.between(1.0, 900.0), d.between(1.0, 600.0)),
        15 => Act::Pick((0..d.below(3)).map(|_| d.of(boxes)).collect()),
        16 if !edges.is_empty() => Act::Arrow(d.of(edges)),
        17 => {
            let all = if edges.is_empty() || d.chance(2) {
                boxes
            } else {
                edges
            };
            Act::Mark(d.of(all), d.below(4) as u8)
        }
        18 => Act::Dark(d.chance(2)),
        19 => Act::Rename(d.of(boxes), d.of(&WORDS).into()),
        20 | 21 => Act::Move(
            d.of(boxes),
            d.between(-100.0, 900.0),
            d.between(-100.0, 900.0),
        ),
        22 => Act::Size(d.of(boxes), d.between(1.0, 700.0), d.between(1.0, 700.0)),
        23 => Act::Delete(d.of(boxes)),
        _ => Act::Pan(0.4, 0.3),
    }
}
