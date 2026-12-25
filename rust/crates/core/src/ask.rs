//! What a model can read: the diagram as text, one level at a time. Ported from `src/ask.ts`.

use std::collections::HashSet;

use crate::json;
use crate::kinds::kind_of;
use crate::library::is_leaf;
use crate::model::{BoxData, BoxId, Diagram, EdgeData, EdgeId, End, Heads, Kind, UNIT};
use crate::steer::behind;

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
pub(crate) fn kind_text(n: &BoxData) -> &str {
    match n.kind {
        Kind::Other => n.extra("kind").and_then(|v| v.as_str()).unwrap_or("other"),
        k => k.as_str(),
    }
}

/// The name people see for the type of a box.
pub(crate) fn type_label(n: &BoxData) -> &str {
    match n.kind {
        Kind::Other => kind_text(n),
        k => kind_of(k).label,
    }
}

/// The name of a box, or what to call one without.
pub fn label(d: &Diagram, n: BoxId) -> String {
    let n = &d[n];
    let name = flat(&n.name);
    if !name.is_empty() {
        name
    } else if n.kind == Kind::Ink {
        type_label(n).to_owned()
    } else {
        "Unnamed".to_owned()
    }
}

/// The name of a box and its id.
pub fn tag(d: &Diagram, n: BoxId) -> String {
    format!("{} #{}", label(d, n), d[n].id)
}

/// The names of the boxes from the outermost down to this one.
pub fn path_of(d: &Diagram, n: BoxId) -> String {
    let names: Vec<String> = d.path(n).into_iter().map(|p| label(d, p)).collect();
    names.join(" / ")
}

/// Finds the box a model means: "#id", a name, or the end of a path such as "Orders service / Checkout".
pub fn locate(d: &Diagram, reference: &str) -> Result<BoxId, String> {
    let want = js_trim(reference);
    if let Some(id) = want.strip_prefix('#') {
        return d.find(id).ok_or_else(|| {
            format!("There is no box {want}. Use find or outline to look up its id.")
        });
    }
    let low = want.to_lowercase();
    let slashed = format!("/ {low}");
    let mut found = Vec::new();
    for n in d.by_age() {
        let name = label(d, n).to_lowercase();
        let ends = low
            .strip_suffix(name.as_str())
            .is_some_and(|rest| rest.ends_with(" / "));
        if low == name
            || (ends && format!("/ {}", path_of(d, n).to_lowercase()).ends_with(&slashed))
        {
            found.push(n);
        }
    }
    match found.len() {
        1 => Ok(found[0]),
        0 => d.find(want).ok_or_else(|| {
            format!(
                "There is no box called \"{}\". Use find or outline to see what is there.",
                flat(want)
            )
        }),
        count => {
            let some: Vec<String> = found
                .iter()
                .take(8)
                .map(|&n| format!("  {} #{}", path_of(d, n), d[n].id))
                .collect();
            Err(format!(
                "{count} boxes are called \"{}\". Say which one by its id:\n{}",
                flat(want),
                some.join("\n")
            ))
        }
    }
}

/// Finds the arrow with this id, with or without `#`.
pub fn locate_arrow(d: &Diagram, reference: &str) -> Result<EdgeId, String> {
    let want = js_trim(reference);
    d.find_edge(want.strip_prefix('#').unwrap_or(want))
        .ok_or_else(|| {
            format!(
                "There is no arrow {}. Use read on one of its boxes to see arrow ids.",
                flat(reference)
            )
        })
}

/// What the file says an end of an arrow is. `None` when it says nothing.
pub(crate) fn end_text<'a>(e: &'a EdgeData, key: &str, end: Option<End>) -> Option<&'a str> {
    match end {
        Some(End::Other) | None => e.extra(key).and_then(|v| v.as_str()),
        Some(end) => Some(end.as_str()),
    }
}

