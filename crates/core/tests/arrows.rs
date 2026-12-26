//! Arrow paths, steering and lanes: what the TypeScript app recorded, its own tests, and how fast it all is.

use std::cell::Cell;
use std::time::Instant;

use infinigram_core::lanes::{self, Strand};
use infinigram_core::model::{Diagram, Shape};
use infinigram_core::routes::{self, Anchor, Path, Walls};
use infinigram_core::steer;
use infinigram_draw::{Pt, Rect, pt, rect};
use serde_json::Value;

const NONE: [Option<usize>; 2] = [None, None];

fn read(file: &str) -> Value {
    let path = format!("{}/../../recordings/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("a recording is JSON")
}

fn list(v: &Value) -> &[Value] {
    v.as_array().expect("a list")
}

fn num(v: &Value) -> f64 {
    v.as_f64().expect("a number")
}

fn point(v: &Value) -> Pt {
    pt(num(&v[0]), num(&v[1]))
}

fn points(v: &Value) -> Vec<Pt> {
    list(v).iter().map(point).collect()
}

fn area(v: &Value) -> Rect {
    rect(num(&v["x"]), num(&v["y"]), num(&v["w"]), num(&v["h"]))
}

fn areas(v: &Value) -> Vec<Rect> {
    list(v).iter().map(area).collect()
}

fn anchor(v: &Value) -> Anchor {
    Anchor {
        rect: area(v),
        mid: v["mid"].as_bool().unwrap_or(false),
        flat: v["flat"].as_bool().unwrap_or(false),
        shape: v["shape"].as_str().map(Shape::parse),
    }
}

fn close(got: &[Pt], want: &[Pt]) -> bool {
    got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(a, b)| (a.x - b.x).abs() <= 1e-6 && (a.y - b.y).abs() <= 1e-6)
}

/// A recorded path, `null` for none.
fn same(got: Option<&[Pt]>, want: &Value, at: &str) {
    match got {
        None => assert!(want.is_null(), "{at}: no path, want {want}"),
        Some(got) => assert!(
            !want.is_null() && close(got, &points(want)),
            "{at}: {got:?}, want {want}"
        ),
    }
}

/// The walls with the two ends put among them, and where those are, so that leaving them out changes nothing.
fn with_ends(boxes: &[Rect], a: Rect, b: Rect) -> (Walls, [Option<usize>; 2]) {
    let mut all = boxes.to_vec();
    let i = all.len() / 2;
    all.insert(i, a);
    all.insert(0, b);
    (Walls::new(&all), [Some(i + 1), Some(0)])
}

#[test]
fn recorded_routes() {
    let data = read("routes.json");
    for case in list(&data["crossings"]) {
        let n = routes::crossings(&points(&case["pts"]), &areas(&case["boxes"]));
        assert_eq!(n as f64, num(&case["n"]), "{}", case["name"]);
    }
    for case in list(&data["cases"]) {
        let name = case["name"].as_str().expect("a case has a name");
        let (a, b) = (anchor(&case["a"]), anchor(&case["b"]));
        same(routes::direct(&a, &b).as_deref(), &case["direct"], name);
        let boxes = if case["boxes"].is_null() {
            Vec::new()
        } else {
            areas(&case["boxes"])
        };
        let gap = case["gap"].as_f64().unwrap_or(12.0);
        let others: Option<Vec<Path>> = case["others"].as_array().map(|all| {
            all.iter()
                .map(|p| Path::from_vec(points(p)))
                .collect::<Vec<_>>()
        });
        for (walls, skip) in [
            (Walls::new(&boxes), NONE),
            with_ends(&boxes, a.rect, b.rect),
        ] {
            let asked = Cell::new(false);
            let ask = || {
                asked.set(true);
                others.clone().unwrap_or_default()
            };
            let ask: Option<&dyn Fn() -> Vec<Path>> = others.is_some().then_some(&ask);
            let got = routes::route(&a, &b, &walls, skip, gap, ask);
            same(got.as_deref(), &case["route"], name);
            assert_eq!(
                asked.get(),
                case["othersAsked"]
                    .as_bool()
                    .expect("a case says if others were asked"),
                "{name}"
            );
            for (path, key) in [
                (routes::direct(&a, &b), "crossingsDirect"),
                (got, "crossingsRoute"),
            ] {
                if let (Some(path), Some(want)) = (path, case[key].as_f64()) {
                    assert_eq!(
                        routes::crossings(&path, &boxes) as f64,
                        want,
                        "{name} {key}"
                    );
                }
            }
        }
    }
}

