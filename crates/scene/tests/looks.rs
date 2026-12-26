//! Whole drawings, clicks and arrow dots against the files in `recordings/looks/`, from the views in
//! `recordings/tests/`.

mod common;

use std::fs;

use common::{Report, view};
use infinigram_core::model::Diagram;
use infinigram_draw::svg::SvgSurface;
use infinigram_scene::{Camera, Layouter, Mark, Marks, Painter, Style, Theme, View};
use serde_json::Value;

fn case_diagram(path: &str) -> Diagram {
    common::diagram(&format!("recordings/{path}"))
}

fn setup(c: &Value) -> (Diagram, View, Option<Marks>, Style) {
    let d = case_diagram(common::str(&c["diagram"]));
    let cam = Camera {
        box_id: view::id(&d, &c["camera"]["box"]),
        x: common::num(&c["camera"]["x"]),
        y: common::num(&c["camera"]["y"]),
        scale: common::num(&c["camera"]["k"]),
    };
    let mut view = View::at(common::num(&c["W"]), common::num(&c["H"]), cam);
    view.inset = common::num(&c["inset"]);
    let marks = c["marks"].as_array().map(|all| {
        let mut marks = Marks::default();
        for m in all {
            let mark = match common::str(&m[1]) {
                "add" => Mark::Add,
                "change" => Mark::Change,
                "move" => Mark::Move,
                _ => Mark::Delete,
            };
            marks.set(common::str(&m[0]).into(), mark);
        }
        marks
    });
    let theme = if c["theme"] == "dark" {
        Theme::Dark
    } else {
        Theme::Light
    };
    (d, view, marks, Style::new(theme))
}

/// The value of ` name="…"` taken out of a line.
fn without(line: &mut String, name: &str) -> Option<String> {
    let at = line.find(&format!(" {name}=\""))?;
    let from = at + name.len() + 3;
    let end = from + line[from..].find('"')?;
    let value = line[from..end].to_owned();
    line.replace_range(at..=end, "");
    Some(value)
}

/// The SVG made shorter, as `recordings/README.md` describes.
fn shortened(svg: &str) -> Vec<String> {
    svg.lines()
        .map(|line| {
            let mut line = line.to_owned();
            for name in ["xml:space", "dy", "stroke-linecap", "stroke-linejoin"] {
                without(&mut line, name);
            }
            if let Some(at) = line.find(" font-family=\"") {
                let family =
                    without(&mut line, "font-family").expect("the attribute was just found");
                if family.contains("Mono") {
                    line.insert_str(at, " mono");
                }
            }
            if line.starts_with("<path d=\"") && line.contains("\" transform") {
                let end = 9 + line[9..]
                    .find('"')
                    .expect("the path data is closed by a quote");
                let keep = (9 + 12).min(end);
                line.replace_range(keep..end, "");
                line.replace_range(..5, "<icon");
            }
            // Every number with a decimal point to one decimal.
            let (skeleton, numbers) = common::split_numbers(&line);
            let mut parts = skeleton.split('\u{1}');
            let mut out = parts.next().unwrap_or_default().to_owned();
            let originals = originals(&line);
            for ((part, v), original) in parts.zip(numbers).zip(originals) {
                if original.contains('.') {
                    let r: f64 = format!("{v:.1}")
                        .parse()
                        .expect("a written number can be read");
                    out.push_str(&if r == 0.0 {
                        "0".to_owned()
                    } else {
                        r.to_string()
                    });
                } else {
                    out.push_str(original);
                }
                out.push_str(part);
            }
            out
        })
        .collect()
}

/// The numbers of a line as they are written.
fn originals(line: &str) -> Vec<&str> {
    let b = line.as_bytes();
    let digit = |i: usize| i < b.len() && b[i].is_ascii_digit();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if digit(i) || (b[i] == b'-' && digit(i + 1)) {
            let start = i;
            i += 1;
            while digit(i) {
                i += 1;
            }
            if i < b.len() && b[i] == b'.' && digit(i + 1) {
                i += 1;
                while digit(i) {
                    i += 1;
                }
            }
            out.push(&line[start..i]);
        } else {
            i += 1;
        }
    }
    out
}

fn compare_lines(r: &mut Report, name: &str, ours: &[String], theirs: &[&str]) {
    if ours.len() != theirs.len() {
        let at = ours
            .iter()
            .zip(theirs)
            .position(|(a, b)| common::split_numbers(a).0 != common::split_numbers(b).0)
            .unwrap_or_else(|| ours.len().min(theirs.len()));
        r.fail(format!(
            "{name}: {} lines, not {}; first other line {at}\n    ours   {:.200}\n    theirs {:.200}",
            ours.len(),
            theirs.len(),
            ours.get(at).map_or("", String::as_str),
            theirs.get(at).unwrap_or(&""),
        ));
        return;
    }
    for (i, (a, b)) in ours.iter().zip(theirs).enumerate() {
        r.checked += 1;
        if a == b {
            r.close += 1;
            continue;
        }
        let ((s, m), (t, n)) = (common::split_numbers(a), common::split_numbers(b));
        if s != t || m.iter().zip(&n).any(|(m, n)| (m - n).abs() > 0.6) {
            r.fail(format!(
                "{name} line {i}:\n    ours   {a:.200}\n    theirs {b:.200}"
            ));
        }
    }
}

