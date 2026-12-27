//! JSON as JavaScript writes it.

use serde_json::Value;
use std::str;

/// Reads JSON as JavaScript writes it. Text cut through the middle of an emoji leaves half a character, written as
/// `\udxxx`, which `serde_json` refuses; such a half becomes the replacement character.
pub(crate) fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text)
        .ok()
        .or_else(|| serde_json::from_str(&mend(text)).ok())
}

fn mend(text: &str) -> String {
    let bytes = text.as_bytes();
    let unit_at = |at: usize| -> Option<u16> {
        if bytes.get(at..at + 2)? != b"\\u" {
            return None;
        }
        u16::from_str_radix(str::from_utf8(bytes.get(at + 2..at + 6)?).ok()?, 16).ok()
    };
    let mut mended = String::with_capacity(text.len());
    let (mut copied, mut i) = (0, 0);
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        match unit_at(i) {
            Some(0xd800..=0xdbff) if matches!(unit_at(i + 6), Some(0xdc00..=0xdfff)) => i += 12,
            Some(0xd800..=0xdfff) => {
                mended.push_str(&text[copied..i]);
                mended.push_str("\\ufffd");
                i += 6;
                copied = i;
            }
            // Any other escape, so that `\\ud800` stays the plain text it is.
            _ => i += 2,
        }
    }
    mended.push_str(&text[copied.min(text.len())..]);
    mended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_of_emoji_are_mended() {
        let v = parse_json(r#"{"text":"a\ud83d… \ud83d\ude00 \\ud800"}"#).expect("json");
        assert_eq!(v["text"], "a\u{fffd}… \u{1f600} \\ud800");
    }
}