#[test]
fn recorded_steering() {
    let data = read("steer.json");
    for case in list(&data["cases"]) {
        let name = case["name"].as_str().expect("a case has a name");
        let (a, b) = (anchor(&case["a"]), anchor(&case["b"]));
        let (via, boxes) = (points(&case["via"]), areas(&case["boxes"]));
        let gap = num(&case["gap"]);
        for (walls, skip) in [
            (Walls::new(&boxes), NONE),
            with_ends(&boxes, a.rect, b.rect),
        ] {
            let got = steer::steer(&a, &b, &via, &walls, skip, gap);
            same(got.as_deref(), &case["pts"], name);
        }
    }
    for case in list(&data["behind"]) {
        let d = Diagram::from_json(&case["diagram"].to_string()).expect("a recorded diagram loads");
        for entry in list(&case["edges"]) {
            let e = d
                .find_edge(entry[0].as_str().expect("an arrow id"))
                .expect("the arrow of the case");
            let got: Vec<&str> = steer::behind(&d, e)
                .into_iter()
                .map(|n| &*d[n].id)
                .collect();
            let want: Vec<&str> = list(&entry[1])
                .iter()
                .map(|v| v.as_str().expect("a box id"))
                .collect();
            assert_eq!(got, want, "{} {}", case["name"], entry[0]);
        }
    }
}

#[test]
fn recorded_lanes() {
    for case in list(&read("lanes.json")["cases"]) {
        let name = case["name"].as_str().expect("a case has a name");
        let strands: Vec<Strand> = list(&case["strands"])
            .iter()
            .map(|s| Strand {
                points: Path::from_vec(points(&s["pts"])),
                start: anchor(&s["a"]),
                end: anchor(&s["b"]),
                via: s["via"]
                    .as_array()
                    .map_or_else(Vec::new, |_| points(&s["via"])),
            })
            .collect();
        let walls = Walls::new(&areas(&case["walls"]));
        let got = lanes::separate(strands, &walls, num(&case["gap"]), num(&case["eps"]));
        let want = list(&case["out"]);
        assert_eq!(got.len(), want.len(), "{name}");
        for (i, (got, want)) in got.iter().zip(want).enumerate() {
            same(Some(got), want, &format!("{name}, strand {i}"));
        }
    }
}

// ---------- the TypeScript app's own tests ----------

fn at(x: f64, y: f64, w: f64, h: f64) -> Anchor {
    Anchor {
        rect: rect(x, y, w, h),
        ..Anchor::default()
    }
}

fn square_box(x: f64, y: f64) -> Anchor {
    at(x, y, 100.0, 100.0)
}

fn path(pts: &[(f64, f64)]) -> Path {
    pts.iter().map(|&(x, y)| pt(x, y)).collect()
}

fn plain(a: &Anchor, b: &Anchor, walls: &[Rect]) -> Option<Path> {
    routes::route(a, b, &Walls::new(walls), NONE, 12.0, None)
}

fn level_or_upright(pts: &[Pt]) -> bool {
    pts.windows(2).all(|p| p[0].x == p[1].x || p[0].y == p[1].y)
}

#[test]
fn a_clear_way_is_one_straight_line() {
    let got = plain(
        &at(0.0, 0.0, 100.0, 60.0),
        &at(300.0, 0.0, 100.0, 60.0),
        &[rect(0.0, 200.0, 100.0, 60.0)],
    );
    assert_eq!(got, Some(path(&[(100.0, 30.0), (300.0, 30.0)])));
}

