//! The camera under recorded moves and flights, as in `camera.json`.

mod common;

use std::collections::HashMap;

use common::view;
use infinigram_core::model::Diagram;
use infinigram_scene::{Camera, Flight, Motion, View, Wheel, Wheeling};
use serde_json::Value;

fn diagrams(all: &Value) -> HashMap<&str, Diagram> {
    all["diagrams"]
        .as_object()
        .expect("the recording lists diagrams by name")
        .iter()
        .map(|(name, data)| {
            let d = Diagram::from_json(&serde_json::to_string(data).expect("JSON can be written"))
                .expect("a recorded diagram is valid");
            (name.as_str(), d)
        })
        .collect()
}

/// How far numbers may be off. Each system works out sines and powers a little differently in the last digits, and that
/// grows along a flight.
const WITHIN: f64 = 1e-6;

/// Cameras have to agree to six places, far past anything that could be seen.
#[derive(Default)]
struct Cameras {
    checked: usize,
    exact: usize,
    failed: Vec<String>,
}

impl Cameras {
    /// `want` is `[box, x, y, k]`, from `at`.
    fn same(&mut self, what: impl Fn() -> String, d: &Diagram, ours: Camera, want: &[Value]) {
        self.checked += 1;
        let theirs = [
            common::num(&want[1]),
            common::num(&want[2]),
            common::num(&want[3]),
        ];
        let mine = [ours.x, ours.y, ours.scale];
        let close = mine
            .iter()
            .zip(theirs)
            .all(|(&a, b)| (a - b).abs() <= WITHIN * b.abs().max(1.0));
        if *d[ours.box_id].id != *common::str(&want[0]) || !close {
            if self.failed.len() < 30 {
                self.failed.push(format!(
                    "{}: {} {mine:?} is not {} {theirs:?}",
                    what(),
                    d[ours.box_id].id,
                    common::str(&want[0])
                ));
            }
        } else if mine == theirs {
            self.exact += 1;
        }
    }
}

fn view(d: &Diagram, c: &Value) -> View {
    let mut view = View::new(d, common::num(&c["W"]), common::num(&c["H"]));
    view.inset = common::num(&c["inset"]);
    view.foot = common::num(&c["foot"]);
    view.camera = view.frame(d, d.root());
    view.rebase(d);
    view
}

fn camera(d: &Diagram, v: &Value) -> Camera {
    Camera {
        box_id: view::id(d, &v[0]),
        x: common::num(&v[1]),
        y: common::num(&v[2]),
        scale: common::num(&v[3]),
    }
}

#[test]
fn moves_end_where_recorded() {
    let all = common::json("recordings/camera.json");
    let diagrams = diagrams(&all);
    let mut r = Cameras::default();
    let mut flags = Vec::new();
    for c in common::list(&all["cases"]) {
        let name = common::str(&c["name"]);
        let d = &diagrams[common::str(&c["diagram"])];
        let mut view = view(d, c);
        r.same(
            || format!("{name} start"),
            d,
            view.camera,
            common::list(&c["start"]),
        );
        for (i, m) in common::list(&c["moves"]).iter().enumerate() {
            match common::str(&m["do"]) {
                "zoomAt" => view.zoom_at(
                    d,
                    common::num(&m["px"]),
                    common::num(&m["py"]),
                    common::num(&m["z"]),
                ),
                "pan" => view.pan(d, common::num(&m["dx"]), common::num(&m["dy"])),
                "wheel" => {
                    let e = &m["e"];
                    let wheel = Wheel {
                        delta_mode: common::num(&e["deltaMode"]) as u32,
                        delta_x: common::num(&e["deltaX"]),
                        delta_y: common::num(&e["deltaY"]),
                        ctrl: e["ctrlKey"] == true,
                        meta: e["metaKey"] == true,
                        shift: e["shiftKey"] == true,
                    };
                    view.wheel(
                        d,
                        wheel,
                        common::num(&m["x"]),
                        common::num(&m["y"]),
                        if m["pans"] == true {
                            Wheeling::Pans
                        } else {
                            Wheeling::Zooms
                        },
                    );
                }
                "look" => view.look(d, camera(d, &m["to"])),
                "go" => view.look(d, view.frame(d, view::id(d, &m["box"]))),
                other => panic!("move {other}"),
            }
            let what = || format!("{name} move {i} {}", common::str(&m["do"]));
            r.same(what, d, view.camera, common::list(&m["cam"]));
            if *d[view.here(d)].id != *common::str(&m["here"])
                || view.is_fitted(d) != (m["fitted"] == true)
            {
                flags.push(format!(
                    "{}: here {} fitted {}",
                    what(),
                    d[view.here(d)].id,
                    view.is_fitted(d)
                ));
            }
        }
    }
    println!(
        "moves: {} cameras, {} to the last bit, {} off",
        r.checked,
        r.exact,
        r.failed.len()
    );
    assert!(
        r.failed.is_empty() && flags.is_empty(),
        "{:#?} {:#?}",
        r.failed,
        flags.first()
    );
}

