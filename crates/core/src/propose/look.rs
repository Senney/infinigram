//! What the words of a model mean: types of box, colours, icons and arrow ends.

use super::refusal::Refusal;
use crate::library::{COLORS, Category, KINDS, LIBRARY};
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
    let wanted = ask::js_trim(text).to_lowercase();
    for (group, Category { rows, .. }) in LIBRARY.iter().enumerate() {
        for row in *rows {
            if row.label.to_lowercase() == wanted {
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
        .find(|listed| listed.kind.as_str() == wanted || listed.label.to_lowercase() == wanted)
        .map(|listed| listed.kind)
        .filter(|&k| suggestable(k))
        .map(|k| Look {
            kind: Some(k),
            ..Look::default()
        })
        .ok_or_else(|| Refusal::UnknownType(text.to_owned()))
}

pub(super) fn colour(text: &str) -> Result<Option<Color>, Refusal> {
    if text.is_empty() || text == "none" {
        return Ok(None);
    }
    match Color::parse(text) {
        Color::Other => {
            let all: Vec<&str> = COLORS.iter().map(|swatch| swatch.color.as_str()).collect();
            Err(Refusal::UnknownColour {
                given: text.to_owned(),
                known: all.join(", "),
            })
        }
        found => Ok(Some(found)),
    }
}

pub(super) fn icon_name(name: &str) -> Result<Option<String>, Refusal> {
    if !name.is_empty() && icons::get(name).is_none() {
        return Err(Refusal::UnknownIcon(name.to_owned()));
    }
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

pub(super) fn arrow_end(text: &str) -> Result<End, Refusal> {
    match End::parse(text) {
        End::Other => {
            let all: Vec<&str> = End::ALL.iter().map(|text| text.as_str()).collect();
            Err(Refusal::UnknownEnd {
                given: text.to_owned(),
                known: all.join(", "),
            })
        }
        found => Ok(found),
    }
}
