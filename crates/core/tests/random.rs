//! Random changes, from a fixed seed: undo and redo give back the same diagram, and the arrow index that is
//! kept up to date stays equal to one made from nothing.

use infinigram_core::model::{
    Asset, BoxId, BoxPatch, Color, Diagram, EdgeData, EdgePatch, Kind, Op, Tree,
};
use infinigram_draw::pt;
use serde_json::{Value, json};
use std::sync::Arc;

/// xorshift64*
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
}

struct Maker {
    random: Random,
    made: usize,
}

impl Maker {
    fn id(&mut self, prefix: &str) -> String {
        self.made += 1;
        format!("{prefix}{}", self.made)
    }

    fn tree(&mut self, depth: usize) -> Tree {
        let r = &mut self.random;
        let (x, y) = (r.below(900) as f64 / 4.0, r.below(900) as f64 / 8.0);
        let (w, h) = (1.0 + r.below(400) as f64, 1.0 + r.below(300) as f64);
        let kids = if depth == 0 { 0 } else { r.below(3) };
        let id = self.id("b");
        let mut t = Tree::new(id, Kind::Component, x, y, w, h);
        t.kids = (0..kids).map(|_| self.tree(depth - 1)).collect();
        t
    }

    /// A batch that fits the diagram, built on a copy so that later changes see earlier ones.
    fn batch(&mut self, d: &Diagram) -> Vec<Op> {
        let mut copy = d.clone();
        let mut ops = Vec::new();
        for _ in 0..=self.random.below(5) {
            let next = self.change(&copy);
            copy.apply(next.clone()).expect("a change that fits");
            ops.extend(next);
        }
        ops
    }

    fn change(&mut self, d: &Diagram) -> Vec<Op> {
        let all: Vec<BoxId> = d.walk(d.root()).collect();
        let others = &all[1..];
        let edges = d.edges();
        let id = |n: BoxId| Arc::clone(&d[n].id);
        let any = self.random.pick(&all);
        let at = self.random.below(d.kids(any).len() + 1);
        let at = (self.random.below(4) > 0).then_some(at);
        match self.random.below(12) {
            0 | 1 => vec![Op::Add {
                parent: id(any),
                index: at,
                tree: Box::new(self.tree(2)),
            }],
            2 if !others.is_empty() => {
                let n = self.random.pick(others);
                let mut ops: Vec<Op> = d
                    .touching(&[n])
                    .iter()
                    .map(|&e| Op::delete_edge(Arc::clone(&d[e].id)))
                    .collect();
                ops.push(Op::delete(id(n)));
                ops
            }
            3 => {
                let color = self
                    .random
                    .pick(&[None, Some(Color::Red), Some(Color::Blue)]);
                let v = BoxPatch::new()
                    .name(self.id("name "))
                    .color(color)
                    .x(self.random.below(500) as f64 / 3.0);
                vec![Op::set(id(any), v)]
            }
            4 | 5 if !others.is_empty() => {
                let n = self.random.pick(others);
                if d.inside(any, n) {
                    return vec![];
                }
                let len = d.kids(any).len() - usize::from(d.up(n) == Some(any));
                let v = BoxPatch::new().y(self.random.below(100) as f64);
                let i = at.map(|i| i.min(len));
                vec![Op::move_into(id(n), id(any), i, v)]
            }
            6 | 7 if others.len() > 1 => {
                let (a, b) = (self.random.pick(others), self.random.pick(others));
                if a == b {
                    return vec![];
                }
                let e = EdgeData::new(self.id("e"), id(a), id(b));
                let i = self.random.below(edges.len() + 1);
                let i = (self.random.below(2) > 0).then_some(i);
                vec![Op::AddEdge {
                    edge: Box::new(e),
                    index: i,
                }]
            }
            8 if !edges.is_empty() => {
                vec![Op::delete_edge(Arc::clone(&d[self.random.pick(edges)].id))]
            }
            9 if !edges.is_empty() => {
                let e = &d[self.random.pick(edges)];
                let via = self
                    .random
                    .pick(&[None, Some([pt(1.0, 2.0), pt(30.5, 40.0)])])
                    .map(|v| v.as_slice().into());
                let v = EdgePatch::new().via(via).label(Some(self.id("label ")));
                vec![Op::set_edge(Arc::clone(&e.id), v)]
            }
            10 if !edges.is_empty() && others.len() > 1 => {
                let e = &d[self.random.pick(edges)];
                let to = self.random.pick(others);
                if id(to) == e.from {
                    return vec![];
                }
                vec![Op::set_edge(Arc::clone(&e.id), EdgePatch::new().to(id(to)))]
            }
            11 => {
                let v = self
                    .random
                    .pick(&[false, true])
                    .then(|| Asset::new("pic", "data:,", Some(2.0)));
                let name = self.random.pick(&["p", "q"]);
                vec![Op::asset(name, v)]
            }
            _ => vec![],
        }
    }
}

