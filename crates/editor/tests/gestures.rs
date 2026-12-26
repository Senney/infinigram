//! Replays `recordings/tests/gestures.json`: the same pointer and key events go into an editor, and what it then says,
//! draws and changes is compared with what the TypeScript app did (`recordings/looks/gestures.json` for the words).

mod common;

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use common::{App, Report};
use infinigram_core::model::{BoxId, Diagram};
use infinigram_draw::Pt;
use infinigram_draw::svg::SvgSurface;
use infinigram_editor::{Button, Command, Key, Pointer, PointerKind, Reply, Theme, Wheel};
use infinigram_scene::{Layouter, paint_overlay};
use serde_json::{Map, Value, json};

/// JavaScript's `Math.round`.
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// A number as JavaScript writes it, for those of the recording.
fn js(v: f64) -> String {
    if v == 0.0 { "0".into() } else { v.to_string() }
}

/// What the diagram was like when a gesture began, and the names given to new things.
struct Began {
    was: HashMap<String, String>,
    ids: Vec<(String, String)>,
    start: String,
    flat: Map<String, Value>,
}

fn name(was: &HashMap<String, String>, ids: &mut Vec<(String, String)>, id: &str) -> String {
    if was.contains_key(id) {
        return id.to_owned();
    }
    if let Some((_, name)) = ids.iter().find(|(made, _)| made == id) {
        return name.clone();
    }
    let name = format!("new{}", ids.len() + 1);
    ids.push((id.to_owned(), name.clone()));
    name
}

/// One line for each box and arrow, in the diagram's order.
fn things(
    diagram: &Diagram,
    was: &HashMap<String, String>,
    ids: &mut Vec<(String, String)>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for n in diagram.walk(diagram.root()) {
        let b = &diagram[n];
        let r: Vec<String> = [b.x, b.y, b.w, b.h]
            .iter()
            .map(|v| js(round(v * 10.0) / 10.0))
            .collect();
        let parent = diagram
            .up(n)
            .map_or_else(|| "-".into(), |p| name(was, ids, &diagram[p].id));
        let mut line = format!(
            "{} \"{}\" in {parent} at {}",
            b.kind.as_str(),
            b.name,
            r.join(",")
        );
        if let Some(fs) = b.font_size.filter(|&v| v != 0.0) {
            write!(line, " size {fs:.1}").expect("writing to a string cannot fail");
        }
        if let Some(pts) = &b.points {
            let many = if pts.len() > 8 {
                "many".into()
            } else {
                pts.len().to_string()
            };
            write!(line, " with {many} numbers").expect("writing to a string cannot fail");
        }
        out.push((b.id.to_string(), line));
    }
    for &e in diagram.edges() {
        let a = &diagram[e];
        let mut line = format!(
            "arrow {} to {}",
            name(was, ids, &a.from),
            name(was, ids, &a.to)
        );
        if let Some(via) = &a.via {
            let via: Vec<String> = via
                .iter()
                .map(|p| format!("{},{}", js(round(p.x)), js(round(p.y))))
                .collect();
            write!(line, " through {}", via.join(" and "))
                .expect("writing to a string cannot fail");
        }
        out.push((a.id.to_string(), line));
    }
    out
}

/// Every box, without its boxes but with where it is, and every arrow.
fn flat(diagram: &Diagram) -> Map<String, Value> {
    let file: Value = serde_json::from_str(&diagram.to_json()).expect("a saved diagram is JSON");
    let mut out = Map::new();
    let mut left = vec![(file["root"].clone(), Value::Null, 0)];
    while let Some((mut b, parent, index)) = left.pop() {
        let kids = b
            .as_object_mut()
            .expect("an object")
            .remove("kids")
            .expect("every box in a file has a list of kids");
        let id = b["id"].clone();
        for (i, kid) in kids.as_array().expect("a list").iter().enumerate() {
            left.push((kid.clone(), id.clone(), i));
        }
        if !parent.is_null() {
            b["parent"] = parent;
            b["index"] = index.into();
        }
        out.insert(id.as_str().expect("a string").to_owned(), b);
    }
    for e in file["edges"].as_array().expect("a list") {
        out.insert(
            format!("arrow {}", e["id"].as_str().expect("a string")),
            e.clone(),
        );
    }
    out
}

