//! What a model can read: the diagram as text, one level at a time.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;

use infinigram_draw::Pt;

use crate::model::{BoxData, BoxId, Diagram, EdgeData, EdgeId, End, Heads, Kind, UNIT};
use crate::{json, steer};

const MAX_BOXES: usize = 400;
const MAX_ARROWS: usize = 200;

/// White space as JavaScript counts it, in `\s` and `trim`.
pub(crate) fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// The characters that `.` does not match in JavaScript.
pub(crate) fn is_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// The first `max` UTF-16 units. A character cut in half becomes the replacement character, which counts as one.
pub(crate) fn clip(s: &str, max: usize) -> String {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units + c.len_utf16() > max {
            let mut out = s[..i].to_owned();
            if units < max {
                out.push('\u{fffd}');
            }
            return out;
        }
        units += c.len_utf16();
    }
    s.to_owned()
}

/// On one line, and not too long.
pub(crate) fn flat(t: &str) -> String {
    const MAX: usize = 160;
    let mut s = String::new();
    let mut units = 0;
    for word in t.split(is_js_space).filter(|w| !w.is_empty()) {
        if !s.is_empty() {
            s.push(' ');
            units += 1;
        }
        s.push_str(word);
        units += word.encode_utf16().count();
        if units > MAX {
            let mut out = clip(&s, MAX - 1);
            out.push('…');
            return out;
        }
    }
    s
}

/// The type of a box as the file says it, also one this version does not know.
pub(crate) fn kind_text(data: &BoxData) -> &str {
    match data.kind {
        Kind::Other => data
            .extra("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("other"),
        k => k.as_str(),
    }
}

/// The name people see for the type of a box.
pub(crate) fn type_label(data: &BoxData) -> &str {
    match data.kind {
        Kind::Other => kind_text(data),
        k => k.definition().label,
    }
}

/// The name of a box, or what to call one without.
pub fn label(diagram: &Diagram, id: BoxId) -> String {
    let data = &diagram[id];
    let name = flat(&data.name);
    if !name.is_empty() {
        name
    } else if data.kind == Kind::Ink {
        type_label(data).to_owned()
    } else {
        "Unnamed".to_owned()
    }
}

/// The name of a box and its id.
pub fn tag(diagram: &Diagram, id: BoxId) -> String {
    format!("{} #{}", label(diagram, id), diagram[id].id)
}

/// The names of the boxes from the outermost down to this one.
pub fn path_of(diagram: &Diagram, id: BoxId) -> String {
    let names: Vec<String> = diagram
        .path(id)
        .into_iter()
        .map(|p| label(diagram, p))
        .collect();
    names.join(" / ")
}

/// Why a box or an arrow was not found. The message says what a model can do about it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LocateError {
    /// No box has this id, which is written with its `#`.
    NoBoxId(String),
    /// No box has this name.
    NoBoxName(String),
    /// Several boxes have the name.
    Ambiguous {
        /// How many.
        count: usize,
        /// The name.
        name: String,
        /// A line for each of the first of them, with its path and id.
        some: Vec<String>,
    },
    /// No arrow has this id.
    NoArrow(String),
}

impl fmt::Display for LocateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBoxId(id) => write!(
                f,
                "There is no box {id}. Use find or outline to look up its id."
            ),
            Self::NoBoxName(name) => write!(
                f,
                "There is no box called \"{name}\". Use find or outline to see what is there."
            ),
            Self::Ambiguous { count, name, some } => write!(
                f,
                "{count} boxes are called \"{name}\". Say which one by its id:\n{}",
                some.join("\n")
            ),
            Self::NoArrow(id) => write!(
                f,
                "There is no arrow {id}. Use read on one of its boxes to see arrow ids."
            ),
        }
    }
}

impl Error for LocateError {}

