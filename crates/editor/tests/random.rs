//! Thousands of pointer, key and command events picked by chance, on diagrams of every sort. Nothing may panic,
//! undoing everything has to give the first diagram back byte for byte, and redoing the last.

mod common;

use std::ops::Range;
use std::thread;

use common::App;
use infinigram_core::model::{BoxId, Color, Diagram, End, Kind, Shape};
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Pt, pt};
use infinigram_editor::{
    Align, Button, Command, ExportKind, Incoming, Item, Key, LibraryItem, Mods, OutlineRow,
    Pointer, PointerKind, Reply, Stride, Theme, Tool, Wheel,
};

use serde::Deserialize;
use serde_json::{Deserializer, Value, json};
/// The same numbers every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * ((self.next() >> 11) as f64 / (1u64 << 53) as f64)
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
    fn of<T: Clone>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())].clone()
    }
}

fn some_box(app: &App, dice: &mut Dice) -> BoxId {
    let diagram = app.editor.diagram();
    // Mostly from what is near, as a person would.
    if !dice.chance(4) {
        let here: Vec<BoxId> = diagram
            .walk(diagram.root())
            .filter(|&n| {
                let r = app.editor.view().rect(diagram, n);
                r.w > 8.0 && r.w < 3000.0 && r.right() > 0.0 && r.x < 1280.0 && r.bottom() > 0.0
            })
            .take(60)
            .collect();
        if !here.is_empty() {
            return dice.of(&here);
        }
    }
    let all: Vec<BoxId> = diagram.walk(diagram.root()).collect();
    dice.of(&all)
}

/// Somewhere worth pressing: on a box, its corner, beside it, on a dot, or anywhere.
fn spot(app: &mut App, dice: &mut Dice) -> Pt {
    let dots = app.editor.overlay(Theme::Light).dots;
    if !dots.is_empty() && dice.chance(5) {
        return dice.of(&dots).at;
    }
    let n = some_box(app, dice);
    let r = app.editor.view().rect(app.editor.diagram(), n);
    let p = match dice.below(8) {
        0 => (r.right(), r.bottom()),
        1 => (r.right() + 16.0, r.y + r.h / 2.0),
        2 => (r.x + r.w / 2.0, r.y - 16.0),
        3 => (r.x + r.w / 2.0, r.y + r.h / 2.0),
        4 | 5 => (
            r.x + dice.between(0.0, r.w.max(1.0)),
            r.y + dice.between(0.0, r.h.max(1.0)),
        ),
        _ => (dice.between(0.0, 1280.0), dice.between(0.0, 800.0)),
    };
    Pt {
        x: p.0.clamp(-200.0, 1500.0),
        y: p.1.clamp(-200.0, 1000.0),
    }
}

fn mods(dice: &mut Dice) -> Mods {
    Mods {
        shift: dice.chance(6),
        alt: dice.chance(8),
        ctrl: dice.chance(10),
        meta: dice.chance(30),
    }
}

const WORDS: [&str; 8] = [
    "",
    " ",
    "Orders",
    "two\nlines",
    "Zürich 東京 🙂",
    "</script>",
    "#a",
    "a very long name that goes on and on and on past the edge of any box it is put on",
];

