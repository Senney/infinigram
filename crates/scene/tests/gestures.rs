//! What is drawn over the diagram during and after the recorded gestures of `recordings/tests/gestures.json`.
//!
//! The gestures themselves are the app's. Here the diagram, the camera and the selection of each moment are rebuilt from
//! its line in `recordings/looks/gestures.json`, and whether the pointer is down from the steps. Guide lines and the box a
//! drag would drop into are what a gesture works out, so those are taken from the recording; outlines, the corner,
//! handles, dots, the frame, the link line and the ink so far are worked out here.

mod common;

use common::Report;
use infinigram_core::model::{BoxId, Diagram};
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Pt, Rect, pt, rect};
use infinigram_scene::{Camera, Drag, Guide, Layouter, Pull, Stroking, Theme, View};
use serde_json::{Value, json};

/// Takes the box with an id out of the tree.
fn take_box(tree: &mut Value, id: &str) -> Option<(Value, String, usize)> {
    let parent = tree["id"].as_str().expect("a box has an id").to_owned();
    let kids = tree.get_mut("kids")?.as_array_mut()?;
    if let Some(i) = kids.iter().position(|k| k["id"] == id) {
        return Some((kids.remove(i), parent, i));
    }
    kids.iter_mut().find_map(|k| take_box(k, id))
}

fn find_box<'a>(tree: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    if tree["id"] == id {
        return Some(tree);
    }
    tree.get_mut("kids")?
        .as_array_mut()?
        .iter_mut()
        .find_map(|k| find_box(k, id))
}

fn numbers(s: &str) -> Vec<f64> {
    s.split(',')
        .map(|v| v.parse().expect("a recorded number"))
        .collect()
}

/// One line of the recording, taken apart.
struct State {
    diagram: Value,
    boxes: Vec<String>,
    edge: Option<String>,
    root: [f64; 3],
}

fn state(base: &Value, line: &str) -> State {
    let mut diagram = base.clone();
    let line = line
        .split_once(": ")
        .expect("a line starts with its moment")
        .1;
    let (mut boxes, mut edge, mut root) = (Vec::new(), None, [0.0; 3]);
    for part in line.split("; ") {
        if let Some(what) = part.strip_prefix("selected ") {
            if let Some(e) = what.strip_prefix("arrow ") {
                edge = Some(e.to_owned());
            } else if what != "nothing" {
                boxes = what.split(' ').map(str::to_owned).collect();
            }
        } else if let Some(at) = part.strip_prefix("root at ") {
            root = numbers(at).try_into().expect("the root has x, y and width");
        } else if let Some((id, what)) = part.split_once(": ") {
            let edges = diagram["edges"]
                .as_array_mut()
                .expect("the diagram has a list of arrows");
            if what == "gone" {
                edges.retain(|e| e["id"] != id);
                take_box(&mut diagram["root"], id);
            } else if let Some(arrow) = what.strip_prefix("arrow ") {
                let (ends, via) = arrow.split_once(" through ").unwrap_or((arrow, ""));
                let (from, to) = ends.split_once(" to ").expect("an arrow has two ends");
                let at = edges.iter().position(|e| e["id"] == id).unwrap_or_else(|| {
                    edges.push(json!({"id": id, "label": ""}));
                    edges.len() - 1
                });
                let e = edges[at].as_object_mut().expect("an arrow is an object");
                e.insert("from".into(), from.into());
                e.insert("to".into(), to.into());
                e.remove("via");
                if !via.is_empty() {
                    let via: Vec<Vec<f64>> = via.split(" and ").map(numbers).collect();
                    e.insert("via".into(), json!(via));
                }
            } else {
                let (kind, rest) = what
                    .split_once(' ')
                    .expect("a box's line starts with its kind");
                let (name, rest) = rest[1..]
                    .split_once("\" in ")
                    .expect("the name ends before its parent");
                let (parent, rest) = rest
                    .split_once(" at ")
                    .expect("the parent is followed by the place");
                let mut words = rest.split(' ');
                let at = numbers(words.next().expect("the place follows"));
                let size =
                    (words.next() == Some("size")).then(|| words.next().expect("a size follows"));
                let had = take_box(&mut diagram["root"], id);
                let (mut b, was, index) = had.unwrap_or_else(|| {
                    let new = json!({"id": id, "desc": "", "code": "", "kids": []});
                    (new, String::new(), 0)
                });
                b["kind"] = kind.into();
                b["name"] = name.into();
                for (key, v) in ["x", "y", "w", "h"].into_iter().zip(&at) {
                    b[key] = (*v).into();
                }
                if let Some(size) = size {
                    b["fs"] = size.parse::<f64>().expect("a recorded size").into();
                }
                if kind == "ink" && b.get("pts").is_none() {
                    b["pts"] = json!([0, 0, 1000, 1000]);
                    b["sw"] = 2.into();
                }
                let kids = find_box(&mut diagram["root"], parent)
                    .expect("the parent is in the tree")["kids"]
                    .as_array_mut()
                    .expect("a box has a list of boxes");
                let index = if was == parent { index } else { kids.len() };
                kids.insert(index, b);
            }
        }
    }
    State {
        diagram,
        boxes,
        edge,
        root,
    }
}

