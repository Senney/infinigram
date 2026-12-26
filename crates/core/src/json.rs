//! A small JSON reader and writer that behave like JavaScript's `JSON.parse` and `JSON.stringify`.
//!
//! The reader is driven by its caller, so that the tree of boxes is read without recursion and depth has no limit.

use std::borrow::Cow;
use std::error::Error;
use std::{fmt, iter, str};

use serde_json::{Map, Number, Value};

/// How deep a value that is not part of the box tree may be nested.
const MAX_DEPTH: u32 = 256;

/// The text is not JSON.
#[derive(Debug)]
pub(crate) struct Syntax;

impl fmt::Display for Syntax {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The text is not JSON.")
    }
}

impl Error for Syntax {}

pub(crate) type Read<T> = Result<T, Syntax>;

pub(crate) struct Parser<'text> {
    text: &'text str,
    at: usize,
}

impl<'text> Parser<'text> {
    pub(crate) fn new(text: &'text str) -> Self {
        Parser { text, at: 0 }
    }

    /// The next character that is not white space, without taking it. 0 at the end.
    pub(crate) fn peek(&mut self) -> u8 {
        let bytes = self.text.as_bytes();
        while let Some(&b) = bytes.get(self.at) {
            if !matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                return b;
            }
            self.at += 1;
        }
        0
    }

    fn take(&mut self, want: u8) -> bool {
        let found = self.peek() == want;
        if found {
            self.at += 1;
        }
        found
    }

    fn expect(&mut self, want: u8) -> Read<()> {
        if self.take(want) { Ok(()) } else { Err(Syntax) }
    }

    pub(crate) fn end(&mut self) -> Read<()> {
        self.peek();
        if self.at == self.text.len() {
            Ok(())
        } else {
            Err(Syntax)
        }
    }

    /// Takes the `{` or `[` that was peeked at.
    pub(crate) fn open(&mut self) {
        self.at += 1;
    }

    /// The next key of an open object, or `None` when the object ends.
    pub(crate) fn key(&mut self, first: bool) -> Read<Option<Cow<'text, str>>> {
        if self.take(b'}') {
            return Ok(None);
        }
        if !first {
            self.expect(b',')?;
        }
        self.expect(b'"')?;
        let key = self.string_body()?;
        self.expect(b':')?;
        Ok(Some(key))
    }

    /// Whether an open array has another item.
    pub(crate) fn item(&mut self, first: bool) -> Read<bool> {
        if self.take(b']') {
            return Ok(false);
        }
        if !first {
            self.expect(b',')?;
        }
        Ok(true)
    }

    /// The next value when it is a string, which `peek` says.
    pub(crate) fn string(&mut self) -> Read<Cow<'text, str>> {
        self.at += 1;
        self.string_body()
    }

    /// The next value when it is a number.
    pub(crate) fn num(&mut self) -> Read<f64> {
        self.peek();
        self.number()
    }

    pub(crate) fn value(&mut self) -> Read<Value> {
        self.nested(0)
    }

    fn nested(&mut self, depth: u32) -> Read<Value> {
        if depth > MAX_DEPTH {
            return Err(Syntax);
        }
        Ok(match self.peek() {
            b'"' => {
                self.at += 1;
                Value::String(self.string_body()?.into_owned())
            }
            b'{' => {
                self.at += 1;
                let mut map = Map::new();
                let mut first = true;
                while let Some(key) = self.key(first)? {
                    first = false;
                    let v = self.nested(depth + 1)?;
                    map.insert(key.into_owned(), v);
                }
                Value::Object(map)
            }
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                while self.item(list.is_empty())? {
                    list.push(self.nested(depth + 1)?);
                }
                Value::Array(list)
            }
            b't' => self.word("true", Value::Bool(true))?,
            b'f' => self.word("false", Value::Bool(false))?,
            b'n' => self.word("null", Value::Null)?,
            _ => number(self.number()?),
        })
    }

    fn word(&mut self, word: &str, value: Value) -> Read<Value> {
        if self.text.as_bytes()[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(Syntax)
        }
    }

    fn number(&mut self) -> Read<f64> {
        let bytes = self.text.as_bytes();
        let start = self.at;
        let mut i = start;
        let digits = |i: &mut usize| {
            let from = *i;
            while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
            }
            *i - from
        };
        if bytes.get(i) == Some(&b'-') {
            i += 1;
        }
        let whole = i;
        let n = digits(&mut i);
        if n == 0 || (n > 1 && bytes[whole] == b'0') {
            return Err(Syntax);
        }
        let mut plain = n <= 15;
        if bytes.get(i) == Some(&b'.') {
            i += 1;
            plain = false;
            if digits(&mut i) == 0 {
                return Err(Syntax);
            }
        }
        if matches!(bytes.get(i), Some(b'e' | b'E')) {
            i += 1;
            plain = false;
            if matches!(bytes.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            if digits(&mut i) == 0 {
                return Err(Syntax);
            }
        }
        self.at = i;
        if plain {
            let v = bytes[whole..i]
                .iter()
                .fold(0i64, |v, b| v * 10 + i64::from(b - b'0')) as f64;
            return Ok(if whole > start { -v } else { v });
        }
        self.text[start..i].parse().map_err(|_| Syntax)
    }

    /// The rest of a string, after its opening quote.
    fn string_body(&mut self) -> Read<Cow<'text, str>> {
        let bytes = self.text.as_bytes();
        let start = self.at;
        let mut i = start;
        loop {
            match bytes.get(i) {
                Some(b'"') => {
                    self.at = i + 1;
                    return Ok(Cow::Borrowed(&self.text[start..i]));
                }
                Some(b'\\') => break,
                Some(&b) if b >= 0x20 => i += 1,
                _ => return Err(Syntax),
            }
        }
        let mut out = String::from(&self.text[start..i]);
        let mut from = i;
        loop {
            match bytes.get(i) {
                Some(b'"') => {
                    out.push_str(&self.text[from..i]);
                    self.at = i + 1;
                    return Ok(Cow::Owned(out));
                }
                Some(b'\\') => {
                    out.push_str(&self.text[from..i]);
                    let c = *bytes.get(i + 1).ok_or(Syntax)?;
                    i += 2;
                    out.push(match c {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let high = hex4(bytes, i)?;
                            i += 4;
                            let mut code = high;
                            if (0xd800..0xdc00).contains(&high)
                                && bytes[i..].starts_with(b"\\u")
                                && let Ok(low) = hex4(bytes, i + 2)
                                && (0xdc00..0xe000).contains(&low)
                            {
                                code = 0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00);
                                i += 6;
                            }
                            // Half of a pair cannot be kept in a Rust string.
                            char::from_u32(code).unwrap_or('\u{fffd}')
                        }
                        _ => return Err(Syntax),
                    });
                    from = i;
                }
                Some(&b) if b >= 0x20 => i += 1,
                _ => return Err(Syntax),
            }
        }
    }
}