fn command(app: &App, dice: &mut Dice) -> Command {
    let words = |dice: &mut Dice| dice.of(&WORDS).to_owned();
    let ends = [
        End::Nothing,
        End::Arrow,
        End::One,
        End::Many,
        End::ZeroMany,
        End::Diamond,
    ];
    match dice.below(52) {
        0 | 50 => Command::Undo,
        1 => Command::Redo,
        2 => Command::Copy,
        3 => Command::Cut,
        4 => Command::Paste,
        5 => Command::Duplicate,
        6 => Command::Delete,
        7 => Command::Group,
        8 => Command::Align(dice.of(&Align::ALL)),
        9 => Command::BringToFront,
        10 => Command::SendToBack,
        11 => Command::Nudge {
            dx: dice.of(&[-1, 0, 1]),
            dy: dice.of(&[-1, 0, 1]),
            stride: if dice.chance(2) {
                Stride::Big
            } else {
                Stride::Small
            },
        },
        12 => Command::Tidy,
        13 if dice.chance(5) => Command::LevelAbove,
        14 => Command::Fit,
        15 => Command::FlyTo(some_box(app, dice)),
        16 => Command::FlyInto(some_box(app, dice)),
        17 => Command::Enter,
        18 => Command::StepOut,
        20 => Command::ZoomBy(dice.of(&[1.6, 1.0 / 1.6, 1.3, 20.0, 0.05])),
        21 => Command::SelectAll,
        22 => Command::SetColor(dice.of(&[None, Some(Color::Red), Some(Color::Dark)])),
        23 => Command::SetKind(dice.of(&[
            Kind::Service,
            Kind::Table,
            Kind::Note,
            Kind::Text,
            Kind::Group,
            Kind::Column,
        ])),
        24 => Command::SetShape(dice.of(&[None, Some(Shape::Pill), Some(Shape::Icon)])),
        25 => Command::SetName(words(dice)),
        26 => Command::SetDescription(words(dice)),
        27 => Command::SetCode(words(dice)),
        28 => Command::SetLabel(words(dice)),
        29 => Command::SetDiagramName(words(dice)),
        30 => Command::SetDashed(dice.chance(2)),
        31 => Command::SetTail(dice.of(&ends)),
        32 => Command::SetHead(dice.of(&ends)),
        33 => Command::SwapDirection,
        34 => Command::AutomaticPath,
        35 => Command::AddPoint {
            index: dice.below(3),
            at: pt(dice.between(0.0, 1280.0), dice.between(0.0, 800.0)),
        },
        36 => Command::RemovePoint(dice.below(3)),
        37 => Command::Rename,
        38 => Command::PickIcon,
        39 => Command::RemoveIcon,
        40 => Command::Tool(dice.of(&Tool::ALL)),
        41 => Command::Find,
        42 => Command::Tour,
        43 => Command::ShowSuggestion,
        44 => Command::HideSuggestion,
        45 => Command::NextChange,
        46 => Command::Accept,
        47 => Command::Reject,
        48 => Command::Save,
        49 => Command::Export(ExportKind::Svg),
        _ => Command::Escape,
    }
}

fn request(app: &App, dice: &mut Dice) -> Value {
    let diagram = app.editor.diagram();
    let name = |dice: &mut Dice| {
        if dice.chance(8) {
            "#nothing".to_owned()
        } else {
            format!("#{}", diagram[some_box(app, dice)].id)
        }
    };
    let args = match dice.below(8) {
        0 => return json!({"tool": "outline", "args": {"depth": dice.below(9)}}),
        1 => return json!({"tool": "find", "args": {"text": dice.of(&WORDS)}}),
        2 => return json!({"tool": "read", "args": {"box": name(dice)}}),
        3 => return json!({"tool": "picture", "args": {"box": name(dice)}}),
        4 => return json!({"tool": "show", "args": {"box": name(dice)}}),
        5 => {
            return json!({"tool": "suggestion_status", "args": {"wait_seconds": dice.below(3)}});
        }
        _ => {
            let changes: Vec<Value> = (0..=dice.below(4))
                .map(|i| match dice.below(5) {
                    0 => json!({"do": "add", "in": name(dice), "name": "New thing", "type": "Service",
                                "key": format!("k{i}")}),
                    1 => json!({"do": "connect", "from": name(dice), "to": name(dice), "label": "asks"}),
                    2 => json!({"do": "set", "box": name(dice), "name": "Renamed"}),
                    3 => json!({"do": "move", "box": name(dice), "in": name(dice)}),
                    _ => json!({"do": "delete", "box": name(dice)}),
                })
                .collect();
            json!({"changes": changes, "summary": "By chance", "replace": dice.chance(2)})
        }
    };
    json!({"tool": "suggest_changes", "args": args, "client": "claude-code"})
}

