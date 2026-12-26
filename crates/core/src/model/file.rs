//! Reading and writing diagram files (`.izd`).

use std::mem;
use std::sync::Arc;

use super::codes::BoxCode;
use super::data::{Asset, Assets, BoxData, EdgeData, Id, Tree};
use super::diagram::{BoxId, Builder, Diagram};
use super::fields::{FieldRef, Fields, Record};
use super::op::LoadError;
use crate::json::{self, Parser, Read, Syntax};

/// A box being read.
struct Open {
    n: BoxId,
    /// No key has been read yet.
    first: bool,
    /// Set while reading its boxes, and true before the first.
    items: Option<bool>,
}

struct Root {
    n: BoxId,
    /// `kids` is a list, which the outermost box has to have.
    listed: bool,
}

/// Reads a box and all in it, after its `{`. Without recursion, so there is no limit to depth.
fn read_boxes(p: &mut Parser, b: &mut Builder, empty: &Id, odd: &mut bool) -> Read<Root> {
    let root = b.add(BoxData::blank(empty.clone()), None);
    let mut listed = false;
    let mut stack = vec![Open {
        n: root,
        first: true,
        items: None,
    }];
    while let Some(top) = stack.last_mut() {
        let n = top.n;
        if let Some(first) = top.items {
            if !p.item(first)? {
                top.items = None;
                continue;
            }
            top.items = Some(false);
            if p.peek() == b'{' {
                p.open();
                let kid = b.add(BoxData::blank(empty.clone()), Some(n));
                stack.push(Open {
                    n: kid,
                    first: true,
                    items: None,
                });
            } else {
                p.value()?;
                *odd = true;
            }
            continue;
        }
        let Some(key) = p.key(top.first)? else {
            stack.pop();
            continue;
        };
        top.first = false;
        if key != "kids" {
            // Strings and numbers are most of a file, and go straight in.
            match p.peek() {
                b'"' => {
                    let s = p.string()?;
                    b.node(n).data.read_str(&key, s);
                }
                b'-' | b'0'..=b'9' => {
                    let v = p.num()?;
                    b.node(n).data.read_num(&key, v);
                }
                _ => {
                    let v = p.value()?;
                    b.node(n).data.read(&key, v);
                }
            }
            continue;
        }
        let node = b.node(n);
        node.data.order.push(BoxCode::Kids);
        node.kids.clear();
        let list = p.peek() == b'[';
        if n == root {
            listed = list;
        }
        if list {
            p.open();
            top.items = Some(true);
        } else {
            // Anything empty becomes an empty list. Other things make this no diagram.
            let v = p.value()?;
            let empty = v.is_null() || v == false || v == "" || v.as_f64() == Some(0.0);
            *odd |= !empty;
        }
    }
    Ok(Root { n: root, listed })
}

fn read_edge(p: &mut Parser, empty: &Id) -> Read<EdgeData> {
    let mut e = EdgeData::blank(empty.clone());
    let mut first = true;
    while let Some(key) = p.key(first)? {
        first = false;
        let v = p.value()?;
        e.read(&key, v);
    }
    Ok(e)
}

struct File {
    boxes: Builder,
    root: Option<Root>,
    edges: Vec<EdgeData>,
    assets: Assets,
    /// Something is where it cannot be.
    odd_boxes: bool,
    odd_edges: bool,
}

fn read(text: &str) -> Result<File, Syntax> {
    let mut p = Parser::new(text);
    // A box takes a hundred characters or more.
    let mut file = File {
        boxes: Builder::with_capacity(text.len() / 110),
        root: None,
        edges: Vec::new(),
        assets: Assets::default(),
        odd_boxes: false,
        odd_edges: false,
    };
    if p.peek() != b'{' {
        p.value()?;
        p.end()?;
        return Ok(file);
    }
    p.open();
    let empty: Id = Arc::from("");
    let mut first = true;
    while let Some(key) = p.key(first)? {
        first = false;
        match &*key {
            "root" => {
                file.boxes = Builder::new();
                file.odd_boxes = false;
                file.root = if p.peek() == b'{' {
                    p.open();
                    Some(read_boxes(
                        &mut p,
                        &mut file.boxes,
                        &empty,
                        &mut file.odd_boxes,
                    )?)
                } else {
                    p.value()?;
                    None
                };
            }
            "edges" => {
                file.edges.clear();
                file.odd_edges = false;
                if p.peek() == b'[' {
                    p.open();
                    let mut first = true;
                    while p.item(first)? {
                        first = false;
                        if p.peek() == b'{' {
                            p.open();
                            file.edges.push(read_edge(&mut p, &empty)?);
                        } else {
                            file.odd_edges |= p.value()?.is_null();
                        }
                    }
                } else {
                    file.odd_edges = !p.value()?.is_null();
                }
            }
            "assets" => {
                file.assets = Assets::default();
                if p.peek() == b'{' {
                    p.open();
                    let mut first = true;
                    while let Some(id) = p.key(first)? {
                        first = false;
                        let v = p.value()?;
                        file.assets.insert(id.into_owned(), Asset::from_json(v));
                    }
                } else {
                    p.value()?;
                }
            }
            _ => {
                p.value()?;
            }
        }
    }
    p.end()?;
    Ok(file)
}

