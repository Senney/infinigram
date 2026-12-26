//! Reading and writing diagram files (`.izd`).

use std::mem;
use std::sync::Arc;

use infinigram_draw::Pt;

use super::codes::BoxCode;
use super::data::{Asset, Assets, BoxData, EdgeData, Id, Tree};
use super::diagram::{BoxId, Builder, Diagram};
use super::fields::{FieldRef, Fields, Record};
use super::op::LoadError;
use crate::json::{self, Parser, Read, Syntax};

/// A box being read.
struct Open {
    box_id: BoxId,
    /// No key has been read yet.
    first: bool,
    /// Set while reading its boxes, and true before the first.
    items: Option<bool>,
}

struct Root {
    box_id: BoxId,
    /// `kids` is a list, which the outermost box has to have.
    listed: bool,
}

/// Reads a box and all in it, after its `{`. Without recursion, so there is no limit to depth.
fn read_boxes(
    parser: &mut Parser<'_>,
    builder: &mut Builder,
    empty: &Id,
    odd: &mut bool,
) -> Read<Root> {
    let root = builder.add(BoxData::blank(Arc::clone(empty)), None);
    let mut listed = false;
    let mut stack = vec![Open {
        box_id: root,
        first: true,
        items: None,
    }];
    while let Some(top) = stack.last_mut() {
        let box_id = top.box_id;
        if let Some(first) = top.items {
            if !parser.item(first)? {
                top.items = None;
                continue;
            }
            top.items = Some(false);
            if parser.peek() == b'{' {
                parser.open();
                let kid = builder.add(BoxData::blank(Arc::clone(empty)), Some(box_id));
                stack.push(Open {
                    box_id: kid,
                    first: true,
                    items: None,
                });
            } else {
                parser.value()?;
                *odd = true;
            }
            continue;
        }
        let Some(key) = parser.key(top.first)? else {
            stack.pop();
            continue;
        };
        top.first = false;
        if key != "kids" {
            // Strings and numbers are most of a file, and go straight in.
            match parser.peek() {
                b'"' => {
                    let s = parser.string()?;
                    builder.node(box_id).data.read_str(&key, s);
                }
                b'-' | b'0'..=b'9' => {
                    let value = parser.num()?;
                    builder.node(box_id).data.read_num(&key, value);
                }
                _ => {
                    let value = parser.value()?;
                    builder.node(box_id).data.read(&key, value);
                }
            }
            continue;
        }
        let node = builder.node(box_id);
        node.data.order.push(BoxCode::Kids);
        node.kids.clear();
        let list = parser.peek() == b'[';
        if box_id == root {
            listed = list;
        }
        if list {
            parser.open();
            top.items = Some(true);
        } else {
            // Anything empty becomes an empty list. Other things make this no diagram.
            let value = parser.value()?;
            let empty =
                value.is_null() || value == false || value == "" || value.as_f64() == Some(0.0);
            *odd |= !empty;
        }
    }
    Ok(Root {
        box_id: root,
        listed,
    })
}

fn read_edge(parser: &mut Parser<'_>, empty: &Id) -> Read<EdgeData> {
    let mut edge = EdgeData::blank(Arc::clone(empty));
    let mut first = true;
    while let Some(key) = parser.key(first)? {
        first = false;
        let value = parser.value()?;
        edge.read(&key, value);
    }
    Ok(edge)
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
    let mut parser = Parser::new(text);
    // A box takes a hundred characters or more.
    let mut file = File {
        boxes: Builder::with_capacity(text.len() / 110),
        root: None,
        edges: Vec::new(),
        assets: Assets::default(),
        odd_boxes: false,
        odd_edges: false,
    };
    if parser.peek() != b'{' {
        parser.value()?;
        parser.end()?;
        return Ok(file);
    }
    parser.open();
    let empty: Id = Arc::from("");
    let mut first = true;
    while let Some(key) = parser.key(first)? {
        first = false;
        match &*key {
            "root" => {
                file.boxes = Builder::new();
                file.odd_boxes = false;
                file.root = if parser.peek() == b'{' {
                    parser.open();
                    Some(read_boxes(
                        &mut parser,
                        &mut file.boxes,
                        &empty,
                        &mut file.odd_boxes,
                    )?)
                } else {
                    parser.value()?;
                    None
                };
            }
            "edges" => {
                file.edges.clear();
                file.odd_edges = false;
                if parser.peek() == b'[' {
                    parser.open();
                    let mut first = true;
                    while parser.item(first)? {
                        first = false;
                        if parser.peek() == b'{' {
                            parser.open();
                            file.edges.push(read_edge(&mut parser, &empty)?);
                        } else {
                            file.odd_edges |= parser.value()?.is_null();
                        }
                    }
                } else {
                    file.odd_edges = !parser.value()?.is_null();
                }
            }
            "assets" => {
                file.assets = Assets::default();
                if parser.peek() == b'{' {
                    parser.open();
                    let mut first = true;
                    while let Some(id) = parser.key(first)? {
                        first = false;
                        let value = parser.value()?;
                        file.assets.insert(id.into_owned(), Asset::from_json(value));
                    }
                } else {
                    parser.value()?;
                }
            }
            _ => {
                parser.value()?;
            }
        }
    }
    parser.end()?;
    Ok(file)
}