/// Finds the box a model means: "#id", a name, or the end of a path such as "Orders service / Checkout".
///
/// # Errors
///
/// When there is no such box, or more than one has that name.
pub fn locate(diagram: &Diagram, reference: &str) -> Result<BoxId, LocateError> {
    let want = js_trim(reference);
    if let Some(id) = want.strip_prefix('#') {
        return diagram
            .find(id)
            .ok_or_else(|| LocateError::NoBoxId(want.to_owned()));
    }
    let low = want.to_lowercase();
    let slashed = format!("/ {low}");
    let mut found = Vec::new();
    for id in diagram.by_age() {
        let name = label(diagram, id).to_lowercase();
        let ends = low
            .strip_suffix(name.as_str())
            .is_some_and(|rest| rest.ends_with(" / "));
        if low == name
            || (ends && format!("/ {}", path_of(diagram, id).to_lowercase()).ends_with(&slashed))
        {
            found.push(id);
        }
    }
    match found.len() {
        1 => Ok(found[0]),
        0 => diagram
            .find(want)
            .ok_or_else(|| LocateError::NoBoxName(flat(want))),
        count => {
            let some: Vec<String> = found
                .iter()
                .take(8)
                .map(|&id| format!("  {} #{}", path_of(diagram, id), diagram[id].id))
                .collect();
            Err(LocateError::Ambiguous {
                count,
                name: flat(want),
                some,
            })
        }
    }
}

/// Finds the arrow with this id, with or without `#`.
///
/// # Errors
///
/// When there is no arrow with this id.
pub fn locate_arrow(diagram: &Diagram, reference: &str) -> Result<EdgeId, LocateError> {
    let want = js_trim(reference);
    diagram
        .find_edge(want.strip_prefix('#').unwrap_or(want))
        .ok_or_else(|| LocateError::NoArrow(flat(reference)))
}

/// What the file says an end of an arrow is. `None` when it says nothing.
pub(crate) fn end_text<'a>(edge: &'a EdgeData, key: &str, end: Option<End>) -> Option<&'a str> {
    match end {
        Some(End::Other) | None => edge.extra(key).and_then(|v| v.as_str()),
        Some(end) => Some(end.as_str()),
    }
}

/// One arrow in words. Empty while one of its ends is deleted.
pub fn arrow_line(diagram: &Diagram, id: EdgeId) -> String {
    let Some((a, b)) = diagram.ends(id) else {
        return String::new();
    };
    let edge = &diagram[id];
    let some = |s: Option<&'_ str>| s.filter(|s| !s.is_empty()).map(str::to_owned);
    let tail = end_text(edge, "tail", edge.tail);
    let head = end_text(edge, "head", edge.head);
    let both = edge.heads == Some(Heads::Both) || some(tail).is_some_and(|t| t != "none");
    let ends = if some(tail).is_some() || some(head).is_some() {
        format!(
            " {{{} to {}}}",
            tail.unwrap_or("none"),
            head.unwrap_or("arrow")
        )
    } else {
        String::new()
    };
    let words = some(edge.label.as_deref()).map_or_default(|l| format!(" \"{}\"", flat(&l)));
    format!(
        "{} {} {}{words}{ends} (arrow #{})",
        tag(diagram, a),
        if both { "<->" } else { "->" },
        tag(diagram, b),
        edge.id
    )
}

/// To one decimal, with halves going up.
fn whole(v: f64) -> String {
    let v = v * 10.0;
    let down = v.floor();
    let rounded = if v - down >= 0.5 { down + 1.0 } else { down };
    let mut out = String::new();
    json::write_number(&mut out, rounded / 10.0);
    out
}

fn place(data: &BoxData) -> String {
    format!(
        " at x {}, y {}, size {} by {}",
        whole(data.x),
        whole(data.y),
        whole(data.w),
        whole(data.h)
    )
}

/// The points a line was given, and the boxes it passes behind.
fn path_line(diagram: &Diagram, edge: EdgeId) -> String {
    let mut out = String::new();
    if let (Some(via), Some(top)) = (&diagram[edge].via, diagram.edge_top(edge)) {
        let points: Vec<String> = via
            .iter()
            .map(|&Pt { x, y }| format!("({}, {})", whole(x), whole(y)))
            .collect();
        out = format!(", path in {}: {}", tag(diagram, top), points.join(" "));
    }
    let over = steer::behind(diagram, edge);
    if !over.is_empty() {
        let tags: Vec<String> = over.into_iter().map(|id| tag(diagram, id)).collect();
        out.push_str(", passes behind ");
        out.push_str(&tags.join(", "));
    }
    out
}

