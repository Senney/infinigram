//! What a click finds, as recorded in `scene/hits.json`.

mod common;

use common::{Report, view};
use infinigram_scene::{Hit, Layouter};

#[test]
fn what_is_under_the_pointer_is_as_recorded() {
    let views = common::json("recordings/scene/views.json");
    let all = common::json("recordings/scene/hits.json");
    let mut r = Report::default();
    for case in common::list(&all["cases"]) {
        let name = common::str(&case["view"]);
        let c = common::list(&views["cases"])
            .iter()
            .find(|c| c["name"] == name)
            .expect("each case of hits names a view");
        let s = view::setup(c);
        let d = &s.d;
        let edge = c["edge"].as_str().map(|e| {
            d.find_edge(e)
                .expect("the recorded arrow is in the diagram")
        });
        let scene = s.view.scene(d, &s.selected, edge, s.marks.as_ref());
        let mut layouter = Layouter::default();
        let out = layouter.layout(&scene, &mut common::measured());

        let segments = common::list(&case["segments"]);
        r.same(
            || format!("{name} segments"),
            out.hits.len(),
            segments.len(),
        );
        for (
            i,
            (
                &Hit {
                    edge: e,
                    from: p,
                    to: q,
                },
                want,
            ),
        ) in out.hits.iter().zip(segments).enumerate()
        {
            r.same(
                || format!("{name} segment {i}"),
                &*d[e].id,
                common::str(&want[0]),
            );
            for (ours, theirs) in [
                (p.x, &want[1][0]),
                (p.y, &want[1][1]),
                (q.x, &want[2][0]),
                (q.y, &want[2][1]),
            ] {
                r.near(|| format!("{name} segment {i}"), ours, common::num(theirs));
            }
        }

        let anchors = common::list(&case["anchors"]);
        r.same(|| format!("{name} anchors"), d.edges().len(), anchors.len());
        for (&e, want) in d.edges().iter().zip(anchors) {
            let what = || format!("{name} anchor {}", d[e].id);
            r.same(what, &*d[e].id, common::str(&want[0]));
            let (a, b) = d.ends(e).expect("an arrow of the diagram has two ends");
            let top = d.shared(a, b);
            if a == top || b == top {
                r.same(what, want[1].is_null(), true);
                continue;
            }
            r.same(what, &*d[top].id, common::str(&want[1]));
            let places = layouter.positions();
            for (end, want) in [(a, &want[2]), (b, &want[3])] {
                let ours = places.anchor(d, end, top);
                let q = ours.rect;
                for (v, key) in [(q.x, "x"), (q.y, "y"), (q.w, "w"), (q.h, "h")] {
                    r.near(what, v, common::num(&want[key]));
                }
                r.same(what, ours.flat, want["flat"] == true);
                r.same(what, ours.mid, want["mid"] == true);
                r.same(what, ours.shape.is_some(), !want["shape"].is_null());
            }
        }

        let out = layouter.last();
        for point in common::list(&case["points"]) {
            let (x, y) = (common::num(&point["p"][0]), common::num(&point["p"][1]));
            let what = || format!("{name} at {x},{y}");
            let hit = s.view.hit(d, x, y);
            r.same(what, &*d[hit].id, common::str(&point["hit"]));
            r.same(
                what,
                &*d[s.view.room(d, x, y, |_| false)].id,
                common::str(&point["room"]),
            );
            let on = s.view.hit_edge(out, x, y).map(|e| &*d[e].id);
            r.same(what, on, point["edge"].as_str());
            r.same(what, s.view.movable(d, hit), point["movable"] == true);
            if let (Some(e), Some(want)) = (edge, point.get("grab")) {
                let ours = infinigram_scene::grab(&s.view, d, out, e, x, y, 10.0);
                r.same(what, ours.is_some(), !want.is_null());
                if let Some(dot) = ours.filter(|_| !want.is_null()) {
                    r.near(what, dot.at.x, common::num(&want["at"][0]));
                    r.near(what, dot.at.y, common::num(&want["at"][1]));
                    r.same(what, dot.i as f64, common::num(&want["i"]));
                    r.same(what, dot.solid, want["solid"] == true);
                }
            }
        }
    }
    r.finish("hits");
}
