//! What the replays of the recordings share: reading them, measuring text as the recorder did, and comparing SVG.
#![allow(dead_code, reason = "each test uses only some of this")]
#![allow(
    unreachable_pub,
    reason = "the editor's tests include this file and pass its items on"
)]

pub mod view;

use std::collections::HashMap;
use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::{env, fs};

use infinigram_core::model::Diagram;
use infinigram_draw::{Face, Ruler};
use infinigram_gpu::Offscreen;
use serde::Deserialize;
use serde_json::ser::PrettyFormatter;
use serde_json::{Serializer, Value};

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn text(path: &str) -> String {
    fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Whether `UPDATE=1` asks for what no longer matches to be saved, instead of failing. See `recordings/README.md`.
pub fn updating() -> bool {
    env::var_os("UPDATE").is_some_and(|v| v == "1")
}

pub fn save(path: &str, text: &str) {
    fs::write(repo().join(path), text).unwrap_or_else(|e| panic!("{path}: {e}"));
    println!("saved {path}");
}

/// Indented by one space, as the files that are read by eye are.
pub fn pretty(v: &Value) -> String {
    use serde::Serialize as _;

    let mut out = Vec::new();
    let format = PrettyFormatter::with_indent(b" ");
    let mut to = Serializer::with_formatter(&mut out, format);
    v.serialize(&mut to).expect("JSON can be written");
    out.push(b'\n');
    String::from_utf8(out).expect("JSON is text")
}

/// A number written as the recordings write it, without ".0" when it is whole.
pub fn number(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

pub fn json(path: &str) -> Value {
    let text = text(path);
    let mut de = serde_json::Deserializer::from_str(&text);
    de.disable_recursion_limit();
    Value::deserialize(&mut de).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn diagram(path: &str) -> Diagram {
    Diagram::from_json(&text(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn scene_diagram(name: &str) -> Diagram {
    diagram(&format!("recordings/scene/diagrams/{name}.json"))
}

pub fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

pub fn str(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not a string: {v}"))
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array()
        .map_or_else(|| panic!("not a list: {v}"), Vec::as_slice)
}

pub const FACES: [Face; 5] = [
    Face::Sans,
    Face::SansMedium,
    Face::SansBold,
    Face::Mono,
    Face::MonoSemi,
];

/// Widths that Chromium gave, by text, face and the bits of the size.
type Widths = HashMap<(String, Face, u64), f64>;

/// Those of `scene/widths.json`, and those in `data/widths.json` for the other texts and sizes that the replays ask
/// for, measured by the same browser with `data/measure.mjs`.
fn recorded() -> &'static Widths {
    static R: OnceLock<Widths> = OnceLock::new();
    R.get_or_init(|| {
        let v = json("recordings/scene/widths.json");
        let sizes: Vec<f64> = list(&v["sizes"]).iter().map(num).collect();
        let mut out = HashMap::new();
        for c in list(&v["cases"]) {
            if c["fallback"] == true {
                continue;
            }
            for (i, face) in FACES.into_iter().enumerate() {
                for (j, px) in sizes.iter().enumerate() {
                    out.insert(
                        (str(&c["s"]).to_owned(), face, px.to_bits()),
                        num(&c["w"][i][j]),
                    );
                }
            }
        }
        // Left out while the list of what is missing is being made.
        if env::var_os("WIDTH_MISSES").is_none() {
            for c in list(&json("crates/scene/tests/data/widths.json")) {
                let face = FACES[num(&c[0]) as usize];
                out.insert(
                    (str(&c[2]).to_owned(), face, num(&c[1]).to_bits()),
                    num(&c[3]),
                );
            }
        }
        out
    })
}

fn gpu() -> &'static Mutex<Offscreen> {
    static G: OnceLock<Mutex<Offscreen>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(Offscreen::new().expect("a graphics adapter, software or not")))
}

/// The width that Chromium measured, or else the width that the app will draw.
#[derive(Debug)]
pub struct TestRuler {
    pub only_shaped: bool,
}

impl Ruler for TestRuler {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        if !self.only_shaped {
            if let Some(&w) = recorded().get(&(text.to_owned(), face, px.to_bits())) {
                return w;
            }
            if env::var_os("WIDTH_MISSES").is_some() {
                let face = FACES
                    .iter()
                    .position(|f| *f == face)
                    .expect("FACES lists every face");
                println!(
                    "miss\t{face}\t{px}\t{}",
                    serde_json::to_string(text).expect("a string can be written")
                );
            }
        }
        // Chromium gives widths in single precision, and ties in the layout depend on the last bits.
        f64::from(
            gpu()
                .lock()
                .expect("no test panicked while measuring")
                .canvas
                .width(text, face, px) as f32,
        )
    }
}

/// The ruler of the replays.
pub fn measured() -> TestRuler {
    TestRuler { only_shaped: false }
}

/// Failures, counted and the first of them kept to be shown.
#[derive(Default, Debug)]
pub struct Report {
    pub checked: usize,
    /// Of those, the ones where every number is within 0.02.
    pub close: usize,
    pub failed: Vec<String>,
}

impl Report {
    pub fn fail(&mut self, what: String) {
        if self.failed.len() < 4000 {
            self.failed.push(what);
        }
    }

    /// `ours` against `theirs`: false when they differ by more than half a pixel.
    pub fn near(&mut self, what: impl Fn() -> String, ours: f64, theirs: f64) {
        self.checked += 1;
        let off = (ours - theirs).abs();
        if off <= 0.02 {
            self.close += 1;
        } else if off > 0.5 {
            self.fail(format!("{}: {ours} is not {theirs}", what()));
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "what is compared is made where it is passed"
    )]
    pub fn same<T: PartialEq + Debug>(&mut self, what: impl Fn() -> String, ours: T, theirs: T) {
        if ours != theirs {
            self.fail(format!("{}: {ours:?} is not {theirs:?}", what()));
        }
    }

    /// Takes in what another one counted.
    pub fn add(&mut self, other: Self) {
        self.checked += other.checked;
        self.close += other.close;
        for f in other.failed {
            self.fail(f);
        }
    }

    pub fn finish(&self, name: &str) {
        assert!(self.passed(name), "{name}: {} failures", self.failed.len());
    }

    /// Prints what was compared and the first failures.
    pub fn passed(&self, name: &str) -> bool {
        println!(
            "{name}: {} compared, {} within 0.02, {} failures",
            self.checked,
            self.close,
            self.failed.len()
        );
        for f in self.failed.iter().take(25) {
            println!("  {f}");
        }
        self.failed.is_empty()
    }
}

/// The numbers in a text and the text with a marker where they were.
pub fn split_numbers(s: &str) -> (String, Vec<f64>) {
    let b = s.as_bytes();
    let (mut skeleton, mut numbers) = (String::new(), Vec::new());
    let mut i = 0;
    let mut kept = 0;
    while i < b.len() {
        let digit = |i: usize| i < b.len() && b[i].is_ascii_digit();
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
            skeleton.push_str(&s[kept..start]);
            skeleton.push('\u{1}');
            numbers.push(s[start..i].parse().expect("digits are a number"));
            kept = i;
        } else {
            i += 1;
        }
    }
    skeleton.push_str(&s[kept..]);
    (skeleton, numbers)
}

/// One line of SVG: its tag, its attributes and what is between the tags.
struct Element<'svg> {
    tag: &'svg str,
    attrs: Vec<(&'svg str, &'svg str)>,
    body: &'svg str,
}

