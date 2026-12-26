//! Turns outside files into icons: SVG, and Excalidraw libraries (.excalidrawlib).
//! Reading picture files is done elsewhere.
//!
//! An imported SVG may come from anywhere, so scripts, event handlers and everything that reaches outside the file
//! are taken out of it.

use std::error::Error;
use std::f64::consts::PI;
use std::fmt;

use roxmltree::{Document, Node, NodeType, ParsingOptions};
use serde_json::Value;

use crate::model::Asset;
use crate::{ask, json};

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// The most nodes an imported SVG can have.
const MAX_NODES: u32 = 1_000_000;
/// The most text that drawing one Excalidraw item can make.
const MAX_DRAWING: usize = 32 << 20;

/// An SVG made safe and given a size.
#[derive(Clone, Debug, PartialEq)]
pub struct CleanSvg {
    /// The picture, as a data URL.
    pub src: String,
    /// Height over width.
    pub ratio: f64,
}

/// A number as JavaScript writes it.
fn js_number(v: f64) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else {
        let mut out = String::new();
        json::write_number(&mut out, v);
        out
    }
}

/// `+v.toFixed(digits)`, for 2 or 3 digits: a value exactly between two goes away from zero.
pub(crate) fn to_fixed(v: f64, digits: usize) -> f64 {
    if !v.is_finite() {
        return v;
    }
    // Only multiples of this many parts can be exactly between two.
    let parts = f64::from(2u32 << digits);
    if (v * parts) % 2.0 != 0.0 && (v * parts).fract() == 0.0 {
        let p = 10f64.powi(digits as i32);
        return ((v.abs() * p + 0.5).floor() / p).copysign(v);
    }
    format!("{v:.digits$}").parse().unwrap_or(v)
}

/// `Math.hypot` of two numbers, summed as V8 does it, so that ties come out the same.
pub(crate) fn js_hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let max = a.max(b);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut lost) = (0.0f64, 0.0f64);
    for v in [a, b] {
        let n = v / max;
        let add = n * n - lost;
        let next = sum + add;
        lost = (next - sum) - add;
        sum = next;
    }
    sum.sqrt() * max
}

/// Like `encodeURIComponent`, after the start of a data URL.
fn data_svg(s: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(s.len() * 2 + 40);
    out.push_str("data:image/svg+xml;charset=utf-8,");
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

// ---------- SVG ----------

/// Why an SVG is not taken. The message is for the person.
#[derive(Debug)]
pub enum SvgError {
    /// Its entities would grow too large.
    Entities,
    /// It is not XML.
    Xml(roxmltree::Error),
    /// The outermost element is not a plain `svg`.
    NotSvg,
    /// It has no size that can be worked with.
    NoSize,
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("That SVG could not be read.")
    }
}

impl Error for SvgError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Xml(error) => Some(error),
            Self::Entities | Self::NotSvg | Self::NoSize => None,
        }
    }
}

/// Entities are expanded while reading, so long ones used often could fill the memory.
fn entities_too_big(text: &str) -> bool {
    if !text.contains("<!ENTITY") {
        return false;
    }
    let long = text.split("<!ENTITY").skip(1).any(|after| {
        let Some(open) = after.find(['"', '\'']) else {
            return false;
        };
        let quote = char::from(after.as_bytes()[open]);
        after[open + 1..].find(quote).is_none_or(|end| end > 200)
    });
    long || text.bytes().filter(|&b| b == b'&').count() > 500
}

/// Whether a style, or a value that can hold one, reaches nothing outside the file.
fn css_safe(value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    if [
        "\\",
        "@import",
        "image-set(",
        "image(",
        "src(",
        "javascript:",
        "expression(",
    ]
    .iter()
    .any(|bad| v.contains(bad))
    {
        return false;
    }
    v.split("url(").skip(1).all(|to| {
        let to = to.trim_start_matches(|c: char| ask::is_js_space(c) || c == '"' || c == '\'');
        link_safe(to)
            || [
                "data:font/",
                "data:application/font",
                "data:application/x-font",
            ]
            .iter()
            .any(|p| to.starts_with(p))
    })
}

