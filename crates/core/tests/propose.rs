//! Replays `recordings/propose.json`, and feeds `propose` odd changes.

mod compare_json;

use compare_json::Rng;
use infinigram_core::model::Diagram;
use infinigram_core::propose;
use serde_json::{Map, Value, json};

fn worked(d: &Diagram, edits: &Value, ids: &mut Vec<String>) -> Result<Value, String> {
    let edits = propose::parse_edits(edits).map_err(|error| error.to_string())?;
    let p = propose::propose(d, &edits, ids).map_err(|error| error.to_string())?;
    Ok(json!({
        "ops": p.ops,
        "lines": p.lines,
        "notes": p.notes,
        "marks": p.marks.iter().map(|(id, m)| json!([id, m.as_str()])).collect::<Vec<_>>(),
        "places": p.places.iter().map(|p| &**p).collect::<Vec<_>>(),
        "after": serde_json::from_str::<Value>(&p.diagram.to_json()).expect("a diagram saves as JSON"),
    }))
}

fn diagrams(all: &Value) -> Vec<(String, Diagram)> {
    all["diagrams"]
        .as_object()
        .expect("the diagrams by name")
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                Diagram::from_json(&v.to_string()).expect("a recorded diagram loads"),
            )
        })
        .collect()
}

#[test]
fn recorded_suggestions() {
    let (all, cases) = compare_json::recording("propose.json");
    let diagrams = diagrams(&all);
    let ids: Vec<String> = serde_json::from_value(all["ids"].clone()).expect("the recorded ids");
    let mut wrong = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().expect("a case has a name");
        let d = &diagrams
            .iter()
            .find(|(k, _)| c["diagram"] == **k)
            .expect("the diagram of the case")
            .1;
        let got = worked(d, &c["edits"], &mut ids.clone()).unwrap_or_else(|e| json!({"error": e}));
        let mut want: Map<String, Value> = c.as_object().expect("a case is an object").clone();
        for key in ["name", "diagram", "edits"] {
            want.remove(key);
        }
        if let Some(d) = compare_json::differ(&got, &Value::Object(want), "") {
            wrong.push(format!("{name}: {d}"));
        }
    }
    compare_json::report(cases.len(), wrong);
}

const KEYS: &[&str] = &[
    "in",
    "box",
    "name",
    "key",
    "type",
    "description",
    "code",
    "color",
    "icon",
    "near",
    "from",
    "to",
    "label",
    "tail",
    "head",
    "arrow",
    "side",
    "beside",
];
const DOES: &[&str] = &[
    "add",
    "add",
    "add",
    "set",
    "move",
    "connect",
    "set_arrow",
    "delete",
    "tidy",
    "x",
];
#[test]
fn odd_changes_do_not_panic() {
    let (all, _) = compare_json::recording("propose.json");
    let diagrams = diagrams(&all);
    let (_, d) = diagrams
        .iter()
        .find(|(k, _)| k == "small")
        .expect("the small diagram");
    let names: Vec<String> = d
        .by_age()
        .iter()
        .map(|&n| format!("#{}", d[n].id))
        .collect();
    let mut words: Vec<&str> = names.iter().map(String::as_str).collect();
    words.extend([
        "",
        " ",
        "#",
        "k",
        "#k",
        "new1",
        "new2",
        "e1",
        "e3",
        "none",
        "Table",
        "Class",
        "Field",
        "Method",
        "Boundary",
        "Sticky note",
        "Text",
        "Cache",
        "red",
        "server",
        "above",
        "left",
        "arrow",
        "nope",
        "😀 é",
        "\u{0}",
    ]);
    let mut r = Rng(3);
    let mut worked_out = 0;
    for _ in 0..1500 {
        let edits: Vec<Value> = (0..=r.below(5))
            .map(|_| {
                let mut e = Map::new();
                e.insert("do".into(), json!(DOES[r.below(DOES.len())]));
                // What each kind of change needs, mostly, and then anything.
                for key in ["in", "box", "from", "to"] {
                    if r.below(8) > 0 {
                        e.insert(key.into(), json!(names[r.below(names.len())]));
                    }
                }
                e.insert("name".into(), json!("n"));
                for _ in 0..r.below(4) {
                    let value = match r.below(8) {
                        0 => json!(r.below(5)),
                        1 => Value::Null,
                        2 => json!(true),
                        _ => json!(words[r.below(words.len())]),
                    };
                    e.insert(KEYS[r.below(KEYS.len())].into(), value);
                }
                if r.below(4) == 0 {
                    let path: Vec<Value> = (0..r.below(3))
                        .map(|_| match r.below(3) {
                            0 => json!({"x": 1e308, "y": -1e308}),
                            1 => json!({"x": r.below(900)}),
                            _ => json!({"beside": names[r.below(names.len())], "side": "above"}),
                        })
                        .collect();
                    e.insert("path".into(), json!(path));
                }
                Value::Object(e)
            })
            .collect();
        worked_out += usize::from(worked(d, &json!(edits), &mut Vec::new()).is_ok());
    }
    assert!(worked_out > 30, "only {worked_out} were worked out");
    for odd in [
        json!(1),
        json!([1]),
        json!([{}]),
        json!([{"do": 5}]),
        json!([{"do": "add"}]),
    ] {
        assert!(worked(d, &odd, &mut Vec::new()).is_err());
    }
}