#[test]
fn frames_are_as_recorded() {
    let all = common::json("recordings/camera.json");
    let diagrams = diagrams(&all);
    let mut r = Cameras::default();
    for c in common::list(&all["frames"]) {
        let name = common::str(&c["name"]);
        let d = &diagrams[common::str(&c["diagram"])];
        let view = view(d, c);
        let e = infinigram_scene::extent(d, d.root());
        for (ours, key) in [(e.x, "x"), (e.y, "y"), (e.w, "w"), (e.h, "h")] {
            assert!(
                (ours - common::num(&c["extentRoot"][key])).abs() < 1e-9,
                "{name} extent {key}"
            );
        }
        for f in common::list(&c["frames"]) {
            let asked = view::id(d, &f[0]);
            r.same(
                || format!("{name} frame {}", common::str(&f[0])),
                d,
                view.frame(d, asked),
                &common::list(f)[1..],
            );
        }
    }
    println!(
        "frames: {}, {} to the last bit, {} off",
        r.checked,
        r.exact,
        r.failed.len()
    );
    assert!(r.failed.is_empty(), "{:#?}", r.failed);
}

#[test]
fn flights_pass_where_recorded() {
    let all = common::json("recordings/camera.json");
    let diagrams = diagrams(&all);
    let mut r = Cameras::default();
    let mut arrivals = Vec::new();
    for c in common::list(&all["flights"]) {
        let name = common::str(&c["name"]);
        let d = &diagrams[common::str(&c["diagram"])];
        let mut view = view(d, c);
        view.look(d, view.frame(d, view::id(d, &c["from"])));
        r.same(
            || format!("{name} start"),
            d,
            view.camera,
            common::list(&c["start"]),
        );
        let mut flight = Flight::new(
            d,
            &mut view,
            view::id(d, &c["to"]),
            if c["calm"] == true {
                Motion::Reduced
            } else {
                Motion::Animated
            },
        );
        for (i, tick) in common::list(&c["ticks"]).iter().enumerate() {
            flight.tick(d, &mut view, common::num(&tick[0]));
            r.same(
                || format!("{name} tick {i}"),
                d,
                view.camera,
                &common::list(tick)[1..],
            );
        }
        r.same(
            || format!("{name} end"),
            d,
            view.camera,
            common::list(&c["end"]),
        );
        if flight.done() != (c["arrived"] == true) {
            arrivals.push(name.to_owned());
        }
    }
    println!(
        "flights: {} cameras, {} to the last bit, {} off",
        r.checked,
        r.exact,
        r.failed.len()
    );
    assert!(
        r.failed.is_empty() && arrivals.is_empty(),
        "{:#?} {arrivals:?}",
        r.failed
    );
}