/// One arrow in words. Empty while one of its ends is deleted.
pub fn arrow_line(d: &Diagram, e: EdgeId) -> String {
    let Some((a, b)) = d.ends(e) else {
        return String::new();
    };
    let edge = &d[e];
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
    let words = some(edge.label.as_deref())
        .map(|l| format!(" \"{}\"", flat(&l)))
        .unwrap_or_default();
    format!(
        "{} {} {}{words}{ends} (arrow #{})",
        tag(d, a),
        if both { "<->" } else { "->" },
        tag(d, b),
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

fn place(n: &BoxData) -> String {
    format!(
        " at x {}, y {}, size {} by {}",
        whole(n.x),
        whole(n.y),
        whole(n.w),
        whole(n.h)
    )
}

/// The points a line was given, and the boxes it passes behind.
fn path_line(d: &Diagram, e: EdgeId) -> String {
    let mut out = String::new();
    if let (Some(via), Some(top)) = (&d[e].via, d.edge_top(e)) {
        let points: Vec<String> = via
            .iter()
            .map(|&[x, y]| format!("({}, {})", whole(x), whole(y)))
            .collect();
        out = format!(", path in {}: {}", tag(d, top), points.join(" "));
    }
    let over = behind(d, e);
    if !over.is_empty() {
        let tags: Vec<String> = over.into_iter().map(|n| tag(d, n)).collect();
        out.push_str(", passes behind ");
        out.push_str(&tags.join(", "));
    }
    out
}

fn box_line(d: &Diagram, id: BoxId, open: bool) -> String {
    let n = &d[id];
    let mut out = format!("{} ({})", tag(d, id), type_label(n).to_lowercase());
    if !n.desc.is_empty() {
        out.push_str(": ");
        out.push_str(&flat(&n.desc));
    }
    if !n.code.is_empty() {
        out.push_str(" [has code]");
    }
    if !open && !n.kids().is_empty() {
        out.push_str(&format!(" [{} inside]", n.kids().len()));
    }
    out
}

fn arrows(d: &Diagram, list: &[EdgeId], paths: bool) -> Vec<String> {
    if list.is_empty() {
        return Vec::new();
    }
    let mut out = vec![String::new(), "Arrows:".to_owned()];
    for &e in list.iter().take(MAX_ARROWS) {
        let extra = if paths {
            path_line(d, e)
        } else {
            String::new()
        };
        out.push(format!("  {}{extra}", arrow_line(d, e)));
    }
    if list.len() > MAX_ARROWS {
        out.push(format!(
            "  … and {} more. Ask about a smaller box to see them.",
            list.len() - MAX_ARROWS
        ));
    }
    out
}

fn walk(d: &Diagram, n: BoxId, indent: &str, listed: &HashSet<BoxId>, lines: &mut Vec<String>) {
    // No deeper than the number of boxes listed, which is limited.
    for &k in d.kids(n) {
        if !listed.contains(&k) {
            continue;
        }
        let open = d.kids(k).iter().any(|q| listed.contains(q));
        lines.push(format!("{indent}{}", box_line(d, k, open)));
        walk(d, k, &format!("{indent}  "), listed, lines);
    }
}

/// The boxes inside a box, to a depth, and the arrows among them. The usual depth is 2.
pub fn outline(d: &Diagram, at: BoxId, depth: usize) -> String {
    let mut first = String::new();
    let path = d.path(at);
    for &p in &path[..path.len() - 1] {
        first.push_str(&label(d, p));
        first.push_str(" / ");
    }
    first.push_str(&box_line(d, at, true));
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
            for &k in d.kids(n) {
                if d[k].kind == Kind::Ink {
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
    walk(d, at, "  ", &listed, &mut lines);
    if d.kids(at).is_empty() {
        lines.push("  Nothing inside.".to_owned());
    }
    if left > 0 {
        lines.push(format!(
            "  … and {left} more. Ask for one of these boxes, or a smaller depth."
        ));
    }
    let seen = |p: BoxId| p != d.root() && p != at && listed.contains(&p);
    let within = |n: BoxId| d.ancestors(n).any(seen);
    let list: Vec<EdgeId> = d
        .edges()
        .iter()
        .copied()
        .filter(|&e| {
            d.ends(e).is_some_and(|(a, b)| {
                (at == d.root() && depth >= 1) || [a, b].iter().any(|&n| n == at || within(n))
            })
        })
        .collect();
    lines.extend(arrows(d, &list, false));
    lines.join("\n")
}

/// Everything about one box, the arrows that cross its wall, and those between the boxes in it.
pub fn read(d: &Diagram, id: BoxId) -> String {
    let n = &d[id];
    let mut lines = vec![
        format!("{} #{}", path_of(d, id), n.id),
        format!("Type: {}", type_label(n)),
    ];
    let color = match n.color {
        Some(c) if c != crate::model::Color::Other => Some(c.as_str()),
        _ => n.extra("color").and_then(|v| v.as_str()),
    };
    if let Some(color) = color.filter(|c| !c.is_empty()) {
        lines.push(format!("Colour: {color}"));
    }
    if !n.desc.is_empty() {
        lines.push(format!("Description: {}", n.desc));
    }
    if !n.code.is_empty() {
        lines.push("Code or notes:".to_owned());
        lines.push(n.code.clone());
    }
    if !n.kids().is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "Inside: (positions are from its top left corner, and it is {UNIT} wide and {} high)",
            whole(n.interior_h())
        ));
        for &k in n.kids().iter().take(MAX_BOXES) {
            lines.push(format!("  {}{}", box_line(d, k, false), place(&d[k])));
        }
    }
    let list: Vec<EdgeId> = d
        .edges()
        .iter()
        .copied()
        .filter(|&e| {
            d.ends(e).is_some_and(|(a, b)| {
                a == id || b == id || d.inside(a, id) != d.inside(b, id) || d.shared(a, b) == id
            })
        })
        .collect();
    lines.extend(arrows(d, &list, true));
    lines.join("\n")
}

/// Boxes whose name, description or code has the text in it. Names come first. An empty type means any type.
pub fn find(d: &Diagram, text: &str, kind: &str) -> String {
    let want = js_trim(text).to_lowercase();
    let kind = js_trim(kind).to_lowercase();
    let mut hits = Vec::new();
    for id in d.by_age() {
        let n = &d[id];
        if id == d.root() || n.kind == Kind::Ink {
            continue;
        }
        if !kind.is_empty() && kind_text(n) != kind && type_label(n).to_lowercase() != kind {
            continue;
        }
        let name = n.name.to_lowercase();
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
            || n.desc.to_lowercase().contains(&want)
            || n.code.to_lowercase().contains(&want)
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
            let n = &d[id];
            let mut line = format!(
                "{} #{} ({})",
                path_of(d, id),
                n.id,
                type_label(n).to_lowercase()
            );
            if !n.desc.is_empty() && !is_leaf(n.kind) {
                line.push_str(": ");
                line.push_str(&flat(&n.desc));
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