#[test]
fn goes_around_a_box_in_the_way() {
    let wall = [rect(200.0, -10.0, 100.0, 80.0)];
    let pts = plain(
        &at(0.0, 0.0, 100.0, 60.0),
        &at(400.0, 0.0, 100.0, 60.0),
        &wall,
    )
    .expect("a path through the point");
    assert_eq!(
        routes::crossings(&path(&[(100.0, 30.0), (400.0, 30.0)]), &wall),
        1
    );
    assert_eq!(routes::crossings(&pts, &wall), 0);
    assert!(level_or_upright(&pts));
}

#[test]
fn rows_are_met_at_their_sides() {
    let row = |x, y| Anchor {
        flat: true,
        ..at(x, y, 100.0, 10.0)
    };
    let pts = plain(&row(0.0, 0.0), &row(20.0, 200.0), &[]).expect("a path between the rows");
    assert_eq!(pts[0].y, 5.0);
    assert_eq!(pts[0].y, pts[1].y);
    assert_eq!(pts[2].y, pts[3].y);
    assert!(pts[1].x > 120.0 || pts[1].x < 0.0);
}

#[test]
fn touching_boxes_get_no_arrow() {
    let got = plain(
        &at(0.0, 0.0, 100.0, 60.0),
        &at(10.0, 10.0, 100.0, 60.0),
        &[],
    );
    assert_eq!(got, None);
}

fn strands(pairs: &[(Anchor, Anchor)]) -> Vec<Strand> {
    pairs
        .iter()
        .map(|&(a, b)| Strand {
            points: plain(&a, &b, &[]).expect("a path between the boxes"),
            start: a,
            end: b,
            via: Vec::new(),
        })
        .collect()
}

fn apart(strands: Vec<Strand>, gap: f64) -> Vec<Path> {
    lanes::separate(strands, &Walls::default(), gap, 0.01)
}

/// No two paths cross or touch.
fn clear(all: &[Path]) {
    for (i, p) in all.iter().enumerate() {
        for q in &all[..i] {
            for a in p.windows(2) {
                for b in q.windows(2) {
                    let meet = a[0].x.max(a[1].x) >= b[0].x.min(b[1].x)
                        && b[0].x.max(b[1].x) >= a[0].x.min(a[1].x)
                        && a[0].y.max(a[1].y) >= b[0].y.min(b[1].y)
                        && b[0].y.max(b[1].y) >= a[0].y.min(a[1].y);
                    assert!(!meet, "{p:?} meets {q:?}");
                }
            }
        }
    }
}

#[test]
fn arrows_between_the_same_boxes_run_side_by_side() {
    let (a, b) = (square_box(0.0, 0.0), square_box(400.0, 300.0));
    let all = apart(strands(&[(a, b), (b, a), (a, b), (b, a)]), 10.0);
    clear(&all);
    let mut ys: Vec<f64> = all
        .iter()
        .map(|p| p.iter().find(|p| p.x == 100.0).expect("a piece at x 100").y)
        .collect();
    ys.sort_by(f64::total_cmp);
    let gaps: Vec<f64> = ys.windows(2).map(|p| p[1] - p[0]).collect();
    assert_eq!(gaps, [10.0, 10.0, 10.0]);
}

#[test]
fn arrows_go_on_to_the_leaning_sides_of_a_slanted_box() {
    let slant = Anchor {
        mid: true,
        shape: Some(Shape::Slant),
        ..square_box(200.0, 0.0)
    };
    let (left, right) = (square_box(0.0, 0.0), square_box(400.0, 0.0));
    let all = apart(
        strands(&[(left, slant), (slant, right), (slant, right)]),
        10.0,
    );
    // The sides lean over by 12 in a height of 100.
    assert_eq!(all[0].last(), Some(&pt(206.0, 50.0)));
    for p in &all[1..] {
        assert!((p[0].x - (300.0 - 12.0 * p[0].y / 100.0)).abs() < 0.01);
    }
    assert_ne!(all[1][0].y, all[2][0].y);
}

#[test]
fn arrows_from_one_box_leave_in_an_order_that_does_not_cross() {
    let a = square_box(0.0, 400.0);
    let to = |y| square_box(400.0, y);
    clear(&apart(
        strands(&[(a, to(800.0)), (a, to(0.0)), (to(600.0), a), (a, to(200.0))]),
        10.0,
    ));
}

