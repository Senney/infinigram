//! Draws every view of `scene/views.json` and compares the SVG and what the layout worked out.

mod common;

use common::view::{self, Setup};
use common::{FACES, Report, TestRuler};
use infinigram_core::model::BoxId;
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Ruler, Size};
use infinigram_scene::{Painter, Scene};
use serde_json::{Value, json};

fn draw(c: &Value, s: &Setup, ruler: TestRuler) -> (String, Painter) {
    let edge = c["edge"].as_str().map(|e| {
        s.d.find_edge(e)
            .expect("the recorded arrow is in the diagram")
    });
    let scene = Scene {
        ..s.view.scene(&s.d, &s.selected, edge, s.marks.as_ref())
    };
    let mut surface = SvgSurface::new(s.view.w.round(), s.view.h.round(), ruler);
    if let Some(pictures) = c["pictures"].as_object() {
        for (id, size) in pictures {
            let size = Size {
                w: common::num(&size[0]),
                h: common::num(&size[1]),
            };
            surface.set_picture_size(id.as_str(), size);
        }
    }
    let mut painter = Painter::default();
    painter.paint(&mut surface, &scene, &s.style);
    (surface.into_svg(""), painter)
}

/// The case with what comes out now in the place of what was recorded.
fn retake(c: &Value, s: &Setup, svg: &str, painter: &Painter) -> Value {
    let d = &s.d;
    let out = painter.layout();
    let id = |n: BoxId| Value::from(&*d[n].id);
    let pair = |x, y| Value::from(vec![common::number(x), common::number(y)]);
    let mut new = c.clone();
    new["svg"] = svg.into();
    new["start"] = out.start().map_or(Value::Null, id);
    new["shown"] = out.seen.len().into();
    new["boxes"] = out
        .seen
        .iter()
        .map(|b| {
            let r = b.rect;
            let mut row = vec![id(b.node)];
            row.extend([r.x, r.y, r.w, r.h, b.open].map(common::number));
            Value::from(row)
        })
        .collect();
    // Left empty where it was, for the views with very many arrows.
    if !c["paths"].as_array().is_some_and(Vec::is_empty) {
        new["paths"] = d
            .edges()
            .iter()
            .filter_map(|&e| Some((e, out.path(e)?)))
            .map(|(e, path)| {
                let pts: Vec<Value> = path.points.iter().map(|p| pair(p.x, p.y)).collect();
                let spot = path.spot.map_or(Value::Null, |spot| {
                    let q = spot.rect;
                    let up = f64::from(u8::from(spot.up));
                    [q.x, q.y, q.w, q.h, up]
                        .map(common::number)
                        .into_iter()
                        .collect()
                });
                Value::from(vec![Value::from(&*d[e].id), pts.into(), spot])
            })
            .collect();
    }
    new["here"] = id(s.view.here(d));
    new["dots"] = c["edge"].as_str().map_or(Value::Null, |e| {
        s.view
            .dots(
                d,
                out,
                d.find_edge(e)
                    .expect("the recorded arrow is in the diagram"),
            )
            .iter()
            .map(|o| {
                let at = pair(o.at.x, o.at.y);
                json!({"at": at, "i": o.i, "solid": o.solid})
            })
            .collect()
    });
    new["handles"] = (s.selected.len() == 1 && s.view.movable(d, s.selected[0]))
        .then(|| s.selected[0])
        .filter(|&n| s.view.shows_handles(d, n))
        .map_or(Value::Null, |n| {
            s.view
                .handles(d, n)
                .iter()
                .map(|p| pair(p.x, p.y))
                .collect()
        });
    new
}