fn write_key(out: &mut String, key: &str, first: &mut bool) {
    if !mem::take(first) {
        out.push(',');
    }
    json::write_string(out, key);
    out.push(':');
}

fn write_field(out: &mut String, value: FieldRef<'_>) {
    match value {
        FieldRef::Str(s) => json::write_string(out, s),
        FieldRef::Num(value) => json::write_number(out, value),
        FieldRef::Json(value) => json::write_value(out, value),
        FieldRef::Nums(list) => {
            out.push('[');
            for (i, &value) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json::write_number(out, value);
            }
            out.push(']');
        }
        FieldRef::Points(list) => {
            out.push('[');
            for (i, &Pt { x, y }) in list.iter().enumerate() {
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
fn write_boxes<'diagram, K: Copy>(
    out: &mut String,
    root: K,
    data: impl Fn(K) -> &'diagram BoxData,
    kid: impl Fn(K, usize) -> Option<K>,
) {
    struct Writing<'diagram, K> {
        of: K,
        fields: Fields<'diagram, BoxData>,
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
        if let Some((key, value)) = top.fields.next() {
            write_key(out, key, &mut top.first);
            if matches!(value, FieldRef::Kids) {
                out.push('[');
                top.next = Some(0);
            } else {
                write_field(out, value);
            }
        } else {
            out.push('}');
            stack.pop();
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
            Some(value) => json::write_value(out, value),
            None => write_record(out, asset),
        }
    }
}

/// Boxes, arrows and pictures copied out of a diagram, as they go over the clipboard.
#[derive(Clone, Debug, Default, PartialEq)]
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
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\"{}\":{{\"boxes\":[", Self::KEY);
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
    ///
    /// # Errors
    ///
    /// [`LoadError::Json`] when the text is not JSON, and otherwise why it is not a copy of boxes.
    pub fn from_json(text: &str) -> Result<Self, LoadError> {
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
        for box_id in roots {
            boxes.adopt(holder, box_id);
        }
        let diagram = boxes.finish(holder, Vec::new(), Assets::default())?;
        Ok(Self {
            boxes: diagram
                .kids(diagram.root())
                .iter()
                .map(|&box_id| diagram.tree(box_id))
                .collect(),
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
    let mut parser = Parser::new(text);
    let mut builder = Builder::new();
    let (mut roots, mut edges, mut assets) = (None, Vec::new(), Assets::default());
    let empty: Id = Arc::from("");
    let mut odd = false;
    if parser.peek() != b'{' {
        parser.value()?;
        parser.end()?;
        return Ok(ClipParts {
            boxes: builder,
            roots,
            edges,
            assets,
        });
    }
    parser.open();
    let mut first = true;
    while let Some(key) = parser.key(first)? {
        first = false;
        if key != Clip::KEY || parser.peek() != b'{' {
            parser.value()?;
            continue;
        }
        parser.open();
        let mut first = true;
        while let Some(key) = parser.key(first)? {
            first = false;
            match &*key {
                "boxes" if parser.peek() == b'[' => {
                    parser.open();
                    let list: &mut Vec<BoxId> = roots.insert(Vec::new());
                    let mut first = true;
                    while parser.item(first)? {
                        first = false;
                        if parser.peek() == b'{' {
                            parser.open();
                            list.push(
                                read_boxes(&mut parser, &mut builder, &empty, &mut odd)?.box_id,
                            );
                        } else {
                            parser.value()?;
                            odd = true;
                        }
                    }
                }
                "edges" if parser.peek() == b'[' => {
                    parser.open();
                    let mut first = true;
                    while parser.item(first)? {
                        first = false;
                        if parser.peek() == b'{' {
                            parser.open();
                            edges.push(read_edge(&mut parser, &empty)?);
                        } else {
                            parser.value()?;
                            odd = true;
                        }
                    }
                }
                "assets" if parser.peek() == b'{' => {
                    parser.open();
                    let mut first = true;
                    while let Some(id) = parser.key(first)? {
                        first = false;
                        let value = parser.value()?;
                        assets.insert(id.into_owned(), Asset::from_json(value));
                    }
                }
                _ => {
                    parser.value()?;
                }
            }
        }
    }
    parser.end()?;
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
    ///
    /// # Errors
    ///
    /// [`LoadError::Json`] when the text is not JSON, and otherwise why it is not a diagram.
    pub fn from_json(text: &str) -> Result<Self, LoadError> {
        let file = read(text).map_err(|Syntax| LoadError::Json)?;
        let Some(root) = file.root.filter(|r| r.listed) else {
            return Err(LoadError::NotADiagram);
        };
        let diagram = file.boxes.finish(root.box_id, file.edges, file.assets)?;
        if file.odd_boxes || file.odd_edges {
            return Err(LoadError::NotADiagram);
        }
        Ok(diagram)
    }

    /// The diagram as a file: the same text the TypeScript app saves.
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(self.len() * 160 + 256);
        out.push_str("{\"version\":3,\"root\":");
        write_boxes(
            &mut out,
            self.root(),
            |box_id| &self[box_id].data,
            |box_id, i| self.kids(box_id).get(i).copied(),
        );
        out.push_str(",\"edges\":[");
        for (i, &edge) in self.edges().iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_record(&mut out, &self[edge].data);
        }
        out.push_str("],\"assets\":{");
        write_assets(&mut out, self.assets());
        out.push_str("}}");
        out
    }
}