/// Whether the boxes inside a box are listed after its line, or the line says how many there are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Inside {
    Listed,
    Counted,
}

/// Whether the line of an arrow says where it goes.
#[derive(Clone, Copy)]
enum Paths {
    Told,
    Left,
}

fn box_line(diagram: &Diagram, id: BoxId, inside: Inside) -> String {
    use std::fmt::Write as _;

    let data = &diagram[id];
    let mut out = format!("{} ({})", tag(diagram, id), type_label(data).to_lowercase());
    if !data.description.is_empty() {
        out.push_str(": ");
        out.push_str(&flat(&data.description));
    }
    if !data.code.is_empty() {
        out.push_str(" [has code]");
    }
    if inside == Inside::Counted && !data.kids().is_empty() {
        // Writing into a `String` cannot fail.
        let _ = write!(out, " [{} inside]", data.kids().len());
    }
    out
}

fn arrows(diagram: &Diagram, list: &[EdgeId], paths: Paths) -> Vec<String> {
    if list.is_empty() {
        return Vec::new();
    }
    let mut out = vec![String::new(), "Arrows:".to_owned()];
    for &edge in list.iter().take(MAX_ARROWS) {
        let extra = match paths {
            Paths::Told => path_line(diagram, edge),
            Paths::Left => String::new(),
        };
        out.push(format!("  {}{extra}", arrow_line(diagram, edge)));
    }
    if list.len() > MAX_ARROWS {
        out.push(format!(
            "  … and {} more. Ask about a smaller box to see them.",
            list.len() - MAX_ARROWS
        ));
    }
    out
}

fn walk(
    diagram: &Diagram,
    id: BoxId,
    indent: &str,
    listed: &HashSet<BoxId>,
    lines: &mut Vec<String>,
) {
    // No deeper than the number of boxes listed, which is limited.
    for &k in diagram.kids(id) {
        if !listed.contains(&k) {
            continue;
        }
        let inside = if diagram.kids(k).iter().any(|q| listed.contains(q)) {
            Inside::Listed
        } else {
            Inside::Counted
        };
        lines.push(format!("{indent}{}", box_line(diagram, k, inside)));
        walk(diagram, k, &format!("{indent}  "), listed, lines);
    }
}

/// The boxes inside a box, to a depth, and the arrows among them. The usual depth is 2.
pub fn outline(diagram: &Diagram, at: BoxId, depth: usize) -> String {
    let mut first = String::new();
    let path = diagram.path(at);
    for &p in &path[..path.len() - 1] {
        first.push_str(&label(diagram, p));
        first.push_str(" / ");
    }
    first.push_str(&box_line(diagram, at, Inside::Listed));
    let mut lines = vec![first];
    let mut left = 0;
    // Level by level, so that a big first branch does not hide the ones beside it.
    let mut level = vec![at];
    let mut listed = HashSet::new();
    for _ in 0..depth {
        if level.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for &n in &level {
            for &k in diagram.kids(n) {
                if diagram[k].kind == Kind::Ink {
                    continue;
                }
                if listed.len() >= MAX_BOXES {
                    left += 1;
                } else {
                    listed.insert(k);
                    next.push(k);
                }
            }
        }
        level = next;
    }
    walk(diagram, at, "  ", &listed, &mut lines);
    if diagram.kids(at).is_empty() {
        lines.push("  Nothing inside.".to_owned());
    }
    if left > 0 {
        lines.push(format!(
            "  … and {left} more. Ask for one of these boxes, or a smaller depth."
        ));
    }
    let seen = |p: BoxId| p != diagram.root() && p != at && listed.contains(&p);
    let within = |n: BoxId| diagram.ancestors(n).any(seen);
    let list: Vec<EdgeId> = diagram
        .edges()
        .iter()
        .copied()
        .filter(|&edge| {
            diagram.ends(edge).is_some_and(|(a, b)| {
                (at == diagram.root() && depth >= 1) || [a, b].iter().any(|&n| n == at || within(n))
            })
        })
        .collect();
    lines.extend(arrows(diagram, &list, Paths::Left));
    lines.join("\n")
}

