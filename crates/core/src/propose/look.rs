//! What the words of a model mean: types of box, colours, icons and arrow ends.

use crate::library::{COLORS, KINDS, LIBRARY};
use crate::model::{Color, End, Kind, Shape};
use crate::{ask, icons};

#[derive(Default)]
pub(super) struct Look {
    pub(super) kind: Option<Kind>,
    pub(super) icon: Option<&'static str>,
    pub(super) shape: Option<Shape>,
    pub(super) color: Option<Color>,
    pub(super) ratio: Option<f64>,
}

pub(super) fn suggestable(kind: Kind) -> bool {
    !matches!(kind, Kind::Text | Kind::Ink)
}

pub(super) fn look_of(text: &str) -> Result<Look, String> {
    let t = ask::js_trim(text).to_lowercase();
    for (group, (_, rows)) in LIBRARY.iter().enumerate() {
        for row in *rows {
            if row.label.to_lowercase() == t {
                return Ok(Look {
                    kind: Some(row.kind),
                    // Basic shapes are placed without their icon.
                    icon: (group != 0).then_some(row.icon),
                    shape: row.shape,
                    color: row.color,
                    ratio: row.ratio,
                });
            }
        }
    }
    KINDS
        .iter()
        .find(|(k, name)| k.as_str() == t || name.to_lowercase() == t)
        .map(|&(k, _)| k)
        .filter(|&k| suggestable(k))
        .map(|k| Look {
            kind: Some(k),
            ..Look::default()
        })
        .ok_or_else(|| format!("\"{text}\" is not a type of box. The tool lists them."))
}

pub(super) fn colour(c: &str) -> Result<Option<Color>, String> {
    if c.is_empty() || c == "none" {
        return Ok(None);
    }
    match Color::parse(c) {
        Color::Other => {
            let all: Vec<&str> = COLORS.iter().map(|(c, _)| c.as_str()).collect();
            Err(format!(
                "\"{c}\" is not a colour. Use {} or none.",
                all.join(", ")
            ))
        }
        found => Ok(Some(found)),
    }
}

pub(super) fn icon_name(i: &str) -> Result<Option<String>, String> {
    if !i.is_empty() && icons::get(i).is_none() {
        return Err(format!(
            "There is no icon \"{i}\". Icons are named as in Lucide, such as \"shield-check\"."
        ));
    }
    Ok((!i.is_empty()).then(|| i.to_owned()))
}

pub(super) fn arrow_end(e: &str) -> Result<End, String> {
    match End::parse(e) {
        End::Other => {
            let all: Vec<&str> = End::ALL.iter().map(|e| e.as_str()).collect();
            Err(format!(
                "\"{e}\" is not an arrow end. Use {}.",
                all.join(", ")
            ))
        }
        found => Ok(found),
    }
}
