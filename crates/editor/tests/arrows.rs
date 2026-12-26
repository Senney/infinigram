//! The counterpart of `test/arrows.mjs`. Where arrows and labels go and what a point hits is checked in the scene's
//! tests; here the editor is in between: its dots, its pictures, suggested changes and clicks.

mod common;

use common::{App, Report};
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Pt, Size};
use infinigram_editor::{Command, PictureJob, Reply, Theme, Wheel};
use infinigram_scene::Layouter;
use serde_json::{Value, json};

fn open(name: &str) -> App {
    let mut app = App::new(
        common::diagram(&format!("recordings/corpus/{name}.izd")),
        1280.0,
        800.0,
    );
    app.drain();
    app
}

/// Looks at a box, and so much closer than when it fills the window.
fn stand(app: &mut App, id: &str, closer: f64) {
    app.editor.stop();
    let mut at = app
        .editor
        .view()
        .frame(app.editor.diagram(), app.box_of(id));
    app.editor.look(at);
    at = app.editor.view().camera;
    at.scale *= closer;
    app.editor.look(at);
    app.drain();
}

fn export(app: &mut App) -> String {
    let Size { w, h } = app.editor.export_size();
    let mut surface = SvgSurface::new(w, h, common::measured());
    app.editor.paint_export(&mut surface, Theme::Light);
    surface.into_svg("")
}

/// Every dot of the first forty arrows, each picked in turn.
#[test]
fn the_dots_of_a_picked_arrow_are_where_they_were() {
    let stops: [(&str, &[(&str, f64)]); 4] = [
        (
            "system-overview",
            &[
                ("root", 1.0),
                ("root", 1.7),
                ("root", 2.6),
                ("zone", 1.0),
                ("lending", 0.7),
                ("lending", 1.0),
                ("due", 1.0),
                ("db", 0.8),
                ("t1", 1.0),
            ],
        ),
        (
            "busy-arrows",
            &[
                ("root", 1.0),
                ("root", 2.0),
                ("a", 0.4),
                ("wall", 0.5),
                ("f", 0.3),
                ("l7", 0.2),
            ],
        ),
        (
            "deep-nesting",
            &[("root", 1.0), ("d1", 1.0), ("d2", 1.3), ("d5", 0.8)],
        ),
        ("database", &[("root", 1.0), ("root", 2.2), ("root", 5.0)]),
    ];
    let mut r = Report::default();
    for (name, stops) in stops {
        let mut app = open(name);
        for (i, &(id, closer)) in stops.iter().enumerate() {
            let at = format!("arrows-{name}-{}", i + 1);
            stand(&mut app, id, closer);
            let theirs = common::text(&format!("recordings/looks/{at}-dots.txt"));
            let edges: Vec<_> = app
                .editor
                .diagram()
                .edges()
                .iter()
                .copied()
                .take(40)
                .collect();
            for (e, was) in edges.into_iter().zip(theirs.lines()) {
                app.editor.select(&[], Some(e));
                let list: Vec<String> = app
                    .editor
                    .overlay(Theme::Light)
                    .dots
                    .iter()
                    .map(|d| {
                        let kind = if d.solid { "point" } else { "pull" };
                        let round = |v: f64| (v + 0.5).floor() as i64;
                        format!("{kind} {} at {},{}", d.i, round(d.at.x), round(d.at.y))
                    })
                    .collect();
                let got = format!("{}: {}", app.editor.diagram()[e].id, list.join("; "));
                r.checked += 1;
                r.same(|| at.clone(), got.as_str(), was);
            }
            app.editor.select(&[], None);
        }
    }
    r.finish("dots");
}

/// Text and order have to be the same as in `recordings/looks`, which leaves out what never changes. Numbers may differ
/// a little.
fn same_look(name: &str, svg: &str) {
    let numbers = |line: &str| -> (String, Vec<f64>) {
        let (mut words, mut list, mut n) = (String::new(), Vec::new(), String::new());
        for c in line.chars().chain(['\n']) {
            if c.is_ascii_digit() || (c == '.' && !n.is_empty()) || (c == '-' && n.is_empty()) {
                n.push(c);
                continue;
            }
            match n.parse::<f64>() {
                Ok(v) => {
                    list.push(v);
                    words.push('#');
                }
                Err(_) => words.push_str(&n),
            }
            n.clear();
            words.push(c);
        }
        (words, list)
    };
    let brief = |line: &str| {
        let mut line = line.to_owned();
        for attribute in ["xml:space", "dy", "stroke-linecap", "stroke-linejoin"] {
            if let Some(at) = line.find(&format!(" {attribute}=\"")) {
                let from = at + attribute.len() + 3;
                let end = from + line[from..].find('"').expect("the quote is closed") + 1;
                line.replace_range(at..end, "");
            }
        }
        if let Some(at) = line.find(" font-family=\"") {
            let from = at + " font-family=\"".len();
            let end = from + line[from..].find('"').expect("the quote is closed");
            let mono = if line[from..end].contains("Mono") {
                " mono"
            } else {
                ""
            };
            line.replace_range(at..=end, mono);
        }
        if line.starts_with("<path d=\"")
            && let Some(end) = line.find("\" transform")
        {
            line.replace_range(end.min(21)..end, "");
            line.replace_range(..5, "<icon");
        }
        line
    };
    let theirs = common::text(&format!("recordings/looks/{name}.svg.txt"));
    let ours: Vec<String> = svg.lines().map(brief).collect();
    let theirs: Vec<&str> = theirs.lines().collect();
    for (i, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        let ((s, m), (t, n)) = (numbers(a), numbers(b));
        assert!(
            s == t && m.iter().zip(&n).all(|(m, n)| (m - n).abs() <= 0.6),
            "{name} line {i}:\n  ours   {a:.300}\n  theirs {b:.300}"
        );
    }
    assert_eq!(ours.len(), theirs.len(), "{name}");
}

