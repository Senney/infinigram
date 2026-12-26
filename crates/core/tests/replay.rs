//! Replays what the TypeScript app did, as recorded in `recordings/`.

use std::collections::{HashMap, HashSet};
use std::fs;

use infinigram_core::links;
use infinigram_core::model::{BoxId, Diagram, EdgeId, Op};
use infinigram_draw::pt;
use serde_json::{Value, json};

fn cases(file: &str) -> (Value, Vec<Value>) {
    let path = format!("{}/../../recordings/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut all: Value = serde_json::from_str(&text).expect("valid JSON");
    let cases = serde_json::from_value(all["cases"].take()).expect("the JSON has the right form");
    (all, cases)
}

fn load(v: &Value) -> Result<Diagram, String> {
    Diagram::from_json(&v.to_string()).map_err(|e| e.to_string())
}

fn order(d: &Diagram) -> Value {
    d.by_age().iter().map(|&n| json!(&*d[n].id)).collect()
}

/// The saved file has to be the same text, keys in the same order. `Value::to_string` writes what was read.
fn same_file(d: &Diagram, want: &Value, at: &str) {
    assert_eq!(d.to_json(), want.to_string(), "{at}");
}

fn read_ops(v: &Value) -> Result<Vec<Op>, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}

#[test]
fn changes() {
    for case in cases("ops.json").1 {
        let name = case["name"].as_str().expect("a string");
        let mut d = load(&case["diagram"]).expect("the diagram loads");
        same_file(&d, &case["diagram"], name);
        d.edges_in(d.root()); // so that the index is kept up through every change
        for (i, step) in case["steps"].as_array().expect("a list").iter().enumerate() {
            let at = format!("{name}, step {i}: {}", step["ops"]);
            let before: Value = serde_json::from_str(&d.to_json()).expect("valid JSON");
            let made =
                read_ops(&step["ops"]).and_then(|ops| d.apply(ops).map_err(|e| e.to_string()));
            let back = match made {
                Ok(back) => back,
                Err(error) => {
                    assert_eq!(json!(error), step["error"], "{at}");
                    let want = Some(&step["after"]).filter(|v| !v.is_null());
                    let now: Value = serde_json::from_str(&d.to_json()).expect("valid JSON");
                    assert_eq!(&now, want.unwrap_or(&before), "{at}");
                    assert_eq!(order(&d), step["order"], "{at}");
                    assert_eq!(json!(d.rev()), step["rev"], "{at}");
                    continue;
                }
            };
            assert_eq!(step["error"], Value::Null, "{at}");
            assert_eq!(
                serde_json::to_value(&back).expect("it can be written as JSON"),
                step["back"],
                "{at}"
            );
            same_file(&d, &step["after"], &at);
            assert_eq!(order(&d), step["order"], "{at}");
            check_index(&d, &at);

            let again = d.apply(back).expect("the changes fit the diagram");
            let now: Value = serde_json::from_str(&d.to_json()).expect("valid JSON");
            let want = Some(&step["undone"]).filter(|v| !v.is_null());
            assert_eq!(&now, want.unwrap_or(&before), "{at}");
            assert_eq!(order(&d), step["undoneOrder"], "{at}");
            check_index(&d, &at);

            d.apply(again).expect("the changes fit the diagram");
            let now: Value = serde_json::from_str(&d.to_json()).expect("valid JSON");
            let want = Some(&step["redone"]).filter(|v| !v.is_null());
            assert_eq!(&now, want.unwrap_or_else(|| &step["after"]), "{at}");
            assert_eq!(order(&d), step["redoneOrder"], "{at}");
            assert_eq!(json!(d.rev()), step["rev"], "{at}");
        }
    }
}

fn check_index(d: &Diagram, at: &str) {
    let fresh = Diagram::from_json(&d.to_json()).expect("the diagram loads");
    for n in d.walk(d.root()) {
        let twin = fresh.find(&d[n].id).expect("the box is in the diagram");
        let ids = |d: &Diagram, n| -> Vec<String> {
            d.edges_in(n).iter().map(|&e| d[e].id.to_string()).collect()
        };
        assert_eq!(ids(d, n), ids(&fresh, twin), "{at}: {}", d[n].id);
    }
}

