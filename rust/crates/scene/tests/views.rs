//! Draws every view of `scene/views.json` and compares the SVG and what the layout worked out.

mod common;

use common::view::{Setup, setup};
use common::*;
use infinigram_draw::{Ruler, svg::SvgSurface};
use infinigram_scene::{Painter, Scene, dots};
use serde_json::Value;

fn draw(c: &Value, s: &Setup, ruler: TestRuler) -> (String, Painter) {
    let edge = c["edge"].as_str().map(|e| s.d.find_edge(e).unwrap());
    let scene = Scene {
        ..s.view.scene(&s.d, &s.selected, edge, s.marks.as_ref())
    };
    let mut surface = SvgSurface::new(s.view.w.round(), s.view.h.round(), ruler);
    if let Some(pictures) = c["pictures"].as_object() {
        for (id, size) in pictures {
            surface.set_picture_size(id.as_str(), num(&size[0]), num(&size[1]));
        }
    }
    let mut painter = Painter::default();
    painter.paint(&mut surface, &scene, &s.style);
    (surface.into_svg(""), painter)
}

#[test]
fn every_view_is_drawn_as_recorded() {
    let all = json("rust/reference/data/scene/views.json");
    let mut svg = Report::default();
    let mut layout = Report::default();
    let mut good_views = 0;
    let cases = list(&all["cases"]);
    for c in cases {
        let name = str(&c["name"]);
        let s = setup(c);
        let before = svg.failed.len() + layout.failed.len();
        let (ours, painter) = draw(c, &s, measured());
        compare_svg(&mut svg, name, &ours, str(&c["svg"]));
        let out = painter.layout();
        let d = &s.d;
        let r = &mut layout;
        r.same(
            || format!("{name} start"),
            &*d[out.start().unwrap()].id,
            str(&c["start"]),
        );
        r.same(
            || format!("{name} shown"),
            out.seen.len() as f64,
            num(&c["shown"]),
        );
        for (seen, b) in out.seen.iter().zip(list(&c["boxes"])) {
            r.same(|| format!("{name} box"), &*d[seen.n].id, str(&b[0]));
            for (ours, at) in [seen.r.x, seen.r.y, seen.r.w, seen.r.h]
                .into_iter()
                .zip(1..)
            {
                r.near(|| format!("{name} box {}", d[seen.n].id), ours, num(&b[at]));
            }
            r.near(
                || format!("{name} openness {}", d[seen.n].id),
                seen.open,
                num(&b[5]),
            );
        }
        let recorded = list(&c["paths"]);
        if !recorded.is_empty() {
            let paths: Vec<_> = d
                .edges()
                .iter()
                .filter_map(|&e| Some((e, out.path(e)?)))
                .collect();
            r.same(|| format!("{name} paths"), paths.len(), recorded.len());
            for ((e, path), want) in paths.iter().zip(recorded) {
                let what = || format!("{name} path {}", d[*e].id);
                r.same(what, &*d[*e].id, str(&want[0]));
                r.same(what, path.pts.len(), list(&want[1]).len());
                for (p, w) in path.pts.iter().zip(list(&want[1])) {
                    r.near(what, p.x, num(&w[0]));
                    r.near(what, p.y, num(&w[1]));
                }
                r.same(what, path.spot.is_some(), !want[2].is_null());
                if let Some(spot) = path.spot {
                    let q = spot.rect;
                    for (at, ours) in [q.x, q.y, q.w, q.h].into_iter().enumerate() {
                        r.near(|| format!("{} spot", what()), ours, num(&want[2][at]));
                    }
                    r.same(what, spot.up, num(&want[2][4]) == 1.0);
                }
            }
        }
        r.same(
            || format!("{name} here"),
            &*d[s.view.here(d)].id,
            str(&c["here"]),
        );
        let edge = c["edge"].as_str().map(|e| d.find_edge(e).unwrap());
        match edge {
            Some(e) => {
                let ours = dots(&s.view, d, out, e);
                let want = list(&c["dots"]);
                r.same(|| format!("{name} dots"), ours.len(), want.len());
                for (a, b) in ours.iter().zip(want) {
                    r.near(|| format!("{name} dot x"), a.at.x, num(&b["at"][0]));
                    r.near(|| format!("{name} dot y"), a.at.y, num(&b["at"][1]));
                    r.same(|| format!("{name} dot i"), a.i as f64, num(&b["i"]));
                    r.same(|| format!("{name} dot solid"), a.solid, b["solid"] == true);
                }
            }
            None => r.same(|| format!("{name} dots"), c["dots"].is_null(), true),
        }
        let one =
            (s.selected.len() == 1 && s.view.movable(d, s.selected[0])).then(|| s.selected[0]);
        match one.filter(|&n| s.view.shows_handles(d, n)) {
            Some(n) => {
                for (p, w) in s.view.handles(d, n).iter().zip(list(&c["handles"])) {
                    r.near(|| format!("{name} handle"), p.x, num(&w[0]));
                    r.near(|| format!("{name} handle"), p.y, num(&w[1]));
                }
            }
            None => r.same(|| format!("{name} handles"), c["handles"].is_null(), true),
        }
        if svg.failed.len() + layout.failed.len() == before {
            good_views += 1;
        }
    }
    println!("{good_views} of {} views pass", cases.len());
    let ok = [svg.passed("SVG elements"), layout.passed("layout numbers")];
    assert_eq!(ok, [true; 2]);
}

/// How far the widths that the app draws are from those that Chromium measured, at 100 px. All but a handful of texts
/// with a slash or many signs agree; the others are up to 1.3% wider as shaped by the graphics crate.
#[test]
fn shaped_widths_are_close_to_the_recorded_ones() {
    let v = json("rust/reference/data/scene/widths.json");
    let at = list(&v["sizes"])
        .iter()
        .position(|s| num(s) == 100.0)
        .unwrap();
    let mut ruler = TestRuler { only_shaped: true };
    let (mut checked, mut off, mut worst) = (0, 0, 0.0f64);
    for c in list(&v["cases"]) {
        if c["fallback"] == true {
            continue;
        }
        for (i, face) in FACES.into_iter().enumerate() {
            let want = num(&c["w"][i][at]);
            let apart = (ruler.width(str(&c["s"]), face, 100.0) - want).abs();
            checked += 1;
            off += usize::from(apart > 0.2);
            worst = worst.max(apart / want.max(100.0));
        }
    }
    println!(
        "{checked} widths, {off} more than 0.2 px apart at 100 px, worst {:.2}%",
        worst * 100.0
    );
    assert!(off <= 18 && worst < 0.015);
}