#[test]
fn they_stay_on_the_side_of_a_small_box() {
    let (a, b) = (at(0.0, 0.0, 100.0, 20.0), at(130.0, 200.0, 100.0, 20.0));
    let all = apart(strands(&[(a, b); 9]), 24.0);
    clear(&all);
    for p in &all {
        assert!(p[0].y > 0.0 && p[0].y < 20.0);
        assert!(p[1].x > 100.0 && p[1].x < 130.0);
    }
}

#[test]
fn an_arrow_with_nothing_in_its_way_is_left_alone() {
    let make = |dx: f64| {
        let (a, b) = (square_box(dx, 0.0), square_box(dx + 400.0, 300.0));
        let (c, d) = (square_box(dx, 900.0), square_box(dx + 400.0, 900.0));
        apart(strands(&[(a, b), (a, b), (c, d)]), 10.0)
    };
    let still = make(0.0);
    assert_eq!(still[2], path(&[(100.0, 950.0), (400.0, 950.0)]));
    let moved: Vec<Path> = still
        .iter()
        .map(|p| p.iter().map(|p| pt(p.x + 77.0, p.y)).collect())
        .collect();
    assert_eq!(make(77.0), moved);
}

fn turns(a: &Anchor, b: &Anchor, via: &[Pt], walls: &[Rect], gap: f64) -> Option<Path> {
    steer::steer(a, b, via, &Walls::new(walls), NONE, gap)
}

fn passes(pts: &[Pt], v: Pt) -> bool {
    pts.windows(2).any(|p| {
        p[0].x.min(p[1].x) <= v.x
            && v.x <= p[0].x.max(p[1].x)
            && p[0].y.min(p[1].y) <= v.y
            && v.y <= p[0].y.max(p[1].y)
    })
}

#[test]
fn steered_arrows() {
    let (a, b) = (square_box(0.0, 0.0), square_box(600.0, 0.0));
    let wall = [rect(300.0, 0.0, 100.0, 100.0)];
    assert_eq!(
        turns(&a, &b, &[pt(350.0, 200.0)], &wall, 26.0),
        Some(path(&[
            (50.0, 100.0),
            (50.0, 200.0),
            (650.0, 200.0),
            (650.0, 100.0)
        ]))
    );
    assert_eq!(
        turns(&a, &b, &[pt(350.0, 30.0)], &[], 26.0),
        Some(path(&[(100.0, 30.0), (600.0, 30.0)]))
    );
    let via = path(&[
        (200.0, 50.0),
        (200.0, -80.0),
        (400.0, -80.0),
        (400.0, 300.0),
        (650.0, 300.0),
    ]);
    let mut want = path(&[(100.0, 50.0)]);
    want.extend(via.iter().copied());
    want.push(pt(650.0, 100.0));
    assert_eq!(turns(&a, &b, &via, &[], 26.0), Some(want));
    assert_eq!(turns(&a, &b, &[pt(50.0, 50.0)], &[], 26.0), None);
    let pts = turns(&a, &b, &[pt(50.0, 50.0), pt(350.0, 200.0)], &[], 26.0)
        .expect("a path through the points");
    assert_eq!(pts[1], pt(50.0, 200.0));
    let row = |a: Anchor| Anchor { flat: true, ..a };
    let pts =
        turns(&row(a), &row(b), &[pt(350.0, 200.0)], &[], 26.0).expect("a path through the points");
    assert_eq!(
        (pts[0].y, pts.last().expect("a path has points").y),
        (50.0, 50.0)
    );
    assert!(passes(&pts, pt(350.0, 200.0)));
}

/// Numbers that are the same each time.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: f64) -> f64 {
        self.0 = self.0 * 16807 % 2_147_483_647;
        self.0 as f64 / 2_147_483_647.0 * below
    }
}