fn write_key(out: &mut String, key: &str, first: &mut bool) {
    if !mem::take(first) {
        out.push(',');
    }
    json::write_string(out, key);
    out.push(':');
}

fn write_field(out: &mut String, value: FieldRef) {
    match value {
        FieldRef::Str(s) => json::write_string(out, s),
        FieldRef::Num(v) => json::write_number(out, v),
        FieldRef::Json(v) => json::write_value(out, v),
        FieldRef::Nums(list) => {
            out.push('[');
            for (i, &v) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json::write_number(out, v);
            }
            out.push(']');
        }
        FieldRef::Points(list) => {
            out.push('[');
            for (i, &[x, y]) in list.iter().enumerate() {
                out.push_str(if i > 0 { ",[" } else { "[" });
                json::write_number(out, x);
                out.push(',');
                json::write_number(out, y);
                out.push(']');
            }
            out.push(']');
        }
        FieldRef::Kids => out.push_str("[]"),
    }
}

/// Writes a box and all in it, without recursion. `kid` gives the box at a place in another.
fn write_boxes<'a, K: Copy>(
    out: &mut String,
    root: K,
    data: impl Fn(K) -> &'a BoxData,
    kid: impl Fn(K, usize) -> Option<K>,
) {
    struct Writing<'a, K> {
        of: K,
        fields: Fields<'a, BoxData>,
        /// Next box to write, while writing them.
        next: Option<usize>,
        first: bool,
    }
    let open = |of: K| Writing {
        of,
        fields: Fields::new(data(of)),
        next: None,
        first: true,
    };
    out.push('{');
    let mut stack = vec![open(root)];
    while let Some(top) = stack.last_mut() {
        if let Some(i) = top.next {
            if let Some(kid) = kid(top.of, i) {
                top.next = Some(i + 1);
                out.push_str(if i > 0 { ",{" } else { "{" });
                stack.push(open(kid));
            } else {
                out.push(']');
                top.next = None;
            }
            continue;
        }
        match top.fields.next() {
            Some((key, value)) => {
                write_key(out, key, &mut top.first);
                if matches!(value, FieldRef::Kids) {
                    out.push('[');
                    top.next = Some(0);
                } else {
                    write_field(out, value);
                }
            }
            None => {
                out.push('}');
                stack.pop();
            }
        }
    }
}

fn write_record<R: Record>(out: &mut String, of: &R) {
    out.push('{');
    let mut first = true;
    for (key, value) in Fields::new(of) {
        write_key(out, key, &mut first);
        write_field(out, value);
    }
    out.push('}');
}

fn write_assets(out: &mut String, assets: &Assets) {
    for (i, (id, asset)) in assets.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json::write_string(out, id);
        out.push(':');
        match &asset.odd {
            Some(v) => json::write_value(out, v),
            None => write_record(out, asset),
        }
    }
}

/// Boxes, arrows and pictures copied out of a diagram, as they go over the clipboard.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    /// The copied boxes, with all that is in them.
    pub boxes: Vec<Tree>,
    /// The arrows that go with them.
    pub edges: Vec<EdgeData>,
    /// The pictures that the boxes use.
    pub assets: Assets,
}

impl Clip {
    /// The key that tells a copy from other text.
    pub const KEY: &'static str = "zoomDiagramClip";

