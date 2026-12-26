//! The model tests of the TypeScript app, and the file format.

use infinigram_core::model::{
    Asset, Assets, BoxPatch, Color, Diagram, EdgeData, EdgePatch, End, Kind, LoadError, Op,
    OpError, Tree,
};
use infinigram_draw::{Pt, pt};
use serde_json::{Value, json};

fn boxed(id: &str, kids: Vec<Tree>) -> Tree {
    let mut t = Tree::new(id, Kind::Component, 10.0, 10.0, 100.0, 80.0);
    t.name = id.into();
    t.kids = kids;
    t
}

fn fresh() -> Diagram {
    let a = boxed("a", vec![boxed("a1", vec![]), boxed("a2", vec![])]);
    let b = boxed("b", vec![boxed("b1", vec![])]);
    let mut root = boxed("root", vec![a, b]);
    root.kind = Kind::System;
    let edges = vec![
        EdgeData::new("e", "a1", "b1"),
        EdgeData::new("f", "a1", "a2"),
    ];
    Diagram::new(root, edges, Assets::default()).expect("the parts make a diagram")
}

fn plain(d: &Diagram) -> Value {
    serde_json::from_str(&d.to_json()).expect("valid JSON")
}

#[test]
fn every_kind_of_change_can_be_undone_exactly() {
    let mut d = fresh();
    let before = plain(&d);
    let text = d.to_json();
    let a2 = d.find("a2").expect("the box is in the diagram");
    let back = d
        .apply(vec![
            Op::set("a", BoxPatch::new().name("x").color(Some(Color::Red))),
            Op::add("b1", boxed("n", vec![])),
            Op::Move {
                id: "a2".into(),
                parent: "b".into(),
                index: Some(0),
                patch: BoxPatch::new().x(5.0),
            },
            Op::add_edge(EdgeData::new("g", "n", "a")),
            Op::set_edge("e", EdgePatch::new().label(Some("hi".into()))),
            Op::delete_edge("f"),
            Op::asset("i", Some(Asset::new("pic", "", None))),
        ])
        .expect("the changes fit the diagram");
    assert_eq!(d[d.find("a").expect("the box is in the diagram")].name, "x");
    assert_eq!(&*d[d.up(a2).expect("the box is inside another")].id, "b");
    assert_eq!(d.rev(), 1);
    d.apply(back).expect("the changes fit the diagram");
    assert_eq!(plain(&d), before);
    assert_eq!(d.find("a2"), Some(a2));
    assert_eq!(d.rev(), 2);
    // Fields that were taken away come back at the end, but nothing else moves.
    assert_eq!(d.to_json().len(), text.len());
}

#[test]
fn a_failing_batch_changes_nothing() {
    let mut d = fresh();
    let before = d.to_json();
    let err = d.apply(vec![
        Op::set("a", BoxPatch::new().name("x")),
        Op::delete("a2"),
        Op::delete("nope"),
    ]);
    assert_eq!(
        err.expect_err("there is no such box").to_string(),
        "No box with id nope"
    );
    assert_eq!(
        plain(&d),
        serde_json::from_str::<Value>(&before).expect("valid JSON")
    );
    assert_eq!(d.rev(), 0);
}

#[test]
fn changes_are_refused_with_the_same_words() {
    let mut d = fresh();
    let mut fails = |op: Op| d.apply(vec![op]).expect_err("the change is refused");
    assert_eq!(
        fails(Op::move_into("a", "a1", None, BoxPatch::new())),
        OpError::IntoItself
    );
    assert_eq!(
        fails(Op::delete("root")).to_string(),
        "The outermost box cannot be deleted."
    );
    assert_eq!(
        fails(Op::add_edge(EdgeData::new("e", "a", "b"))).to_string(),
        "Two arrows share the id e"
    );
    assert_eq!(
        fails(Op::delete_edge("zz")).to_string(),
        "No arrow with id zz"
    );
    assert_eq!(
        fails(Op::add("a", boxed("b1", vec![]))).to_string(),
        "Two boxes share the id b1"
    );
    let twice = boxed("q", vec![boxed("r", vec![]), boxed("r", vec![])]);
    assert_eq!(
        fails(Op::add("a", twice)).to_string(),
        "Two boxes share the id r"
    );
    assert!(d.find("q").is_none() && d.find("r").is_none());
}