fn plain(d: &Diagram) -> Value {
    let mut v: Value = serde_json::from_str(&d.to_json()).expect("valid JSON");
    // Pictures have no order that matters.
    v["assets"] = json!(v["assets"].as_object());
    v
}

fn index(d: &Diagram) -> Vec<(String, Vec<String>)> {
    let mut all: Vec<_> = d
        .walk(d.root())
        .map(|n| {
            let edges = d.edges_in(n).iter().map(|&e| d[e].id.to_string()).collect();
            (d[n].id.to_string(), edges)
        })
        .collect();
    all.sort();
    all
}

fn check_index(d: &Diagram) {
    let fresh = Diagram::from_json(&d.to_json()).expect("the diagram loads");
    assert_eq!(index(d), index(&fresh));
}

fn numbers(d: &Diagram) -> Vec<(String, BoxId)> {
    d.walk(d.root()).map(|n| (d[n].id.to_string(), n)).collect()
}

#[test]
fn random_changes_undo_and_redo() {
    for seed in 1..60u64 {
        let mut maker = Maker {
            random: Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
            made: 0,
        };
        let mut d = Diagram::blank();
        d.edges_in(d.root()); // so that the index is kept from the start
        let mut history = Vec::new();
        for _ in 0..40 {
            let ops = maker.batch(&d);
            let before = plain(&d);
            let ids = numbers(&d);

            // The same batch with something that cannot work at its end changes nothing.
            let mut failing = ops.clone();
            failing.push(Op::delete("no such box"));
            assert!(d.apply(failing).is_err());
            assert_eq!(plain(&d), before, "seed {seed}");
            check_index(&d);

            let back = d.apply(ops).expect("the changes fit the diagram");
            let after = plain(&d);
            check_index(&d);

            let text = serde_json::to_string(&back).expect("it can be written as JSON");
            let back: Vec<Op> = serde_json::from_str(&text).expect("valid JSON");
            let again = d.apply(back).expect("the changes fit the diagram");
            assert_eq!(plain(&d), before, "seed {seed}");
            assert_eq!(numbers(&d), ids, "seed {seed}");
            check_index(&d);

            history.push(d.apply(again).expect("the changes fit the diagram"));
            assert_eq!(plain(&d), after, "seed {seed}");
            check_index(&d);
        }
        for back in history.into_iter().rev() {
            d.apply(back).expect("the changes fit the diagram");
        }
        assert_eq!(plain(&d), plain(&Diagram::blank()), "seed {seed}");
        check_index(&d);
    }
}

#[test]
fn many_arrows_put_between_two_others_stay_in_order() {
    let mut d = Diagram::blank();
    let tree = |id: &str| Tree::new(id, Kind::Service, 0.0, 0.0, 1.0, 1.0);
    d.apply(vec![Op::add("root", tree("a")), Op::add("root", tree("b"))])
        .expect("the changes fit the diagram");
    d.edges_in(d.root());
    for i in 0..100 {
        let e = EdgeData::new(format!("e{i}"), "a", "b");
        let op = Op::AddEdge {
            edge: Box::new(e),
            index: Some(1),
        };
        d.apply(vec![op]).expect("the changes fit the diagram");
    }
    assert_eq!(d.edges_in(d.root()), d.edges());
    check_index(&d);
    assert_eq!(&*d[d.edges()[1]].id, "e99");
}
