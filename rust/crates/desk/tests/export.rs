//! SVG, PNG and HTML exports, pictures of one box, and where an AI app may write.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use infinigram_core::model::{Asset, BoxPatch, Diagram, Op};
use infinigram_desk::export::{
    PICTURE, PageParts, contents, export_html, kind_name, picture_of, place_page, png,
    suggested_name, svg,
};
use infinigram_desk::files::sample;
use infinigram_gpu::Offscreen;
use infinigram_scene::{Camera, Scene, Style, Theme, View};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn gpu() -> MutexGuard<'static, Offscreen> {
    static G: OnceLock<Mutex<Offscreen>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(Offscreen::new().expect("a graphics adapter, software or not")))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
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
            let end = at + name.len() + s[at + name.len()..].find('"').unwrap() + 1;
            s.replace_range(at..end, "");
        }
    }
    while let Some(at) = s.find(" font-family=\"") {
        let from = at + " font-family=\"".len();
        let end = from + s[from..].find('"').unwrap();
        let mono = if s[from..end].contains("Mono") {
            " mono"
        } else {
            ""
        };
        s.replace_range(at..=end, mono);
    }
    let mut from = 0;
    while let Some(at) = s[from..].find("<path d=\"").map(|i| i + from) {
        let d = at + "<path d=\"".len();
        let end = d + s[d..].find('"').unwrap();
        if s[end..].starts_with("\" transform") {
            let icon = format!("<icon d=\"{}", &s[d..d + 12]);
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
        numbers.push(rest[start..at + len].trim_end_matches('.').parse().unwrap());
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
    for (i, (p, q)) in a.iter().zip(&b).enumerate() {
        let ((w, m), (x, n)) = (split_numbers(p), split_numbers(q));
        // Saved with one decimal, so ours are rounded to that too.
        let near = m
            .iter()
            .zip(&n)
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
        let all: Value =
            serde_json::from_str(&text_of(&format!("rust/reference/data/tests/{list}.json")))
                .unwrap();
        for c in all["cases"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            // Suggestions are drawn from marks, which the scene's own tests cover.
            if !c["marks"].is_null() {
                continue;
            }
            let d = {
                let path = c["diagram"].as_str().unwrap();
                let under = if path.starts_with("tests/") {
                    "rust/reference/data/"
                } else {
                    ""
                };
                Diagram::from_json(&text_of(&format!("{under}{path}"))).unwrap()
            };
            let num = |v: &Value| v.as_f64().unwrap();
            let cam = &c["camera"];
            let f = d.find(cam["box"].as_str().unwrap()).unwrap();
            let view = View::at(
                num(&c["W"]),
                num(&c["H"]),
                Camera {
                    f,
                    x: num(&cam["x"]),
                    y: num(&cam["y"]),
                    k: num(&cam["k"]),
                },
            );
            let theme = if c["theme"] == "dark" {
                Theme::Dark
            } else {
                Theme::Light
            };
            let selected = [d.root()];
            // Selection and panel are left out of an export.
            let scene = Scene {
                inset: 200.0,
                boxes: &selected,
                ..view.scene(&d, &[], None, None)
            };
            let out = svg(&scene, &Style::new(theme), &mut on.canvas);
            assert!(out.starts_with("<svg xmlns=") && out.contains("@font-face"));
            let style = out.find("<style>").unwrap()..out.find("</style>").unwrap() + 8;
            let mut plain = out.clone();
            plain.replace_range(style, "");
            let diff = differences(&plain, &text_of(&format!("test/looks/{name}.svg.txt")));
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

fn view_of(d: &Diagram) -> View {
    View::new(d, 640.0, 400.0)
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
    let d = sample();
    let view = view_of(&d);
    let style = Style::new(Theme::Light);
    let mut on = gpu();
    let open = |bytes: Vec<u8>| image::load_from_memory(&bytes).unwrap().into_rgba8();
    let out = open(png(&view.scene(&d, &[], None, None), &style, &mut on).unwrap());
    assert_eq!(out.dimensions(), (1280, 800));
    assert_eq!(out.get_pixel(1, 1).0, [0xe7, 0xe4, 0xdf, 255]);
    let n = d.find("orders").unwrap();
    let out = open(picture_of(&d, n, None, &style, PICTURE, &mut on).unwrap());
    assert_eq!(out.dimensions(), (1200, 800));
    let dark = Style::new(Theme::Dark);
    let out = open(picture_of(&d, d.root(), None, &dark, (300.0, 200.0), &mut on).unwrap());
    assert_eq!(out.dimensions(), (300, 200));
    let huge = picture_of(&d, d.root(), None, &style, (100_000.0, 10.0), &mut on);
    assert!(
        huge.unwrap_err()
            .starts_with("The picture could not be made: ")
    );

    // A placed picture is in the export at once, though it was never shown.
    let mut d = sample();
    d.apply(vec![
        Op::asset("used", Some(dot())),
        Op::set("stripe", BoxPatch::default().img(Some("used".to_owned()))),
    ])
    .unwrap();
    let out = open(picture_of(&d, d.root(), None, &style, PICTURE, &mut on).unwrap());
    assert!(out.pixels().any(|p| p.0 == [255, 0, 255, 255]));
}

#[test]
fn a_web_page_holds_only_what_it_shows() {
    let nasty = "</script><script>window.bad=1</script><!-- \"Tom\" & $&";
    let mut d = sample();
    d.apply(vec![
        Op::asset("used", Some(dot())),
        Op::asset("spare", Some(Asset::new("Private spare", "data:,x", None))),
        Op::set(
            "stripe",
            BoxPatch::default()
                .img(Some("used".to_owned()))
                .desc("Zürich, 東京 🙂"),
        ),
        Op::set("root", BoxPatch::default().name(nasty)),
    ])
    .unwrap();
    let parts = PageParts {
        script: "start()",
        wasm: b"\0asm",
        css: "body{margin:0}",
        body: "<canvas id=\"c\"></canvas>",
        licenses: "Notices",
    };
    parts.check().unwrap();
    let name = &d[d.root()].name;
    let page = export_html(&d, name, None, &parts);
    assert!(page.starts_with("<!doctype html>\n<html lang=\"en\">"));
    assert!(page.contains("<meta name=\"generator\" content=\"Infinigram\">"));
    assert!(page.contains("@font-face") && page.contains("body{margin:0}</style>"));
    assert!(page.contains("script-src 'sha256-"), "{page:.600}");
    assert!(page.contains("<title>&#60;/script&#62;"));
    assert!(!page.contains("Private spare"));
    assert!(!page.contains("window.bad=1</script>"));
    assert!(page.contains("id=\"wasm\">AGFzbQ==</script>"));
    assert!(!page.contains("id=\"view\""));
    let data = page.split("id=\"diagram\">").nth(1).unwrap();
    let data = &data[..data.find("</script>").unwrap()];
    let back = Diagram::from_json(data).unwrap();
    assert_eq!(back[back.root()].name, nasty);
    assert_eq!(back.assets().len(), 1);
    assert_eq!(back.len(), d.len());
    assert_eq!(d.assets().len(), 2, "the open diagram is left alone");
    assert!(contents(&d).contains("東京"));
    let view = serde_json::json!({"theme": "dark"});
    assert!(export_html(&d, "", Some(&view), &parts).contains("<title>Diagram</title>"));
    let bad = PageParts {
        script: "'</SCRIPT>'",
        ..parts
    };
    assert!(bad.check().is_err());
    assert_eq!(suggested_name(&sample(), "svg"), "Online shop.svg");
    assert_eq!(kind_name("html"), "Web page");
    assert_eq!(kind_name("png"), "PNG picture");
}

#[test]
fn an_ai_app_can_only_write_its_own_pages() {
    let dir = std::env::temp_dir().join(format!("desk-place-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let page = "<html><meta name=\"generator\" content=\"Infinigram\">one";
    let first = place_page(page, "Shop", &dir, "", false).unwrap();
    assert_eq!(first, dir.join("Shop.html"));
    let second = place_page(page, "../Shop", &dir, "", false).unwrap();
    assert_eq!(second, dir.join("Shop (2).html"));
    let wanted = first.to_str().unwrap();
    let err = place_page(page, "Shop", &dir, wanted, false).unwrap_err();
    assert!(err.ends_with(
        "already exists. Set replace to true to export over it, or choose another name."
    ));
    let two = page.replace("one", "two");
    assert_eq!(place_page(&two, "x", &dir, wanted, true).unwrap(), first);
    assert_eq!(fs::read_to_string(&first).unwrap(), two);
    let other = dir.join("mine.html");
    fs::write(&other, "<html>mine").unwrap();
    let err = place_page(page, "x", &dir, other.to_str().unwrap(), true).unwrap_err();
    assert!(
        err.contains("is not an Infinigram export, so it was left alone"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(&other).unwrap(), "<html>mine");
    let gone = dir.join("no/a.html");
    let err = place_page(page, "x", &dir, gone.to_str().unwrap(), false).unwrap_err();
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
            place_page(page, "x", &dir, wanted, true).unwrap_err(),
            error
        );
    }
    fs::remove_dir_all(&dir).unwrap();
}