fn began(diagram: &Diagram) -> Began {
    let mut was: HashMap<String, String> = diagram
        .walk(diagram.root())
        .map(|n| diagram[n].id.to_string())
        .chain(diagram.edges().iter().map(|&e| diagram[e].id.to_string()))
        .map(|id| (id, String::new()))
        .collect();
    let lines = things(diagram, &was, &mut Vec::new());
    was.extend(lines);
    Began {
        was,
        ids: Vec::new(),
        start: diagram.to_json(),
        flat: flat(diagram),
    }
}

fn state(app: &mut App, began: &mut Began) -> String {
    let diagram = app.editor.diagram();
    let now = things(diagram, &began.was, &mut began.ids);
    let was = &began.was;
    let ids = &mut began.ids;
    let changed: Vec<String> = now
        .iter()
        .filter(|(id, line)| was.get(id) != Some(line))
        .map(|(id, line)| format!("{}: {line}", name(was, ids, id)))
        .collect();
    let there: HashSet<&str> = now.iter().map(|(id, _)| id.as_str()).collect();
    let mut gone: Vec<&String> = was
        .keys()
        .filter(|id| !there.contains(id.as_str()))
        .collect();
    gone.sort();
    let selected: Vec<String> = app
        .editor
        .store()
        .selected()
        .iter()
        .map(|&n| name(was, ids, &diagram[n].id))
        .collect();
    let selected = if !selected.is_empty() {
        selected.join(" ")
    } else if let Some(e) = app.editor.store().selected_edge() {
        format!("arrow {}", name(was, ids, &diagram[e].id))
    } else {
        "nothing".into()
    };
    let r = app.editor.view().rect(diagram, diagram.root());
    let mut parts = vec![
        format!("selected {selected}"),
        format!("cursor {}", app.editor.cursor().css()),
        format!("tool t{}", app.editor.tool().key()),
        format!(
            "root at {},{},{}",
            js(round(r.x)),
            js(round(r.y)),
            js(round(r.w))
        ),
    ];
    let held: BoxId = app.editor.view().camera.box_id;
    if held != diagram.root() {
        parts.push(format!(
            "view held in {}",
            name(was, ids, &diagram[held].id)
        ));
    }
    if let Some(field) = app.editor.text_field() {
        parts.push(format!("typing \"{}\"", field.text));
    }
    if app.field_focus {
        parts.push("typing the label".into());
    }
    parts.extend(changed);
    parts.extend(gone.iter().map(|id| format!("{id}: gone")));
    parts.join("; ")
}

/// Ours against theirs, with new ids matched up as they are met.
fn same_value(
    ours: &Value,
    theirs: &Value,
    old: &HashMap<String, String>,
    names: &mut HashMap<String, String>,
) -> bool {
    match (ours, theirs) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().expect("a number") - b.as_f64().expect("a number")).abs() < 1e-6
        }
        (Value::String(a), Value::String(b)) => {
            if old.contains_key(a) || !a.starts_with('n') || a.len() < 8 {
                a == b
            } else {
                names.entry(a.clone()).or_insert_with(|| b.clone()) == b
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b, old, names))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| same_value(v, w, old, names)))
        }
        (a, b) => a == b,
    }
}

const SHIFT: &str = "Shift";

struct Play {
    app: App,
    /// Where the last dot step put the pointer.
    place: (f64, f64),
    fingers: Vec<(f64, f64)>,
    /// A right-click menu is open.
    menu: bool,
}

impl Play {
    fn finger(&mut self, i: usize, at: (f64, f64)) -> Pointer {
        self.app.time += 1.0;
        Pointer {
            id: 10 + i as u64,
            kind: PointerKind::Touch,
            mods: self.app.mods,
            ..Pointer::new(at.0, at.1, self.app.time)
        }
    }

    fn touch(&mut self, to: Vec<(f64, f64)>) {
        let was = std::mem::take(&mut self.fingers);
        match to.len().cmp(&was.len()) {
            Ordering::Greater => {
                for (i, &at) in to.iter().enumerate().skip(was.len()) {
                    let p = self.finger(i, at);
                    self.app.editor.pointer_down(p);
                    self.app.drain();
                }
            }
            Ordering::Less => {
                for (i, &at) in was.iter().enumerate().skip(to.len()) {
                    let p = self.finger(i, at);
                    self.app.editor.pointer_up(p);
                    self.app.drain();
                }
            }
            Ordering::Equal => {
                for (i, &at) in to.iter().enumerate() {
                    if at != was[i] {
                        let p = self.finger(i, at);
                        self.app.editor.pointer_move(p, &[]);
                        self.app.drain();
                    }
                }
            }
        }
        self.fingers = to;
    }