#[test]
fn opening() {
    for case in cases("open.json").1 {
        let name = case["name"].as_str().expect("a string");
        match load(&case["data"]) {
            Ok(d) => {
                assert_eq!(case["error"], Value::Null, "{name}");
                same_file(&d, &case["result"], name);
                assert_eq!(order(&d), case["order"], "{name}");
            }
            Err(error) => assert_eq!(json!(error), case["error"], "{name}"),
        }
    }
}

#[test]
fn questions() {
    let (head, cases) = cases("queries.json");
    let mut diagrams = HashMap::new();
    for case in cases {
        let name = case["name"].as_str().expect("a string").to_owned();
        let d = load(&case["diagram"]).expect("the diagram loads");
        let id = |n: BoxId| d[n].id.to_string();
        let edge = |e: EdgeId| d[e].id.to_string();
        let found = |v: &Value| -> Vec<BoxId> {
            v.as_array()
                .expect("a list")
                .iter()
                .map(|i| {
                    d.find(i.as_str().expect("a string"))
                        .expect("the box is in the diagram")
                })
                .collect()
        };
        // Only boxes with something to say are listed, outermost first.
        let listed = |f: &dyn Fn(BoxId) -> Vec<Value>| -> Value {
            d.walk(d.root())
                .filter_map(|n| {
                    let list = f(n);
                    (!list.is_empty()).then(|| json!([id(n), list]))
                })
                .collect()
        };
        let by_id = |v: &Value| {
            let mut all: Vec<String> = v
                .as_array()
                .expect("a list")
                .iter()
                .map(Value::to_string)
                .collect();
            all.sort();
            all
        };
        let same =
            |got: Value, key: &str| assert_eq!(by_id(&got), by_id(&case[key]), "{name} {key}");

        same(
            listed(&|n| d.edges_in(n).iter().map(|&e| json!(edge(e))).collect()),
            "edgesIn",
        );
        same(
            listed(&|n| {
                d.links_between_kids(n)
                    .iter()
                    .map(|&(a, b)| json!([id(a), id(b)]))
                    .collect()
            }),
            "linksBetweenKids",
        );
        same(
            listed(&|n| {
                links::links_of(&d, n)
                    .iter()
                    .map(|l| json!([edge(l.edge), l.way.as_str(), id(l.own), id(l.other)]))
                    .collect()
            }),
            "linksOf",
        );
        let ends: Vec<Value> = d
            .edges()
            .iter()
            .map(|&e| {
                let links::Ends { tail, head } = links::ends_of(&d[e]);
                json!([edge(e), tail.as_str(), head.as_str()])
            })
            .collect();
        assert_eq!(json!(ends), case["ends"], "{name}");
        for set in case["wayOf"].as_array().expect("a list") {
            let boxes: HashSet<BoxId> = found(&set["boxes"]).into_iter().collect();
            let ways: Vec<Value> = d
                .edges()
                .iter()
                .map(|&e| {
                    json!([
                        edge(e),
                        links::way_of(&d, e, &boxes).map(infinigram_core::links::Way::as_str)
                    ])
                })
                .collect();
            assert_eq!(json!(ways), set["ways"], "{name}");
        }
        for set in case["touching"].as_array().expect("a list") {
            let got: Vec<String> = d
                .touching(&found(&set["boxes"]))
                .into_iter()
                .map(edge)
                .collect();
            assert_eq!(json!(got), set["edges"], "{name}");
        }
        diagrams.insert(name, d);
    }
    for c in head["conversions"].as_array().expect("a list") {
        let d = &diagrams[c["diagram"].as_str().expect("a string")];
        let find = |key: &str| {
            d.find(c[key].as_str().expect("a string"))
                .expect("the box is in the diagram")
        };
        let num = |v: &Value, i: usize| v[i].as_f64().expect("a number");
        let (from, to) = (find("from"), find("to"));
        let got = d.convert(pt(num(&c["p"], 0), num(&c["p"], 1)), from, to);
        for (i, got) in [got.x, got.y].into_iter().enumerate() {
            let want = num(&c["out"], i);
            assert!((got - want).abs() <= 1e-6 * want.abs().max(1.0), "{c}");
        }
        assert_eq!(
            &*d[d.shared(from, to)].id,
            c["shared"].as_str().expect("a string")
        );
    }
}
