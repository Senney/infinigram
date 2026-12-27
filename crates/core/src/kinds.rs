//! What each type of box is: its name, what it holds, when it opens, its size and its colours. Ported from
//! `src/kinds.ts`. A new type needs only an entry here, and a row in `library.rs` to offer it in the panel.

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
    /// Behind everything.
    Bg,
    /// Text and lines.
    Ink,
    /// Fainter text.
    Dim,
    /// Borders.
    Line,
    /// What is selected, and arrows out.
    Hot,
    /// Arrows in.
    Inward,
    /// The usual fill of a box.
    White,
    /// The fill of components.
    Stone,
    /// The fill of rows.
    Row,
    /// The fill of databases.
    Deep,
    /// Text on a database.
    DeepInk,
    /// Fainter text on a database.
    DeepDim,
    /// Behind code.
    Code,
    /// Code itself.
    CodeInk,
    /// The fill of external systems.
    Ext,
    /// The fill of states.
    State,
    /// The fill of sticky notes.
    Note,
    /// The fill of queues.
    Queue,
}

/// When a box opens, as it gets bigger on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    /// How many pixels big it is when it starts to open.
    pub from: f64,
    /// How many pixels more it grows until it is fully open.
    pub over: f64,
    /// Only its width counts.
    pub by_width: bool,
}

/// All that depends on the type of a box.
#[derive(Debug)]
pub struct KindDef {
    /// The name people see.
    pub label: &'static str,
    /// What a box drawn inside it starts out as.
    pub next: Option<Kind>,
    /// Set for what holds nothing and never opens.
    pub leaf: Option<Leaf>,
    /// Drawn as one line: name on the left, type on the right. Arrows meet it at the left or right only.
    pub row: bool,
    /// Only marks off an area: it takes the colour of what is behind it, and arrows run across it.
    pub frame: bool,
    /// Holds a list of rows, so its title is larger and it grows with them.
    pub list: bool,
    /// Rows of this type go above the others in the list.
    pub first: Option<Kind>,
    /// Several of them are laid out from left to right.
    pub across: bool,
    /// Shows less of its description when closed, and not what is inside.
    pub brief: bool,
    /// On the outermost canvas, a box drawn beside one of these is one too.
    pub spreads: bool,
    /// When it opens.
    pub opens: Opening,
    /// Its width in pixels when it is placed by hand.
    pub placed: Option<f64>,
    /// For boxes placed by an AI app: its width next to that of others.
    pub scale: Option<f64>,
    /// For boxes placed by an AI app: its height over its width.
    pub ratio: Option<f64>,
    /// Fill, when it is not the usual one.
    pub fill: Option<Tone>,
    /// Text colour, when it is not the usual one.
    pub ink: Option<Tone>,
    /// Fainter text colour, when it is not the usual one.
    pub dim: Option<Tone>,
    /// Its border is dashed.
    pub dash: bool,
    /// Its fill is dark.
    pub dark: bool,
}

/// A plain box, which the others differ from.
const PLAIN: KindDef = KindDef {
    label: "Box",
    next: None,
    leaf: None,
    row: false,
    frame: false,
    list: false,
    first: None,
    across: false,
    brief: false,
    spreads: false,
    opens: Opening {
        from: 250.0,
        over: 170.0,
        by_width: false,
    },
    placed: None,
    scale: None,
    ratio: None,
    fill: None,
    ink: None,
    dim: None,
    dash: false,
    dark: false,
};

const ROW: KindDef = KindDef {
    row: true,
    placed: Some(300.0),
    ratio: Some(0.1),
    fill: Some(Tone::Row),
    ..PLAIN
};