/// A press that has not been let go.
#[derive(Clone, Copy)]
struct Press {
    at: Pt,
    now: Pt,
    moved: bool,
    tool: char,
    /// Shift was held: the drag makes a frame.
    shift: bool,
    /// The middle button or Space: the drag pans.
    pans: bool,
    /// An arrow was selected: the drag steers it.
    steers: bool,
}

/// What the steps say about the pointer at one moment.
#[derive(Clone, Default)]
struct Pointer {
    press: Option<Press>,
    /// The places of a line being drawn.
    line: Vec<Pt>,
}

/// The pointer at each `see` and `picture`, and at the end.
fn moments(steps: &[Value]) -> Vec<Pointer> {
    let mut out = Vec::new();
    let mut now = Pointer::default();
    let (mut tool, mut shift, mut space, mut picked, mut fingers) = ('v', false, false, false, 0);
    let place = |x: &Value, y: &Value| pt(common::num(x), common::num(y));
    let press = |at: Pt, tool: char, shift: bool, pans: bool, steers: bool| Press {
        at,
        now: at,
        moved: false,
        tool,
        shift,
        pans,
        steers,
    };
    let go = |p: &mut Pointer, to: Pt| {
        if let Some(press) = &mut p.press {
            press.moved |= (to.x - press.at.x).hypot(to.y - press.at.y) >= 4.0;
            press.now = to;
            if let Some(last) = p.line.last()
                && (to.x - last.x).hypot(to.y - last.y) > 1.5
            {
                p.line.push(to);
            }
        }
    };
    for step in steps {
        if let Some(key) = step.as_str() {
            match key {
                "see" | "picture" => out.push(now.clone()),
                "a" | "b" | "p" | "t" | "v" => {
                    tool = key.chars().next().expect("the key is one letter");
                }
                "+Shift" => shift = true,
                "-Shift" => shift = false,
                "+Space" => space = true,
                "-Space" => space = false,
                "cancel" => {
                    (now, fingers) = (Pointer::default(), 0);
                }
                _ => {}
            }
            continue;
        }
        let a = common::list(step);
        match common::str(&a[0]) {
            "down" => {
                let at = place(&a[1], &a[2]);
                let button = a.get(3).and_then(Value::as_str).unwrap_or("left");
                if button != "right" {
                    let pans = button == "middle" || space;
                    now.press = Some(press(at, tool, shift, pans, picked));
                    now.line = vec![at];
                }
            }
            "to" => {
                let mut to = place(&a[1], &a[2]);
                if a.len() > 3
                    && let Some(p) = now.press
                {
                    to = pt(p.at.x + to.x, p.at.y + to.y);
                }
                go(&mut now, to);
            }
            "up" => now = Pointer::default(),
            "click" => {
                picked = false;
                tool = 'v';
            }
            "pick" => picked = true,
            "select" => picked = false,
            "dot" => {
                now.press = Some(press(
                    pt(0.0, 0.0),
                    tool,
                    shift,
                    /* pans */ false,
                    /* steers */ true,
                ));
            }
            "touch" => {
                let down = a.len() - 1;
                if down == 0 || down > 1 {
                    now = Pointer::default();
                } else if fingers == 0 {
                    let at = place(&a[1][0], &a[1][1]);
                    now.press = Some(press(
                        at, tool, false, /* pans */ false, /* steers */ picked,
                    ));
                    now.line = vec![at];
                } else if fingers == 1 {
                    go(&mut now, place(&a[1][0], &a[1][1]));
                }
                fingers = down;
            }
            _ => {}
        }
    }
    out.push(now);
    out
}

/// The recorded value of an attribute.
fn attr<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let from = line.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(&line[from..from + line[from..].find('"')?])
}

/// The guide lines in a recorded overlay.
fn guides(svg: &str) -> Vec<Guide> {
    svg.lines()
        .filter(|l| attr(l, "stroke-width") == Some("1"))
        .map(|l| {
            let (_, n) = common::split_numbers(attr(l, "d").expect("a guide is a path"));
            let [x1, y1, x2, y2] = n.try_into().expect("a guide has two ends");
            Guide {
                from: pt(x1, y1),
                to: pt(x2, y2),
            }
        })
        .collect()
}

