//! Reading one request: how much is taken, how long it may take, and the password.

use super::json;
use std::time::{Duration, Instant};
use std::{hint, io};

use serde_json::{Value, json};

use super::sys;

/// The longest request, counted as JavaScript counts text.
const LIMIT: usize = 4_000_000;

/// Takes the same time however much of the password is right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && hint::black_box(a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

/// The request in a line, if it is one and the password is right.
pub(super) fn admit(line: &[u8], token: &str) -> Option<Value> {
    let m = json::parse_json(&String::from_utf8_lossy(line))?;
    if !same(m.get("token")?.as_str()?.as_bytes(), token.as_bytes()) {
        return None;
    }
    let text = |key: &str| match m.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let args = match m.get("args") {
        None | Some(Value::Null) => json!({}),
        Some(a) => a.clone(),
    };
    Some(json!({ "tool": text("tool"), "args": args, "client": text("client") }))
}

/// The first line that arrives, unless it is too long or too slow.
pub(super) fn first_line(conn: &mut sys::Conn, wait: Duration) -> Option<Vec<u8>> {
    use std::io::Read as _;

    let until = Instant::now() + wait;
    let (mut got, mut units) = (Vec::new(), 0);
    let mut part = vec![0; 64 * 1024];
    loop {
        conn.set_deadline(until);
        let n = match conn.read(&mut part) {
            Ok(0) => return None,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        // UTF-16 units: one for each character, two for those of four bytes.
        units += part[..n]
            .iter()
            .map(|&b| usize::from(b & 0xc0 != 0x80) + usize::from(b >= 0xf0))
            .sum::<usize>();
        if units > LIMIT {
            return None;
        }
        let end = part[..n].iter().position(|&b| b == b'\n');
        got.extend_from_slice(&part[..end.unwrap_or(n)]);
        if end.is_some() {
            return Some(got);
        }
    }
}