impl Kind {
    /// What a type is. One that is not known here is a plain box.
    #[must_use]
    pub const fn definition(self) -> &'static KindDef {
        match self {
            Self::System => &KindDef {
                label: "System",
                next: Some(Self::Service),
                spreads: true,
                ..PLAIN
            },
            Self::App => &KindDef {
                label: "App",
                next: Some(Self::Component),
                ..PLAIN
            },
            Self::Service => &KindDef {
                label: "Service",
                next: Some(Self::Component),
                ..PLAIN
            },
            Self::Component => &KindDef {
                label: "Component",
                next: Some(Self::Class),
                fill: Some(Tone::Stone),
                ..PLAIN
            },
            Self::Class => &KindDef {
                label: "Class",
                next: Some(Self::Method),
                list: true,
                first: Some(Self::Field),
                opens: Opening {
                    from: 165.0,
                    over: 45.0,
                    by_width: true,
                },
                ..PLAIN
            },
            Self::Field => &KindDef {
                label: "Field",
                ..ROW
            },
            Self::Method => &KindDef {
                label: "Method",
                next: Some(Self::Step),
                ..ROW
            },
            Self::Step => &KindDef {
                label: "Step",
                next: Some(Self::Step),
                brief: true,
                ..PLAIN
            },
            Self::State => &KindDef {
                label: "State",
                next: Some(Self::State),
                fill: Some(Tone::State),
                dim: Some(Tone::Ink),
                ..PLAIN
            },
            Self::Database => &KindDef {
                label: "Database",
                next: Some(Self::Table),
                fill: Some(Tone::Deep),
                ink: Some(Tone::DeepInk),
                dim: Some(Tone::DeepDim),
                dark: true,
                ..PLAIN
            },
            // An ERD is about its columns, so tables open early.
            Self::Table => &KindDef {
                label: "Table",
                next: Some(Self::Column),
                list: true,
                across: true,
                opens: Opening {
                    from: 130.0,
                    over: 50.0,
                    by_width: true,
                },
                ..PLAIN
            },
            Self::Column => &KindDef {
                label: "Column",
                next: Some(Self::State),
                ..ROW
            },
            Self::Queue => &KindDef {
                label: "Queue",
                fill: Some(Tone::Queue),
                dim: Some(Tone::Ink),
                ..PLAIN
            },
            Self::External => &KindDef {
                label: "External system",
                fill: Some(Tone::Ext),
                dash: true,
                ..PLAIN
            },
            Self::Actor => &KindDef {
                label: "Person",
                ..PLAIN
            },
            Self::Group => &KindDef {
                label: "Boundary",
                next: Some(Self::Service),
                frame: true,
                opens: Opening {
                    from: 70.0,
                    over: 50.0,
                    by_width: false,
                },
                placed: Some(320.0),
                scale: Some(1.6),
                ..PLAIN
            },
            Self::Note => &KindDef {
                label: "Sticky note",
                leaf: Some(Leaf::Card),
                scale: Some(0.7),
                ratio: Some(0.9),
                fill: Some(Tone::Note),
                ..PLAIN
            },
            Self::Text => &KindDef {
                label: "Text",
                leaf: Some(Leaf::Words),
                ..PLAIN
            },
            Self::Ink => &KindDef {
                label: "Drawing",
                leaf: Some(Leaf::Line),
                ..PLAIN
            },
            Self::Other => &PLAIN,
        }
    }

    /// The name people see for a type.
    #[must_use]
    pub fn label(self) -> &'static str {
        self.definition().label
    }

    /// What a box drawn inside this type starts out as.
    #[must_use]
    pub fn next_inside(self) -> Self {
        self.definition().next.unwrap_or(Self::Component)
    }

    /// It holds nothing and never opens.
    #[must_use]
    pub fn is_leaf(self) -> bool {
        self.definition().leaf.is_some()
    }

    /// It is drawn as one line in a list.
    #[must_use]
    pub fn is_row(self) -> bool {
        self.definition().row
    }

    /// It only marks off an area.
    #[must_use]
    pub fn is_frame(self) -> bool {
        self.definition().frame
    }

    /// It is words alone.
    #[must_use]
    pub fn is_words(self) -> bool {
        self.definition().leaf == Some(Leaf::Words)
    }

    /// It is a freehand line.
    #[must_use]
    pub fn is_ink(self) -> bool {
        self.definition().leaf == Some(Leaf::Line)
    }

    /// Arrows and their labels keep clear of these.
    #[must_use]
    pub fn is_solid(self) -> bool {
        !self.is_leaf() && !self.is_frame()
    }

    /// AI apps can add and change these. Words and freehand lines are only made by hand.
    #[must_use]
    pub fn is_suggestable(self) -> bool {
        !self.is_words() && !self.is_ink()
    }
}
