//! Reads changes from JSON, with messages that a model can act on.

use serde_json::{Map, Value};

use super::refusal::{self, Refusal};
use super::{Edit, Side, Stop};

struct Fields<'a>(&'a Map<String, Value>);

impl Fields<'_> {
    fn text(&self, key: &str) -> Result<Option<String>, Refusal> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(Refusal::NotText(key.to_owned())),
        }
    }

    fn needed(&self, key: &str) -> Result<String, Refusal> {
        self.text(key)?
            .ok_or_else(|| Refusal::Missing(key.to_owned()))
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, Refusal> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(Refusal::NotTrueOrFalse(key.to_owned())),
        }
    }

    fn path(&self) -> Result<Option<Vec<Stop>>, Refusal> {
        match self.0.get("path") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(list)) => list.iter().map(stop).collect::<Result<_, _>>().map(Some),
            Some(_) => Err(Refusal::PathNotAList),
        }
    }
}

fn stop(v: &Value) -> Result<Stop, Refusal> {
    let map = v.as_object().ok_or(Refusal::BadPoint)?;
    let fields = Fields(map);
    if map.contains_key("beside") {
        let side = match map.get("side") {
            Some(Value::String(s)) => Side::parse(s),
            Some(other) => Side::Other(other.to_string()),
            None => Side::Other("undefined".to_owned()),
        };
        return Ok(Stop::Beside {
            beside: fields.needed("beside")?,
            side,
        });
    }
    let number = |key: &str| map.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN);
    Ok(Stop::At {
        x: number("x"),
        y: number("y"),
    })
}

pub(super) fn edit(map: &Map<String, Value>) -> Result<Edit, Refusal> {
    let f = Fields(map);
    Ok(match map.get("do").and_then(Value::as_str) {
        Some("add") => Edit::Add {
            into: f.needed("in")?,
            name: f.text("name")?.unwrap_or_default(),
            key: f.text("key")?,
            kind: f.text("type")?,
            description: f.text("description")?,
            code: f.text("code")?,
            color: f.text("color")?,
            icon: f.text("icon")?,
            near: f.text("near")?,
        },
        Some("set") => Edit::Set {
            target: f.needed("box")?,
            name: f.text("name")?,
            kind: f.text("type")?,
            description: f.text("description")?,
            code: f.text("code")?,
            color: f.text("color")?,
            icon: f.text("icon")?,
            given: map
                .iter()
                .filter(|(k, v)| {
                    !v.is_null()
                        && matches!(
                            k.as_str(),
                            "name" | "type" | "description" | "code" | "color" | "icon"
                        )
                })
                .map(|(k, _)| k.clone())
                .collect(),
        },
        Some("move") => Edit::Move {
            target: f.needed("box")?,
            into: f.needed("in")?,
            near: f.text("near")?,
        },
        Some("connect") => Edit::Connect {
            from: f.needed("from")?,
            to: f.needed("to")?,
            label: f.text("label")?,
            dashed: f.flag("dashed")?,
            tail: f.text("tail")?,
            head: f.text("head")?,
            path: f.path()?,
        },
        Some("set_arrow") => Edit::SetArrow {
            arrow: f.needed("arrow")?,
            label: f.text("label")?,
            dashed: f.flag("dashed")?,
            tail: f.text("tail")?,
            head: f.text("head")?,
            path: f.path()?,
        },
        Some("delete") => Edit::Delete {
            target: f.text("box")?,
            arrow: f.text("arrow")?,
        },
        Some("tidy") => Edit::Tidy {
            into: f.needed("in")?,
        },
        Some(other) => Edit::Unknown(other.to_owned()),
        None => Edit::Unknown(
            map.get("do")
                .map_or_else(|| "undefined".to_owned(), Value::to_string),
        ),
    })
}

/// Reads the list of changes as AI apps send it, with a message a model can act on when it does not fit.
pub fn parse_edits(v: &Value) -> Result<Vec<Edit>, String> {
    let list = v
        .as_array()
        .ok_or_else(|| Refusal::ChangesNotAList.to_string())?;
    list.iter()
        .enumerate()
        .map(|(i, v)| {
            let map = v
                .as_object()
                .ok_or_else(|| refusal::refused(i, "?", &Refusal::ChangeNotAnObject))?;
            edit(map).map_err(|why| {
                let action = map.get("do").and_then(Value::as_str).unwrap_or("?");
                refusal::refused(i, action, &why)
            })
        })
        .collect()
}
