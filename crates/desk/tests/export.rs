//! SVG, PNG and HTML exports, pictures of one box, and where an AI app may write.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::{env, fs, process};

use infinigram_core::model::{Asset, BoxPatch, Diagram, Op};
use infinigram_desk::export::{Existing, PICTURE};
use infinigram_desk::{export, files};
use infinigram_draw::Size;
use infinigram_gpu::Offscreen;
use infinigram_scene::{Camera, Scene, Style, Theme, View};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gpu() -> MutexGuard<'static, Offscreen> {
    static G: OnceLock<Mutex<Offscreen>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(Offscreen::new().expect("a graphics adapter, software or not")))
        .lock()
        .expect("no test panicked while drawing")
}

/// The same drawing in fewer words, as `test/saved.mjs` keeps it.
fn brief(svg: &str) -> String {
    let mut s = svg.to_owned();
    for name in [
        " xml:space=\"",
        " dy=\"",
        " stroke-linecap=\"",
        " stroke-linejoin=\"",
    ] {
        while let Some(at) = s.find(name) {
            let end = at + name.len() + s[at + name.len()..].find('"').expect("it is there") + 1;
            s.replace_range(at..end, "");
        }
    }
    while let Some(at) = s.find(" font-family=\"") {
        let from = at + " font-family=\"".len();
        let end = from + s[from..].find('"').expect("it is there");
        let mono = if s[from..end].contains("Mono") {
            " mono"
        } else {
            ""
        };
        s.replace_range(at..=end, mono);
    }
    let mut from = 0;
    while let Some(at) = s[from..].find("<path d=\"").map(|i| i + from) {
        let start = at + "<path d=\"".len();
        let end = start + s[start..].find('"').expect("it is there");
        if s[end..].starts_with("\" transform") {
            let icon = format!("<icon d=\"{}", &s[start..start + 12]);
            s.replace_range(at..end, &icon);
        }
        from = at + 1;
    }
    s
}

fn split_numbers(line: &str) -> (String, Vec<f64>) {
    let (mut words, mut numbers) = (String::new(), Vec::new());
    let mut rest = line;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let start = if rest[..at].ends_with('-') {
            at - 1
        } else {
            at
        };
        words.push_str(&rest[..start]);
        words.push('#');
        let len = rest[at..]
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len() - at);
        numbers.push(
            rest[start..at + len]
                .trim_end_matches('.')
                .parse()
                .expect("it is a number"),
        );
        rest = &rest[at + len..];
    }
    words.push_str(rest);
    (words, numbers)
}

/// The lines that differ by more than the app's own comparison lets through. Widths here are those the app draws
/// with, not Chromium's.
fn differences(ours: &str, saved: &str) -> Vec<String> {
    let ours = brief(ours);
    let (a, b): (Vec<_>, Vec<_>) = (saved.lines().collect(), ours.lines().collect());
    let mut out = Vec::new();
    if a.len() != b.len() {
        out.push(format!("{} lines, not {}", b.len(), a.len()));
    }
    let pairs = a.iter().zip(&b).enumerate();
    for (i, (p, q)) in pairs {
        let ((w, m), (x, id)) = (split_numbers(p), split_numbers(q));
        // Saved with one decimal, so ours are rounded to that too.
        let near = m
            .iter()
            .zip(&id)
            .all(|(v, k)| (v - (k * 10.0).round() / 10.0).abs() <= 0.6);
        if p != q && !(w == x && near) {
            let short = |s: &str| s.chars().take(160).collect::<String>();
            out.push(format!("line {}: was {} now {}", i + 1, short(p), short(q)));
        }
    }
    out
}

