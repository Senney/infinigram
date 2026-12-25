//! Replays the calls to dagre recorded in `rust/reference/data/dagre.json`.

use std::collections::HashMap;

use serde_json::Value;

use super::{Dir, order};

#[test]
fn recorded_calls() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../reference/data/dagre.json"
    );
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = all["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    let num = |v: &Value| v.as_f64().unwrap();
    let close = |a: f64, b: &Value, at: &str| {
        assert!((a - num(b)).abs() <= 1e-6, "{at}: {a} and not {b}");
    };
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let nodes = case["nodes"].as_array().unwrap();
        let ids: HashMap<&str, u32> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n["id"].as_str().unwrap(), i as u32))
            .collect();
        let sizes: Vec<(f64, f64)> = nodes
            .iter()
            .map(|n| (num(&n["width"]), num(&n["height"])))
            .collect();
        let edges: Vec<(u32, u32)> = case["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (ids[e[0].as_str().unwrap()], ids[e[1].as_str().unwrap()]))
            .collect();
        let graph = &case["graph"];
        let dir = match graph["rankdir"].as_str().unwrap() {
            "LR" => Dir::LeftRight,
            "TB" => Dir::TopBottom,
            other => panic!("{name}: {other}"),
        };
        assert_eq!(num(&graph["marginx"]), 0.0);
        assert_eq!(num(&graph["marginy"]), 0.0);
        let placed = order(sizes.len(), &edges, 0).place(
            &sizes,
            dir,
            num(&graph["nodesep"]),
            num(&graph["ranksep"]),
        );
        let out = &case["out"];
        close(placed.width, &out["width"], name);
        close(placed.height, &out["height"], name);
        for want in out["nodes"].as_array().unwrap() {
            let id = want[0].as_str().unwrap();
            let (x, y) = placed.at[ids[id] as usize];
            close(x, &want[1], &format!("{name} {id} x"));
            close(y, &want[2], &format!("{name} {id} y"));
        }
    }
}
