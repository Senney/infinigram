//! Replays the calls to dagre recorded in `recordings/dagre.json`.

use std::collections::HashMap;
use std::fs;

use serde_json::Value;

use super::Dir;
use crate::dagre;

#[test]
fn recorded_calls() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../recordings/dagre.json");
    let all: Value = serde_json::from_str(&fs::read_to_string(path).expect("the file can be read"))
        .expect("valid JSON");
    let cases = all["cases"].as_array().expect("a list");
    assert_ne!(cases.len(), 0, "the recording has calls");
    let num = |v: &Value| v.as_f64().expect("a number");
    let close = |a: f64, b: &Value, at: &str| {
        assert!((a - num(b)).abs() <= 1e-6, "{at}: {a} and not {b}");
    };
    for case in cases {
        let name = case["name"].as_str().expect("a string");
        let nodes = case["nodes"].as_array().expect("a list");
        let ids: HashMap<&str, u32> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n["id"].as_str().expect("a string"), i as u32))
            .collect();
        let sizes: Vec<(f64, f64)> = nodes
            .iter()
            .map(|n| (num(&n["width"]), num(&n["height"])))
            .collect();
        let edges: Vec<(u32, u32)> = case["edges"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|e| {
                (
                    ids[e[0].as_str().expect("a string")],
                    ids[e[1].as_str().expect("a string")],
                )
            })
            .collect();
        let graph = &case["graph"];
        let dir = match graph["rankdir"].as_str().expect("a string") {
            "LR" => Dir::LeftRight,
            "TB" => Dir::TopBottom,
            other => panic!("{name}: {other}"),
        };
        assert_eq!(num(&graph["marginx"]), 0.0);
        assert_eq!(num(&graph["marginy"]), 0.0);
        let placed = dagre::order(sizes.len(), &edges, 0).place(
            &sizes,
            dir,
            num(&graph["nodesep"]),
            num(&graph["ranksep"]),
        );
        let out = &case["out"];
        close(placed.width, &out["width"], name);
        close(placed.height, &out["height"], name);
        for want in out["nodes"].as_array().expect("a list") {
            let id = want[0].as_str().expect("a string");
            let (x, y) = placed.at[ids[id] as usize];
            close(x, &want[1], &format!("{name} {id} x"));
            close(y, &want[2], &format!("{name} {id} y"));
        }
    }
}