/// Everything about one box, the arrows that cross its wall, and those between the boxes in it.
pub fn read(diagram: &Diagram, id: BoxId) -> String {
    let data = &diagram[id];
    let mut lines = vec![
        format!("{} #{}", path_of(diagram, id), data.id),
        format!("Type: {}", type_label(data)),
    ];
    let color = match data.color {
        Some(c) if c != crate::model::Color::Other => Some(c.as_str()),
        _ => data.extra("color").and_then(|v| v.as_str()),
    };
    if let Some(color) = color.filter(|c| !c.is_empty()) {
        lines.push(format!("Colour: {color}"));
    }
    if !data.description.is_empty() {
        lines.push(format!("Description: {}", data.description));
    }
    if !data.code.is_empty() {
        lines.push("Code or notes:".to_owned());
        lines.push(data.code.clone());
    }
    if !data.kids().is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "Inside: (positions are from its top left corner, and it is {UNIT} wide and {} high)",
            whole(data.interior_h())
        ));
        for &k in data.kids().iter().take(MAX_BOXES) {
            lines.push(format!(
                "  {}{}",
                box_line(diagram, k, Inside::Counted),
                place(&diagram[k])
            ));
        }
    }
    let list: Vec<EdgeId> = diagram
        .edges()
        .iter()
        .copied()
        .filter(|&edge| {
            diagram.ends(edge).is_some_and(|(a, b)| {
                a == id
                    || b == id
                    || diagram.inside(a, id) != diagram.inside(b, id)
                    || diagram.shared(a, b) == id
            })
        })
        .collect();
    lines.extend(arrows(diagram, &list, Paths::Told));
    lines.join("\n")
}

/// Boxes whose name, description or code has the text in it. Names come first. An empty type means any type.
pub fn find(diagram: &Diagram, text: &str, kind: Option<&str>) -> String {
    let want = js_trim(text).to_lowercase();
    // A type of only spaces asks for any, as none does.
    let kind = kind
        .map(|kind| js_trim(kind).to_lowercase())
        .filter(|kind| !kind.is_empty());
    let mut hits = Vec::new();
    for id in diagram.by_age() {
        let data = &diagram[id];
        if id == diagram.root() || data.kind == Kind::Ink {
            continue;
        }
        if let Some(kind) = &kind
            && kind_text(data) != kind.as_str()
            && type_label(data).to_lowercase() != *kind
        {
            continue;
        }
        let name = data.name.to_lowercase();
        let score = if name == want {
            0
        } else if name.starts_with(&want) {
            1
        } else if name.contains(&want) {
            2
        } else {
            3
        };
        if score < 3
            || data.description.to_lowercase().contains(&want)
            || data.code.to_lowercase().contains(&want)
        {
            hits.push((score, id));
        }
    }
    if hits.is_empty() {
        return "Nothing found.".to_owned();
    }
    hits.sort_by_key(|h| h.0);
    let mut out: Vec<String> = hits
        .iter()
        .take(50)
        .map(|&(_, id)| {
            let data = &diagram[id];
            let mut line = format!(
                "{} #{} ({})",
                path_of(diagram, id),
                data.id,
                type_label(data).to_lowercase()
            );
            if !data.description.is_empty() && !data.kind.is_leaf() {
                line.push_str(": ");
                line.push_str(&flat(&data.description));
            }
            line
        })
        .collect();
    if hits.len() > 50 {
        out.push(format!(
            "… and {} more. Search for something narrower.",
            hits.len() - 50
        ));
    }
    out.join("\n")
}
