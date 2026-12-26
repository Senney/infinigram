//! The counterpart of `test/boxes.mjs`: what each type of box and each shape does when a person works with it,
//! compared with `recordings/looks/boxes.json`.

mod common;

use std::sync::{Mutex, MutexGuard};

use common::{App, Report};
use infinigram_core::model::{Diagram, Kind, Shape};
use infinigram_draw::Pt;
use infinigram_editor::{Command, Item, Key, LibraryItem, OutlineRow};
use serde_json::{Map, Value, json};

const KINDS: [&str; 19] = [
    "system",
    "app",
    "service",
    "component",
    "class",
    "field",
    "method",
    "step",
    "state",
    "database",
    "table",
    "column",
    "queue",
    "external",
    "actor",
    "group",
    "note",
    "text",
    "ink",
];
const SHAPES: [&str; 7] = [
    "pill", "ellipse", "diamond", "hexagon", "slant", "cylinder", "icon",
];

/// A box as `box()` in `test/scenes.mjs` makes it.
fn made(kind: &str, at: [f64; 4], more: &Value) -> Value {
    let [_, _, w, h] = at;
    let mut extra = json!({"name": format!("A {kind}")});
    if kind == "text" {
        extra["fs"] = (h * 0.5).into();
    }
    if kind == "ink" {
        extra["sw"] = 3.into();
        extra["pts"] = json!([0, 0, 300, (900.0 * h) / w, 600, 100, 1000, (1000.0 * h) / w]);
    }
    for (k, v) in more.as_object().expect("an object") {
        extra[k] = v.clone();
    }
    common::node("one", kind, at, extra)
}

/// Opens a diagram with one unit as one pixel.
fn open(kids: Vec<Value>) -> App {
    let mut app = App::new(
        common::diagram_of(kids, json!([]), 1000.0, 800.0),
        1280.0,
        800.0,
    );
    app.look("root", 540.0, 340.0, 1.0);
    app
}

