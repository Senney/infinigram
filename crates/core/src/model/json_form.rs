//! Boxes, arrows and changes as JSON for serde, in the same form as the TypeScript app.

use std::sync::Arc;

use infinigram_draw::Pt;
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::codes::BoxCode;
use super::data::{Asset, BoxData, EdgeData, Id, Tree};
use super::fields::{FieldRef, Fields, Record};
use super::op::Op;
use super::patch::{BoxField, BoxPatch, EdgeField, EdgePatch};
use crate::json;

/// A number that is written without `.0` when it is whole.
struct Num(f64);

impl Serialize for Num {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match json::whole(self.0) {
            Some(i) => serializer.serialize_i64(i),
            None => serializer.serialize_f64(self.0),
        }
    }
}

struct Nums<'diagram>(&'diagram [f64]);

impl Serialize for Nums<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|&value| Num(value)))
    }
}

struct Points<'diagram>(&'diagram [Pt]);

impl Serialize for Points<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|&p| Point(p)))
    }
}

/// A point as files write it, `[x, y]`.
struct Point(Pt);

impl Serialize for Point {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq([Num(self.0.x), Num(self.0.y)])
    }
}

struct Field<'diagram>(FieldRef<'diagram>, &'diagram [Tree]);

impl Serialize for Field<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            FieldRef::Str(value) => serializer.serialize_str(value),
            FieldRef::Num(value) => Num(value).serialize(serializer),
            FieldRef::Nums(value) => Nums(value).serialize(serializer),
            FieldRef::Points(value) => Points(value).serialize(serializer),
            FieldRef::Json(value) => value.serialize(serializer),
            FieldRef::Kids => {
                let mut seq = serializer.serialize_seq(Some(self.1.len()))?;
                for kid in self.1 {
                    seq.serialize_element(kid)?;
                }
                seq.end()
            }
        }
    }
}

fn record<R: Record, S: Serializer>(
    of: &R,
    kids: &[Tree],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(None)?;
    for (key, value) in Fields::new(of) {
        map.serialize_entry(key, &Field(value, kids))?;
    }
    map.end()
}

impl Serialize for Tree {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        record(&self.data, &self.kids, serializer)
    }
}

impl Serialize for EdgeData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        record(self, &[], serializer)
    }
}

impl Serialize for Asset {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.odd {
            Some(value) => value.serialize(serializer),
            None => record(self, &[], serializer),
        }
    }
}

fn object(value: Value) -> Result<Map<String, Value>, String> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err("Expected an object.".into()),
    }
}

fn tree(value: Value, empty: &Id) -> Result<Tree, String> {
    let mut built = Tree {
        data: BoxData::blank(Arc::clone(empty)),
        kids: Vec::new(),
    };
    for (key, value) in object(value)? {
        if key != "kids" {
            built.data.read(&key, value);
            continue;
        }
        built.data.order.push(BoxCode::Kids);
        match value {
            Value::Array(list) => {
                built.kids = list
                    .into_iter()
                    .map(|value| tree(value, empty))
                    .collect::<Result<_, _>>()?;
            }
            Value::Null => built.kids = Vec::new(),
            _ => return Err("A box's kids have to be a list.".into()),
        }
    }
    built.data.defaults();
    Ok(built)
}

fn edge(value: Value) -> Result<EdgeData, String> {
    let mut edge = EdgeData::blank(Arc::from(""));
    for (key, value) in object(value)? {
        edge.read(&key, value);
    }
    Ok(edge)
}

fn box_patch(value: Value) -> Result<BoxPatch, String> {
    let map = if value.is_null() {
        Map::new()
    } else {
        object(value)?
    };
    Ok(BoxPatch(
        map.into_iter()
            .map(|(k, value)| BoxField::from_json(&k, value))
            .collect(),
    ))
}

fn edge_patch(value: Value) -> Result<EdgePatch, String> {
    Ok(EdgePatch(
        object(value)?
            .into_iter()
            .map(|(k, value)| EdgeField::from_json(&k, value))
            .collect(),
    ))
}

/// A patch writes what each field would be after it: null for one that goes.
impl Serialize for BoxPatch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for field in &self.0 {
            let key = field.key();
            match field {
                BoxField::Kind(value) => {
                    map.serialize_entry(key, &value.map(super::data::Kind::as_str))?;
                }
                BoxField::Name(value)
                | BoxField::Description(value)
                | BoxField::Code(value)
                | BoxField::Icon(value)
                | BoxField::Image(value) => map.serialize_entry(key, value)?,
                BoxField::X(value)
                | BoxField::Y(value)
                | BoxField::W(value)
                | BoxField::H(value)
                | BoxField::FontSize(value)
                | BoxField::StrokeWidth(value) => map.serialize_entry(key, &value.map(Num))?,
                BoxField::Shape(value) => {
                    map.serialize_entry(key, &value.map(super::data::Shape::as_str))?;
                }
                BoxField::Color(value) => {
                    map.serialize_entry(key, &value.map(super::data::Color::as_str))?;
                }
                BoxField::Points(value) => map.serialize_entry(key, &value.as_deref().map(Nums))?,
                BoxField::Other(_, value) => map.serialize_entry(key, value)?,
            }
        }
        map.end()
    }
}

