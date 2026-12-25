//! Replays layout and tidy as recorded in `rust/reference/data`, and measures `arrange`. Times with
//! `cargo test --release -p infinigram-core --test layout -- --ignored --nocapture`.
//!
//! The recorded calls to dagre are replayed in `src/dagre/tests.rs`.

use std::collections::HashMap;
use std::time::Instant;

use infinigram_core::layout::arrange;
use infinigram_core::model::{BoxId, Diagram};
use infinigram_core::tidy::tidy_ops;
use serde_json::Value;

fn read(file: &str) -> Value {
    let path = format!("{}/../../reference/data/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

/// Equal in value and order, but for numbers within 1e-6 of each other.
fn same(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(_), Value::Number(_)) => {
            assert!(
                (num(got) - num(want)).abs() <= 1e-6,
                "{at}: {got} and not {want}"
            );
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: {got} and not {want}");
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                same(a, b, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let keys = |m: &serde_json::Map<String, Value>| m.keys().cloned().collect::<Vec<_>>();
            assert_eq!(keys(a), keys(b), "{at}: {got} and not {want}");
            for (k, v) in a {
                same(v, &b[k], &format!("{at}.{k}"));
            }
        }
        _ => assert_eq!(got, want, "{at}"),
    }
}

#[test]
fn layouts() {
    let all = read("layout.json");
    let cases = all["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let items = case["items"].as_array().unwrap();
        let place: HashMap<&str, usize> = items
            .iter()
            .enumerate()
            .map(|(i, v)| (v["id"].as_str().unwrap(), i))
            .collect();
        let sizes: Vec<(f64, f64)> = items.iter().map(|v| (num(&v["w"]), num(&v["h"]))).collect();
        // A link to something that is not there is left out, as the app does.
        let links: Vec<(usize, usize)> = case["links"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| {
                Some((
                    *place.get(l[0].as_str().unwrap())?,
                    *place.get(l[1].as_str().unwrap())?,
                ))
            })
            .collect();
        let aspect = case["aspect"].as_f64().unwrap_or(1.4);
        let plan = arrange(&sizes, &links, aspect, case["across"].as_bool().unwrap());
        let close = |got: f64, want: &Value, what: &str| {
            assert!(
                (got - num(want)).abs() <= 1e-6,
                "{name} {what}: {got} and not {want}"
            );
        };
        close(plan.w, &case["w"], "width");
        close(plan.h, &case["h"], "height");
        let at = case["at"].as_array().unwrap();
        assert_eq!(plan.at.len(), at.len(), "{name}");
        for (got, want) in plan.at.iter().zip(at) {
            let id = want[0].as_str().unwrap();
            close(got.x, &want[1], id);
            close(got.y, &want[2], id);
        }
    }
}

#[test]
fn tidying() {
    let all = read("tidy.json");
    let cases = all["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    let diagrams: HashMap<&str, Diagram> = all["diagrams"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, v)| (name.as_str(), Diagram::from_json(&v.to_string()).unwrap()))
        .collect();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let d = &diagrams[case["diagram"].as_str().unwrap()];
        let find = |v: &Value| -> BoxId { d.find(v.as_str().unwrap()).unwrap() };
        let ns: Vec<BoxId> = case["ns"].as_array().unwrap().iter().map(find).collect();
        let ops = tidy_ops(d, find(&case["p"]), &ns, case["partial"].as_bool().unwrap());
        same(&serde_json::to_value(&ops).unwrap(), &case["ops"], name);
    }
}

/// A repeatable stream of numbers from 0 to below 1.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
}

type Case = (Vec<(f64, f64)>, Vec<(usize, usize)>);

fn made(seed: u64, items: usize, links: usize, near: Option<usize>) -> Case {
    let mut r = Random(seed * 0x9e37_79b9 + 1);
    let sizes = (0..items)
        .map(|_| (100.0 + 200.0 * r.next(), 40.0 + 150.0 * r.next()))
        .collect();
    let links = (0..links)
        .map(|_| {
            let a = r.below(items);
            let b = match near {
                Some(near) => (a + 1 + r.below(near)) % items,
                None => r.below(items),
            };
            (a, b)
        })
        .collect();
    (sizes, links)
}

#[test]
fn a_long_chain_does_not_run_out_of_stack() {
    let sizes = vec![(100.0, 50.0); 3_000];
    let links: Vec<(usize, usize)> = (1..sizes.len()).map(|i| (i - 1, i)).collect();
    let small = std::thread::Builder::new().stack_size(96 * 1024);
    let plan = small
        .spawn(move || arrange(&sizes, &links, 1.4, false))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(plan.at.len(), 3_000);
}

#[test]
#[ignore = "a measurement, not a check"]
fn speed() {
    let sets: [(&str, usize, usize, Option<usize>); 6] = [
        ("60 items, 90 links", 60, 90, None),
        ("60 items, 80 links, short", 60, 80, Some(4)),
        ("400 items, 600 links", 400, 600, None),
        ("400 items, 600 links, short", 400, 600, Some(8)),
        ("400 items, 400 links", 400, 400, None),
        ("400 items, a chain", 400, 0, None),
    ];
    for (name, items, links, near) in sets {
        let mut times = Vec::new();
        for seed in 0..15 {
            let (sizes, mut links) = made(seed, items, links, near);
            if links.is_empty() {
                links = (1..items).map(|i| (i - 1, i)).collect();
            }
            let start = Instant::now();
            std::hint::black_box(arrange(&sizes, &links, 1.4, false));
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{name:32} median {:8.3} ms   slowest {:8.3} ms",
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}