/// One thing that can happen.
fn happen(app: &mut App, dice: &mut Dice, clip: &mut Option<String>) {
    app.time += dice.of(&[1.0, 16.0, 100.0, 500.0]);
    let id = 1 + dice.below(3) as u64;
    let kind = dice.of(&[
        PointerKind::Mouse,
        PointerKind::Mouse,
        PointerKind::Pen,
        PointerKind::Touch,
    ]);
    let button = dice.of(&[
        Button::Left,
        Button::Left,
        Button::Left,
        Button::Left,
        Button::Middle,
        Button::Right,
    ]);
    let pointer = |app: &mut App, dice: &mut Dice, at: Pt| Pointer {
        id: if kind == PointerKind::Touch { id } else { 1 },
        kind,
        button,
        mods: mods(dice),
        ..Pointer::new(at.x, at.y, app.time)
    };
    match dice.below(100) {
        // A whole click or drag, which gets further than loose events do.
        0..22 => {
            let from = spot(app, dice);
            let mut p = pointer(app, dice, from);
            p.id = 1;
            app.editor.pointer_down(p);
            app.drain();
            if !dice.chance(3) {
                let to = spot(app, dice);
                for step in 1..=1 + dice.below(3) {
                    let f = step as f64 / 3.0;
                    p.at = Pt {
                        x: from.x + (to.x - from.x) * f,
                        y: from.y + (to.y - from.y) * f,
                    };
                    p.time += 16.0;
                    let trail = [from, p.at];
                    app.editor
                        .pointer_move(p, if dice.chance(2) { &trail } else { &[] });
                    app.drain();
                }
            }
            app.time = p.time + 8.0;
            p.time = app.time;
            if !dice.chance(15) {
                app.editor.pointer_up(p);
            }
            if dice.chance(6) {
                // Again at once, for a double-click.
                app.editor.pointer_down(p);
                app.editor.pointer_up(p);
            }
        }
        22..28 => {
            let at = spot(app, dice);
            let p = pointer(app, dice, at);
            app.editor.pointer_down(p);
        }
        28..36 => {
            let at = spot(app, dice);
            let p = pointer(app, dice, at);
            app.editor.pointer_move(p, &[]);
        }
        36..41 => {
            let at = spot(app, dice);
            let p = pointer(app, dice, at);
            app.editor.pointer_up(p);
        }
        41 => app.editor.pointer_cancel(id),
        42..52 => {
            let key = dice.of(&[
                Key::Char('v'),
                Key::Char('b'),
                Key::Char('a'),
                Key::Char('t'),
                Key::Char('p'),
                Key::Char('0'),
                Key::Char('f'),
                Key::Char(' '),
                Key::Char('z'),
                Key::Char('y'),
                Key::Char('d'),
                Key::Char('g'),
                Key::Char('k'),
                Key::Char('T'),
                Key::Char('c'),
                Key::Char('x'),
                Key::Char('+'),
                Key::Char('-'),
                Key::Escape,
                Key::Escape,
                Key::Enter,
                Key::Delete,
                Key::Backspace,
                Key::F2,
                Key::Left,
                Key::Right,
                Key::Up,
                Key::Down,
            ]);
            let held = mods(dice);
            app.editor.key(key, held);
            if key == Key::Char(' ') && !dice.chance(3) {
                app.editor.key_up(key);
            }
        }
        52..68 => {
            let c = command(app, dice);
            app.editor.enabled(&c);
            app.run(c);
        }
        68..72 => {
            let turn = Wheel {
                delta_mode: dice.below(3) as u32,
                delta_x: dice.of(&[0.0, 0.0, 40.0, -3.0]),
                delta_y: dice.of(&[-120.0, 120.0, 3.0, -1.0, 4000.0]),
                ctrl: dice.chance(4),
                shift: dice.chance(8),
                meta: dice.chance(20),
            };
            let at = spot(app, dice);
            app.editor.wheel(turn, at);
        }
        72..78 => {
            let ms = dice.of(&[16.0, 100.0, 700.0, 3000.0]);
            app.wait(ms);
        }
        78..82 => {
            if app.editor.text_field().is_some() {
                app.editor.set_text(dice.of(&WORDS));
                match dice.below(4) {
                    0 => app.editor.commit_text(),
                    1 => app.editor.cancel_text(),
                    _ => {}
                }
            }
        }
        82..84 => {
            let at = spot(app, dice);
            let items = app.editor.context_menu(at);
            let entries: Vec<Command> = items
                .into_iter()
                .filter_map(|i| match i {
                    Item::Entry { command, .. } => Some(command),
                    Item::Separator => None,
                })
                .collect();
            if !entries.is_empty() {
                let c = dice.of(&entries);
                app.run(c);
            }
        }
        84..86 => {
            *clip = app.editor.clip_text().or_else(|| clip.take());
            match (&*clip, dice.below(3)) {
                (Some(text), 0 | 1) => app.editor.paste_text(text),
                _ => app.editor.paste_text(dice.of(&WORDS)),
            }
        }
        86..90 => {
            let items: Vec<LibraryItem> = app
                .editor
                .shelf(dice.of(&["", "data", "zzz", "user"]))
                .sections
                .into_iter()
                .flat_map(|s| s.items)
                .collect();
            if !items.is_empty() {
                let item = dice.of(&items);
                if dice.chance(2) {
                    app.editor.pick_item(&item);
                } else {
                    let at = spot(app, dice);
                    app.editor.drop_item(&item, at);
                }
            }
            if dice.chance(5) {
                app.editor.close_library();
            }
        }
        90 => {
            let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\">\
                       <circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
            let file = Incoming::Text {
                file: dice.of(&["a.svg", "b.excalidrawlib", "c.txt"]).to_owned(),
                text: dice.of(&[svg, "{}", ""]).to_owned(),
            };
            let at = dice.chance(2).then(|| spot(app, dice));
            app.editor.add_pictures(vec![file], at);
            if dice.chance(3) {
                let _ = app.editor.import_sql(
                    "create table a (id int primary key, b int references a, s text check (s in ('x','y')));",
                    dice.of(&WORDS),
                );
            }
        }
        91..94 => {
            let what = request(app, dice);
            let reply = app.editor.answer(&what, app.time);
            if let Reply::Picture(job) = reply {
                let mut surface = SvgSurface::new(1200.0, 800.0, common::measured());
                app.editor.paint_picture(&job, &mut surface, Theme::Dark);
            }
        }
        94..97 => {
            // What the panels read, and what is pressed in them.
            app.editor.properties();
            app.editor.breadcrumbs();
            app.editor.zoom_label();
            app.editor.hint();
            app.editor.review_bar();
            let rows = app.editor.outline().rows;
            app.editor.find(dice.of(&WORDS));
            if let Some(list) = app.editor.links() {
                let others: Vec<BoxId> = list
                    .groups
                    .iter()
                    .flat_map(|g| g.rows.iter().map(|r| r.other))
                    .collect();
                if !others.is_empty() && dice.chance(2) {
                    app.editor.follow_link(dice.of(&others));
                }
            }
            if !rows.is_empty()
                && let OutlineRow::Box { node, .. } = dice.of(&rows)
            {
                if dice.chance(2) {
                    app.editor.toggle_row(node);
                } else {
                    app.editor.go_to(node);
                }
            }
        }
        97 => {
            app.picture();
        }
        98 => {
            let (w, h) = dice.of(&[(1280.0, 800.0), (300.0, 100.0), (901.0, 600.0), (0.0, 0.0)]);
            app.editor.resize(w, h, dice.of(&[0.0, 276.0]));
            app.editor.set_review_height(dice.of(&[0.0, 152.0]));
            app.editor.resize(1280.0, 800.0, 0.0);
        }
        _ => match dice.below(6) {
            0 => app.editor.set_field_focus(dice.chance(3)),
            1 => app.editor.set_dialog_open(dice.chance(4)),
            2 => app.editor.set_read_only(dice.chance(6)),
            3 => app.editor.set_wheel_pans(dice.chance(2)),
            4 => app.editor.set_reduced_motion(dice.chance(2)),
            _ => app.editor.blur(),
        },
    }
    app.drain();
}