impl Serialize for EdgePatch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for field in &self.0 {
            let key = field.key();
            match field {
                EdgeField::From(value) | EdgeField::To(value) => {
                    map.serialize_entry(key, &**value)?;
                }
                EdgeField::Label(value) => map.serialize_entry(key, value)?,
                EdgeField::Dash(value) => map.serialize_entry(key, &value.map(Num))?,
                EdgeField::Color(value) => {
                    map.serialize_entry(key, &value.map(super::data::Color::as_str))?;
                }
                EdgeField::Tail(value) | EdgeField::Head(value) => {
                    map.serialize_entry(key, &value.map(super::data::End::as_str))?;
                }
                EdgeField::Via(value) => map.serialize_entry(key, &value.as_deref().map(Points))?,
                EdgeField::Heads(value) => {
                    map.serialize_entry(key, &value.map(super::data::Heads::as_str))?;
                }
                EdgeField::Other(_, value) => map.serialize_entry(key, value)?,
            }
        }
        map.end()
    }
}

impl Serialize for Op {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match self {
            Self::Add {
                parent,
                index,
                tree,
            } => {
                map.serialize_entry("t", "add")?;
                map.serialize_entry("p", &**parent)?;
                if let Some(index) = index {
                    map.serialize_entry("i", index)?;
                }
                map.serialize_entry("n", tree)?;
            }
            Self::Delete { id } => {
                map.serialize_entry("t", "del")?;
                map.serialize_entry("id", &**id)?;
            }
            Self::Set { id, patch } => {
                map.serialize_entry("t", "set")?;
                map.serialize_entry("id", &**id)?;
                map.serialize_entry("v", patch)?;
            }
            Self::Move {
                id,
                parent,
                index,
                patch,
            } => {
                map.serialize_entry("t", "mv")?;
                map.serialize_entry("id", &**id)?;
                map.serialize_entry("p", &**parent)?;
                if let Some(index) = index {
                    map.serialize_entry("i", index)?;
                }
                map.serialize_entry("v", patch)?;
            }
            Self::AddEdge { edge, index } => {
                map.serialize_entry("t", "eadd")?;
                map.serialize_entry("e", edge)?;
                if let Some(index) = index {
                    map.serialize_entry("i", index)?;
                }
            }
            Self::DeleteEdge { id } => {
                map.serialize_entry("t", "edel")?;
                map.serialize_entry("id", &**id)?;
            }
            Self::SetEdge { id, patch } => {
                map.serialize_entry("t", "eset")?;
                map.serialize_entry("id", &**id)?;
                map.serialize_entry("v", patch)?;
            }
            Self::Asset { id, asset } => {
                map.serialize_entry("t", "asset")?;
                map.serialize_entry("id", &**id)?;
                if let Some(asset) = asset {
                    map.serialize_entry("v", asset)?;
                }
            }
        }
        map.end()
    }
}

fn op(value: Value) -> Result<Op, String> {
    let mut map = object(value)?;
    let kind = map.remove("t").unwrap_or(Value::Null);
    let mut take = |key: &str| map.remove(key).unwrap_or(Value::Null);
    let text = |value: Value| -> Result<Id, String> {
        match value {
            Value::String(s) => Ok(s.into()),
            other => Err(format!("Expected an id, not {other}")),
        }
    };
    let place = |value: Value| value.as_u64().map(|i| i as usize);
    Ok(match kind.as_str().unwrap_or_default() {
        "add" => Op::Add {
            parent: text(take("p"))?,
            index: place(take("i")),
            tree: Box::new(tree(take("n"), &Arc::from(""))?),
        },
        "del" => Op::Delete {
            id: text(take("id"))?,
        },
        "set" => Op::Set {
            id: text(take("id"))?,
            patch: box_patch(take("v"))?,
        },
        "mv" => Op::Move {
            id: text(take("id"))?,
            parent: text(take("p"))?,
            index: place(take("i")),
            patch: box_patch(take("v"))?,
        },
        "eadd" => Op::AddEdge {
            edge: Box::new(edge(take("e"))?),
            index: place(take("i")),
        },
        "edel" => Op::DeleteEdge {
            id: text(take("id"))?,
        },
        "eset" => Op::SetEdge {
            id: text(take("id"))?,
            patch: edge_patch(take("v"))?,
        },
        "asset" => Op::Asset {
            id: text(take("id"))?,
            asset: match take("v") {
                Value::Null => None,
                value => Some(Box::new(Asset::from_json(value))),
            },
        },
        other => return Err(format!("Unknown change {other}")),
    })
}

/// Implements `Deserialize` by reading a JSON value first, then taking it apart with the given function.
macro_rules! from_value {
    ($($type:ty: $read:expr;)+) => {
        $(
            impl<'de> Deserialize<'de> for $type {
                fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                    use serde::de::Error as _;

                    $read(Value::deserialize(deserializer)?).map_err(D::Error::custom)
                }
            }
        )+
    };
}

from_value! {
    Tree: |value| tree(value, &Arc::from(""));
    EdgeData: edge;
    Asset: |value| Ok::<_, String>(Asset::from_json(value));
    BoxPatch: box_patch;
    EdgePatch: edge_patch;
    Op: op;
}