#[test]
fn arrows_show_in_the_shared_box_and_in_each_box_they_pass_into() {
    let d = fresh();
    let ids = |n: &str| {
        let mut ids: Vec<&str> = d
            .edges_in(d.find(n).expect("the box is in the diagram"))
            .iter()
            .map(|&e| &*d[e].id)
            .collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(ids("root"), ["e"]);
    assert_eq!(ids("a"), ["e", "f"]);
    assert_eq!(ids("b"), ["e"]);
    let links: Vec<(&str, &str)> = d
        .links_between_kids(d.root())
        .iter()
        .map(|&(a, b)| (&*d[a].id, &*d[b].id))
        .collect();
    assert_eq!(links, [("a", "b")]);
}

#[test]
fn look_ups() {
    let d = fresh();
    let id = |s: &str| d.find(s).expect("the box is in the diagram");
    let (a, a1, b1) = (id("a"), id("a1"), id("b1"));
    assert_eq!(d.path(a1), [d.root(), a, a1]);
    assert_eq!(d.depth(a1), 2);
    assert!(d.inside(a1, a) && d.inside(a, a) && !d.inside(a, a1));
    assert_eq!(d.shared(a1, b1), d.root());
    assert_eq!(d.shared(a1, a), a);
    assert_eq!(d.child_toward(d.root(), b1), Some(id("b")));
    assert_eq!(d.walk(d.root()).count(), d.len());
    assert_eq!(d.by_age().len(), d.len());
    let there = d.convert(pt(0.0, 0.0), a1, b1);
    let back = d.convert(there, b1, a1);
    assert!(back.x.abs() < 1e-9 && back.y.abs() < 1e-9);
    let touching: Vec<&str> = d.touching(&[id("a2")]).iter().map(|&e| &*d[e].id).collect();
    assert_eq!(touching, ["f"]);
}

#[test]
fn bends_stay_where_they_are_when_the_box_that_measures_them_changes() {
    let mut d = fresh();
    d.apply(vec![Op::set_edge(
        "f",
        EdgePatch::new().via(Some([pt(100.0, 200.0)].as_slice().into())),
    )])
    .expect("the changes fit the diagram");
    let before = d.to_json();
    let back = d
        .apply(vec![Op::move_into("a2", "b", None, BoxPatch::new())])
        .expect("the changes fit the diagram");
    let f = d.find_edge("f").expect("the arrow is in the diagram");
    let a = d.find("a").expect("the box is in the diagram");
    let there = d.convert(pt(100.0, 200.0), a, d.root());
    assert_eq!(d[f].via.as_deref(), Some([there].as_slice()));
    d.apply(back).expect("the changes fit the diagram");
    assert_eq!(d.to_json(), before);
}

#[test]
fn a_deleted_box_keeps_its_number_when_it_comes_back() {
    let mut d = fresh();
    let a1 = d.find("a1").expect("the box is in the diagram");
    let e = d.find_edge("e").expect("the arrow is in the diagram");
    let back = d
        .apply(vec![Op::delete("a")])
        .expect("the changes fit the diagram");
    assert!(!d.contains(a1));
    assert_eq!(d.ends(e), None);
    assert_eq!(d.edges_in(d.root()), []);
    d.apply(back).expect("the changes fit the diagram");
    assert!(d.contains(a1));
    assert_eq!(d.ends(e).expect("both ends of the arrow are there").0, a1);
    assert_eq!(d.edges_in(d.root()), [e]);
}

#[test]
fn bad_files_are_refused() {
    let load = |v: Value| {
        Diagram::from_json(&v.to_string())
            .map(|_| ())
            .expect_err("the file is refused")
    };
    let root = |kids: Value| json!({"root": {"id": "r", "kids": kids}});
    let a = json!({"id": "a", "x": 0, "y": 0, "w": 5, "h": 5});
    assert_eq!(load(json!({})), LoadError::NotADiagram);
    assert_eq!(load(json!(null)), LoadError::NotADiagram);
    assert_eq!(load(json!({"root": {"id": "r"}})), LoadError::NotADiagram);
    assert_eq!(load(root(json!([null]))), LoadError::NotADiagram);
    assert_eq!(
        load(root(json!([a, a]))).to_string(),
        "Two boxes share the id a"
    );
    assert_eq!(
        load(root(
            json!([{"id": "q", "name": "Q", "x": 0, "y": 0, "w": 0, "h": 5}])
        ))
        .to_string(),
        "Box \"Q\" has no usable size or position."
    );
    assert_eq!(
        load(root(json!([{"id": "q", "w": 1, "h": 5}]))),
        LoadError::NoSize(String::new())
    );
    for text in ["", "{", "{\"root\":}", "[1,]", "{} x", "{\"a\":01}"] {
        assert_eq!(
            Diagram::from_json(text).expect_err("this is not JSON"),
            LoadError::Json
        );
    }
}

#[test]
fn saving_writes_what_the_typescript_app_would() {
    let text = r#"{"extra":1,"root":{"w":1000,"h":8e2,"id":"root","kids":[
        {"id":"a","kind":"gizmo","x":30.0,"y":-0,"w":1e2,"h":0.1,"color":"mauve","custom":{"z":[1.5,null]},
         "shape":null,"name":"tab\t \u00e9 \ud83d\ude00 \u0001 /","pts":[0,1000,0.25,1e-7],"fs":"big"},
        {"x":1,"y":2,"w":3,"h":4,"id":"b","desc":null}]},
      "edges":[{"to":"b","from":"a","id":"e","via":[],"head":"spoon","weight":2.50},
        {"id":"gone","from":"a","to":"nowhere"},{"id":"self","from":"a","to":"a"},
        {"id":"g","from":"b","to":"a","via":null,"label":"","dash":1}]}"#;
    let d = Diagram::from_json(text).expect("the diagram loads");
    let want = concat!(
        r#"{"version":3,"root":{"w":1000,"h":800,"id":"root","kids":["#,
        r#"{"id":"a","kind":"gizmo","x":30,"y":0,"w":100,"h":0.1,"color":"mauve","custom":{"z":[1.5,null]},"#,
        r#""shape":null,"name":"tab\t é 😀 \u0001 /","pts":[0,1000,0.25,1e-7],"fs":"big","kids":[],"desc":"","code":""},"#,
        r#"{"x":1,"y":2,"w":3,"h":4,"id":"b","desc":"","kids":[],"name":"","code":""}],"#,
        r#""name":"","desc":"","code":""},"#,
        r#""edges":[{"to":"b","from":"a","id":"e","head":"spoon","weight":2.5},"#,
        r#"{"id":"g","from":"b","to":"a","via":null,"label":"","dash":1}],"assets":{}}"#
    );
    assert_eq!(d.to_json(), want);
    let a = d.find("a").expect("the box is in the diagram");
    assert_eq!(d[a].kind, Kind::Other);
    assert_eq!(d[a].color, Some(Color::Other));
    assert_eq!(d[d.edges()[0]].head, Some(End::Other));
    assert_eq!(
        Diagram::from_json(&d.to_json())
            .expect("the diagram loads")
            .to_json(),
        want
    );
}

