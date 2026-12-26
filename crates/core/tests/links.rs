//! The link tests of the TypeScript app.

use std::collections::HashSet;

use infinigram_core::links::{self, Way};
use infinigram_core::model::Diagram;
use serde_json::{Value, json};

/// a holds a1 and a2; b holds b1; c is on its own.
fn make(edges: &[Value]) -> Diagram {
    let boxed = |id: &str, kids: Vec<Value>| json!({"id": id, "kind": "service", "name": id, "x": 10, "y": 10, "w": 100, "h": 80, "kids": kids});
    let edges: Vec<Value> = edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut e = e.clone();
            e["id"] = json!(format!("e{i}"));
            e
        })
        .collect();
    let a = boxed("a", vec![boxed("a1", vec![]), boxed("a2", vec![])]);
    let b = boxed("b", vec![boxed("b1", vec![])]);
    let file = json!({"root": boxed("root", vec![a, b, boxed("c", vec![])]), "edges": edges});
    Diagram::from_json(&file.to_string()).expect("the diagram of the test loads")
}

fn seen(d: &Diagram, id: &str) -> Vec<String> {
    links::links_of(d, d.find(id).expect("a box of the test"))
        .iter()
        .map(|l| format!("{} {} {}", l.way.as_str(), d[l.own].id, d[l.other].id))
        .collect()
}

#[test]
fn links_of_a_box_include_those_of_everything_inside_it() {
    let d = make(&[
        json!({"from": "a1", "to": "b1"}),
        json!({"from": "c", "to": "a"}),
        json!({"from": "a1", "to": "a2"}),
        json!({"from": "b", "to": "c"}),
    ]);
    assert_eq!(seen(&d, "a"), ["out a1 b1", "in a c"]);
    assert_eq!(seen(&d, "a1"), ["out a1 b1", "out a1 a2"]);
    assert_eq!(seen(&d, "b"), ["in b1 a1", "out b c"]);
    assert_eq!(seen(&d, "root"), [""; 0]);
}

#[test]
fn the_arrowheads_say_which_way_a_line_runs() {
    let d = make(&[
        json!({"from": "a", "to": "c", "tail": "arrow", "head": "none"}),
        json!({"from": "a", "to": "c", "heads": "both"}),
        json!({"from": "a", "to": "c", "heads": "none"}),
        json!({"from": "a", "to": "c", "tail": "zero-many", "head": "one"}),
        json!({"from": "a", "to": "c", "tail": "diamond", "head": "none"}),
    ]);
    let ways = |id: &str| -> Vec<String> {
        seen(&d, id)
            .iter()
            .map(|s| {
                s.split(' ')
                    .next()
                    .expect("split gives at least one part")
                    .to_owned()
            })
            .collect()
    };
    assert_eq!(ways("a"), ["in", "both", "both", "out", "out"]);
    assert_eq!(ways("c"), ["out", "both", "both", "in", "in"]);
}

#[test]
fn a_line_between_two_selected_boxes_runs_both_ways() {
    let d = make(&[
        json!({"from": "a1", "to": "b"}),
        json!({"from": "c", "to": "b1"}),
        json!({"from": "a1", "to": "a2"}),
    ]);
    let some: HashSet<_> = ["a", "b"]
        .iter()
        .map(|i| d.find(i).expect("a box of the test"))
        .collect();
    let ways: Vec<Option<&str>> = d
        .edges()
        .iter()
        .map(|&e| links::way_of(&d, e, &some).map(Way::as_str))
        .collect();
    assert_eq!(ways, [Some("both"), Some("in"), None]);
}
