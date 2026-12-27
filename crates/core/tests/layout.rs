//! Replays layout and tidy as recorded in `recordings/`, and measures `arrange`. Times with
//! `cargo test --release -p infinigram-core --test layout -- --ignored --nocapture`.
//!
//! The recorded calls to dagre are replayed in `src/dagre/tests.rs`.

use std::collections::HashMap;
use std::time::Instant;
use std::{fs, hint, thread};

use infinigram_core::layout::{Direction, Link};
use infinigram_core::model::{BoxId, Diagram};
use infinigram_core::tidy::Scope;
use infinigram_core::{layout, tidy};
use infinigram_draw::Size;
use serde_json::Value;

fn read(file: &str) -> Value {
    let path = format!("{}/../../recordings/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("valid JSON")
}

fn num(v: &Value) -> f64 {
    v.as_f64().expect("a number")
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
    let cases = all["cases"].as_array().expect("a list");
    assert_ne!(cases.len(), 0, "the recording has calls");
    for case in cases {
        let name = case["name"].as_str().expect("a string");
        let items = case["items"].as_array().expect("a list");
        let place: HashMap<&str, usize> = items
            .iter()
            .enumerate()
            .map(|(i, v)| (v["id"].as_str().expect("a string"), i))
            .collect();
        let sizes: Vec<Size> = items
            .iter()
            .map(|v| Size {
                w: num(&v["w"]),
                h: num(&v["h"]),
            })
            .collect();
        // A link to something that is not there is left out, as the app does.
        let links: Vec<Link> = case["links"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|l| {
                Some(Link {
                    from: *place.get(l[0].as_str().expect("a string"))?,
                    to: *place.get(l[1].as_str().expect("a string"))?,
                })
            })
            .collect();
        let aspect = case["aspect"].as_f64().unwrap_or(1.4);
        let plan = layout::arrange(
            &sizes,
            &links,
            aspect,
            if case["across"].as_bool().expect("true or false") {
                Direction::Across
            } else {
                Direction::ByShape
            },
        );
        let close = |got: f64, want: &Value, what: &str| {
            assert!(
                (got - num(want)).abs() <= 1e-6,
                "{name} {what}: {got} and not {want}"
            );
        };
        close(plan.w, &case["w"], "width");
        close(plan.h, &case["h"], "height");
        let at = case["at"].as_array().expect("a list");
        assert_eq!(plan.at.len(), at.len(), "{name}");
        for (got, want) in plan.at.iter().zip(at) {
            let id = want[0].as_str().expect("a string");
            close(got.x, &want[1], id);
            close(got.y, &want[2], id);
        }
    }
}

#[test]
fn tidying() {
    let all = read("tidy.json");
    let cases = all["cases"].as_array().expect("a list");
    assert_ne!(cases.len(), 0, "the recording has calls");
    let diagrams: HashMap<&str, Diagram> = all["diagrams"]
        .as_object()
        .expect("an object")
        .iter()
        .map(|(name, v)| {
            (
                name.as_str(),
                Diagram::from_json(&v.to_string()).expect("the diagram loads"),
            )
        })
        .collect();
    for case in cases {
        let name = case["name"].as_str().expect("a string");
        let d = &diagrams[case["diagram"].as_str().expect("a string")];
        let find = |v: &Value| -> BoxId {
            d.find(v.as_str().expect("a string"))
                .expect("the box is in the diagram")
        };
        let ns: Vec<BoxId> = case["ns"]
            .as_array()
            .expect("a list")
            .iter()
            .map(find)
            .collect();
        let ops = tidy::tidy_ops(
            d,
            find(&case["p"]),
            &ns,
            if case["partial"].as_bool().expect("true or false") {
                Scope::Selection
            } else {
                Scope::Level
            },
        );
        same(
            &serde_json::to_value(&ops).expect("it can be written as JSON"),
            &case["ops"],
            name,
        );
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

type Case = (Vec<Size>, Vec<Link>);

fn made(seed: u64, items: usize, links: usize, near: Option<usize>) -> Case {
    let mut r = Random(seed * 0x9e37_79b9 + 1);
    let sizes = (0..items)
        .map(|_| Size {
            w: 100.0 + 200.0 * r.next(),
            h: 40.0 + 150.0 * r.next(),
        })
        .collect();
    let links = (0..links)
        .map(|_| {
            let a = r.below(items);
            let b = match near {
                Some(near) => (a + 1 + r.below(near)) % items,
                None => r.below(items),
            };
            Link { from: a, to: b }
        })
        .collect();
    (sizes, links)
}

#[test]
fn a_long_chain_does_not_run_out_of_stack() {
    let sizes = vec![Size { w: 100.0, h: 50.0 }; 3_000];
    let links: Vec<Link> = (1..sizes.len())
        .map(|i| Link { from: i - 1, to: i })
        .collect();
    let small = thread::Builder::new().stack_size(96 * 1024);
    let plan = small
        .spawn(move || layout::arrange(&sizes, &links, 1.4, Direction::ByShape))
        .expect("a thread starts")
        .join()
        .expect("the thread does not panic");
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
                links = (1..items).map(|i| Link { from: i - 1, to: i }).collect();
            }
            let start = Instant::now();
            hint::black_box(layout::arrange(&sizes, &links, 1.4, Direction::ByShape));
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