fn text_of(path: &str) -> String {
    fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn svg_is_the_drawing_that_to_svg_gives() {
    let mut on = gpu();
    let (mut cases, mut good, mut bad) = (0, 0, Vec::new());
    for list in ["looks", "arrows"] {
        let all: Value = serde_json::from_str(&text_of(&format!("recordings/tests/{list}.json")))
            .expect("it is JSON");
        for c in all["cases"].as_array().expect("it is a list") {
            let name = c["name"].as_str().expect("it is text");
            // Suggestions are drawn from marks, which the scene's own tests cover.
            if !c["marks"].is_null() {
                continue;
            }
            let diagram = {
                let path = c["diagram"].as_str().expect("it is text");
                Diagram::from_json(&text_of(&format!("recordings/{path}")))
                    .expect("it is a diagram")
            };
            let num = |v: &Value| v.as_f64().expect("it is a number");
            let cam = &c["camera"];
            let framed = diagram
                .find(cam["box"].as_str().expect("it is text"))
                .expect("the box is there");
            let view = View::at(
                num(&c["W"]),
                num(&c["H"]),
                Camera {
                    box_id: framed,
                    x: num(&cam["x"]),
                    y: num(&cam["y"]),
                    scale: num(&cam["k"]),
                },
            );
            let theme = if c["theme"] == "dark" {
                Theme::Dark
            } else {
                Theme::Light
            };
            let selected = [diagram.root()];
            // Selection and panel are left out of an export.
            let scene = Scene {
                inset: 200.0,
                boxes: &selected,
                ..view.scene(&diagram, &[], None, None)
            };
            let out = export::svg(&scene, &Style::new(theme), &mut on.canvas);
            assert!(out.starts_with("<svg xmlns=") && out.contains("@font-face"));
            let style = out.find("<style>").expect("it is there")
                ..out.find("</style>").expect("it is there") + 8;
            let mut plain = out;
            plain.replace_range(style, "");
            let diff = differences(
                &plain,
                &text_of(&format!("recordings/looks/{name}.svg.txt")),
            );
            cases += 1;
            if diff.is_empty() {
                good += 1;
            } else {
                bad.push(format!("{name}: {} ({})", diff.len(), diff[0]));
            }
        }
    }
    println!("{good} of {cases} exports match");
    assert!(bad.is_empty() && cases > 20, "{}", bad.join("\n"));
}

fn view_of(diagram: &Diagram) -> View {
    View::new(diagram, 640.0, 400.0)
}

fn dot() -> Asset {
    Asset::new(
        "Private",
        "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='9' height='9'%3E%3Crect width='9' height='9' fill='%23ff00ff'/%3E%3C/svg%3E",
        Some(1.0),
    )
}

#[test]
fn png_and_pictures_of_a_box() {
    let diagram = files::sample();
    let view = view_of(&diagram);
    let style = Style::new(Theme::Light);
    let mut on = gpu();
    let open = |bytes: Vec<u8>| {
        image::load_from_memory(&bytes)
            .expect("it is a picture")
            .into_rgba8()
    };
    let out = open(
        export::png(&view.scene(&diagram, &[], None, None), &style, &mut on)
            .expect("the picture is drawn"),
    );
    assert_eq!(out.dimensions(), (1280, 800));
    assert_eq!(out.get_pixel(1, 1).0, [0xe7, 0xe4, 0xdf, 255]);
    let id = diagram.find("orders").expect("it is there");
    let out = open(
        export::picture_of(&diagram, id, None, &style, PICTURE, &mut on)
            .expect("the picture is drawn"),
    );
    assert_eq!(out.dimensions(), (1200, 800));
    let dark = Style::new(Theme::Dark);
    let out = open(
        export::picture_of(
            &diagram,
            diagram.root(),
            None,
            &dark,
            Size { w: 300.0, h: 200.0 },
            &mut on,
        )
        .expect("the picture is drawn"),
    );
    assert_eq!(out.dimensions(), (300, 200));
    let huge = export::picture_of(
        &diagram,
        diagram.root(),
        None,
        &style,
        Size {
            w: 100_000.0,
            h: 10.0,
        },
        &mut on,
    );
    assert!(
        huge.expect_err("a picture that large is refused")
            .to_string()
            .starts_with("The picture could not be made: ")
    );

    // A placed picture is in the export at once, though it was never shown.
    let mut diagram = files::sample();
    diagram
        .apply(vec![
            Op::asset("used", Some(dot())),
            Op::set("stripe", BoxPatch::default().image(Some("used".to_owned()))),
        ])
        .expect("the change is made");
    let out = open(
        export::picture_of(&diagram, diagram.root(), None, &style, PICTURE, &mut on)
            .expect("the picture is drawn"),
    );
    assert!(out.pixels().any(|p| p.0 == [255, 0, 255, 255]));
}

#[test]
fn names_offered_in_the_save_window() {
    assert_eq!(
        export::suggested_name(&files::sample(), "svg"),
        "Online shop.svg"
    );
    assert_eq!(export::kind_name("html"), "Web page");
    assert_eq!(export::kind_name("png"), "PNG picture");
}

#[test]
fn an_ai_app_can_only_write_its_own_pages() {
    let dir = env::temp_dir().join(format!("desk-place-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a folder is made");
    let page = "<html><meta name=\"generator\" content=\"Infinigram\">one";
    let first =
        export::place_page(page, "Shop", &dir, "", Existing::Keep).expect("the page is placed");
    assert_eq!(first, dir.join("Shop.html"));
    let second =
        export::place_page(page, "../Shop", &dir, "", Existing::Keep).expect("the page is placed");
    assert_eq!(second, dir.join("Shop (2).html"));
    let wanted = first.to_str().expect("the path is text");
    let err = export::place_page(page, "Shop", &dir, wanted, Existing::Keep)
        .expect_err("it is refused")
        .to_string();
    assert!(err.ends_with(
        "already exists. Set replace to true to export over it, or choose another name."
    ));
    let two = page.replace("one", "two");
    assert_eq!(
        export::place_page(&two, "x", &dir, wanted, Existing::Replace).expect("the page is placed"),
        first
    );
    assert_eq!(fs::read_to_string(&first).expect("the file is read"), two);
    let other = dir.join("mine.html");
    fs::write(&other, "<html>mine").expect("the file is written");
    let err = export::place_page(
        page,
        "x",
        &dir,
        other.to_str().expect("the path is text"),
        Existing::Replace,
    )
    .expect_err("it is refused")
    .to_string();
    assert!(
        err.contains("is not an Infinigram export, so it was left alone"),
        "{err}"
    );
    assert_eq!(
        fs::read_to_string(&other).expect("the file is read"),
        "<html>mine"
    );
    let gone = dir.join("no/a.html");
    let err = export::place_page(
        page,
        "x",
        &dir,
        gone.to_str().expect("the path is text"),
        Existing::Keep,
    )
    .expect_err("it is refused")
    .to_string();
    assert_eq!(
        err,
        format!("There is no folder {}.", dir.join("no").display())
    );
    for (wanted, error) in [
        (
            "//host/a.html",
            "The file has to be on this computer, not on a network path.",
        ),
        (
            "a.html",
            "Give the full path of the file, starting from the drive or root.",
        ),
    ] {
        assert_eq!(
            export::place_page(page, "x", &dir, wanted, Existing::Replace)
                .expect_err("it is refused")
                .to_string(),
            error
        );
    }
    fs::remove_dir_all(&dir).expect("the folder is removed");
}