/// The box that a recorded overlay marks as the one to drop into.
fn drop_target(svg: &str, view: &View, d: &Diagram) -> Option<Rect> {
    let line = svg.lines().find(|l| attr(l, "stroke-width") == Some("3"))?;
    let (_, n) = common::split_numbers(attr(line, "d").expect("an outline is a path"));
    let (x, y) = (n[0], n[1]);
    let mut all = vec![d.root()];
    let mut i = 0;
    while i < all.len() {
        all.extend_from_slice(d.kids(all[i]));
        i += 1;
    }
    // The box whose outline, drawn four pixels inside it, starts where the recorded one does.
    all.into_iter().map(|n| view.rect(d, n)).find(|r| {
        let radius = 12f64.min(r.w * 0.2 - 4.0);
        (r.x + 4.0 + radius).max(-60.0 + radius) - x < 0.6
            && x - (r.x + 4.0 + radius) < 0.6
            && (r.y + 4.0 - y).abs() < 0.6
    })
}

#[test]
fn overlays_are_as_recorded() {
    let all = common::json("recordings/tests/gestures.json");
    let lines = common::json("recordings/looks/gestures.json");
    let (w, h) = (common::num(&all["W"]), common::num(&all["H"]));
    let mut r = Report::default();
    let mut moments_checked = 0;
    for case in common::list(&all["cases"]) {
        let name = common::str(&case["name"]);
        let recorded = common::list(&case["overlays"]);
        let states: Vec<&str> = common::list(&lines[name])
            .iter()
            .map(common::str)
            .filter(|l| l.starts_with("then: ") || l.starts_with("in the end: "))
            .collect();
        let pointers = moments(common::list(&case["steps"]));
        r.same(|| format!("{name} lines"), states.len(), recorded.len());
        r.same(|| format!("{name} moments"), pointers.len(), recorded.len());
        for (i, ((line, overlay), pointer)) in states.iter().zip(recorded).zip(pointers).enumerate()
        {
            moments_checked += 1;
            let overlay = common::str(overlay);
            let s = state(&all["diagram"], line);
            let d =
                Diagram::from_json(&s.diagram.to_string()).expect("the rebuilt diagram is valid");
            let [x, y, wide] = s.root;
            let k = wide / 1000.0;
            let cam = Camera {
                box_id: d.root(),
                x: (w / 2.0 - x) / k,
                y: (h / 2.0 - y) / k,
                scale: k,
            };
            let mut view = View::at(w, h, cam);
            view.rebase(&d);
            let boxes: Vec<BoxId> = s
                .boxes
                .iter()
                .map(|b| d.find(b).expect("the selected box is in the diagram"))
                .collect();
            let edge = s.edge.as_deref().map(|e| {
                d.find_edge(e)
                    .expect("the selected arrow is in the diagram")
            });
            let mut layouter = Layouter::default();
            let scene = view.scene(&d, &boxes, edge, None);
            let layout = layouter.layout(&scene, &mut common::measured());
            let drag = pointer.press.map(|p| Drag {
                moved: p.moved,
                keeps_dots: p.steers || p.pans,
            });
            let mut over = view.marks(&d, layout, &boxes, edge, drag);
            if let Some(p) = pointer.press {
                over.guides = guides(overlay);
                over.drop = drop_target(overlay, &view, &d);
                // A press on a dot beside the selected box pulls an arrow from it, as the arrow tool does from a box.
                let dot = match boxes[..] {
                    [one] if view.movable(&d, one) && view.shows_handles(&d, one) => view
                        .handles(&d, one)
                        .iter()
                        .any(|h| (h.x - p.at.x).hypot(h.y - p.at.y) < 10.0)
                        .then_some(one),
                    _ => None,
                };
                let under = view.hit(&d, p.at.x, p.at.y);
                let source = dot.or_else(|| (p.tool == 'a' && under != d.root()).then_some(under));
                if p.pans || p.steers {
                } else if p.shift || p.tool == 'b' {
                    over.frame = Some(rect(
                        p.at.x.min(p.now.x),
                        p.at.y.min(p.now.y),
                        (p.now.x - p.at.x).abs(),
                        (p.now.y - p.at.y).abs(),
                    ));
                } else if let Some(from) = source {
                    let to = view.hit(&d, p.now.x, p.now.y);
                    over.link = Some(Pull {
                        from: view.rect(&d, from),
                        to: p.now,
                        target: view
                            .can_link(&d, Some(from), Some(to))
                            .then(|| view.rect(&d, to)),
                    });
                } else if p.tool == 'p' {
                    let inside = view.room(&d, p.at.x, p.at.y, |_| false);
                    over.ink = Some(Stroking {
                        points: pointer.line,
                        color: Theme::Light.look(&d, inside).ink,
                    });
                }
            }
            let mut surface = SvgSurface::new(w, h, common::measured());
            infinigram_scene::paint_overlay(&mut surface, &over, Theme::Light, w, h);
            common::compare_svg(
                &mut r,
                &format!("{name} #{i}"),
                &surface.into_svg(""),
                overlay,
            );
        }
    }
    println!("{moments_checked} moments");
    r.finish("overlays");
}