/// A link may only point into the file itself, or hold a pixel picture.
fn link_safe(to: &str) -> bool {
    let to = ask::js_trim(to);
    to.starts_with('#')
        || ["png", "jpeg", "jpg", "gif", "webp", "bmp"]
            .iter()
            .any(|kind| {
                to.get(..11)
                    .is_some_and(|p| p.eq_ignore_ascii_case("data:image/"))
                    && to[11..]
                        .get(..kind.len())
                        .is_some_and(|k| k.eq_ignore_ascii_case(kind))
            })
}

fn kept_element(n: Node<'_, '_>) -> bool {
    let tag = n.tag_name();
    if !matches!(tag.namespace(), None | Some(SVG)) {
        return false;
    }
    let name = tag.name().to_ascii_lowercase();
    match name.as_str() {
        "script" | "foreignobject" | "handler" | "listener" | "iframe" | "embed" | "object"
        | "audio" | "video" => false,
        // An animation can set a link or a handler after all.
        "set" | "animate" | "animatetransform" | "animatemotion" | "animatecolor" => {
            let what = n
                .attribute("attributeName")
                .unwrap_or("")
                .to_ascii_lowercase();
            let what = ask::js_trim(&what);
            !(what.ends_with("href") || what.starts_with("on"))
        }
        "style" => {
            let text: String = n
                .children()
                .filter_map(|c| c.is_text().then(|| c.text())?)
                .collect();
            css_safe(&text)
        }
        _ => true,
    }
}

/// Where escaped text goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Within {
    /// The value of an attribute, between quotes.
    Quotes,
    /// The text of an element.
    Element,
}

fn escape(out: &mut String, s: &str, within: Within) {
    let quoted = within == Within::Quotes;
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quoted => out.push_str("&quot;"),
            '\t' if quoted => out.push_str("&#9;"),
            '\n' if quoted => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

fn attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape(out, value, Within::Quotes);
    out.push('"');
}

/// The attributes of an element that are safe to keep, under the names they are written with.
fn attributes<'doc>(n: Node<'doc, '_>) -> impl Iterator<Item = (String, &'doc str)> {
    n.attributes().filter_map(|a| {
        let (name, value) = (a.name(), a.value());
        let written = match a.namespace() {
            None => {
                let low = name.to_ascii_lowercase();
                if low.starts_with("on") || low == "xmlns" {
                    return None;
                }
                if (low == "href" || low == "src") && !link_safe(value) {
                    return None;
                }
                name.to_owned()
            }
            Some(XLINK) if name == "href" && link_safe(value) => "xlink:href".to_owned(),
            Some(XLINK) if name == "title" => "xlink:title".to_owned(),
            Some(XML) if name == "space" || name == "lang" => format!("xml:{name}"),
            _ => return None,
        };
        // A link was checked above, and may hold a picture.
        (written.ends_with("href") || css_safe(value)).then_some((written, value))
    })
}

