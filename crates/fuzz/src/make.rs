//! Makes cases by chance.

use infinigram_core::icons;
use infinigram_core::model::{Color, End, Kind, Shape};
use serde_json::{Value, json};
use std::f64::consts::{PI, TAU};

use crate::call::{Area, Call, Form, Paint, Pen, Point, Step};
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

/// The case with this number, a drawing or a diagram. The same number always makes the same case.
#[must_use]
pub fn case(seed: u64) -> Case {
    let mut dice = Dice::new(seed);
    if dice.chance(3) {
        drawing(&mut dice)
    } else {
        scene(&mut dice)
    }
}

// ---------- drawings ----------

fn paint(dice: &mut Dice) -> Paint {
    let (red, green, blue) = dice.of(&[
        (0, 0, 0),
        (255, 255, 255),
        (200, 55, 30),
        (18, 68, 77),
        (26, 95, 196),
        (255, 224, 138),
    ]);
    let alpha = if dice.chance(3) {
        dice.between(0.0, 1.0)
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

fn pen(dice: &mut Dice, dashes: bool) -> Pen {
    let width = dice.of(&[0.4, 0.5, 1.25, 1.6, 2.5, 6.0, 20.0]);
    Pen {
        paint: paint(dice),
        width,
        round: dice.chance(4),
        dash: (dashes && dice.chance(3)).then(|| dice.of(&[[6.0, 4.0], [8.0, 5.0], [7.0, 5.0]])),
    }
}

/// Somewhere on or near the picture.
fn spot(dice: &mut Dice, w: f64, h: f64) -> Point {
    let v = [
        dice.between(-0.2 * w, 1.2 * w),
        dice.between(-0.2 * h, 1.2 * h),
    ];
    if dice.chance(3) { v.map(f64::round) } else { v }
}

fn area(dice: &mut Dice, w: f64, h: f64) -> Area {
    let (rw, rh) = match dice.below(6) {
        0 => (dice.size(0.05, 4.0), dice.size(0.05, 4.0)),
        1 => (dice.size(500.0, 9000.0), dice.size(500.0, 9000.0)),
        _ => (dice.size(4.0, 500.0), dice.size(4.0, 400.0)),
    };
    let [x, y] = spot(dice, w, h);
    if dice.chance(2) {
        [x, y, rw, rh]
    } else {
        [x - rw / 2.0, y - rh / 2.0, rw, rh]
    }
}

/// The path of an arrow: level and upright by turns.
fn arrow(dice: &mut Dice, w: f64, h: f64) -> Vec<Step> {
    let mut pts = vec![spot(dice, w, h)];
    let mut level = dice.chance(2);
    for _ in 0..=dice.below(5) {
        let last = pts[pts.len() - 1];
        let to = if dice.chance(4) {
            let by = dice.of(&[0.3, 1.0, 3.0, 9.0, -0.3, -3.0, -9.0]);
            [last[0] + by, last[1] + by]
        } else {
            spot(dice, w, h)
        };
        pts.push(if level {
            [to[0], last[1]]
        } else {
            [last[0], to[1]]
        });
        level = !level;
    }
    let half = |a: Point, b: Point| (a[0] - b[0]).hypot(a[1] - b[1]) / 2.0;
    let size: f64 = dice.of(&[0.25, 0.6, 1.0]);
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

#[expect(
    clippy::manual_midpoint,
    reason = "a number has to go on making the same case, to the last bit"
)]
fn call(dice: &mut Dice, w: f64, h: f64) -> Call {
    let shape = |form, fill, pen| Call::Shape { form, fill, pen };
    // A fill, an outline or both.
    let look = |dice: &mut Dice, dashes| {
        let both = dice.below(3);
        (
            (both != 0).then(|| paint(dice)),
            (both != 1).then(|| pen(dice, dashes)),
        )
    };
    match dice.below(14) {
        0 => shape(Form::Rect(area(dice, w, h)), Some(paint(dice)), None),
        1..=3 => {
            let (at, (fill, pen)) = (area(dice, w, h), look(dice, /* dashes */ true));
            let radius = match dice.below(4) {
                0 => at[2].min(at[3]) / 2.0,
                1 => dice.of(&[0.0, 0.2, 3.0]),
                _ => 10f64.min(at[2] * 0.03),
            };
            shape(Form::Round(at, radius), fill, pen)
        }
        4 => {
            let ([x, y, rw, rh], (fill, pen)) = (area(dice, w, h), look(dice, /* dashes */ false));
            shape(
                Form::Ellipse([x + rw / 2.0, y + rh / 2.0], [rw / 2.0, rh / 2.0]),
                fill,
                pen,
            )
        }
        5 => {
            // The slanted outlines.
            let ([x, y, rw, rh], (fill, pen)) = (area(dice, w, h), look(dice, /* dashes */ true));
            let s = (rw * 0.16).min(rh * 0.4);
            let pts: Vec<Point> = match dice.below(3) {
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
            let ([x, y, rw, rh], (fill, pen)) = (area(dice, w, h), look(dice, /* dashes */ true));
            let (c, radii) = ([x + rw / 2.0, y + rh * 0.09], [rw / 2.0, rh * 0.09]);
            if dice.chance(3) {
                let steps = vec![Step::Arc(c, radii, 0.0, PI)];
                // Made even if it is not needed, so that a number goes on making the same case.
                let spare = self::pen(dice, /* dashes */ false);
                return shape(Form::Path(steps), None, pen.or(Some(spare)));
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
            let mut pen = pen(dice, /* dashes */ true);
            pen.width = dice.of(&[0.4, 1.6, 2.5]);
            shape(Form::Path(arrow(dice, w, h)), None, Some(pen))
        }
        9 => {
            // A freehand line.
            let far = dice.of(&[10.0, 60.0, 300.0]);
            let mut at = spot(dice, w, h);
            let mut steps = vec![Step::Move(at)];
            for _ in 0..dice.below(12) {
                let next = [
                    at[0] + dice.between(-far, far),
                    at[1] + dice.between(-far, far),
                ];
                steps.push(Step::Quad(
                    at,
                    [(at[0] + next[0]) / 2.0, (at[1] + next[1]) / 2.0],
                ));
                at = next;
            }
            steps.push(Step::Line(at));
            let mut pen = pen(dice, /* dashes */ false);
            pen.round = true;
            shape(Form::Path(steps), None, Some(pen))
        }
        10 => {
            // The ends of arrows, at any angle.
            let (z, a, size) = (
                spot(dice, w, h),
                dice.between(0.0, TAU),
                dice.of(&[0.25, 1.0, 4.0]),
            );
            let at = |back: f64, side: f64| {
                let (sin, cos) = a.sin_cos();
                [
                    z[0] - back * size * cos - side * size * sin,
                    z[1] - back * size * sin + side * size * cos,
                ]
            };
            let steps = match dice.below(3) {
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
            let mut pen = pen(dice, /* dashes */ false);
            pen.width = 1.6 * size;
            let fill = (!open && dice.chance(2)).then(|| paint(dice));
            shape(Form::Path(steps), fill, Some(pen))
        }
        11 => Call::Text {
            text: dice.of(&WORDS).into(),
            face: dice.below(5),
            px: dice.size(1.0, 400.0),
            at: spot(dice, w, h),
            align: dice.below(3) as u8,
            up: dice.chance(4),
            paint: paint(dice),
        },
        12 => {
            let icon = icons::all()[dice.below(icons::all().len())];
            Call::Icon {
                name: icon.name.into(),
                at: spot(dice, w, h),
                size: dice.size(1.0, 900.0),
                paint: paint(dice),
            }
        }
        _ => {
            let (id, src) = dice.of(&[("dot", RED_DOT), ("flag", FLAG)]);
            Call::Picture {
                id: id.into(),
                src: src.into(),
                at: area(dice, w, h),
                alpha: dice.of(&[1.0, 0.5]),
            }
        }
    }
}

fn drawing(dice: &mut Dice) -> Case {
    let (w, h) = dice.of(&[(400.0, 300.0), (640.0, 400.0), (90.0, 60.0)]);
    let mut calls = Vec::new();
    let mut deep = 0;
    for _ in 0..=dice.below(14) {
        if dice.chance(8) {
            calls.push(Call::Clip(area(dice, w, h)));
            deep += 1;
        } else if deep > 0 && dice.chance(4) {
            calls.push(Call::Unclip);
            deep -= 1;
        }
        calls.push(call(dice, w, h));
    }
    calls.extend((0..deep).map(|_| Call::Unclip));
    Case::Drawing {
        w,
        h,
        scale: dice.of(&[1.0, 1.0, 1.25, 1.5, 2.0]),
        calls,
    }
}

// ---------- diagrams ----------

struct Maker<'dice> {
    dice: &'dice mut Dice,
    ids: Vec<String>,
    /// Sizes and places as nobody would draw them, but a file or an AI app could hold.
    wild: bool,
}

impl Maker<'_> {
    fn one_box(&mut self, depth: usize, max: usize) -> Value {
        let id = format!("b{}", self.ids.len());
        self.ids.push(id.clone());
        let dice = &mut *self.dice;
        let mut kind = match dice.below(8) {
            0 => dice.of(Kind::ALL),
            1 => dice.of(&[Kind::Class, Kind::Table]),
            2 => Kind::Group,
            _ => dice.of(&[Kind::Service, Kind::Component, Kind::Database, Kind::System]),
        };
        if depth > 0 && dice.chance(6) {
            kind = dice.of(&[Kind::Column, Kind::Field, Kind::Note, Kind::Text, Kind::Ink]);
        }
        let (w, h) = match kind {
            Kind::Column | Kind::Field | Kind::Method => (900.0, dice.between(30.0, 90.0)),
            _ if self.wild && dice.chance(3) => (dice.size(1e-3, 1e6), dice.size(1e-3, 1e6)),
            _ => (dice.between(60.0, 420.0), dice.between(40.0, 300.0)),
        };
        let mut place = || {
            if self.wild && dice.chance(4) {
                dice.between(-1.0, 1.0) * dice.size(1.0, 1e7)
            } else {
                dice.between(0.0, 760.0)
            }
        };
        let (x, y) = (place(), place());
        let mut b = json!({"id": id, "kind": kind.as_str(), "name": dice.of(&WORDS), "x": x, "y": y, "w": w, "h": h});
        if dice.chance(3) {
            b["desc"] = dice.of(&WORDS).into();
        }
        if dice.chance(4) {
            b["shape"] = dice.of(Shape::ALL).as_str().into();
        }
        if dice.chance(4) {
            b["icon"] = icons::all()[dice.below(icons::all().len())].name.into();
        }
        if dice.chance(10) {
            b["img"] = dice.of(&["dot", "flag", "broken", "nothing"]).into();
        }
        if dice.chance(4) {
            b["color"] = dice.of(Color::ALL).as_str().into();
        }
        match kind {
            Kind::Text => b["fs"] = dice.between(8.0, 60.0).into(),
            Kind::Ink => {
                b["sw"] = dice.between(1.0, 12.0).into();
                // Points go from 0 to 1000 across, and as far down as the box is high.
                let tall = 1000.0 * h / w;
                let n = dice.below(9);
                b["pts"] = (0..n)
                    .flat_map(|_| [dice.between(0.0, 1000.0), dice.between(0.0, tall)])
                    .collect();
            }
            _ => {}
        }
        let mut kids = Vec::new();
        if !matches!(kind, Kind::Text | Kind::Ink | Kind::Note) && depth < max {
            for _ in 0..dice.below(4) {
                kids.push(self.one_box(depth + 1, max));
            }
        }
        if kids.is_empty() && self.dice.chance(5) {
            let lines = 1 + self.dice.below(12);
            let code: Vec<&str> = (0..lines).map(|_| self.dice.of(&WORDS)).collect();
            b["code"] = code.join("\n").into();
        }
        b["kids"] = kids.into();
        b
    }

    fn diagram(&mut self) -> Value {
        let max = self.dice.below(6);
        let many = 1 + self.dice.below(7);
        let kids: Vec<Value> = (0..many).map(|_| self.one_box(1, max)).collect();
        let mut edges = Vec::new();
        let arrows = if self.dice.chance(4) {
            0
        } else {
            self.dice.below(self.ids.len() * 2)
        };
        for i in 0..arrows {
            let dice = &mut *self.dice;
            let mut e = json!({"id": format!("e{i}"), "from": dice.of(&self.ids), "to": dice.of(&self.ids)});
            if dice.chance(2) {
                e["label"] = dice.of(&WORDS).into();
            }
            if dice.chance(4) {
                e["dash"] = 1.into();
            }
            if dice.chance(3) {
                e["tail"] = dice.of(End::ALL).as_str().into();
                e["head"] = dice.of(End::ALL).as_str().into();
            }
            if dice.chance(5) {
                e["color"] = dice.of(Color::ALL).as_str().into();
            }
            if dice.chance(5) {
                let n = 1 + dice.below(4);
                e["via"] = (0..n)
                    .map(|_| json!([dice.between(-100.0, 1100.0), dice.between(-100.0, 1100.0)]))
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

fn scene(dice: &mut Dice) -> Case {
    let diagram = if dice.chance(5) {
        serde_json::from_str(dice.of(&REAL)).expect("a recorded diagram")
    } else {
        let wild = dice.chance(6);
        Maker {
            dice,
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
    let steps = (0..dice.below(9))
        .map(|_| act(dice, &boxes, &edges))
        .collect();
    let (w, h) = dice.of(&[
        (640.0, 400.0),
        (800.0, 500.0),
        (420.0, 560.0),
        (100.0, 80.0),
    ]);
    Case::Scene {
        w,
        h,
        scale: dice.of(&[1.0, 1.0, 1.25, 2.0]),
        dark: dice.chance(3),
        diagram,
        steps,
    }
}

fn act(dice: &mut Dice, boxes: &[String], edges: &[String]) -> Act {
    let part = |dice: &mut Dice| dice.between(0.0, 1.0);
    match dice.below(24) {
        0..=5 => {
            let by = if dice.chance(4) {
                dice.size(0.01, 100.0)
            } else {
                dice.size(0.7, 1.5)
            };
            Act::Zoom(part(dice), part(dice), by)
        }
        6..=8 => Act::Pan(dice.between(-300.0, 300.0), dice.between(-200.0, 200.0)),
        9..=12 => Act::Frame(dice.of(boxes), dice.size(0.2, 5.0)),
        13 => Act::Fly(dice.of(boxes), part(dice)),
        14 => Act::Resize(dice.between(1.0, 900.0), dice.between(1.0, 600.0)),
        15 => Act::Pick((0..dice.below(3)).map(|_| dice.of(boxes)).collect()),
        16 if !edges.is_empty() => Act::Arrow(dice.of(edges)),
        17 => {
            let all = if edges.is_empty() || dice.chance(2) {
                boxes
            } else {
                edges
            };
            Act::Mark(dice.of(all), dice.below(4) as u8)
        }
        18 => Act::Dark(dice.chance(2)),
        19 => Act::Rename(dice.of(boxes), dice.of(&WORDS).into()),
        20 | 21 => Act::Move(
            dice.of(boxes),
            dice.between(-100.0, 900.0),
            dice.between(-100.0, 900.0),
        ),
        22 => Act::Size(
            dice.of(boxes),
            dice.between(1.0, 700.0),
            dice.between(1.0, 700.0),
        ),
        23 => Act::Delete(dice.of(boxes)),
        _ => Act::Pan(0.4, 0.3),
    }
}