fn drawn(name: &str, c: &Value, r: &mut Report) {
    let (d, view, marks, style) = setup(c);
    let scene = view.scene(&d, &[], None, marks.as_ref());
    let mut surface = SvgSurface::new(view.w.round(), view.h.round(), common::measured());
    Painter::default().paint(&mut surface, &scene, &style);
    let ours = shortened(&surface.into_svg(""));
    let path = format!("recordings/looks/{name}.svg.txt");
    // A new case has no file until it is saved.
    let theirs = if common::updating() {
        fs::read_to_string(common::repo().join(&path)).unwrap_or_default()
    } else {
        common::text(&path)
    };
    let mut one = Report::default();
    compare_lines(&mut one, name, &ours, &theirs.lines().collect::<Vec<_>>());
    if common::updating() && !one.failed.is_empty() {
        return common::save(&path, &format!("{}\n", ours.join("\n")));
    }
    r.add(one);
}

/// Compares `recordings/looks/<name>-<what>.txt`, a row to a line.
fn compare_rows(r: &mut Report, name: &str, what: &str, rows: &[String]) {
    let path = format!("recordings/looks/{name}-{what}.txt");
    let theirs = if common::updating() {
        fs::read_to_string(common::repo().join(&path)).unwrap_or_default()
    } else {
        common::text(&path)
    };
    let theirs: Vec<&str> = theirs.lines().map(str::trim_end).collect();
    let ours: Vec<&str> = rows.iter().map(|l| l.trim_end()).collect();
    if common::updating() && ours != theirs {
        return common::save(&path, &format!("{}\n", rows.join("\n")));
    }
    r.same(|| format!("{name} {what} rows"), ours.len(), theirs.len());
    for (i, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        r.checked += 1;
        r.close += 1;
        r.same(|| format!("{name} {what} row {i}"), a, b);
    }
}

#[test]
fn drawings_look_as_recorded() {
    let mut r = Report::default();
    for file in ["looks", "arrows"] {
        let all = common::json(&format!("recordings/tests/{file}.json"));
        for c in common::list(&all["cases"]) {
            drawn(common::str(&c["name"]), c, &mut r);
        }
    }
    r.finish("drawings");
}

#[test]
fn clicks_and_dots_are_as_recorded() {
    let all = common::json("recordings/tests/arrows.json");
    let mut r = Report::default();
    for c in common::list(&all["cases"]) {
        let name = common::str(&c["name"]);
        if !name.starts_with("arrows-") {
            continue;
        }
        let (d, view, marks, _) = setup(c);
        let mut layouter = Layouter::default();
        let mut ruler = common::measured();

        let scene = view.scene(&d, &[], None, marks.as_ref());
        let layout = layouter.layout(&scene, &mut ruler);
        let mut rows = Vec::new();
        for y in (60..740).step_by(8) {
            let row: String = (4..1276)
                .step_by(8)
                .map(|x| {
                    view.hit_edge(layout, f64::from(x), f64::from(y))
                        .map_or('.', |e| {
                            let i = d
                                .edges()
                                .iter()
                                .position(|&q| q == e)
                                .expect("a click finds an arrow of the diagram");
                            char::from(b'A' + (i % 58) as u8)
                        })
                })
                .collect();
            rows.push(row.trim_end_matches('.').to_owned());
        }
        compare_rows(&mut r, name, "clicks", &rows);

        let written: Vec<String> = d
            .edges()
            .iter()
            .take(40)
            .map(|&e| {
                let scene = view.scene(&d, &[], Some(e), marks.as_ref());
                let layout = layouter.layout(&scene, &mut ruler);
                // `Math.round` takes halves upwards.
                let round = |v: f64| (v + 0.5).floor();
                let written: Vec<String> = view
                    .dots(&d, layout, e)
                    .iter()
                    .map(|o| {
                        let what = if o.solid { "point" } else { "pull" };
                        format!("{what} {} at {},{}", o.i, round(o.at.x), round(o.at.y))
                    })
                    .collect();
                format!("{}: {}", d[e].id, written.join("; "))
            })
            .collect();
        compare_rows(&mut r, name, "dots", &written);
    }
    r.finish("clicks and dots");
}