#[test]
fn every_view_is_drawn_as_recorded() {
    let all = common::json("recordings/scene/views.json");
    let mut svg = Report::default();
    let mut layout = Report::default();
    let mut good_views = 0;
    let cases = common::list(&all["cases"]);
    // What `UPDATE=1` writes back: the recorded cases, with those that differ taken again.
    let mut kept = Vec::new();
    let mut retaken = 0;
    for c in cases {
        let name = common::str(&c["name"]);
        let s = view::setup(c);
        let before = svg.failed.len() + layout.failed.len();
        let was = (svg.failed.len(), layout.failed.len());
        let (ours, painter) = draw(c, &s, common::measured());
        common::compare_svg(&mut svg, name, &ours, common::str(&c["svg"]));
        let out = painter.layout();
        let d = &s.d;
        let r = &mut layout;
        r.same(
            || format!("{name} start"),
            &*d[out.start().expect("something is shown")].id,
            common::str(&c["start"]),
        );
        r.same(
            || format!("{name} shown"),
            out.seen.len() as f64,
            common::num(&c["shown"]),
        );
        for (seen, b) in out.seen.iter().zip(common::list(&c["boxes"])) {
            r.same(
                || format!("{name} box"),
                &*d[seen.node].id,
                common::str(&b[0]),
            );
            for (ours, at) in [seen.rect.x, seen.rect.y, seen.rect.w, seen.rect.h]
                .into_iter()
                .zip(1..)
            {
                r.near(
                    || format!("{name} box {}", d[seen.node].id),
                    ours,
                    common::num(&b[at]),
                );
            }
            r.near(
                || format!("{name} openness {}", d[seen.node].id),
                seen.open,
                common::num(&b[5]),
            );
        }
        let recorded = common::list(&c["paths"]);
        if !recorded.is_empty() {
            let paths: Vec<_> = d
                .edges()
                .iter()
                .filter_map(|&e| Some((e, out.path(e)?)))
                .collect();
            r.same(|| format!("{name} paths"), paths.len(), recorded.len());
            for ((e, path), want) in paths.iter().zip(recorded) {
                let what = || format!("{name} path {}", d[*e].id);
                r.same(what, &*d[*e].id, common::str(&want[0]));
                r.same(what, path.points.len(), common::list(&want[1]).len());
                for (p, w) in path.points.iter().zip(common::list(&want[1])) {
                    r.near(what, p.x, common::num(&w[0]));
                    r.near(what, p.y, common::num(&w[1]));
                }
                r.same(what, path.spot.is_some(), !want[2].is_null());
                if let Some(spot) = path.spot {
                    let q = spot.rect;
                    for (at, ours) in [q.x, q.y, q.w, q.h].into_iter().enumerate() {
                        r.near(
                            || format!("{} spot", what()),
                            ours,
                            common::num(&want[2][at]),
                        );
                    }
                    r.same(what, spot.up, common::num(&want[2][4]) == 1.0);
                }
            }
        }
        r.same(
            || format!("{name} here"),
            &*d[s.view.here(d)].id,
            common::str(&c["here"]),
        );
        let edge = c["edge"].as_str().map(|e| {
            d.find_edge(e)
                .expect("the recorded arrow is in the diagram")
        });
        match edge {
            Some(e) => {
                let ours = s.view.dots(d, out, e);
                let want = common::list(&c["dots"]);
                r.same(|| format!("{name} dots"), ours.len(), want.len());
                for (a, b) in ours.iter().zip(want) {
                    r.near(|| format!("{name} dot x"), a.at.x, common::num(&b["at"][0]));
                    r.near(|| format!("{name} dot y"), a.at.y, common::num(&b["at"][1]));
                    r.same(|| format!("{name} dot i"), a.i as f64, common::num(&b["i"]));
                    r.same(|| format!("{name} dot solid"), a.solid, b["solid"] == true);
                }
            }
            None => r.same(|| format!("{name} dots"), c["dots"].is_null(), true),
        }
        let one =
            (s.selected.len() == 1 && s.view.movable(d, s.selected[0])).then(|| s.selected[0]);
        match one.filter(|&n| s.view.shows_handles(d, n)) {
            Some(n) => {
                for (p, w) in s.view.handles(d, n).iter().zip(common::list(&c["handles"])) {
                    r.near(|| format!("{name} handle"), p.x, common::num(&w[0]));
                    r.near(|| format!("{name} handle"), p.y, common::num(&w[1]));
                }
            }
            None => r.same(|| format!("{name} handles"), c["handles"].is_null(), true),
        }
        if common::updating() && svg.failed.len() + layout.failed.len() > before {
            svg.failed.truncate(was.0);
            layout.failed.truncate(was.1);
            kept.push(retake(c, &s, &ours, &painter));
            retaken += 1;
        } else {
            kept.push(c.clone());
        }
        if svg.failed.len() + layout.failed.len() == before {
            good_views += 1;
        }
    }
    if retaken > 0 {
        let lines: Vec<String> = kept.iter().map(Value::to_string).collect();
        let text = format!("{{\"cases\":[\n{}\n]}}\n", lines.join(",\n"));
        common::save("recordings/scene/views.json", &text);
    }
    println!("{good_views} of {} views pass", cases.len());
    let ok = [svg.passed("SVG elements"), layout.passed("layout numbers")];
    assert_eq!(ok, [true; 2]);
}

/// The widths that the app draws are those that Chromium measured, at 100 px, kerning after a slash or hyphen too.
#[test]
fn shaped_widths_are_close_to_the_recorded_ones() {
    let v = common::json("recordings/scene/widths.json");
    let at = common::list(&v["sizes"])
        .iter()
        .position(|s| common::num(s) == 100.0)
        .expect("widths were recorded at 100 px");
    let mut ruler = TestRuler { only_shaped: true };
    let (mut checked, mut off, mut worst) = (0, 0, 0.0f64);
    for c in common::list(&v["cases"]) {
        if c["fallback"] == true {
            continue;
        }
        for (i, face) in FACES.into_iter().enumerate() {
            let want = common::num(&c["w"][i][at]);
            let apart = (ruler.width(common::str(&c["s"]), face, 100.0) - want).abs();
            checked += 1;
            off += usize::from(apart > 0.2);
            worst = worst.max(apart / want.max(100.0));
        }
    }
    println!(
        "{checked} widths, {off} more than 0.2 px apart at 100 px, worst {:.2}%",
        worst * 100.0
    );
    assert!(off == 0 && worst < 0.001);
}