    fn step(&mut self, step: &Value) {
        if let Some(key) = step.as_str() {
            let (sign, what) = key.split_at(1);
            match (sign, what) {
                ("+", SHIFT) => self.app.mods.shift = true,
                ("-", SHIFT) => self.app.mods.shift = false,
                ("+", "Alt") => self.app.mods.alt = true,
                ("-", "Alt") => self.app.mods.alt = false,
                ("+", "Space") => {
                    self.app.ch(' ');
                }
                ("-", "Space") => {
                    self.app.editor.key_up(Key::Char(' '));
                    self.app.drain();
                }
                _ if key == "cancel" => {
                    for i in 0..self.fingers.len() {
                        self.app.editor.pointer_cancel(10 + i as u64);
                        self.app.drain();
                    }
                    self.fingers.clear();
                }
                // Escape closes an open menu, which the window does before the editor hears of it.
                _ if key == "Escape" => {
                    if !std::mem::take(&mut self.menu) {
                        self.app.key(Key::Escape);
                    }
                }
                _ => {
                    self.app.ch(key.chars().next().expect("a key is named"));
                }
            }
            return;
        }
        let a = common::list(step);
        let at = |i: usize| common::num(&a[i]);
        let button = |i: usize| match a.get(i).and_then(Value::as_str) {
            Some("middle") => Button::Middle,
            Some("right") => Button::Right,
            _ => Button::Left,
        };
        match common::str(&a[0]) {
            "touch" => {
                let to = a[1..]
                    .iter()
                    .map(|p| (common::num(&p[0]), common::num(&p[1])))
                    .collect();
                self.touch(to);
            }
            "select" => {
                let ids: Vec<&str> = a[1..].iter().map(common::str).collect();
                self.app.select(&ids);
            }
            "pick" => self.app.pick(common::str(&a[1])),
            "hover" => self.app.move_to(at(1), at(2)),
            "dot" => {
                let e = self
                    .app
                    .editor
                    .diagram()
                    .find_edge(common::str(&a[1]))
                    .expect("the diagram has that arrow");
                let view = self.app.editor.view();
                let diagram = self.app.editor.diagram();
                let mut layouter = Layouter::default();
                let selected = self.app.editor.store().selected_edge();
                let scene = view.scene(diagram, &[], selected, None);
                let layout = layouter.layout(&scene, &mut common::measured());
                let dot = infinigram_scene::dots(view, diagram, layout, e)[at(2) as usize];
                self.place = (dot.at.x, dot.at.y);
                self.app.down(dot.at.x, dot.at.y, Button::Left);
            }
            "down" => {
                let pressed = button(3);
                self.app.down(at(1), at(2), pressed);
                // The system asks for the menu as the right button goes down.
                if pressed == Button::Right {
                    let (x, y) = self.app.mouse;
                    self.menu = !self.app.editor.context_menu(Pt { x, y }).is_empty();
                    self.app.drain();
                }
            }
            "to" => {
                let (mut x, mut y) = (at(1), at(2));
                if a.len() > 3 {
                    (x, y) = (self.place.0 + x, self.place.1 + y);
                }
                self.app.move_to(x, y);
            }
            "up" => self.app.up(button(1)),
            "click" => self.app.click(at(1), at(2)),
            "pan" => {
                let mut cam = self.app.editor.view().camera;
                cam.x += at(1);
                self.app.editor.look(cam);
                self.app.drain();
            }
            "wheel" => {
                let turn = Wheel {
                    delta_y: at(1),
                    ..Wheel::default()
                };
                let (x, y) = self.app.mouse;
                self.app.editor.wheel(turn, Pt { x, y });
                self.app.drain();
            }
            "wait" => self.app.wait(at(1)),
            "suggest" => {
                // The bar of the recording is this tall: where flights ended there tells it.
                self.app.editor.set_review_height(152.0);
                let reply = self.app.editor.answer(
                    &json!({"tool": "suggest_changes", "client": "A test", "args": {
                        "summary": "To test",
                        "changes": [{"do": "set", "box": "#C", "name": "Archive"}],
                    }}),
                    self.app.time,
                );
                assert!(matches!(&reply, Reply::Now(a) if !a.error), "{reply:?}");
                self.app.drain();
                self.app.wait(3000.0);
                self.app.look("root", 640.0, 400.0, 1.0);
            }
            "reject" => self.app.run(Command::Reject),
            other => panic!("unknown step {other}"),
        }
    }
}

