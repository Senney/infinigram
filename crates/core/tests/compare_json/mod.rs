//! Loading recordings, and comparing JSON with numbers allowed to differ by 1e-6.

#![allow(dead_code, reason = "each test file uses its own part of this")]

use serde_json::Value;
use std::fs;

pub(crate) fn recording(file: &str) -> (Value, Vec<Value>) {
    let path = format!("{}/../../recordings/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut all: Value = serde_json::from_str(&text).expect("valid JSON");
    let cases = serde_json::from_value(all["cases"].take()).expect("the JSON has the right form");
    (all, cases)
}

/// The first place where the two differ.
pub(crate) fn differ(got: &Value, want: &Value, at: &str) -> Option<String> {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().expect("a number"), b.as_f64().expect("a number"));
            ((a - b).abs() > 1e-6).then(|| format!("{at}: {a} instead of {b}"))
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (a, b))| differ(a, b, &format!("{at}[{i}]"))),
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            a.iter().find_map(|(k, a)| {
                let at = format!("{at}.{k}");
                match b.get(k) {
                    Some(b) => differ(a, b, &at),
                    None => Some(format!("{at}: not expected")),
                }
            })
        }
        _ if got == want => None,
        _ => Some(format!("{at}: {got} instead of {want}")),
    }
}

/// Fails with the names of the cases that differ, and what differs in the first few.
#[expect(
    clippy::needless_pass_by_value,
    reason = "a test is done with its list when it reports it"
)]
pub(crate) fn report(total: usize, wrong: Vec<String>) {
    assert!(
        wrong.is_empty(),
        "{} of {total} cases differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(8)].join("\n")
    );
}

/// A small seeded generator for made-up input.
pub(crate) struct Rng(pub u64);

impl Rng {
    pub(crate) fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((self.0 >> 33) % n as u64) as usize
    }

    /// Up to `most` of these pieces, one after another.
    pub(crate) fn text(&mut self, pieces: &[&str], most: usize) -> String {
        (0..self.below(most))
            .map(|_| pieces[self.below(pieces.len())])
            .collect()
    }
}
