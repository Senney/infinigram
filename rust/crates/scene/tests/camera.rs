//! The camera under recorded moves and flights, as in `camera.json`.

mod common;

use std::collections::HashMap;

use common::view::id;
use common::*;
use infinigram_core::model::Diagram;
use infinigram_scene::{Camera, Flight, View, Wheel, extent};
use serde_json::Value;

fn diagrams(all: &Value) -> HashMap<&str, Diagram> {
    all["diagrams"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, data)| {
            let d = Diagram::from_json(&serde_json::to_string(data).unwrap()).unwrap();
            (name.as_str(), d)
        })
        .collect()
}

/// How close a camera has to be to the recorded one, by its size. Flights go through logarithms and powers, whose last
/// bits differ between systems' maths libraries, and a frame far off magnifies that. The recordings are from Linux.
const WITHIN: f64 = if cfg!(target_os = "linux") {
    1e-9
} else {
    1e-6
};

/// Cameras have to agree to nine places, far past anything that could be seen.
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
        let theirs = [num(&want[1]), num(&want[2]), num(&want[3])];
        let mine = [ours.x, ours.y, ours.k];
        let close = mine
            .iter()
            .zip(theirs)
            .all(|(&a, b)| (a - b).abs() <= WITHIN * b.abs().max(1.0));
        if *d[ours.f].id != *str(&want[0]) || !close {
            if self.failed.len() < 30 {
                self.failed.push(format!(
                    "{}: {} {mine:?} is not {} {theirs:?}",
                    what(),
                    d[ours.f].id,
                    str(&want[0])
                ));
            }
        } else if mine == theirs {
            self.exact += 1;
        }
    }
}

fn view(d: &Diagram, c: &Value) -> View {
    let mut view = View::new(d, num(&c["W"]), num(&c["H"]));
    view.inset = num(&c["inset"]);
    view.foot = num(&c["foot"]);
    view.cam = view.frame(d, d.root());
    view.rebase(d);
    view
}

fn camera(d: &Diagram, v: &Value) -> Camera {
    Camera {
        f: id(d, &v[0]),
        x: num(&v[1]),
        y: num(&v[2]),
        k: num(&v[3]),
    }
}

#[test]
fn moves_end_where_recorded() {
    let all = json("rust/reference/data/camera.json");
    let diagrams = diagrams(&all);
    let mut r = Cameras::default();
    let mut flags = Vec::new();
    for c in list(&all["cases"]) {
        let name = str(&c["name"]);
        let d = &diagrams[str(&c["diagram"])];
        let mut view = view(d, c);
        r.same(|| format!("{name} start"), d, view.cam, list(&c["start"]));
        for (i, m) in list(&c["moves"]).iter().enumerate() {
            match str(&m["do"]) {
                "zoomAt" => view.zoom_at(d, num(&m["px"]), num(&m["py"]), num(&m["z"])),
                "pan" => view.pan(d, num(&m["dx"]), num(&m["dy"])),
                "wheel" => {
                    let e = &m["e"];
                    let wheel = Wheel {
                        delta_mode: num(&e["deltaMode"]) as u32,
                        delta_x: num(&e["deltaX"]),
                        delta_y: num(&e["deltaY"]),
                        ctrl: e["ctrlKey"] == true,
                        meta: e["metaKey"] == true,
                        shift: e["shiftKey"] == true,
                    };
                    view.wheel(d, wheel, num(&m["x"]), num(&m["y"]), m["pans"] == true);
                }
                "look" => view.look(d, camera(d, &m["to"])),
                "go" => view.look(d, view.frame(d, id(d, &m["box"]))),
                other => panic!("move {other}"),
            }
            let what = || format!("{name} move {i} {}", str(&m["do"]));
            r.same(what, d, view.cam, list(&m["cam"]));
            if *d[view.here(d)].id != *str(&m["here"]) || view.is_fitted(d) != (m["fitted"] == true)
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
    let all = json("rust/reference/data/camera.json");
    let diagrams = diagrams(&all);
    let mut r = Cameras::default();
    for c in list(&all["frames"]) {
        let name = str(&c["name"]);
        let d = &diagrams[str(&c["diagram"])];
        let view = view(d, c);
        let e = extent(d, d.root());
        for (ours, key) in [(e.x, "x"), (e.y, "y"), (e.w, "w"), (e.h, "h")] {
            assert!(
                (ours - num(&c["extentRoot"][key])).abs() < 1e-9,
                "{name} extent {key}"
            );
        }
        for f in list(&c["frames"]) {
            let asked = id(d, &f[0]);
            r.same(
                || format!("{name} frame {}", str(&f[0])),
                d,
                view.frame(d, asked),
                &list(f)[1..],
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
    let all = json("rust/reference/data/camera.json");
    let diagrams = diagrams(&all);
    let mut r = Cameras::default();
    let mut arrivals = Vec::new();
    for c in list(&all["flights"]) {
        let name = str(&c["name"]);
        let d = &diagrams[str(&c["diagram"])];
        let mut view = view(d, c);
        view.look(d, view.frame(d, id(d, &c["from"])));
        r.same(|| format!("{name} start"), d, view.cam, list(&c["start"]));
        let mut flight = Flight::new(d, &mut view, id(d, &c["to"]), c["calm"] == true);
        for (i, tick) in list(&c["ticks"]).iter().enumerate() {
            flight.tick(d, &mut view, num(&tick[0]));
            r.same(|| format!("{name} tick {i}"), d, view.cam, &list(tick)[1..]);
        }
        r.same(|| format!("{name} end"), d, view.cam, list(&c["end"]));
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
