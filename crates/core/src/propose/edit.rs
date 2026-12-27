//! What a model asks for.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::parse;
use super::refusal::Refusal;

/// A side of a box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    /// Over it.
    Above,
    /// Under it.
    Below,
    /// To its left.
    Left,
    /// To its right.
    Right,
    /// Something else, which is refused when the change is worked out.
    Other(String),
}

impl Side {
    pub(super) fn parse(text: &str) -> Self {
        match text {
            "above" => Self::Above,
            "below" => Self::Below,
            "left" => Self::Left,
            "right" => Self::Right,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// A place that a line has to pass.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// A position in the box that holds both ends of the line. Either is `NaN` when it was not given.
    At {
        /// From the left.
        x: f64,
        /// From the top.
        y: f64,
    },
    /// A side of some box in there.
    Beside {
        /// The box, as a model names it.
        beside: String,
        /// Which side of it.
        side: Side,
    },
}

/// One change that a model asks for. Boxes and arrows are named as models name them.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// `add`: a new box.
    Add {
        /// `in`: the box it goes into.
        into: String,
        /// Its name.
        name: String,
        /// A name of the model's own, for later changes to refer to it.
        key: Option<String>,
        /// `type`.
        kind: Option<String>,
        /// A short line under the name.
        description: Option<String>,
        /// Code or notes.
        code: Option<String>,
        /// A colour, or "none".
        color: Option<String>,
        /// An icon.
        icon: Option<String>,
        /// A box to put it next to.
        near: Option<String>,
    },
    /// `set`: other words or looks for a box.
    Set {
        /// `box`.
        target: String,
        /// A new name.
        name: Option<String>,
        /// `type`.
        kind: Option<String>,
        /// A new description.
        description: Option<String>,
        /// New code.
        code: Option<String>,
        /// A colour, or "none".
        color: Option<String>,
        /// An icon, or nothing when empty.
        icon: Option<String>,
        /// The names of what was given, in the order it was.
        given: Vec<String>,
    },
    /// `move`: a box into another, or elsewhere in the same one.
    Move {
        /// `box`.
        target: String,
        /// `in`.
        into: String,
        /// A box to put it next to.
        near: Option<String>,
    },
    /// `connect`: a new arrow.
    Connect {
        /// Where it starts.
        from: String,
        /// Where it ends.
        to: String,
        /// Words on it.
        label: Option<String>,
        /// Whether it is dashed.
        dashed: Option<bool>,
        /// What is drawn at its start.
        tail: Option<String>,
        /// What is drawn at its end.
        head: Option<String>,
        /// Places it passes.
        path: Option<Vec<Stop>>,
    },
    /// `set_arrow`: changes to an arrow.
    SetArrow {
        /// Its id.
        arrow: String,
        /// Words on it.
        label: Option<String>,
        /// Whether it is dashed.
        dashed: Option<bool>,
        /// What is drawn at its start.
        tail: Option<String>,
        /// What is drawn at its end.
        head: Option<String>,
        /// Places it passes. An empty list makes the path automatic.
        path: Option<Vec<Stop>>,
    },
    /// `delete`: a box or an arrow.
    Delete {
        /// `box`.
        target: Option<String>,
        /// The id of an arrow.
        arrow: Option<String>,
    },
    /// `tidy`: lays out what is in a box again.
    Tidy {
        /// `in`.
        into: String,
    },
    /// Something else, which is refused when the changes are worked out.
    Unknown(String),
}

impl Edit {
    /// The value of `do` in JSON.
    #[must_use]
    pub fn action(&self) -> &str {
        match self {
            Self::Add { .. } => "add",
            Self::Set { .. } => "set",
            Self::Move { .. } => "move",
            Self::Connect { .. } => "connect",
            Self::SetArrow { .. } => "set_arrow",
            Self::Delete { .. } => "delete",
            Self::Tidy { .. } => "tidy",
            Self::Unknown(s) => s,
        }
    }
}

impl<'de> Deserialize<'de> for Edit {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;

        match Value::deserialize(deserializer)? {
            Value::Object(map) => parse::edit(&map).map_err(D::Error::custom),
            _ => Err(D::Error::custom(Refusal::ChangeNotAnObject)),
        }
    }
}
