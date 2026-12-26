//! Reading one request: how much is taken, how long it may take, and the password.

use super::json;
use std::time::{Duration, Instant};
use std::{hint, io};

use serde_json::{Value, json};

use super::sys;

/// The longest request, counted as JavaScript counts text.
const LIMIT: usize = 4_000_000;

/// Takes the same time however much of the password is right.
fn is_same_secret(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && hint::black_box(
            left.iter()
                .zip(right)
                .fold(0, |difference, (one, other)| difference | (one ^ other)),
        ) == 0
}

/// The request in a line, if it is one and the password is right.
pub(super) fn admit(line: &[u8], token: &str) -> Option<Value> {
    let message = json::parse_json(&String::from_utf8_lossy(line))?;
    if !is_same_secret(message.get("token")?.as_str()?.as_bytes(), token.as_bytes()) {
        return None;
    }
    let text = |key: &str| match message.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(value)) => value.clone(),
        Some(other) => other.to_string(),
    };
    let args = match message.get("args") {
        None | Some(Value::Null) => json!({}),
        Some(args) => args.clone(),
    };
    Some(json!({ "tool": text("tool"), "args": args, "client": text("client") }))
}

/// The first line that arrives, unless it is too long or too slow.
pub(super) fn first_line(connection: &mut sys::Conn, wait: Duration) -> Option<Vec<u8>> {
    use std::io::Read as _;

    let deadline = Instant::now() + wait;
    let (mut line, mut units) = (Vec::new(), 0);
    let mut part = vec![0; 64 * 1024];
    loop {
        connection.set_deadline(deadline);
        let count = match connection.read(&mut part) {
            Ok(0) => return None,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        // UTF-16 units: one for each character, two for those of four bytes.
        units += part[..count]
            .iter()
            .map(|&byte| usize::from(byte & 0xc0 != 0x80) + usize::from(byte >= 0xf0))
            .sum::<usize>();
        if units > LIMIT {
            return None;
        }
        let end = part[..count].iter().position(|&byte| byte == b'\n');
        line.extend_from_slice(&part[..end.unwrap_or(count)]);
        if end.is_some() {
            return Some(line);
        }
    }
}
