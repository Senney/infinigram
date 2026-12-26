//! A made-up system of about 100,000 boxes, for measuring speed: 50 services, 40 components each, 50 classes each.

use crate::model::{Assets, Diagram, EdgeData, Kind, Tree, UNIT};
use std::sync::Arc;

struct Numbers(usize);

impl Numbers {
    /// `n` boxes in rows of `cols`, each with what `below` puts in it.
    fn grid(
        &mut self,
        kind: Kind,
        name: &str,
        n: usize,
        cols: usize,
        below: &dyn Fn(&mut Self) -> Vec<Tree>,
    ) -> Vec<Tree> {
        (0..n)
            .map(|j| {
                let gap = 20.0;
                let w = (UNIT - gap * (cols as f64 + 1.0)) / cols as f64;
                let rows = n.div_ceil(cols) as f64;
                let h = (720.0 - gap * rows) / rows;
                self.0 += 1;
                let mut tree = Tree::new(
                    format!("b{}", self.0),
                    kind,
                    gap + (j % cols) as f64 * (w + gap),
                    85.0 + (j / cols) as f64 * (h + gap),
                    w,
                    h.min(w * 0.8),
                );
                tree.name = format!("{name} {}", j + 1);
                tree.kids = below(self);
                tree.kids_last()
            })
            .collect()
    }
}

/// The speed test diagram, 102,051 boxes. Takes a moment to build.
///
/// # Panics
///
/// Never: the diagram it builds is valid.
#[must_use]
pub fn stress() -> Diagram {
    let classes = |ids: &mut Numbers| ids.grid(Kind::Class, "Class", 50, 10, &|_| Vec::new());
    let components = |ids: &mut Numbers| ids.grid(Kind::Component, "Component", 40, 8, &classes);
    let kids = Numbers(0).grid(Kind::Service, "Service", 50, 10, &components);

    let arrow = |id: String, from: &Tree, to: &Tree| {
        EdgeData::new(id, Arc::clone(&from.id), Arc::clone(&to.id)).with_label("")
    };
    let mut edges = Vec::new();
    for (a, s) in kids.iter().enumerate() {
        for (b, c) in s.kids.iter().enumerate() {
            if b % 8 < 7 {
                edges.push(arrow(format!("l{a}_{b}"), c, &s.kids[b + 1]));
            }
        }
        if a % 10 < 9 {
            let to = &kids[a + 1].kids[0].kids[0];
            edges.push(arrow(format!("k{a}"), &s.kids[7].kids[0], to));
        }
    }
    let mut root = Tree::new("root", Kind::System, 0.0, 0.0, 1000.0, 800.0);
    root.name = "Speed test".into();
    root.kids = kids;
    Diagram::new(root.kids_last(), edges, Assets::default())
        .expect("the speed test is a valid diagram")
}