#[test]
fn any_points_give_a_square_path_through_all_of_them() {
    let (a, b) = (square_box(0.0, 0.0), square_box(600.0, 0.0));
    let wall = rect(300.0, 0.0, 100.0, 100.0);
    let mut rnd = Numbers(7);
    for i in 0..400 {
        let via: Vec<Pt> = (0..=(i % 5))
            .map(|_| {
                pt(
                    (rnd.next(1200.0) - 300.0).round(),
                    (rnd.next(700.0) - 175.0).round(),
                )
            })
            .filter(|v| {
                ![a, b].iter().any(|r| {
                    let r = r.rect;
                    v.x >= r.x - 1.0 && v.x <= r.x + 101.0 && v.y >= r.y - 1.0 && v.y <= r.y + 101.0
                })
            })
            .collect();
        if via.is_empty() {
            continue;
        }
        let pts = turns(&a, &b, &via, &[wall], 26.0).expect("a path through the points");
        let flat: Vec<bool> = pts
            .windows(2)
            .map(|p| {
                assert!((p[0].x == p[1].x) != (p[0].y == p[1].y), "{via:?} {pts:?}");
                p[0].y == p[1].y
            })
            .collect();
        assert!(flat.windows(2).all(|p| p[0] != p[1]), "{via:?} {pts:?}");
        let big = |r: Anchor| at(r.rect.x * 8.0, r.rect.y * 8.0, 800.0, 800.0);
        let far_via: Vec<Pt> = via.iter().map(|v| pt(v.x * 8.0, v.y * 8.0)).collect();
        let far_wall = rect(2400.0, 0.0, 800.0, 800.0);
        let far = turns(&big(a), &big(b), &far_via, &[far_wall], 208.0)
            .expect("a path through the points");
        let back: Path = far.iter().map(|p| pt(p.x / 8.0, p.y / 8.0)).collect();
        assert_eq!(back, pts);
        if via.len() == 1 {
            assert!(passes(&pts, via[0]), "{via:?} {pts:?}");
        }
    }
}

#[test]
fn a_steered_arrow_keeps_its_place() {
    let (a, b) = (square_box(0.0, 0.0), square_box(600.0, 0.0));
    let line = path(&[(100.0, 50.0), (600.0, 50.0)]);
    let strand = |pts: &Path, via: Vec<Pt>| Strand {
        points: pts.clone(),
        start: a,
        end: b,
        via,
    };
    let all = apart(
        vec![
            strand(&line, vec![pt(350.0, 50.0)]),
            strand(&line, Vec::new()),
        ],
        10.0,
    );
    assert_eq!(all[0], line);
    assert!(((all[1][0].y - 50.0).abs() - 10.0).abs() < 1e-9);
}

#[test]
fn two_steered_along_the_same_line_still_come_apart() {
    let (a, b) = (square_box(0.0, 0.0), square_box(600.0, 0.0));
    let wall = [rect(300.0, 0.0, 100.0, 100.0)];
    let via = vec![pt(350.0, 200.0)];
    let pts = turns(&a, &b, &via, &wall, 26.0).expect("a path through the points");
    let strand = || Strand {
        points: pts.clone(),
        start: a,
        end: b,
        via: via.clone(),
    };
    let all = lanes::separate(vec![strand(), strand()], &Walls::new(&wall), 10.0, 0.01);
    assert!(((all[0][1].y - all[1][1].y).abs() - 10.0).abs() < 1e-9);
    assert_eq!(
        routes::crossings(&all[0], &wall) + routes::crossings(&all[1], &wall),
        0
    );
}

// ---------- many boxes ----------

/// Boxes in rows, a little out of line when `loose`.
fn field(cols: usize, rows: usize, loose: bool) -> Vec<Rect> {
    let mut rnd = Numbers(11);
    (0..cols * rows)
        .map(|k| {
            let mut jitter = || if loose { rnd.next(40.0).floor() } else { 0.0 };
            rect(
                (k % cols) as f64 * 160.0 + jitter(),
                (k / cols) as f64 * 130.0 + jitter(),
                100.0 + jitter(),
                70.0 + jitter(),
            )
        })
        .collect()
}

