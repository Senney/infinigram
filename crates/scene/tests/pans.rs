//! Arrow paths are kept while only the camera slides. A kept layout has to be the one that would be worked out afresh.
//!
//! It is, within 0.01 px, except where the computation itself does not survive a slide: where routes tie, or lie exactly
//! along each other, the last bits of the screen positions decide, as in the first app. There a fresh layout can take
//! another way from one frame to the next, and a kept one holds on to the way it took first. So two things are checked:
//! that a kept path is always the first one moved along, and that fresh and kept agree on every diagram with no such
//! ties. For the two that have them, the difference is counted.

mod common;

use std::collections::HashMap;

use infinigram_core::model::{Diagram, EdgeId};
use infinigram_draw::Pt;
use infinigram_scene::{Layout, Layouter, View};

/// A small generator of the same numbers every time.
struct Random(u64);

impl Random {
    /// From 0 up to 1.
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

/// The two diagrams made to be full of arrows that tie.
const TIED: [&str; 2] = ["labels", "busy-arrows"];

fn off(p: Pt, q: Pt) -> f64 {
    (p.x - q.x).abs().max((p.y - q.y).abs())
}

/// Whether arrows and labels are the same within 0.01 px.
fn same(kept: &Layout, fresh: &Layout) -> bool {
    kept.arrows.len() == fresh.arrows.len()
        && kept.labels.len() == fresh.labels.len()
        && kept.arrows.iter().zip(&fresh.arrows).all(|(a, b)| {
            let (p, q) = (kept.points(a), fresh.points(b));
            a.edge == b.edge
                && p.len() == q.len()
                && p.iter().zip(q).all(|(&p, &q)| off(p, q) <= 0.01)
        })
        && kept.labels.iter().zip(&fresh.labels).all(|(a, b)| {
            let (p, q) = (a.spot.rect, b.spot.rect);
            (p.x - q.x).abs() <= 0.01 && (p.y - q.y).abs() <= 0.01 && a.spot.up == b.spot.up
        })
}

fn origin(view: &View, d: &Diagram) -> Pt {
    let s = view.space(d, d.root());
    Pt { x: s.x, y: s.y }
}

#[test]
fn kept_paths_are_as_fresh_ones() {
    let mut diagrams: Vec<(String, Diagram)> =
        ["sample", "arrows", "labels", "steered", "kinds", "contents"]
            .iter()
            .map(|n| (n.to_string(), common::scene_diagram(n)))
            .collect();
    for n in ["busy-arrows", "system-overview", "database", "deep-nesting"] {
        diagrams.push((
            n.into(),
            common::diagram(&format!("recordings/corpus/{n}.izd")),
        ));
    }
    let mut random = Random(7);
    let mut failed = Vec::new();
    for (name, d) in &diagrams {
        let mut boxes = vec![d.root()];
        let mut i = 0;
        while i < boxes.len() {
            boxes.extend_from_slice(d.kids(boxes[i]));
            i += 1;
        }
        let (mut frames, mut other) = (0, 0);
        for stop in 0..25 {
            let mut view = View::new(d, 1280.0, 800.0);
            let to = if stop == 0 {
                d.root()
            } else {
                boxes[random.pick(boxes.len())]
            };
            view.look(d, view.frame(d, to));
            view.zoom_at(d, 640.0, 400.0, 0.3 + random.next() * 2.0);
            let mut kept = Layouter::default();
            // Each path as it was first found, and where the diagram then was.
            let mut first: HashMap<EdgeId, (Vec<Pt>, Pt)> = HashMap::new();
            for step in 0..40 {
                if step > 0 {
                    let far = if step % 7 == 0 { 900.0 } else { 90.0 };
                    view.pan(d, (random.next() - 0.5) * far, (random.next() - 0.5) * far);
                }
                let scene = view.scene(d, &[], None, None);
                let mut fresh = Layouter::default();
                let a = kept.layout(&scene, &mut common::measured());
                let b = fresh.layout(&scene, &mut common::measured());
                frames += 1;
                let now = origin(&view, d);
                for arrow in &a.arrows {
                    let pts = a.points(arrow);
                    let (was, at) = first
                        .entry(arrow.edge)
                        .or_insert_with(|| (pts.to_vec(), now));
                    // Points that were cut off far outside the window say nothing.
                    let cut = |p: Pt| p.x.abs() > 3900.0 || p.y.abs() > 3900.0;
                    let moved = pts.len() == was.len()
                        && pts.iter().zip(was.iter()).all(|(&p, &q)| {
                            let q_now = Pt {
                                x: q.x + now.x - at.x,
                                y: q.y + now.y - at.y,
                            };
                            cut(q) || cut(p) || off(p, q_now) <= 0.01
                        });
                    if !moved {
                        failed.push(format!(
                            "{name} stop {stop} step {step}: {} did not just move",
                            d[arrow.edge].id
                        ));
                    }
                }
                if !same(a, b) {
                    other += 1;
                    if step == 0 || !TIED.contains(&name.as_str()) {
                        failed.push(format!("{name} stop {stop} step {step}: not as fresh"));
                    }
                }
            }
        }
        println!("{name}: {frames} frames, {other} where a fresh layout takes another way");
    }
    failed.truncate(10);
    assert!(failed.is_empty(), "{failed:#?}");
}
