//! Reads changes from JSON, with messages that a model can act on.

use serde_json::{Map, Value};

use super::refusal::{self, Refusal};
use super::{Edit, Side, Stop};

struct Fields<'json>(&'json Map<String, Value>);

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

fn stop(value: &Value) -> Result<Stop, Refusal> {
    let map = value.as_object().ok_or(Refusal::BadPoint)?;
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
    let fields = Fields(map);
    Ok(match map.get("do").and_then(Value::as_str) {
        Some("add") => Edit::Add {
            into: fields.needed("in")?,
            name: fields.text("name")?.unwrap_or_default(),
            key: fields.text("key")?,
            kind: fields.text("type")?,
            description: fields.text("description")?,
            code: fields.text("code")?,
            color: fields.text("color")?,
            icon: fields.text("icon")?,
            near: fields.text("near")?,
        },
        Some("set") => Edit::Set {
            target: fields.needed("box")?,
            name: fields.text("name")?,
            kind: fields.text("type")?,
            description: fields.text("description")?,
            code: fields.text("code")?,
            color: fields.text("color")?,
            icon: fields.text("icon")?,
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
            target: fields.needed("box")?,
            into: fields.needed("in")?,
            near: fields.text("near")?,
        },
        Some("connect") => Edit::Connect {
            from: fields.needed("from")?,
            to: fields.needed("to")?,
            label: fields.text("label")?,
            dashed: fields.flag("dashed")?,
            tail: fields.text("tail")?,
            head: fields.text("head")?,
            path: fields.path()?,
        },
        Some("set_arrow") => Edit::SetArrow {
            arrow: fields.needed("arrow")?,
            label: fields.text("label")?,
            dashed: fields.flag("dashed")?,
            tail: fields.text("tail")?,
            head: fields.text("head")?,
            path: fields.path()?,
        },
        Some("delete") => Edit::Delete {
            target: fields.text("box")?,
            arrow: fields.text("arrow")?,
        },
        Some("tidy") => Edit::Tidy {
            into: fields.needed("in")?,
        },
        Some(other) => Edit::Unknown(other.to_owned()),
        None => Edit::Unknown(
            map.get("do")
                .map_or_else(|| "undefined".to_owned(), Value::to_string),
        ),
    })
}

/// Reads the list of changes as AI apps send it, with a message a model can act on when it does not fit.
///
/// # Errors
///
/// When `v` is not a list, or one of the changes in it cannot be read.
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