    /// The text for the clipboard, as the TypeScript app writes it.
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\"{}\":{{\"boxes\":[", Clip::KEY);
        for (i, tree) in self.boxes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_boxes(&mut out, tree, |t| &t.data, |t, i| t.kids.get(i));
        }
        out.push_str("],\"edges\":[");
        for (i, edge) in self.edges.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_record(&mut out, edge);
        }
        out.push_str("],\"assets\":{");
        write_assets(&mut out, &self.assets);
        out.push_str("}}}");
        out
    }

    /// Reads a copy from the clipboard. The boxes have to be there.
    pub fn from_json(text: &str) -> Result<Clip, LoadError> {
        let ClipParts {
            mut boxes,
            roots,
            edges,
            assets,
        } = read_clip(text).map_err(|Syntax| LoadError::Json)?;
        let roots = roots.ok_or(LoadError::NotADiagram)?;
        // They are checked as a diagram is, under an outermost box that is then left behind.
        let empty: Id = Arc::from("");
        let holder = boxes.add(BoxData::blank(empty), None);
        for n in roots {
            boxes.adopt(holder, n);
        }
        let d = boxes.finish(holder, Vec::new(), Assets::default())?;
        Ok(Clip {
            boxes: d.kids(d.root()).iter().map(|&n| d.tree(n)).collect(),
            edges,
            assets,
        })
    }
}

/// What was found in the text of a copy, not yet checked.
struct ClipParts {
    boxes: Builder,
    /// The outermost of the copied boxes. `None` when the text has no usable list of them.
    roots: Option<Vec<BoxId>>,
    edges: Vec<EdgeData>,
    assets: Assets,
}

fn read_clip(text: &str) -> Result<ClipParts, Syntax> {
    let mut p = Parser::new(text);
    let mut builder = Builder::new();
    let (mut roots, mut edges, mut assets) = (None, Vec::new(), Assets::default());
    let empty: Id = Arc::from("");
    let mut odd = false;
    if p.peek() != b'{' {
        p.value()?;
        p.end()?;
        return Ok(ClipParts {
            boxes: builder,
            roots,
            edges,
            assets,
        });
    }
    p.open();
    let mut first = true;
    while let Some(key) = p.key(first)? {
        first = false;
        if key != Clip::KEY || p.peek() != b'{' {
            p.value()?;
            continue;
        }
        p.open();
        let mut first = true;
        while let Some(key) = p.key(first)? {
            first = false;
            match &*key {
                "boxes" if p.peek() == b'[' => {
                    p.open();
                    let list: &mut Vec<BoxId> = roots.insert(Vec::new());
                    let mut first = true;
                    while p.item(first)? {
                        first = false;
                        if p.peek() == b'{' {
                            p.open();
                            list.push(read_boxes(&mut p, &mut builder, &empty, &mut odd)?.n);
                        } else {
                            p.value()?;
                            odd = true;
                        }
                    }
                }
                "edges" if p.peek() == b'[' => {
                    p.open();
                    let mut first = true;
                    while p.item(first)? {
                        first = false;
                        if p.peek() == b'{' {
                            p.open();
                            edges.push(read_edge(&mut p, &empty)?);
                        } else {
                            p.value()?;
                            odd = true;
                        }
                    }
                }
                "assets" if p.peek() == b'{' => {
                    p.open();
                    let mut first = true;
                    while let Some(id) = p.key(first)? {
                        first = false;
                        let v = p.value()?;
                        assets.insert(id.into_owned(), Asset::from_json(v));
                    }
                }
                _ => {
                    p.value()?;
                }
            }
        }
    }
    p.end()?;
    if odd {
        roots = None;
    }
    Ok(ClipParts {
        boxes: builder,
        roots,
        edges,
        assets,
    })
}

impl Diagram {
    /// Reads a diagram file.
    pub fn from_json(text: &str) -> Result<Diagram, LoadError> {
        let file = read(text).map_err(|Syntax| LoadError::Json)?;
        let Some(root) = file.root.filter(|r| r.listed) else {
            return Err(LoadError::NotADiagram);
        };
        let d = file.boxes.finish(root.n, file.edges, file.assets)?;
        if file.odd_boxes || file.odd_edges {
            return Err(LoadError::NotADiagram);
        }
        Ok(d)
    }

    /// The diagram as a file: the same text the TypeScript app saves.
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(self.len() * 160 + 256);
        out.push_str("{\"version\":3,\"root\":");
        write_boxes(
            &mut out,
            self.root(),
            |n| &self[n].data,
            |n, i| self.kids(n).get(i).copied(),
        );
        out.push_str(",\"edges\":[");
        for (i, &e) in self.edges().iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_record(&mut out, &self[e].data);
        }
        out.push_str("],\"assets\":{");
        write_assets(&mut out, self.assets());
        out.push_str("}}");
        out
    }
}