fn edits() -> Value {
    json!([
        {"do": "add", "in": "#zone", "name": "Archive", "type": "Database", "key": "a", "near": "#search"},
        {"do": "connect", "from": "#search", "to": "a", "label": "keeps old titles in"},
        {"do": "set", "box": "#site", "description": "Now also on phones"},
        {"do": "move", "box": "#fines", "in": "#search"},
        {"do": "set_arrow", "arrow": "e8", "label": "adds later"},
        {"do": "delete", "box": "#desk"},
    ])
}

#[expect(clippy::needless_pass_by_value, reason = "made where it is passed")]
fn ask(app: &mut App, tool: &str, args: Value) -> Reply {
    let request = json!({"tool": tool, "args": args, "client": "A test"});
    let reply = app.editor.answer(&request, app.time);
    app.drain();
    reply
}

#[test]
fn suggested_changes_are_marked_and_the_marks_go_when_hidden_or_rejected() {
    let mut app = open("system-overview");
    stand(&mut app, "root", 1.0);
    let before = export(&mut app);
    let args = json!({"changes": edits(), "summary": "To test"});
    let Reply::Now(answer) = ask(&mut app, "suggest_changes", args) else {
        panic!("no answer");
    };
    assert!(!answer.error, "{}", answer.text);
    // As high as the bar is in the app.
    app.editor.set_review_height(152.0);
    app.wait(2500.0);
    stand(&mut app, "root", 1.0);
    same_look("suggested", &export(&mut app));
    stand(&mut app, "zone", 1.0);
    same_look("suggested-inside", &export(&mut app));
    app.run(Command::HideSuggestion);
    stand(&mut app, "root", 1.0);
    // Framed above the bar that is still there.
    assert_ne!(export(&mut app), before);
    app.run(Command::Reject);
    stand(&mut app, "root", 1.0);
    assert_eq!(export(&mut app), before);
}

#[test]
fn a_picture_for_an_ai_app_leaves_the_view_and_the_selection_alone() {
    let mut app = open("system-overview");
    stand(&mut app, "root", 1.0);
    app.select(&["lending"]);
    let state = |app: &mut App| {
        let due = app
            .editor
            .view()
            .rect(app.editor.diagram(), app.box_of("due"));
        (app.editor.view().camera, app.selected(), due, app.picture())
    };
    let was = state(&mut app);
    let take = |app: &mut App| {
        let Reply::Picture(job) = ask(app, "picture", json!({"box": "zone"})) else {
            panic!("no picture");
        };
        let Size { w, h } = PictureJob::SIZE;
        let mut surface = SvgSurface::new(w, h, common::measured());
        app.editor.paint_picture(&job, &mut surface, Theme::Light);
        surface.into_svg("")
    };
    let one = take(&mut app);
    assert_eq!(state(&mut app), was);
    // The same picture, whatever the person looks at or has selected.
    stand(&mut app, "due", 1.0);
    let e = app.editor.diagram().edges()[4];
    app.editor.select(&[], Some(e));
    assert_eq!(take(&mut app), one);
}

#[test]
fn the_exported_svg_leaves_out_what_is_selected_and_leaves_it_selected() {
    let mut app = open("system-overview");
    stand(&mut app, "root", 1.0);
    let plain = export(&mut app);
    app.select(&["zone"]);
    assert_eq!(export(&mut app), plain);
    assert_eq!(app.selected(), ["zone"]);
}

/// The middle of the places where a click would find this arrow.
fn find(app: &App, id: &str) -> (f64, f64) {
    let diagram = app.editor.diagram();
    let view = app.editor.view();
    let scene = view.scene(diagram, &[], None, None);
    let mut layouter = Layouter::default();
    let layout = layouter.layout(&scene, &mut common::measured());
    let wanted = diagram.find_edge(id);
    let mut spots = Vec::new();
    for y in (60..740).step_by(3) {
        for x in (4..1276).step_by(3) {
            let at = (f64::from(x), f64::from(y));
            if view.hit_edge(layout, at.0, at.1) == wanted {
                spots.push(at);
            }
        }
    }
    assert!(!spots.is_empty(), "{id} is nowhere to be clicked");
    spots[spots.len() / 2]
}

#[test]
fn an_arrow_can_be_clicked_right_after_a_change_a_move_an_undo_and_a_zoom() {
    let mut app = open("system-overview");
    stand(&mut app, "root", 1.0);
    let check = |app: &mut App, id: &str| {
        // Not a double-click.
        app.wait(420.0);
        app.editor.select(&[], None);
        let spot = find(app, id);
        app.click(spot.0, spot.1);
        let picked = app
            .editor
            .store()
            .selected_edge()
            .map(|e| app.editor.diagram()[e].id.to_string());
        assert_eq!(picked.as_deref(), Some(id));
    };
    check(&mut app, "e1");
    let change = json!({"t": "set", "id": "reader", "v": {"y": 200}});
    app.editor.apply_for_tests(vec![
        serde_json::from_value(change).expect("the change is one that is known"),
    ]);
    app.drain();
    check(&mut app, "e1");
    app.run(Command::Undo);
    check(&mut app, "e1");
    app.move_to(300.0, 300.0);
    let turn = Wheel {
        delta_y: -120.0,
        ..Wheel::default()
    };
    app.editor.wheel(turn, Pt { x: 300.0, y: 300.0 });
    app.drain();
    check(&mut app, "e2");
}
