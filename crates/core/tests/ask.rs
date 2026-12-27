//! Replays `recordings/ask.json`.

mod compare_json;

use infinigram_core::ask;
use infinigram_core::model::{Diagram, Op};
use serde_json::Value;

fn run(d: &Diagram, f: &str, args: &[Value]) -> Result<String, String> {
    let text = |i: usize| args[i].as_str().expect("a text argument");
    let at = || d.find(text(0)).expect("the box of the case");
    Ok(match f {
        "outline" => ask::outline(
            d,
            at(),
            args.get(1)
                .and_then(Value::as_u64)
                .map_or(2, |v| v as usize),
        ),
        "find" => ask::find(d, text(0), Some(text(1))),
        "locate" => d[ask::locate(d, text(0)).map_err(|error| error.to_string())?]
            .id
            .to_string(),
        "locateArrow" => d[ask::locate_arrow(d, text(0)).map_err(|error| error.to_string())?]
            .id
            .to_string(),
        "read" => ask::read(d, at()),
        "tag" => ask::tag(d, at()),
        "pathOf" => ask::path_of(d, at()),
        "label" => ask::label(d, at()),
        "arrowLine" => ask::arrow_line(d, d.find_edge(text(0)).expect("the arrow of the case")),
        other => panic!("unknown function {other}"),
    })
}

#[test]
fn recorded_reading() {
    let (all, cases) = compare_json::recording("ask.json");
    let mut wrong = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().expect("a case has a name");
        let data = &all["diagrams"][c["diagram"].as_str().expect("a case names its diagram")];
        let mut d = Diagram::from_json(&data.to_string()).expect("a recorded diagram loads");
        if let Some(ops) = c.get("ops") {
            let ops: Vec<Op> = serde_json::from_value(ops.clone()).expect("recorded changes");
            d.apply(ops).expect("the recorded changes apply");
        }
        let got = run(
            &d,
            c["fn"].as_str().expect("a case names a function"),
            c["args"].as_array().expect("a case has arguments"),
        );
        let want = match c.get("error") {
            Some(e) => Err(e.as_str().expect("an error is text").to_owned()),
            None => Ok(c["result"].as_str().expect("a result is text").to_owned()),
        };
        if got != want {
            wrong.push(format!("{name}:\n  got  {got:?}\n  want {want:?}"));
        }
    }
    compare_json::report(cases.len(), wrong);
}