fn rounded(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

/// How many boxes there are and what is selected.
fn state(app: &App) -> Value {
    let diagram = app.editor.diagram();
    let chosen: Vec<Value> = app
        .editor
        .store()
        .selected()
        .iter()
        .map(|&n| {
            let b = &diagram[n];
            let mut v = json!({"kind": b.kind.as_str(), "name": b.name});
            if let Some(shape) = b.shape {
                v["shape"] = shape.as_str().into();
            }
            if let Some(icon) = &b.icon {
                v["icon"] = icon.as_str().into();
            }
            if let Some(fs) = b.font_size.filter(|&v| v != 0.0) {
                v["fs"] = rounded(fs).into();
            }
            v["size"] = json!([rounded(b.w), rounded(b.h)]);
            v["in"] = diagram[diagram.up(n).expect("the box is not the outermost one")]
                .name
                .as_str()
                .into();
            v
        })
        .collect();
    json!({"boxes": diagram.walk(diagram.root()).count(), "chosen": chosen})
}

fn corner(app: &App) -> (f64, f64) {
    let r = app
        .editor
        .view()
        .rect(app.editor.diagram(), app.box_of("one"));
    (r.right(), r.bottom())
}

#[expect(clippy::needless_pass_by_value, reason = "made where it is passed")]
/// All that can be done to one closed box.
fn try_out(kind: &str, more: Value) -> Value {
    let (w, h) = (
        150.0,
        if ["field", "method", "column"].contains(&kind) {
            40.0
        } else {
            110.0
        },
    );
    let described = || {
        let mut extra = json!({"name": "One", "desc": "Words"});
        for (k, v) in more.as_object().expect("an object") {
            extra[k] = v.clone();
        }
        vec![made(kind, [400.0, 300.0, w, h], &extra)]
    };
    // Ink is only there where its line is.
    let spot = |app: &App| {
        if kind == "ink" {
            let (r, b) = corner(app);
            (r - w + 1.0, b - h + 1.0)
        } else {
            app.middle("one")
        }
    };
    let mut got = Map::new();

    let mut app = open(described());
    let (x, y) = spot(&app);
    app.click(x, y);
    let properties = app.editor.properties();
    let mut panel = Vec::new();
    if let Some(p) = &properties {
        for (name, shown) in [
            ("one", p.one.is_some()),
            ("arrow", p.arrow.is_some()),
            ("many", p.many.is_some()),
            ("fly", p.zoom_and_icon),
            ("bicon", p.zoom_and_icon),
            ("bdup", p.duplicate_and_wrap),
        ] {
            if shown {
                panel.push(name);
            }
        }
    }
    let shown_type = properties
        .as_ref()
        .and_then(|p| p.one.as_ref())
        .map(|one| one.kind.as_str());
    got.insert(
        "click".into(),
        json!({"chosen": app.editor.store().selected().len(), "panel": panel, "type": shown_type}),
    );
    app.wait(400.0);
    let (x, y) = spot(&app);
    let menu: Vec<&str> = app
        .editor
        .context_menu(Pt { x, y })
        .iter()
        .filter_map(|item| match item {
            Item::Entry { text, .. } => Some(*text),
            Item::Separator => None,
        })
        .collect();
    got.insert("menu".into(), json!(menu));

    let mut app = open(described());
    app.select(&["one"]);
    let c = corner(&app);
    app.drag(c, (c.0 + 60.0, c.1 + 10.0));
    let resized = state(&app)["chosen"]
        .as_array()
        .expect("a list")
        .first()
        .map(|n| {
            let mut size = n["size"].as_array().expect("a list").clone();
            if let Some(fs) = n.get("fs") {
                size.push(fs.clone());
            }
            Value::Array(size)
        });
    got.insert("resized".into(), resized.unwrap_or(Value::Null));

    let mut app = open(described());
    app.select(&["one"]);
    let m = app.middle("one");
    app.drag((m.0 + w / 2.0 + 16.0, m.1), (m.0 + 330.0, m.1 + 4.0));
    if app.editor.text_field().is_some() {
        app.key(Key::Escape);
    }
    let mut pulled = state(&app);
    pulled["arrows"] = app.editor.diagram().edges().len().into();
    got.insert("pulled".into(), pulled);

    let mut app = open(described());
    app.select(&["one"]);
    app.key(Key::F2);
    let renames = app.editor.text_field().is_some();
    got.insert("renames".into(), renames.into());
    if renames {
        app.editor.set_text("Now two");
        app.mods.shift = true;
        // Where Shift+Enter is not taken, the text field gets it and makes a new line.
        let taken = app.key(Key::Enter);
        app.mods.shift = false;
        if !taken {
            app.editor.set_text("Now two\nlines");
            app.key(Key::Enter);
        }
        assert!(app.editor.text_field().is_none());
        got.insert("renamed".into(), state(&app)["chosen"][0].clone());
    }

    let mut app = open(described());
    app.click(1200.0, 740.0);
    app.wait(400.0);
    let (x, y) = if kind == "ink" {
        let (r, b) = corner(&app);
        (r - w + 1.0, b - h + 1.0)
    } else {
        app.middle("one")
    };
    app.click(x, y);
    app.click(x, y);
    let double = if app.editor.text_field().is_some() {
        "renames".to_owned()
    } else {
        app.wait(2200.0);
        format!(
            "in {}",
            app.editor
                .breadcrumbs()
                .last()
                .expect("the way has at least the whole diagram")
                .label
        )
    };
    got.insert("doubleClick".into(), double.into());

    let mut extra = json!({"name": "One"});
    for (k, v) in more.as_object().expect("an object") {
        if k != "icon" {
            extra[k] = v.clone();
        }
    }
    let mut app = open(vec![made(kind, [200.0, 150.0, 700.0, 480.0], &extra)]);
    app.ch('b');
    app.drag((480.0, 420.0), (620.0, 520.0));
    if app.editor.text_field().is_some() {
        app.key(Key::Enter);
    }
    got.insert("drawnInside".into(), state(&app)["chosen"].clone());

    Value::Object(got)
}

const FILE: &str = "recordings/looks/boxes.json";

/// The tests run side by side, and with `UPDATE=1` each may write the one file.
static TURN: Mutex<()> = Mutex::new(());

/// Waits until no other test reads or writes the file.
fn turn() -> MutexGuard<'static, ()> {
    TURN.lock()
        .expect("the file is read and written without a panic")
}

fn recorded() -> Value {
    let _turn = turn();
    common::json(FILE)
}