/// Lets go of everything, so that the history can be walked.
fn settle(app: &mut App) {
    app.editor.set_dialog_open(false);
    app.editor.set_read_only(false);
    for id in 1..=3 {
        app.editor.pointer_cancel(id);
    }
    app.editor.blur();
    app.editor.cancel_text();
    app.editor.set_field_focus(false);
    app.run(Command::HideSuggestion);
    app.run(Command::Reject);
    app.editor.stop();
    app.drain();
}

/// Byte for byte. The one difference let through is the order of keys: a property that was taken away and comes
/// back is written after the others, as it is in the app of today, whose objects keep keys that way.
fn same_text(now: &str, was: &str, what: &str) {
    if now == was {
        return;
    }
    let read = |s: &str| {
        let mut de = Deserializer::from_str(s);
        de.disable_recursion_limit();
        <Value as Deserialize>::deserialize(&mut de).expect("a saved diagram is JSON")
    };
    let at = now
        .bytes()
        .zip(was.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| now.len().min(was.len()));
    let around = |s: &str| {
        let end = (at + 150).min(s.len());
        String::from_utf8_lossy(&s.as_bytes()[at.saturating_sub(150)..end]).into_owned()
    };
    assert!(
        now.len() == was.len() && read(now) == read(was),
        "{what}, at {at}\n was {}\n now {}",
        around(was),
        around(now)
    );
}