fn element(line: &str) -> Element<'_> {
    let end = line.find([' ', '>']).unwrap_or(line.len());
    let tag = &line[..end];
    let mut rest = &line[end..];
    let mut attrs = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty()
            || rest.starts_with('>')
            || rest.starts_with('/')
            || rest.starts_with('<')
        {
            break;
        }
        let Some(eq) = rest.find("=\"") else { break };
        let close = rest[eq + 2..]
            .find('"')
            .expect("an attribute's value is closed by a quote")
            + eq
            + 2;
        attrs.push((&rest[..eq], &rest[eq + 2..close]));
        rest = &rest[close + 1..];
    }
    Element {
        tag,
        attrs,
        body: rest,
    }
}

/// Compares two SVG files element by element: the same elements in the same order with equal attributes, places and
/// sizes within half a pixel.
pub fn compare_svg(report: &mut Report, name: &str, ours: &str, theirs: &str) {
    let a: Vec<&str> = ours.lines().collect();
    let b: Vec<&str> = theirs.lines().collect();
    if a.len() != b.len() {
        let at = a
            .iter()
            .zip(&b)
            .position(|(x, y)| split_numbers(x).0 != split_numbers(y).0)
            .unwrap_or_else(|| a.len().min(b.len()));
        report.fail(format!(
            "{name}: {} lines, not {}; first other line {at}\n    ours   {:.300}\n    theirs {:.300}",
            a.len(),
            b.len(),
            a.get(at).unwrap_or(&""),
            b.get(at).unwrap_or(&""),
        ));
        return;
    }
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        report.checked += 1;
        if x == y {
            report.close += 1;
            continue;
        }
        let (p, q) = (element(x), element(y));
        let mut good = p.tag == q.tag && p.body == q.body && p.attrs.len() == q.attrs.len();
        let mut worst: f64 = 0.0;
        if good {
            let icon = q.attrs.iter().any(|a| a.0 == "transform") && q.tag == "<path";
            for (&(k, v), &(k2, w)) in p.attrs.iter().zip(&q.attrs) {
                good &= k == k2;
                let placed = matches!(k, "x" | "y" | "width" | "height" | "transform" | "viewBox")
                    || (k == "d" && !icon);
                if v == w {
                    continue;
                }
                if !placed {
                    good = false;
                    continue;
                }
                let ((s, m), (t, n)) = (split_numbers(v), split_numbers(w));
                if s != t {
                    good = false;
                    continue;
                }
                for (j, (m, n)) in m.iter().zip(&n).enumerate() {
                    // The last number of a transform is the scale of an icon.
                    let scale = k == "transform" && j == 2 && v.starts_with("translate");
                    let limit = if scale { 0.001 } else { 0.5 };
                    good &= (m - n).abs() <= limit;
                    worst = worst.max((m - n).abs());
                }
            }
        }
        if !good {
            report.fail(format!(
                "{name} line {i}:\n    ours   {x:.300}\n    theirs {y:.300}"
            ));
        } else if worst <= 0.02 {
            report.close += 1;
        }
    }
}
