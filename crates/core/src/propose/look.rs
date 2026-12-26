//! What the words of a model mean: types of box, colours, icons and arrow ends.

use super::refusal::Refusal;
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

pub(super) fn look_of(text: &str) -> Result<Look, Refusal> {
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
        .ok_or_else(|| Refusal::UnknownType(text.to_owned()))
}

pub(super) fn colour(c: &str) -> Result<Option<Color>, Refusal> {
    if c.is_empty() || c == "none" {
        return Ok(None);
    }
    match Color::parse(c) {
        Color::Other => {
            let all: Vec<&str> = COLORS.iter().map(|(c, _)| c.as_str()).collect();
            Err(Refusal::UnknownColour {
                given: c.to_owned(),
                known: all.join(", "),
            })
        }
        found => Ok(Some(found)),
    }
}

pub(super) fn icon_name(i: &str) -> Result<Option<String>, Refusal> {
    if !i.is_empty() && icons::get(i).is_none() {
        return Err(Refusal::UnknownIcon(i.to_owned()));
    }
    Ok((!i.is_empty()).then(|| i.to_owned()))
}

pub(super) fn arrow_end(e: &str) -> Result<End, Refusal> {
    match End::parse(e) {
        End::Other => {
            let all: Vec<&str> = End::ALL.iter().map(|e| e.as_str()).collect();
            Err(Refusal::UnknownEnd {
                given: e.to_owned(),
                known: all.join(", "),
            })
        }
        found => Ok(found),
    }
}