/// The ids of new things are random, so they are saved as `new1`, `new2`, …, the same ones that the lines call them.
fn renamed_ids(
    v: &Value,
    old: &HashMap<String, String>,
    names: &mut Vec<(String, String)>,
) -> Value {
    let new_id = |s: &str| !old.contains_key(s) && s.starts_with('n') && s.len() >= 8;
    match v {
        Value::String(s) if new_id(s) => name(old, names, s).into(),
        Value::Array(a) => a.iter().map(|v| renamed_ids(v, old, names)).collect(),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| {
                    let k = match k.strip_prefix("arrow ") {
                        Some(id) if new_id(id) => format!("arrow {}", name(old, names, id)),
                        None if new_id(k) => name(old, names, k),
                        _ => k.clone(),
                    };
                    (k, renamed_ids(v, old, names))
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

#[expect(clippy::needless_pass_by_value, reason = "made where it is passed")]
/// Writes the gestures back, in the form they are in: the words to one file and everything else to the other.
fn keep(all: &Value, cases: Vec<Value>, lines: &Value) {
    let head: String = all
        .as_object()
        .expect("the recording is an object")
        .iter()
        .filter(|(k, _)| *k != "cases")
        .flat_map(|(k, v)| ["\"", k, "\":", &v.to_string(), ",\n"].map(str::to_owned))
        .collect();
    let cases: Vec<String> = cases.iter().map(Value::to_string).collect();
    let cases = cases.join(",\n");
    common::save(
        "recordings/tests/gestures.json",
        &format!("{{{head}\"cases\":[\n{cases}\n]}}\n"),
    );
    common::save("recordings/looks/gestures.json", &common::pretty(lines));
}

#[test]
fn gestures_do_what_they_did() {
    let all = common::json("recordings/tests/gestures.json");
    let lines = common::json("recordings/looks/gestures.json");
    // What `UPDATE=1` writes back.
    let (mut kept, mut new_lines, mut retaken) = (Vec::new(), lines.clone(), false);
    let (w, h) = (common::num(&all["W"]), common::num(&all["H"]));
    let mut r = Report::default();
    let mut drawn = Report::default();
    let cases = common::list(&all["cases"]);
    // A new gesture has no lines until it is saved.
    if !common::updating() {
        assert_eq!(cases.len(), lines.as_object().expect("an object").len());
    }
    let recorded_list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let (mut moments, mut ops_checked) = (0, 0);
    for case in cases {
        let title = common::str(&case["name"]);
        let diagram =
            Diagram::from_json(&all["diagram"].to_string()).expect("the test's diagram is sound");
        let mut play = Play {
            app: App::new(diagram, w, h),
            place: (0.0, 0.0),
            fingers: Vec::new(),
            menu: false,
        };
        play.app.look("root", 640.0, 400.0, 1.0);
        play.app.move_to(640.0, 720.0);
        play.app.editor.record_changes();
        let mut began = began(play.app.editor.diagram());
        let recorded = &recorded_list(&case["overlays"]);
        let before = (r.failed.len(), drawn.failed.len());
        let mut said = Vec::new();
        let see = |play: &mut Play, began: &mut Began, said: &mut Vec<String>, what: &str| {
            let over = play.app.editor.overlay(Theme::Light);
            let mut surface = SvgSurface::new(w, h, common::measured());
            paint_overlay(&mut surface, &over, Theme::Light, w, h);
            said.push(format!("{what}: {}", state(&mut play.app, began)));
            surface.into_svg("")
        };
        let mut overlays = Vec::new();
        for step in common::list(&case["steps"]) {
            if step == "see" || step == "picture" {
                overlays.push(see(&mut play, &mut began, &mut said, "then"));
            } else {
                play.step(step);
            }
        }
        overlays.push(see(&mut play, &mut began, &mut said, "in the end"));
        let ops = play.app.editor.take_changes();

        // What was changed, in full.
        let now = flat(play.app.editor.diagram());
        let changed: Map<String, Value> = now
            .iter()
            .filter(|(k, v)| began.flat.get(*k) != Some(*v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let removed: Vec<&String> = began
            .flat
            .keys()
            .filter(|k| !now.contains_key(*k))
            .collect();

        // Stop typing, then take back the one step that it made, if any.
        play.app.editor.commit_text();
        play.app.drain();
        if play.app.editor.to_json() == began.start {
            said.push("nothing changed".into());
        } else {
            play.app.run(Command::Undo);
            said.push(if play.app.editor.to_json() == began.start {
                "one undo takes it back".into()
            } else {
                "one undo does not take all of it back".into()
            });
        }
        said.push(format!(
            "more to undo: {}",
            play.app.editor.store().can_undo()
        ));

        let theirs = recorded_list(&lines[title]);
        let theirs: Vec<&str> = theirs.iter().map(common::str).collect();
        r.same(|| format!("{title}: lines"), said.len(), theirs.len());
        for (i, (ours, theirs)) in said.iter().zip(&theirs).enumerate() {
            r.checked += 1;
            r.same(|| format!("{title} line {i}"), ours.as_str(), *theirs);
        }
        drawn.same(
            || format!("{title}: overlays"),
            overlays.len(),
            recorded.len(),
        );
        for (i, (ours, theirs)) in overlays.iter().zip(recorded).enumerate() {
            moments += 1;
            common::compare_svg(
                &mut drawn,
                &format!("{title} #{i}"),
                ours,
                common::str(theirs),
            );
        }
        // New ids are matched up across the changes and their outcome.
        let mut names: HashMap<String, String> = began.ids.iter().cloned().collect();
        let old = &began.was;
        let theirs = &recorded_list(&case["ops"]);
        r.same(|| format!("{title}: changes made"), ops.len(), theirs.len());
        for (i, (ours, theirs)) in ops.iter().zip(theirs).enumerate() {
            ops_checked += 1;
            let ours = serde_json::to_value(ours).expect("changes can be written as JSON");
            if !same_value(&ours, theirs, old, &mut names) {
                r.fail(format!(
                    "{title} change {i}:\n    ours   {ours}\n    theirs {theirs}"
                ));
            }
        }
        let whole = changed.clone();
        let renamed: Map<String, Value> = changed
            .into_iter()
            .map(|(k, v)| {
                let k = names.get(&k).cloned().unwrap_or(k);
                (k, v)
            })
            .collect();
        let theirs = &case["changed"].as_object().cloned().unwrap_or_default();
        let same = renamed.len() == theirs.len()
            && renamed.iter().all(|(k, v)| {
                let k = match k.strip_prefix("arrow ") {
                    Some(id) => format!("arrow {}", names.get(id).map_or(id, String::as_str)),
                    None => k.clone(),
                };
                theirs
                    .get(&k)
                    .is_some_and(|w| same_value(v, w, old, &mut names))
            });
        if !same {
            r.fail(format!(
                "{title}: changed\n    ours   {}\n    theirs {}",
                Value::Object(renamed),
                case["changed"]
            ));
        }
        let theirs = recorded_list(&case["removed"]);
        let mut theirs: Vec<&str> = theirs.iter().map(common::str).collect();
        theirs.sort_unstable();
        let mut removed: Vec<&str> = removed.into_iter().map(String::as_str).collect();
        removed.sort_unstable();
        r.same(|| format!("{title}: removed"), removed.clone(), theirs);

        let differs = (r.failed.len(), drawn.failed.len()) != before;
        if common::updating() && differs {
            r.failed.truncate(before.0);
            drawn.failed.truncate(before.1);
            let mut new = case.clone();
            new["overlays"] = overlays.into();
            new["ops"] = renamed_ids(
                &serde_json::to_value(&ops).expect("changes can be written as JSON"),
                old,
                &mut began.ids,
            );
            new["changed"] = renamed_ids(&Value::Object(whole), old, &mut began.ids);
            new["removed"] = removed.into();
            new_lines[title] = said.into();
            kept.push(new);
            retaken = true;
        } else {
            kept.push(case.clone());
        }
    }
    if retaken {
        keep(&all, kept, &new_lines);
    }
    println!(
        "{} gestures, {moments} overlays, {ops_checked} changes",
        cases.len()
    );
    let lines = r.passed("lines and changes");
    let overlays = drawn.passed("overlays");
    assert!(lines && overlays);
}