#[expect(clippy::needless_pass_by_value, reason = "made where it is passed")]
/// Saves what came out now in the place of what was recorded under a name.
fn keep(name: &str, got: Value) {
    let _turn = turn();
    let mut all = common::json(FILE);
    all[name] = ordered(&got, &all[name]);
    common::save(FILE, &common::pretty(&all));
}

/// With the keys in the order they were in, so that only what changed shows as changed.
fn ordered(got: &Value, was: &Value) -> Value {
    match got {
        Value::Object(map) => {
            let old = was.as_object().into_iter().flat_map(Map::keys);
            let new = map.keys().filter(|&k| was.get(k).is_none());
            let keys = old.filter(|&k| map.contains_key(k)).chain(new);
            let entry = |k: &String| (k.clone(), ordered(&map[k], &was[k]));
            Value::Object(keys.map(entry).collect())
        }
        Value::Array(list) => {
            let entry = |(i, v)| ordered(v, &was[i]);
            Value::Array(list.iter().enumerate().map(entry).collect())
        }
        other => other.clone(),
    }
}

/// The same as recorded, or with `UPDATE=1` recorded anew.
fn check(was: &Value, name: &str, got: Value) {
    if common::updating() && sorted(&got) != sorted(&was[name]) {
        keep(name, got);
    } else {
        assert_eq!(sorted(&got), sorted(&was[name]), "{name}");
    }
}

/// Compares with what is recorded under a name, telling each part that differs.
fn same(report: &mut Report, was: &Value, name: &str, got: Value) {
    let expected = &was[name];
    if common::updating() && got != *expected {
        return keep(name, got);
    }
    if let (Some(got), Some(expected)) = (got.as_object(), expected.as_object()) {
        let mut keys: Vec<&String> = got.keys().chain(expected.keys()).collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            report.checked += 1;
            report.same(
                || format!("{name} {key}"),
                got.get(key).map(Value::to_string),
                expected.get(key).map(Value::to_string),
            );
        }
    } else {
        report.checked += 1;
        report.same(|| name.to_owned(), got.to_string(), expected.to_string());
    }
}

/// Objects compare by their keys, not by the order these were written in.
fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort();
            Value::Object(keys.iter().map(|&k| (k.clone(), sorted(&map[k]))).collect())
        }
        Value::Array(list) => Value::Array(list.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

#[test]
fn types_and_shapes_do_what_they_did() {
    let was = sorted(&recorded());
    let mut r = Report::default();
    for kind in KINDS {
        same(
            &mut r,
            &was,
            &format!("type {kind}"),
            sorted(&try_out(kind, json!({}))),
        );
    }
    for shape in SHAPES {
        let got = try_out("component", json!({"shape": shape, "icon": "server"}));
        same(&mut r, &was, &format!("shape {shape}"), sorted(&got));
    }
    r.finish("types and shapes");
}

#[test]
fn everything_in_the_library_is_placed_as_before() {
    let was = recorded();
    let mut app = open(Vec::new());
    let shelf = app.editor.shelf("");
    assert!(shelf.add_own && shelf.prompt.is_none() && shelf.nothing.is_none());
    let mut placed = Map::new();
    let items: Vec<&LibraryItem> = shelf.sections.iter().flat_map(|s| &s.items).collect();
    for (i, item) in items.into_iter().enumerate() {
        app.editor.pick_item(item);
        app.drain();
        let diagram = app.editor.diagram();
        let b = &diagram[app.editor.store().selected()[0]];
        let mut parts = vec![b.kind.as_str().to_owned()];
        parts.extend(b.shape.map(|s| s.as_str().to_owned()));
        parts.extend(b.icon.clone());
        parts.push(format!("{} by {}", rounded(b.w), rounded(b.h)));
        parts.extend(b.color.map(|c| c.as_str().to_owned()));
        placed.insert(format!("{i} {}", item.name), parts.join(", ").into());
        app.command('z');
        assert_eq!(app.editor.diagram().len(), 1);
    }
    check(&was, "library", placed.into());
}

#[test]
fn the_type_list_and_changing_a_type() {
    let was = recorded();
    let list: Vec<String> = infinigram_editor::kind_options()
        .map(|(k, label)| format!("{}: {label}", k.as_str()))
        .collect();
    check(&was, "type list", json!(list));
    let mut app = open(vec![made(
        "service",
        [100.0, 100.0, 200.0, 150.0],
        &json!({}),
    )]);
    app.select(&["one"]);
    app.run(Command::SetKind(Kind::Table));
    assert_eq!(app.editor.diagram()[app.box_of("one")].kind, Kind::Table);
    app.run(Command::SetShape(Some(Shape::Pill)));
    assert_eq!(
        app.editor.diagram()[app.box_of("one")].shape,
        Some(Shape::Pill)
    );
}

fn all_kinds() -> App {
    let kids = KINDS
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            let at = [(i % 5) as f64 * 200.0, (i / 5) as f64 * 180.0, 150.0, 110.0];
            let mut b = made(kind, at, &json!({"name": format!("My {kind}")}));
            b["id"] = format!("k{i}").into();
            b
        })
        .collect();
    open(kids)
}