/// Says which event it was, if it is dropped because that event panicked.
struct TellWhere<'name> {
    name: &'name str,
    seed: u64,
    event: usize,
}

impl Drop for TellWhere<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            eprintln!("{}, seed {}, event {}", self.name, self.seed, self.event);
        }
    }
}

fn run(name: &str, seed: u64, events: usize) -> usize {
    let start = match name {
        "sample" => common::sample(),
        "empty" => Diagram::blank(),
        _ => common::diagram(&format!("recordings/corpus/{name}.izd")),
    };
    let mut app = App::new(start, 1280.0, 800.0);
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut clip = None;
    let first = app.editor.to_json();
    for event in 0..events {
        let _tell = TellWhere { name, seed, event };
        happen(&mut app, &mut dice, &mut clip);
    }
    settle(&mut app);
    // What was undone along the way is brought back first: the last diagram is the newest there is.
    while app.editor.enabled(&Command::Redo) {
        app.run(Command::Redo);
    }
    let last = app.editor.to_json();
    let mut steps = 0;
    while app.editor.enabled(&Command::Undo) {
        app.run(Command::Undo);
        steps += 1;
    }
    // The history keeps 500 steps: with more than that the first diagram would be gone.
    assert!(steps < 500, "{name}, seed {seed}: {steps} steps");
    same_text(
        &app.editor.to_json(),
        &first,
        &format!("{name}, seed {seed}: not undone"),
    );
    while app.editor.enabled(&Command::Redo) {
        app.run(Command::Redo);
    }
    same_text(
        &app.editor.to_json(),
        &last,
        &format!("{name}, seed {seed}: not redone"),
    );
    steps
}

fn several(names: &[&str], seeds: Range<u64>, events: usize) {
    let mut steps = 0;
    for name in names {
        for seed in seeds.clone() {
            steps += run(name, seed, events);
        }
    }
    // Something has to have happened for this to show anything.
    assert!(steps > 40 * names.len(), "{steps} steps");
}

#[test]
fn on_the_sample() {
    several(&["sample"], 0..6, 700);
}

#[test]
fn on_an_empty_diagram() {
    several(&["empty"], 100..106, 700);
}

#[test]
fn on_an_overview_and_busy_arrows() {
    several(&["system-overview", "busy-arrows"], 200..203, 600);
}

#[test]
fn on_deep_and_data() {
    several(&["deep-nesting", "database"], 300..303, 600);
}

#[test]
fn on_every_box_shape_and_picture() {
    several(
        &[
            "every-box",
            "every-shape",
            "notes-and-pictures",
            "arrows-to-shapes",
        ],
        400..402,
        500,
    );
}