fn end(r: Rect) -> Anchor {
    Anchor {
        rect: r,
        ..Anchor::default()
    }
}

/// `route` as the TypeScript app has it, which compares every path with every box.
fn slow_route(a: &Anchor, b: &Anchor, boxes: &[Rect], gap: f64) -> Option<Path> {
    let flat = a.flat || b.flat;
    let gap = if flat { gap * 1.6 } else { gap };
    let (ra, rb) = (a.rect, b.rect);
    let (ax, ay) = (ra.x + ra.w / 2.0, ra.y + ra.h / 2.0);
    let (bx, by) = (rb.x + rb.w / 2.0, rb.y + rb.h / 2.0);
    let mut tries: Vec<Path> = Vec::new();
    if flat {
        let mut add = |x: f64| {
            let side = |r: Rect| {
                if x >= r.x + r.w {
                    Some(r.x + r.w)
                } else if x <= r.x {
                    Some(r.x)
                } else {
                    None
                }
            };
            let (Some(p), Some(q)) = (side(ra), side(rb)) else {
                return;
            };
            tries.push(if (ay - by).abs() < 1.0 && p != q {
                path(&[(p, ay), (q, ay)])
            } else {
                path(&[(p, ay), (x, ay), (x, by), (q, by)])
            });
        };
        add(if ra.x + ra.w <= rb.x {
            (ra.x + ra.w + rb.x) / 2.0
        } else {
            (rb.x + rb.w + ra.x) / 2.0
        });
        add((ra.x + ra.w).max(rb.x + rb.w) + gap);
        add(ra.x.min(rb.x) - gap);
        for r in boxes {
            add(r.x - gap);
            add(r.x + r.w + gap);
        }
    } else {
        let plain = routes::direct(a, b)?;
        if routes::crossings(&plain, boxes) == 0 {
            return Some(plain);
        }
        tries.push(plain);
        let side = |lo: f64, size: f64, v: f64| {
            if v >= lo + size + gap / 2.0 {
                Some(lo + size)
            } else if v <= lo - gap / 2.0 {
                Some(lo)
            } else {
                None
            }
        };
        let side_x = |r: Rect, x: f64| side(r.x, r.w, x);
        let side_y = |r: Rect, y: f64| side(r.y, r.h, y);
        for r in boxes.iter().chain([&ra, &rb]) {
            for x in [r.x - gap, r.x + r.w + gap] {
                if let (Some(p), Some(q)) = (side_x(ra, x), side_x(rb, x)) {
                    tries.push(path(&[(p, ay), (x, ay), (x, by), (q, by)]));
                }
            }
            for y in [r.y - gap, r.y + r.h + gap] {
                if let (Some(p), Some(q)) = (side_y(ra, y), side_y(rb, y)) {
                    tries.push(path(&[(ax, p), (ax, y), (bx, y), (bx, q)]));
                }
            }
        }
        if let (Some(px), Some(qy)) = (side_x(ra, bx), side_y(rb, ay)) {
            tries.push(path(&[(px, ay), (bx, ay), (bx, qy)]));
        }
        if let (Some(py), Some(qx)) = (side_y(ra, by), side_x(rb, ax)) {
            tries.push(path(&[(ax, py), (ax, by), (qx, by)]));
        }
    }
    let (mut best, mut score) = (None, f64::INFINITY);
    for p in tries {
        let length = p.windows(2).fold(0.0, |s, p| {
            s + (p[1].x - p[0].x).abs() + (p[1].y - p[0].y).abs()
        });
        let s = routes::crossings(&p, boxes) as f64 * 1e9 + length;
        if s < score - 0.5 {
            (best, score) = (Some(p), s);
        }
    }
    best
}