fn hex4(bytes: &[u8], at: usize) -> Read<u32> {
    let four = bytes.get(at..at + 4).ok_or(Syntax)?;
    four.iter().try_fold(0, |v, &b| {
        Ok(v * 16 + (b as char).to_digit(16).ok_or(Syntax)?)
    })
}

/// A number as a JSON value. Whole numbers are kept as integers, so that serde writes `30` and not `30.0`.
pub(crate) fn number(v: f64) -> Value {
    match whole(v) {
        Some(i) => Value::Number(i.into()),
        None => Number::from_f64(v).map_or(Value::Null, Value::Number),
    }
}

/// The number as an integer, when it is one and holds exactly.
pub(crate) fn whole(v: f64) -> Option<i64> {
    (v.fract() == 0.0 && v.abs() <= 9e15).then_some(v as i64)
}

/// Writes a number the way JavaScript does.
pub(crate) fn write_number(out: &mut String, v: f64) {
    use std::fmt::Write as _;

    if let Some(i) = whole(v) {
        let _ = write!(out, "{i}");
        return;
    }
    if !v.is_finite() {
        out.push_str("null");
        return;
    }
    // The shortest digits that read back, with a tie going to the even one, as in JavaScript. Only the layout differs.
    let mut buffer = zmij::Buffer::new();
    let text = buffer.format_finite(v.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let mut digits = [0u8; 40];
    let (mut len, mut point) = (0, None);
    for b in mantissa.bytes() {
        if b == b'.' {
            point = Some(len as i32);
        } else if len > 0 || b != b'0' {
            digits[len] = b;
            len += 1;
        } else if point.is_some() {
            // A zero between the point and the first digit.
            point = point.map(|p| p - 1);
        }
    }
    // Where the point goes, counted from the first digit.
    let n = point.unwrap_or(len as i32) + exponent;
    while len > 1 && digits[len - 1] == b'0' {
        len -= 1;
    }
    let digits = str::from_utf8(&digits[..len]).unwrap_or_default();
    let k = len as i32;
    if v < 0.0 {
        out.push('-');
    }
    if k <= n && n <= 21 {
        out.push_str(digits);
        out.extend(iter::repeat_n('0', (n - k) as usize));
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(iter::repeat_n('0', (-n) as usize));
        out.push_str(digits);
    } else {
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        let _ = write!(out, "e{:+}", n - 1);
    }
}

/// Writes a string with quotes, escaped the way JavaScript does.
pub(crate) fn write_string(out: &mut String, s: &str) {
    use std::fmt::Write as _;

    out.push('"');
    let mut from = 0;
    for (i, &b) in s.as_bytes().iter().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        out.push_str(&s[from..i]);
        from = i + 1;
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            8 => out.push_str("\\b"),
            12 => out.push_str("\\f"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            _ => {
                let _ = write!(out, "\\u{b:04x}");
            }
        }
    }
    out.push_str(&s[from..]);
    out.push('"');
}

pub(crate) fn write_value(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => write_number(out, n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => write_string(out, s),
        Value::Array(list) => {
            out.push('[');
            for (i, v) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, v);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, k);
                out.push(':');
                write_value(out, v);
            }
            out.push('}');
        }
    }
}