#[test]
fn ink_text_and_notes_are_not_in_the_outline_but_can_be_found() {
    let was = recorded();
    let mut app = all_kinds();
    let rows: Vec<String> = app
        .editor
        .outline()
        .rows
        .iter()
        .map(|row| match row {
            OutlineRow::Box { name, kind, .. } => format!("{name}{kind}"),
            OutlineRow::More { text, .. } => text.clone(),
        })
        .collect();
    check(&was, "outline", json!(rows));
    let found: Vec<String> = app
        .editor
        .find("my")
        .iter()
        .map(|f| format!("{}\n{}", f.name, f.about))
        .collect();
    check(&was, "found", json!(found));
}

#[test]
fn tidy_leaves_notes_beside_their_boxes_and_lays_rows_in_a_column() {
    let was = recorded();
    let laid = |host: &str, kids: Vec<Value>| -> Value {
        let mut outer = made(host, [100.0, 80.0, 800.0, 600.0], &json!({"kids": kids}));
        outer["id"] = "host".into();
        let mut app = open(vec![outer]);
        app.run(Command::Tidy);
        // And again from inside it.
        let r = app
            .editor
            .view()
            .frame(app.editor.diagram(), app.box_of("host"));
        app.editor.look(r);
        app.select(&[]);
        app.run(Command::Tidy);
        let diagram = app.editor.diagram();
        json!(
            diagram
                .kids(app.box_of("host"))
                .iter()
                .map(|&k| {
                    let b = &diagram[k];
                    json!([
                        b.kind.as_str(),
                        rounded(b.x),
                        rounded(b.y),
                        rounded(b.w),
                        rounded(b.h)
                    ])
                })
                .collect::<Vec<_>>()
        )
    };
    let numbered = |mut boxes: Vec<Value>| {
        for (i, b) in boxes.iter_mut().enumerate() {
            b["id"] = format!("t{i}").into();
        }
        boxes
    };
    let mut mixed: Vec<Value> = ["component", "component", "group", "queue"]
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let at = [i as f64 * 90.0, 100.0 + i as f64 * 60.0, 260.0, 180.0];
            made(k, at, &json!({}))
        })
        .collect();
    mixed.extend(
        ["note", "text", "ink"]
            .iter()
            .enumerate()
            .map(|(i, k)| made(k, [40.0 + i as f64 * 300.0, 560.0, 120.0, 80.0], &json!({}))),
    );
    let columns = [3.0, 1.0, 2.0]
        .iter()
        .map(|&v| {
            let name = json!({"name": format!("c{v}")});
            made("column", [40.0, v * 130.0, 900.0, 60.0], &name)
        })
        .collect();
    let tables = [1.0, 2.0, 3.0]
        .iter()
        .map(|&v| made("table", [v * 80.0, v * 60.0, 200.0, 160.0], &json!({})))
        .collect();
    let got = json!({
        "service": laid("service", numbered(mixed)),
        "table": laid("table", numbered(columns)),
        "database": laid("database", numbered(tables)),
    });
    check(&was, "tidy", got);
}

#[test]
fn a_diagram_can_be_empty() {
    let mut app = App::new(Diagram::blank(), 800.0, 600.0);
    assert_eq!(app.editor.find("x"), [] as [infinigram_editor::Found; 0]);
    assert_eq!(app.editor.breadcrumbs().len(), 1);
    app.run(Command::LevelAbove);
    assert_eq!(
        app.notices,
        ["Draw something first. Then a level can go above it."]
    );
}