#[test]
fn unknown_values_survive_changes_and_undo() {
    let text = r#"{"root":{"id":"r","kids":[{"id":"a","kind":"gizmo","x":0,"y":0,"w":1,"h":1,"mood":"glad"}]}}"#;
    let mut d = Diagram::from_json(text).expect("the diagram loads");
    let before = d.to_json();
    let v: BoxPatch = serde_json::from_value(json!({"kind": "app", "mood": null}))
        .expect("the JSON has the right form");
    let back = d
        .apply(vec![Op::set("a", v)])
        .expect("the changes fit the diagram");
    assert!(d.to_json().contains(r#""kind":"app""#));
    assert!(!d.to_json().contains("mood"));
    assert_eq!(
        serde_json::to_value(&back).expect("it can be written as JSON"),
        json!([{"t": "set", "id": "a", "v": {"kind": "gizmo", "mood": "glad"}}])
    );
    d.apply(back).expect("the changes fit the diagram");
    assert_eq!(
        serde_json::from_str::<Value>(&d.to_json()).expect("valid JSON"),
        serde_json::from_str::<Value>(&before).expect("valid JSON")
    );
}

#[test]
fn changes_read_and_write_as_the_typescript_app_has_them() {
    let ops = json!([
        {"t": "add", "p": "a", "i": 0, "n": {"id": "n", "kind": "app", "x": 1.5, "y": 2, "w": 3, "h": 4,
            "kids": [], "name": "", "desc": "", "code": ""}},
        {"t": "set", "id": "a", "v": {"name": "x", "color": "red", "icon": null}},
        {"t": "mv", "id": "b1", "p": "a", "i": 1, "v": {"x": 5}},
        {"t": "eadd", "e": {"id": "g", "from": "n", "to": "b", "tail": "many"}, "i": 0},
        {"t": "edel", "id": "f"},
        {"t": "del", "id": "a2"},
        {"t": "eset", "id": "g", "v": {"label": "hi", "via": [[1, 2.5]], "heads": null}},
        {"t": "asset", "id": "i", "v": {"name": "pic", "src": "data:,", "ratio": 2}},
        {"t": "asset", "id": "i"}
    ]);
    let read: Vec<Op> = serde_json::from_value(ops.clone()).expect("the JSON has the right form");
    assert_eq!(
        serde_json::to_value(&read).expect("it can be written as JSON"),
        ops
    );
    let mut d = fresh();
    let before = plain(&d);
    let back = d.apply(read).expect("the changes fit the diagram");
    let back: Vec<Op> =
        serde_json::from_str(&serde_json::to_string(&back).expect("it can be written as JSON"))
            .expect("valid JSON");
    d.apply(back).expect("the changes fit the diagram");
    assert_eq!(plain(&d), before);
    let bad = serde_json::from_value::<Op>(json!({"t": "zap"}));
    assert_eq!(
        bad.expect_err("there is no such change").to_string(),
        "Unknown change zap"
    );
}

#[test]
fn depth_has_no_limit() {
    use std::fmt::Write as _;

    let mut text = String::from(r#"{"root":{"id":"0","kids":["#);
    for i in 1..3000 {
        write!(text, r#"{{"id":"{i}","x":0,"y":0,"w":10,"h":10,"kids":["#)
            .expect("a String takes all that is written");
    }
    text += &"]}".repeat(3000);
    text += "}";
    let d = Diagram::from_json(&text).expect("the diagram loads");
    assert_eq!(
        d.depth(d.find("2999").expect("the box is in the diagram")),
        2999
    );
    assert_eq!(
        Diagram::from_json(&d.to_json())
            .expect("the diagram loads")
            .len(),
        3000
    );

    let mut d = d;
    let back = d
        .apply(vec![Op::delete("1")])
        .expect("the changes fit the diagram");
    assert_eq!(d.len(), 1);
    d.apply(back).expect("the changes fit the diagram");
    assert_eq!(
        d.to_json().len(),
        Diagram::from_json(&d.to_json())
            .expect("the diagram loads")
            .to_json()
            .len()
    );
    let copy = d.clone();
    let Pt { x, y } = copy.convert(
        pt(1.0, 1.0),
        copy.root(),
        copy.find("5").expect("the box is in the diagram"),
    );
    assert!(x.is_finite() && y.is_finite());
}

#[test]
fn the_sample_loads_and_saves_unchanged() {
    let d = Diagram::from_json(infinigram_core::sample()).expect("the diagram loads");
    assert!(d.len() > 100);
    let again = d.to_json();
    assert_eq!(
        Diagram::from_json(&again)
            .expect("the diagram loads")
            .to_json(),
        again
    );
    let mut want: Value = serde_json::from_str(infinigram_core::sample()).expect("valid JSON");
    want["assets"] = want.get("assets").cloned().unwrap_or(json!({}));
    let got: Value = serde_json::from_str(&again).expect("valid JSON");
    assert_eq!(
        got["edges"].as_array().expect("a list").len(),
        want["edges"].as_array().expect("a list").len()
    );
}
