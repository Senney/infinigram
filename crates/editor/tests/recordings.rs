//! The recorded changes and questions in `recordings/`, as far as they go through the editor.

mod common;

use common::App;
use infinigram_core::links::Way;
use infinigram_core::model::{BoxId, Diagram, EdgeId, Op};
use infinigram_editor::Command;
use serde_json::{Value, json};

fn cases(file: &str) -> Vec<Value> {
    let all = common::json(&format!("recordings/{file}"));
    all["cases"].as_array().expect("a list").clone()
}

fn open(diagram: &Value) -> App {
    let diagram = Diagram::from_json(&diagram.to_string()).expect("the test's diagram is sound");
    App::new(diagram, 1280.0, 800.0)
}

fn now(app: &App) -> Value {
    serde_json::from_str(&app.editor.to_json()).expect("a saved diagram is JSON")
}

#[test]
fn every_recorded_change_is_one_step_to_undo_and_redo() {
    let mut steps = 0;
    for case in cases("ops.json") {
        let name = case["name"].as_str().expect("a string");
        let mut app = open(&case["diagram"]);
        for (i, step) in case["steps"].as_array().expect("a list").iter().enumerate() {
            let at = format!("{name}, step {i}: {}", step["ops"]);
            let before = now(&app);
            let ops: Vec<Op> = match serde_json::from_value(step["ops"].clone()) {
                Ok(ops) => ops,
                // A change nothing knows cannot even be written down here.
                Err(_) => {
                    assert!(!step["error"].is_null(), "{at}");
                    continue;
                }
            };
            let empty = ops.is_empty();
            app.notices.clear();
            app.editor.apply_for_tests(ops);
            app.drain();
            steps += 1;
            if !step["error"].is_null() {
                assert_eq!(json!(app.notices), json!([step["error"]]), "{at}");
                let want = Some(&step["after"]).filter(|v| !v.is_null());
                assert_eq!(&now(&app), want.unwrap_or(&before), "{at}");
                continue;
            }
            assert!(app.notices.is_empty(), "{at}: {:?}", app.notices);
            assert_eq!(now(&app), step["after"], "{at}");
            if empty {
                continue;
            }
            app.run(Command::Undo);
            let want = Some(&step["undone"]).filter(|v| !v.is_null());
            assert_eq!(&now(&app), want.unwrap_or(&before), "{at}");
            app.run(Command::Redo);
            let want = Some(&step["redone"]).filter(|v| !v.is_null());
            assert_eq!(&now(&app), want.unwrap_or(&step["after"]), "{at}");
        }
    }
    assert!(steps > 400, "{steps}");
}

/// The box or arrow a file calls this.
fn box_of(app: &App, id: &Value) -> BoxId {
    app.box_of(id.as_str().expect("a string"))
}

fn edge_of(app: &App, id: &Value) -> EdgeId {
    app.editor
        .diagram()
        .find_edge(id.as_str().expect("a string"))
        .expect("the diagram has that arrow")
}

fn arrow_ids(app: &App) -> Vec<String> {
    let diagram = app.editor.diagram();
    diagram
        .edges()
        .iter()
        .map(|&e| diagram[e].id.to_string())
        .collect()
}

#[test]
fn the_links_list_the_arrow_ends_and_what_goes_with_a_deleted_box() {
    let (mut listed, mut ends, mut deleted) = (0, 0, 0);
    for case in cases("queries.json") {
        let name = case["name"].as_str().expect("a string");
        let mut app = open(&case["diagram"]);

        for pair in case["linksOf"].as_array().expect("a list") {
            let n = box_of(&app, &pair[0]);
            app.editor.select(&[n], None);
            // The outermost box has no list.
            let Some(list) = app.editor.links() else {
                assert!(app.editor.diagram().up(n).is_none(), "{name}");
                continue;
            };
            for way in [Way::In, Way::Out, Way::Both] {
                let word = match way {
                    Way::In => "in",
                    Way::Out => "out",
                    Way::Both => "both",
                };
                let want: Vec<BoxId> = pair[1]
                    .as_array()
                    .expect("the links are a list")
                    .iter()
                    .filter(|l| l[1] == word)
                    .map(|l| box_of(&app, &l[3]))
                    .collect();
                let group = list.groups.iter().find(|g| g.way == way);
                let got: Vec<BoxId> = group
                    .iter()
                    .flat_map(|g| g.rows.iter().map(|r| r.other))
                    .collect();
                assert_eq!(got, want, "{name}: {} {word}", pair[0]);
                listed += got.len();
            }
        }

        for triple in case["ends"].as_array().expect("a list") {
            let e = edge_of(&app, &triple[0]);
            app.editor.select(&[], Some(e));
            let arrow = app
                .editor
                .properties()
                .and_then(|p| p.arrow)
                .expect("an arrow is selected");
            assert_eq!(
                json!([arrow.tail.as_str(), arrow.head.as_str()]),
                json!([triple[1], triple[2]]),
                "{name}: {}",
                triple[0]
            );
            ends += 1;
        }

        for group in case["touching"].as_array().expect("a list") {
            let boxes: Vec<BoxId> = group["boxes"]
                .as_array()
                .expect("the boxes are a list")
                .iter()
                .map(|id| box_of(&app, id))
                .filter(|&n| app.editor.diagram().up(n).is_some())
                .collect();
            if boxes.len() != group["boxes"].as_array().expect("a list").len() {
                continue;
            }
            let before = now(&app);
            let had = arrow_ids(&app);
            app.editor.select(&boxes, None);
            app.run(Command::Delete);
            let kept = arrow_ids(&app);
            let mut gone: Vec<&String> = had.iter().filter(|e| !kept.contains(e)).collect();
            let mut want: Vec<&str> = group["edges"]
                .as_array()
                .expect("the arrows are a list")
                .iter()
                .map(|e| e.as_str().expect("a string"))
                .collect();
            gone.sort();
            want.sort();
            assert_eq!(gone, want, "{name}: {}", group["boxes"]);
            app.run(Command::Undo);
            assert_eq!(now(&app), before, "{name}: {}", group["boxes"]);
            deleted += 1;
        }
    }
    assert!(
        listed > 100 && ends > 100 && deleted > 20,
        "{listed} {ends} {deleted}"
    );
}