#[test]
fn looking_up_boxes_by_place_changes_nothing() {
    for loose in [false, true] {
        let mut boxes = field(20, 15, loose);
        // One that covers much of the field, and so is kept aside.
        boxes.push(rect(1500.0, 300.0, 900.0, 700.0));
        let walls = Walls::new(&boxes);
        let mut rnd = Numbers(3);
        for i in 0..400 {
            let n = boxes.len() - 1;
            let j = rnd.next(n as f64) as usize;
            // Mostly near each other, and sometimes across everything.
            let k = if i % 4 == 0 {
                rnd.next(n as f64) as usize
            } else {
                (j + 1 + rnd.next(45.0) as usize) % n
            };
            if j == k {
                continue;
            }
            let flat = i % 5 == 0;
            let a = Anchor {
                flat,
                ..end(boxes[j])
            };
            let b = end(boxes[k]);
            let others: Vec<Rect> = boxes
                .iter()
                .enumerate()
                .filter(|&(n, _)| n != j && n != k)
                .map(|(_, &r)| r)
                .collect();
            let got = routes::route(&a, &b, &walls, [Some(j), Some(k)], 12.0, None);
            assert_eq!(
                got,
                slow_route(&a, &b, &others, 12.0),
                "loose {loose}, {j} to {k}, flat {flat}"
            );
        }
    }
}

// ---------- speed ----------

/// Runs both steps a few times and prints the best of each.
fn time(name: &str, boxes: &[Rect], pairs: &[(usize, usize)], walled: bool) -> f64 {
    let (mut walls_ms, mut route_ms, mut apart_ms) = (f64::MAX, f64::MAX, f64::MAX);
    let ms = |from: Instant| from.elapsed().as_secs_f64() * 1e3;
    for _ in 0..7 {
        let start = Instant::now();
        let walls = if walled {
            Walls::new(boxes)
        } else {
            Walls::default()
        };
        walls_ms = walls_ms.min(ms(start));
        let start = Instant::now();
        let strands: Vec<Strand> = pairs
            .iter()
            .filter_map(|&(i, j)| {
                let (a, b) = (end(boxes[i]), end(boxes[j]));
                let skip = if walled { [Some(i), Some(j)] } else { NONE };
                let pts = routes::route(&a, &b, &walls, skip, 26.0, None)?;
                Some(Strand {
                    points: pts,
                    start: a,
                    end: b,
                    via: Vec::new(),
                })
            })
            .collect();
        route_ms = route_ms.min(ms(start));
        let start = Instant::now();
        let out = lanes::separate(strands, &walls, 11.0, 0.01);
        apart_ms = apart_ms.min(ms(start));
        std::hint::black_box(out);
    }
    println!(
        "{name}: walls {walls_ms:.2} ms, route {route_ms:.2} ms, separate {apart_ms:.2} ms, together {:.2} ms",
        walls_ms + route_ms + apart_ms
    );
    walls_ms + route_ms + apart_ms
}

/// `cargo test -p infinigram-core --release --test arrows -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, for release builds"]
fn speed() {
    let boxes = field(100, 100, /* loose */ false);
    // Each to the one on its right, and down the first column.
    let mut near: Vec<(usize, usize)> = (0..10_000)
        .filter(|k| k % 100 != 99)
        .map(|k| (k, k + 1))
        .collect();
    near.extend((0..100).map(|k| (k * 100, ((k + 1) % 100) * 100)));
    assert_eq!(near.len(), 10_000);
    time("grid, no walls", &boxes, &near, /* walled */ false);
    time("grid, all walls", &boxes, &near, /* walled */ true);
    time(
        "loose grid, all walls",
        &field(100, 100, /* loose */ true),
        &near,
        /* walled */ true,
    );

    let mut rnd = Numbers(5);
    let long: Vec<(usize, usize)> = (0..2000)
        .map(|_| (rnd.next(10_000.0) as usize, rnd.next(10_000.0) as usize))
        .filter(|(i, j)| i != j)
        .collect();
    time(
        "2,000 long, no walls",
        &boxes,
        &long,
        /* walled */ false,
    );
    time(
        "2,000 long, all walls",
        &boxes,
        &long,
        /* walled */ true,
    );

    // Each two along, so that all of them have to go around a box.
    let around: Vec<(usize, usize)> = (0..10_000)
        .filter(|k| k % 100 < 98)
        .map(|k| (k, k + 2))
        .collect();
    time(
        "9,800 going around, all walls",
        &boxes,
        &around,
        /* walled */ true,
    );
}
