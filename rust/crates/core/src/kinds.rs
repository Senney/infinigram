//! What each type of box is. Ported from `src/kinds.ts`.
use crate::model::Kind;

/// Set for what holds nothing and never opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    /// A card with words on it.
    Card,
    /// Words alone.
    Words,
    /// A freehand line.
    Line,
}

/// The colours of the theme, by what they are for. Their values are in `infinigram-scene`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Bg,
    Ink,
    Dim,
    Line,
    Hot,
    Inward,
    White,
    Stone,
    Row,
    Deep,
    DeepInk,
    DeepDim,
    Code,
    CodeInk,
    Ext,
    State,
    Note,
    Queue,
}

pub struct KindDef {
    pub label: &'static str,
    pub next: Option<Kind>,
    pub leaf: Option<Leaf>,
    pub row: bool,
    pub frame: bool,
    pub list: bool,
    pub first: Option<Kind>,
    pub across: bool,
    pub brief: bool,
    pub spreads: bool,
    /// From, over, and whether only the width counts.
    pub opens: (f64, f64, bool),
    pub placed: Option<f64>,
    pub scale: Option<f64>,
    pub ratio: Option<f64>,
    pub fill: Option<Tone>,
    pub ink: Option<Tone>,
    pub dim: Option<Tone>,
    pub dash: bool,
    pub dark: bool,
}

/// What a type is. One that is not known here is a plain box.
pub fn kind_of(_k: Kind) -> &'static KindDef {
    todo!()
}
