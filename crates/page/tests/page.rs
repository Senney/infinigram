//! The page's logic and the files it is put into, without a browser.

use infinigram_core::model::Diagram;
use infinigram_draw::{Face, Size};
use infinigram_page::{Click, Host, Page, PageParts, op};
use infinigram_scene::Motion;

/// Every character is half as wide as the text is high.
struct Fixed;

impl Host for Fixed {
    fn measure(&mut self, text: &str, _face: Face) -> f64 {
        50.0 * text.chars().count() as f64
    }
    fn picture_size(&mut self, _id: &str, _src: &str) -> Option<Size> {
        None
    }
}

fn sample() -> Page<Fixed> {
    let d = Diagram::from_json(infinigram_core::sample()).expect("the sample is a diagram");
    Page::new(
        d,
        Size {
            w: 1280.0,
            h: 800.0,
        },
        None,
        Fixed,
    )
}

/// The strings sent in a frame.
fn strings(list: &[f64]) -> usize {
    let mut i = 0;
    let mut found = 0;
    while i < list.len() {
        let size = match list[i] {
            x if x == op::BEGIN || x == op::CLOSE || x == op::UNCLIP || x == op::FORGET => 0,
            x if x == op::MOVE || x == op::LINE || x == op::FILL => 2,
            x if x == op::QUAD || x == op::ELLIPSE || x == op::CLIP => 4,
            x if x == op::CORNER || x == op::ROUND => 5,
            x if x == op::ARC || x == op::STROKE || x == op::FILL_RECT => 6,
            x if x == op::ICON || x == op::PICTURE => 6,
            x if x == op::TEXT => 9,
            x if x == op::STRING => {
                found += 1;
                3
            }
            x => panic!("no such call: {x} at {i}"),
        };
        i += 1 + size;
    }
    assert_eq!(i, list.len());
    found
}

#[test]
fn a_frame_is_a_well_formed_list_and_strings_are_sent_once() {
    let mut p = sample();
    assert!(strings(p.paint()) > 10);
    assert_eq!(strings(p.paint()), 0);
}

#[test]
fn clicking_selects_flying_arrives_and_the_panels_fill() {
    let mut p = sample();
    p.paint();
    let pay = p.find("pay");
    let r = p.rect(pay);
    let at = |k: &str| r[k].as_f64().expect("a number");
    let (x, y) = (at("x") + at("w") / 2.0, at("y") + at("h") / 2.0);
    assert_eq!(p.click(x, y, Click::Single), 0);
    assert_eq!(p.selected(), pay);
    assert_eq!(p.details()["kind"], "Service");
    assert!(
        p.links()["title"]
            .as_str()
            .expect("a title")
            .starts_with("Links of")
    );
    let into = p.click(x, y, Click::Double);
    assert_eq!(into, pay);
    assert!(!p.fly(into, Motion::Animated));
    let mut t = 0.0;
    while !p.tick(t) {
        t += 16.0;
    }
    assert_eq!(p.here(), pay);
    assert!(p.zoom_lg() > 0.0);
    let crumbs = p.crumbs();
    assert_eq!(crumbs.as_array().expect("a list").len(), 2);
    assert!(p.crumbs().is_null());
    p.show_tree(true);
    assert!(p.tree().as_array().expect("a list").len() > 3);
    let hits = p.search("stockledger");
    assert_eq!(hits[0]["name"], "StockLedger");
    assert!(p.tour().as_array().expect("a list").len() > 5);
    assert!(p.state().contains("\"selected\":[]"));
}

#[test]
fn a_file_holds_only_what_it_shows_and_text_cannot_break_out_of_it() {
    let nasty = r#"</script><script>window.bad=1</script><!-- "Tom" & $&"#;
    let json = serde_json::json!({
        "root": { "id": "root", "kind": "system", "name": nasty, "x": 0, "y": 0, "w": 1000, "h": 700, "kids": [
            { "id": "a", "kind": "service", "name": "A", "img": "used", "icon": "database", "x": 0, "y": 0, "w": 100, "h": 80, "kids": [] },
        ] },
        "assets": { "used": { "name": "Used", "src": "data:," }, "spare": { "name": "Private spare", "src": "data:," } },
    });
    let d = Diagram::from_json(&json.to_string()).expect("a diagram");
    let parts = PageParts {
        script: "go()",
        wasm_gz: b"w",
        style: "",
        fonts: "",
        body: "<canvas></canvas>",
        licenses: "",
    };
    assert_eq!(parts.check(), Ok(()));
    let page = infinigram_page::assemble(&parts, &d, None, Some("\"><"));
    // What lets an AI app write over an earlier export.
    assert!(infinigram_core::place::is_export(page.as_bytes()));
    assert!(!page.contains("window.bad=1</script>"));
    assert!(page.contains("<title>&#60;/script&#62;"));
    assert!(page.contains("data-start=\"&#34;&#62;&#60;\""));
    assert_eq!(page.matches("<script").count(), 4);
    // The hash of "go()".
    assert!(page.contains("script-src 'sha256-"));
    assert!(page.contains("' 'wasm-unsafe-eval'; style-src"));
    let block = |id: &str| {
        let from = page
            .split(&format!("id=\"{id}\""))
            .nth(1)
            .expect("the element");
        let from = &from[from.find('>').expect("the end of the tag") + 1..];
        unpack(&from[..from.find('<').expect("a closing tag")])
    };
    let data = block("diagram");
    assert!(data.contains("Used") && !data.contains("Private spare"));
    assert_eq!(Diagram::from_json(&data).expect("a diagram").len(), 2);
    let icons = block("icons");
    assert!(icons.starts_with("database\tM"));
    assert_eq!(icons.lines().count(), 1);
}

#[test]
fn parts_that_would_break_the_file_are_refused() {
    let good = PageParts {
        script: "go()",
        wasm_gz: b"w",
        style: "",
        fonts: "",
        body: "",
        licenses: "",
    };
    assert!(good.check().is_ok());
    for bad in [
        PageParts {
            script: "'</SCRIPT>'",
            ..good
        },
        PageParts {
            script: "a()\r\nb()",
            ..good
        },
        PageParts {
            style: "</style>",
            ..good
        },
        PageParts {
            licenses: "-->",
            ..good
        },
    ] {
        assert!(bad.check().is_err(), "{bad:?}");
    }
}

/// Base64 of gzip, back to text.
fn unpack(data: &str) -> String {
    let mut bytes = Vec::new();
    let (mut held, mut bits) = (0u32, 0);
    let digits = data.bytes().filter(|&c| c != b'=');
    for c in digits {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        held = held << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut out)
        .expect("gzipped text");
    out
}
