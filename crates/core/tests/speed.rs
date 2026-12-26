//! Times for the speed test diagram. Run with
//! `cargo test --release -p infinigram-core --test speed -- --ignored --nocapture`.

use std::hint;
use std::sync::Arc;
use std::time::Instant;

use infinigram_core::model::{BoxPatch, Diagram, EdgePatch, Op, Tree};
use infinigram_core::stress;

/// The fastest and the middle of several runs, in milliseconds.
fn time(name: &str, runs: usize, mut f: impl FnMut()) {
    let mut all: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    all.sort_by(f64::total_cmp);
    println!(
        "{name:40} best {:9.4} ms   median {:9.4} ms",
        all[0],
        all[runs / 2]
    );
}

#[test]
#[ignore = "a measurement, not a check"]
fn speed() {
    let mut d = stress::stress();
    let text = d.to_json();
    println!("{} boxes, {} bytes", d.len(), text.len());
    time("build", 5, || drop(hint::black_box(stress::stress())));
    let mut kept = Vec::new();
    time("load", 15, || {
        kept.push(Diagram::from_json(&text).expect("the diagram loads"));
    });
    kept.clear();
    time("save", 15, || drop(hint::black_box(d.to_json())));
    time("copy", 5, || drop(hint::black_box(d.clone())));
    let root = d.root();
    time("first edges_in (builds the index)", 15, || {
        let copy = d.clone();
        let start = Instant::now();
        hint::black_box(copy.edges_in(root));
        println!(
            "  index alone {:.4} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
    });
    d.edges_in(root);

    let undo = |d: &mut Diagram, name: &str, ops: &dyn Fn() -> Vec<Op>| {
        time(name, 101, || {
            let back = d.apply(ops()).expect("the changes fit the diagram");
            d.apply(back).expect("the changes fit the diagram");
        });
    };
    undo(&mut d, "apply + undo: rename a box", &|| {
        vec![Op::set("b3", BoxPatch::new().name("x"))]
    });
    undo(&mut d, "apply + undo: label an arrow", &|| {
        vec![Op::set_edge(
            "l0_0",
            EdgePatch::new().label(Some("x".into())),
        )]
    });
    undo(&mut d, "apply + undo: move a class", &|| {
        vec![Op::move_into("b4", "b2100", None, BoxPatch::new())]
    });
    let tree: Tree = d.tree(d.find("b4").expect("the box is in the diagram"));
    undo(&mut d, "apply + undo: add a box", &|| {
        let mut t = tree.clone();
        t.data.id = "new".into();
        vec![Op::add("b2", t)]
    });
    undo(&mut d, "apply + undo: delete a class", &|| {
        vec![Op::delete("b5")]
    });
    let b1 = d.find("b1").expect("the box is in the diagram");
    let edels: Vec<Op> = d
        .touching(&[b1])
        .iter()
        .map(|&e| Op::delete_edge(Arc::clone(&d[e].id)))
        .collect();
    undo(&mut d, "apply + undo: delete a service (2041)", &|| {
        edels.iter().cloned().chain([Op::delete("b1")]).collect()
    });
}