/// Writes the tree without recursion, so that depth has no limit. `top` holds the attributes of the outermost.
fn write_svg(root: Node<'_, '_>, top: &[(String, String)]) -> String {
    enum Next<'doc, 'input> {
        Open(Node<'doc, 'input>),
        Close(&'doc str),
    }
    let linked = root
        .descendants()
        .any(|n| n.attributes().any(|a| a.namespace() == Some(XLINK)));
    let mut out = String::new();
    let mut stack = vec![Next::Open(root)];
    while let Some(next) = stack.pop() {
        let n = match next {
            Next::Close(name) => {
                out.push_str("</");
                out.push_str(name);
                out.push('>');
                continue;
            }
            Next::Open(n) => n,
        };
        if n.node_type() == NodeType::Text {
            escape(&mut out, n.text().unwrap_or(""), Within::Element);
            continue;
        }
        if !n.is_element() || (n != root && !kept_element(n)) {
            continue;
        }
        let name = n.tag_name().name();
        out.push('<');
        out.push_str(name);
        if n == root {
            attribute(&mut out, "xmlns", SVG);
            if linked {
                attribute(&mut out, "xmlns:xlink", XLINK);
            }
            for (k, v) in top {
                attribute(&mut out, k, v);
            }
        } else {
            for (k, v) in attributes(n) {
                attribute(&mut out, &k, v);
            }
        }
        if !n.has_children() {
            out.push_str("/>");
            continue;
        }
        out.push('>');
        stack.push(Next::Close(name));
        let style = name.eq_ignore_ascii_case("style");
        let from = stack.len();
        stack.extend(
            n.children()
                .filter(|c| !style || c.is_text())
                .map(Next::Open),
        );
        stack[from..].reverse();
    }
    out
}

/// The number at the start of `width` or `height`, when that is all there is apart from `px`. Else 0.
fn length(v: Option<&str>) -> f64 {
    let v = v.unwrap_or("");
    let v = v.strip_suffix("px").unwrap_or(v);
    if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return 0.0;
    }
    let second_point = v.match_indices('.').nth(1).map_or(v.len(), |(i, _)| i);
    v[..second_point].parse().unwrap_or(0.0)
}

/// A string as `Number()` reads it.
fn string_number(s: &str) -> f64 {
    let t = ask::js_trim(s);
    match t {
        "" => return 0.0,
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if t.get(..2).is_some_and(|p| p.eq_ignore_ascii_case(prefix)) {
            let digits = &t[2..];
            let value = digits.chars().try_fold(0.0, |v, c| {
                Some(v * f64::from(radix) + f64::from(c.to_digit(radix)?))
            });
            return value.filter(|_| !digits.is_empty()).unwrap_or(f64::NAN);
        }
    }
    if t.bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b))
    {
        t.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// Makes an SVG safe to keep as a picture, and gives it a size of 256 along its longer side.
///
/// # Errors
///
/// When the text is not an SVG that can be read and given a size.
pub fn clean_svg(text: &str) -> Result<CleanSvg, SvgError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if entities_too_big(text) {
        return Err(SvgError::Entities);
    }
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(text, options).map_err(SvgError::Xml)?;
    let root = doc.root_element();
    let tag = root.tag_name();
    let prefixed = text[root.range().start..]
        .get(1..)
        .is_none_or(|t| !t.starts_with("svg"));
    if tag.name() != "svg" || !matches!(tag.namespace(), None | Some(SVG)) || prefixed {
        return Err(SvgError::NotSvg);
    }
    let view: Vec<f64> = {
        let v = ask::js_trim(root.attribute("viewBox").unwrap_or(""));
        let mut parts = Vec::new();
        let mut rest = v;
        let sep = |c: char| ask::is_js_space(c) || c == ',';
        loop {
            let end = rest.find(sep).unwrap_or(rest.len());
            parts.push(string_number(&rest[..end]));
            if end == rest.len() || parts.len() > 3 {
                break;
            }
            rest = rest[end..].trim_start_matches(sep);
        }
        parts
    };
    // `a || b || 100`, where 0 and NaN count as nothing.
    let pick = |a: f64, b: Option<&f64>| {
        [Some(&a), b]
            .into_iter()
            .flatten()
            .copied()
            .find(|v| *v != 0.0 && !v.is_nan())
            .unwrap_or(100.0)
    };
    let w = pick(length(root.attribute("width")), view.get(2));
    let h = pick(length(root.attribute("height")), view.get(3));
    let k = 256.0 / w.max(h);
    let ratio = h / w;
    if !(ratio.is_finite() && (w * k).is_finite() && (h * k).is_finite()) {
        return Err(SvgError::NoSize);
    }
    let mut top: Vec<(String, String)> = attributes(root).map(|(k, v)| (k, v.to_owned())).collect();
    let mut put = |key: &str, value: String| match top.iter_mut().find(|(k, _)| k == key) {
        Some(found) => found.1 = value,
        None => top.push((key.to_owned(), value)),
    };
    if root.attribute("viewBox").is_none() {
        put("viewBox", format!("0 0 {} {}", js_number(w), js_number(h)));
    }
    put("width", js_number(w * k));
    put("height", js_number(h * k));
    Ok(CleanSvg {
        src: data_svg(&write_svg(root, &top)),
        ratio,
    })
}

