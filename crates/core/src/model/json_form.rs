//! Boxes, arrows and changes as JSON for serde, in the same form as the TypeScript app.

use std::sync::Arc;

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use super::codes::BoxCode;
use super::data::{Asset, BoxData, EdgeData, Id, Pt, Tree};
use super::fields::{FieldRef, Fields, Record};
use super::op::Op;
use super::patch::{BoxField, BoxPatch, EdgeField, EdgePatch};
use crate::json;

/// A number that is written without `.0` when it is whole.
struct Num(f64);

impl Serialize for Num {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match json::whole(self.0) {
            Some(i) => s.serialize_i64(i),
            None => s.serialize_f64(self.0),
        }
    }
}

struct Nums<'a>(&'a [f64]);

impl Serialize for Nums<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(|&v| Num(v)))
    }
}

struct Points<'a>(&'a [Pt]);

impl Serialize for Points<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(|p| Nums(p)))
    }
}

struct Field<'a>(FieldRef<'a>, &'a [Tree]);

impl Serialize for Field<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            FieldRef::Str(v) => s.serialize_str(v),
            FieldRef::Num(v) => Num(v).serialize(s),
            FieldRef::Nums(v) => Nums(v).serialize(s),
            FieldRef::Points(v) => Points(v).serialize(s),
            FieldRef::Json(v) => v.serialize(s),
            FieldRef::Kids => {
                let mut seq = s.serialize_seq(Some(self.1.len()))?;
                for kid in self.1 {
                    seq.serialize_element(kid)?;
                }
                seq.end()
            }
        }
    }
}

fn record<R: Record, S: Serializer>(of: &R, kids: &[Tree], s: S) -> Result<S::Ok, S::Error> {
    let mut map = s.serialize_map(None)?;
    for (key, value) in Fields::new(of) {
        map.serialize_entry(key, &Field(value, kids))?;
    }
    map.end()
}

impl Serialize for Tree {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        record(&self.data, &self.kids, s)
    }
}

impl Serialize for EdgeData {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        record(self, &[], s)
    }
}

impl Serialize for Asset {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.odd {
            Some(v) => v.serialize(s),
            None => record(self, &[], s),
        }
    }
}

fn object(v: Value) -> Result<Map<String, Value>, String> {
    match v {
        Value::Object(map) => Ok(map),
        _ => Err("Expected an object.".into()),
    }
}

fn tree(v: Value, empty: &Id) -> Result<Tree, String> {
    let mut t = Tree {
        data: BoxData::blank(empty.clone()),
        kids: Vec::new(),
    };
    for (key, v) in object(v)? {
        if key != "kids" {
            t.data.read(&key, v);
            continue;
        }
        t.data.order.push(BoxCode::Kids);
        match v {
            Value::Array(list) => {
                t.kids = list
                    .into_iter()
                    .map(|v| tree(v, empty))
                    .collect::<Result<_, _>>()?;
            }
            Value::Null => t.kids = Vec::new(),
            _ => return Err("A box's kids have to be a list.".into()),
        }
    }
    t.data.defaults();
    Ok(t)
}

fn edge(v: Value) -> Result<EdgeData, String> {
    let mut e = EdgeData::blank(Arc::from(""));
    for (key, v) in object(v)? {
        e.read(&key, v);
    }
    Ok(e)
}

fn box_patch(v: Value) -> Result<BoxPatch, String> {
    let map = if v.is_null() { Map::new() } else { object(v)? };
    Ok(BoxPatch(
        map.into_iter()
            .map(|(k, v)| BoxField::from_json(&k, v))
            .collect(),
    ))
}

fn edge_patch(v: Value) -> Result<EdgePatch, String> {
    Ok(EdgePatch(
        object(v)?
            .into_iter()
            .map(|(k, v)| EdgeField::from_json(&k, v))
            .collect(),
    ))
}

/// A patch writes what each field would be after it: null for one that goes.
impl Serialize for BoxPatch {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for field in &self.0 {
            let key = field.key();
            match field {
                BoxField::Kind(v) => map.serialize_entry(key, &v.map(|v| v.as_str()))?,
                BoxField::Name(v)
                | BoxField::Desc(v)
                | BoxField::Code(v)
                | BoxField::Icon(v)
                | BoxField::Img(v) => map.serialize_entry(key, v)?,
                BoxField::X(v)
                | BoxField::Y(v)
                | BoxField::W(v)
                | BoxField::H(v)
                | BoxField::Fs(v)
                | BoxField::Sw(v) => map.serialize_entry(key, &v.map(Num))?,
                BoxField::Shape(v) => map.serialize_entry(key, &v.map(|v| v.as_str()))?,
                BoxField::Color(v) => map.serialize_entry(key, &v.map(|v| v.as_str()))?,
                BoxField::Pts(v) => map.serialize_entry(key, &v.as_deref().map(Nums))?,
                BoxField::Other(_, v) => map.serialize_entry(key, v)?,
            }
        }
        map.end()
    }
}

impl Serialize for EdgePatch {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for field in &self.0 {
            let key = field.key();
            match field {
                EdgeField::From(v) | EdgeField::To(v) => map.serialize_entry(key, &**v)?,
                EdgeField::Label(v) => map.serialize_entry(key, v)?,
                EdgeField::Dash(v) => map.serialize_entry(key, &v.map(Num))?,
                EdgeField::Color(v) => map.serialize_entry(key, &v.map(|v| v.as_str()))?,
                EdgeField::Tail(v) | EdgeField::Head(v) => {
                    map.serialize_entry(key, &v.map(|v| v.as_str()))?
                }
                EdgeField::Via(v) => map.serialize_entry(key, &v.as_deref().map(Points))?,
                EdgeField::Heads(v) => map.serialize_entry(key, &v.map(|v| v.as_str()))?,
                EdgeField::Other(_, v) => map.serialize_entry(key, v)?,
            }
        }
        map.end()
    }
}

impl Serialize for Op {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        match self {
            Op::Add { p, i, n } => {
                map.serialize_entry("t", "add")?;
                map.serialize_entry("p", &**p)?;
                if let Some(i) = i {
                    map.serialize_entry("i", i)?;
                }
                map.serialize_entry("n", n)?;
            }
            Op::Del { id } => {
                map.serialize_entry("t", "del")?;
                map.serialize_entry("id", &**id)?;
            }
            Op::Set { id, v } => {
                map.serialize_entry("t", "set")?;
                map.serialize_entry("id", &**id)?;
                map.serialize_entry("v", v)?;
            }
            Op::Mv { id, p, i, v } => {
                map.serialize_entry("t", "mv")?;
                map.serialize_entry("id", &**id)?;
                map.serialize_entry("p", &**p)?;
                if let Some(i) = i {
                    map.serialize_entry("i", i)?;
                }
                map.serialize_entry("v", v)?;
            }
            Op::Eadd { e, i } => {
                map.serialize_entry("t", "eadd")?;
                map.serialize_entry("e", e)?;
                if let Some(i) = i {
                    map.serialize_entry("i", i)?;
                }
            }
            Op::Edel { id } => {
                map.serialize_entry("t", "edel")?;
                map.serialize_entry("id", &**id)?;
            }
            Op::Eset { id, v } => {
                map.serialize_entry("t", "eset")?;
                map.serialize_entry("id", &**id)?;
                map.serialize_entry("v", v)?;
            }
            Op::Asset { id, v } => {
                map.serialize_entry("t", "asset")?;
                map.serialize_entry("id", &**id)?;
                if let Some(v) = v {
                    map.serialize_entry("v", v)?;
                }
            }
        }
        map.end()
    }
}

fn op(v: Value) -> Result<Op, String> {
    let mut map = object(v)?;
    let t = map.remove("t").unwrap_or(Value::Null);
    let mut take = |key: &str| map.remove(key).unwrap_or(Value::Null);
    let text = |v: Value| -> Result<Id, String> {
        match v {
            Value::String(s) => Ok(s.into()),
            other => Err(format!("Expected an id, not {other}")),
        }
    };
    let place = |v: Value| v.as_u64().map(|i| i as usize);
    Ok(match t.as_str().unwrap_or_default() {
        "add" => Op::Add {
            p: text(take("p"))?,
            i: place(take("i")),
            n: Box::new(tree(take("n"), &Arc::from(""))?),
        },
        "del" => Op::Del {
            id: text(take("id"))?,
        },
        "set" => Op::Set {
            id: text(take("id"))?,
            v: box_patch(take("v"))?,
        },
        "mv" => Op::Mv {
            id: text(take("id"))?,
            p: text(take("p"))?,
            i: place(take("i")),
            v: box_patch(take("v"))?,
        },
        "eadd" => Op::Eadd {
            e: Box::new(edge(take("e"))?),
            i: place(take("i")),
        },
        "edel" => Op::Edel {
            id: text(take("id"))?,
        },
        "eset" => Op::Eset {
            id: text(take("id"))?,
            v: edge_patch(take("v"))?,
        },
        "asset" => Op::Asset {
            id: text(take("id"))?,
            v: match take("v") {
                Value::Null => None,
                v => Some(Box::new(Asset::from_json(v))),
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
                fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                    use serde::de::Error as _;

                    $read(Value::deserialize(d)?).map_err(D::Error::custom)
                }
            }
        )+
    };
}

from_value! {
    Tree: |v| tree(v, &Arc::from(""));
    EdgeData: edge;
    Asset: |v| Ok::<_, String>(Asset::from_json(v));
    BoxPatch: box_patch;
    EdgePatch: edge_patch;
    Op: op;
}