// ---------- Excalidraw ----------

/// Why an Excalidraw library is not taken. The message is for the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LibraryError {
    /// The text is not such a library.
    NotALibrary,
    /// It draws too much.
    TooLarge,
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotALibrary => "That is not an Excalidraw library.",
            Self::TooLarge => "That library is too large.",
        })
    }
}

impl Error for LibraryError {}

/// A value as `Number()` reads it. A missing one is `NaN`.
fn number(v: Option<&Value>) -> f64 {
    match v {
        None | Some(Value::Object(_)) => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => string_number(s),
        Some(Value::Array(list)) => match list.as_slice() {
            [] => 0.0,
            [one] => string_number(&string(Some(one).filter(|v| !v.is_null()))),
            _ => f64::NAN,
        },
    }
}

/// `String(v ?? '')`.
fn string(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js_number(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Array(list)) => {
            let parts: Vec<String> = list.iter().map(|v| string(Some(v))).collect();
            parts.join(",")
        }
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn escaped(v: Option<&Value>) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    for c in string(v).chars() {
        if matches!(c, '&' | '<' | '>' | '"' | '\'') {
            let _ = write!(out, "&#{};", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

fn round(v: f64) -> f64 {
    // `Number(v) || 0`, then two decimals.
    if v.is_nan() { 0.0 } else { to_fixed(v, 2) }
}

/// Rounded, and written as JavaScript writes it.
fn rounded_text(v: f64) -> String {
    js_number(round(v))
}

/// `Math.min` and `Math.max`, which give `NaN` when either is.
fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}
fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// Draws the elements of one item. `None` when there is nothing to draw.
fn excalidraw_svg(elements: &[Value]) -> Result<Option<CleanSvg>, LibraryError> {
    use std::fmt::Write as _;

    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut out = String::new();
    for element in elements {
        if element.is_null() {
            return Err(LibraryError::NotALibrary);
        }
        let get = |key: &str| element.get(key);
        let num = |key: &str| number(element.get(key));
        if truthy(get("isDeleted")) {
            continue;
        }
        let points: Vec<[f64; 2]> = match get("points") {
            Some(v) if truthy(Some(v)) => v
                .as_array()
                .ok_or(LibraryError::NotALibrary)?
                .iter()
                .map(|p| {
                    let p = p.as_array().ok_or(LibraryError::NotALibrary)?;
                    Ok([num("x") + number(p.first()), num("y") + number(p.get(1))])
                })
                .collect::<Result<_, LibraryError>>()?,
            _ => Vec::new(),
        };
        let corners = [
            [num("x"), num("y")],
            [num("x") + num("width"), num("y") + num("height")],
        ];
        let stroke_width = if truthy(get("strokeWidth")) {
            num("strokeWidth")
        } else {
            1.0
        };
        let pad = stroke_width + 2.0;
        for &[x, y] in if points.is_empty() {
            &corners[..]
        } else {
            &points
        } {
            x0 = min(x0, x - pad);
            y0 = min(y0, y - pad);
            x1 = max(x1, x + pad);
            y1 = max(y1, y + pad);
        }
        let (x, y) = (round(num("x")), round(num("y")));
        let (w, h) = (round(num("width")), round(num("height")));
        let colour = |key: &str| {
            let v = get(key);
            if !truthy(v) || v.and_then(Value::as_str) == Some("transparent") {
                "none".to_owned()
            } else {
                escaped(v)
            }
        };
        let opacity = match get("opacity") {
            None | Some(Value::Null) => 100.0,
            v => number(v),
        };
        let dashes = match get("strokeStyle").and_then(Value::as_str) {
            Some("dashed") => " stroke-dasharray=\"8 6\"",
            Some("dotted") => " stroke-dasharray=\"2 5\"",
            _ => "",
        };
        let turn = if truthy(get("angle")) {
            format!(
                " transform=\"rotate({} {} {})\"",
                rounded_text((num("angle") * 180.0) / PI),
                rounded_text(num("x") + num("width") / 2.0),
                rounded_text(num("y") + num("height") / 2.0)
            )
        } else {
            String::new()
        };
        let stroke = colour("strokeColor");
        let width = rounded_text(stroke_width);
        let opacity = rounded_text(opacity / 100.0);
        // The look of the element, with this as its fill.
        let style = |fill: &str| {
            format!(
                "stroke=\"{stroke}\" stroke-width=\"{width}\" fill=\"{fill}\" opacity=\"{opacity}\" \
                 stroke-linecap=\"round\" stroke-linejoin=\"round\"{dashes}{turn}"
            )
        };
        let kind = get("type").and_then(Value::as_str);
        // The longest piece one element can add at a time is its look, so checking here bounds the whole.
        if out.len() > MAX_DRAWING {
            return Err(LibraryError::TooLarge);
        }
        match kind {
            Some("rectangle") => {
                let rx = if truthy(get("roundness")) {
                    rounded_text(min(w, h) * 0.12)
                } else {
                    "0".to_owned()
                };
                let _ = write!(
                    out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{rx}\" {}/>",
                    js_number(x),
                    js_number(y),
                    js_number(w),
                    js_number(h),
                    style(&colour("backgroundColor"))
                );
            }
            Some("ellipse") => {
                let _ = write!(
                    out,
                    "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" {}/>",
                    rounded_text(x + w / 2.0),
                    rounded_text(y + h / 2.0),
                    rounded_text(w / 2.0),
                    rounded_text(h / 2.0),
                    style(&colour("backgroundColor"))
                );
            }
            Some("diamond") => {
                let (mx, my) = (rounded_text(x + w / 2.0), rounded_text(y + h / 2.0));
                let _ = write!(
                    out,
                    "<path d=\"M{mx} {}L{} {my}L{mx} {}L{} {my}z\" {}/>",
                    js_number(y),
                    rounded_text(x + w),
                    rounded_text(y + h),
                    js_number(x),
                    style(&colour("backgroundColor"))
                );
            }
            _ if points.len() > 1 => {
                let (first, last) = (points[0], points[points.len() - 1]);
                let closed =
                    points.len() > 2 && js_hypot(first[0] - last[0], first[1] - last[1]) < 3.0;
                let path: Vec<String> = points
                    .iter()
                    .map(|p| format!("{} {}", rounded_text(p[0]), rounded_text(p[1])))
                    .collect();
                let fill = if closed {
                    colour("backgroundColor")
                } else {
                    "none".to_owned()
                };
                let _ = write!(
                    out,
                    "<path d=\"M{}{}\" {}/>",
                    path.join("L"),
                    if closed { "z" } else { "" },
                    style(&fill)
                );
                if kind == Some("arrow") {
                    let (a, b) = (points[points.len() - 2], last);
                    let t = (b[1] - a[1]).atan2(b[0] - a[0]);
                    let q = |s: f64| {
                        format!(
                            "{} {}",
                            rounded_text(b[0] - 12.0 * (t + s).cos()),
                            rounded_text(b[1] - 12.0 * (t + s).sin())
                        )
                    };
                    let _ = write!(
                        out,
                        "<path d=\"M{}L{} {}L{}\" {}/>",
                        q(0.45),
                        rounded_text(b[0]),
                        rounded_text(b[1]),
                        q(-0.45),
                        style("none")
                    );
                }
            }
            Some("text") => {
                let text = if truthy(get("text")) {
                    string(get("text"))
                } else {
                    String::new()
                };
                let centre = get("textAlign").and_then(Value::as_str) == Some("center");
                let size = match get("fontSize") {
                    None | Some(Value::Null) => 20.0,
                    v => number(v),
                };
                let left = rounded_text(x + if centre { w / 2.0 } else { 0.0 });
                let font = rounded_text(num("fontSize"));
                let anchor = if centre { "middle" } else { "start" };
                let fill = escaped(get("strokeColor"));
                for (i, line) in text.split('\n').enumerate() {
                    if out.len() > MAX_DRAWING {
                        return Err(LibraryError::TooLarge);
                    }
                    let _ = write!(
                        out,
                        "<text x=\"{left}\" y=\"{}\" font-size=\"{font}\" font-family=\"sans-serif\" \
                         text-anchor=\"{anchor}\" fill=\"{fill}\">{}</text>",
                        rounded_text(y + (i as f64 + 0.8) * size * 1.25),
                        escaped(Some(&Value::String(line.to_owned())))
                    );
                }
            }
            _ => {}
        }
    }
    if out.is_empty() {
        return Ok(None);
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let k = 256.0 / max(w, h);
    let svg = format!(
        "<svg xmlns=\"{SVG}\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\">{out}</svg>",
        rounded_text(x0),
        rounded_text(y0),
        rounded_text(w),
        rounded_text(h),
        rounded_text(w * k),
        rounded_text(h * k)
    );
    Ok(Some(CleanSvg {
        src: data_svg(&svg),
        ratio: h / w,
    }))
}

fn json_value(text: &str) -> Option<Value> {
    let mut p = json::Parser::new(text);
    let v = p.value().ok()?;
    p.end().ok()?;
    Some(v)
}

/// One item of a library, as found.
struct Item<'library> {
    name: Option<&'library Value>,
    elements: Option<&'library Value>,
}

/// The items of an Excalidraw library, each as a picture. Items with nothing to draw are left out.
///
/// # Errors
///
/// When the text is not an Excalidraw library, or draws too much.
pub fn excalidraw_icons(text: &str) -> Result<Vec<Asset>, LibraryError> {
    let library = json_value(text).ok_or(LibraryError::NotALibrary)?;
    let list = |key: &str| match library.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(list)) => Ok(Some(list)),
        Some(_) => Err(LibraryError::NotALibrary),
    };
    let items: Vec<Item<'_>> = match list("libraryItems")? {
        Some(items) => items
            .iter()
            .map(|item| Item {
                name: item.get("name"),
                elements: item.get("elements"),
            })
            .collect(),
        None => list("library")?
            .ok_or(LibraryError::NotALibrary)?
            .iter()
            .map(|elements| Item {
                name: None,
                elements: Some(elements),
            })
            .collect(),
    };
    let mut out = Vec::new();
    for (i, Item { name, elements }) in items.into_iter().enumerate() {
        let elements = elements
            .and_then(Value::as_array)
            .ok_or(LibraryError::NotALibrary)?;
        let name = if let Some(name) = name.filter(|v| truthy(Some(v))) {
            string(Some(name))
        } else {
            let words = elements
                .iter()
                .find(|e| e.get("type").and_then(Value::as_str) == Some("text"))
                .and_then(|e| e.get("text"))
                .filter(|t| !t.is_null());
            let first = match words {
                Some(t) => t
                    .as_str()
                    .ok_or(LibraryError::NotALibrary)?
                    .split('\n')
                    .next()
                    .unwrap_or(""),
                None => "",
            };
            if first.is_empty() {
                format!("Item {}", i + 1)
            } else {
                first.to_owned()
            }
        };
        if let Some(CleanSvg { src, ratio }) = excalidraw_svg(elements)? {
            out.push(Asset::new(name, src, Some(ratio)));
        }
    }
    Ok(out)
}
