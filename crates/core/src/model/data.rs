//! What a box, an arrow and a picture are made of.

use std::collections::HashMap;
use std::mem;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use infinigram_draw::Pt;
use serde_json::Value;

use super::UNIT;
use super::codes::{AssetCode, BoxCode, EdgeCode};
use super::order::Order;

/// The id of a box, arrow or picture as files, AI apps and undo steps know it.
pub type Id = Arc<str>;

/// Writes an enum of the words that files use in one place, with `Other` for the rest, so that the variants, their
/// docs, `ALL`, `parse` and `as_str` all come from one list and cannot drift apart.
macro_rules! names {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $(
                #[doc = concat!("`\"", $text, "\"` in files.")]
                $variant,
            )+
            /// A value this version does not know. The file keeps what it said.
            Other,
        }

        impl $name {
            /// Every known value.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// Reads the name used in files. Unknown names give `Other`.
            pub fn parse(word: &str) -> Self {
                match word {
                    $($text => $name::$variant,)+
                    _ => $name::Other,
                }
            }

            /// The name used in files.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)+
                    $name::Other => "other",
                }
            }
        }
    };
}

names!(
    /// What a box stands for.
    Kind {
        System = "system",
        App = "app",
        Service = "service",
        Component = "component",
        Class = "class",
        Field = "field",
        Method = "method",
        Step = "step",
        State = "state",
        Database = "database",
        Table = "table",
        Column = "column",
        Queue = "queue",
        External = "external",
        Actor = "actor",
        Group = "group",
        Note = "note",
        Text = "text",
        Ink = "ink",
    }
);
names!(
    /// The outline of a box that is not a plain rounded rectangle.
    Shape {
        Pill = "pill",
        Ellipse = "ellipse",
        Diamond = "diamond",
        Hexagon = "hexagon",
        Slant = "slant",
        Cylinder = "cylinder",
        Icon = "icon",
    }
);
names!(
    /// A colour a person can pick. `library::COLORS` holds its shades.
    Color {
        Yellow = "yellow",
        Red = "red",
        Plum = "plum",
        Blue = "blue",
        Teal = "teal",
        Green = "green",
        Dark = "dark",
    }
);
names!(
    /// What is drawn at one end of an arrow.
    End {
        Nothing = "none",
        Arrow = "arrow",
        Open = "open",
        Triangle = "triangle",
        Diamond = "diamond",
        One = "one",
        ZeroOne = "zero-one",
        Many = "many",
        ZeroMany = "zero-many",
    }
);
names!(
    /// Arrow ends as files from version 0.1 give them.
    Heads {
        Both = "both",
        Neither = "none",
    }
);

/// Fields that this version does not know, and values it cannot read, in the order they came.
pub(crate) type Extras = Option<Box<Vec<(String, Value)>>>;

/// Everything a file says about one box, apart from what is in it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxData {
    /// The id used in files.
    pub id: Id,
    /// What the box stands for.
    pub kind: Kind,
    /// The name on the box, or the words of a text.
    pub name: String,
    /// A longer description.
    pub description: String,
    /// Code shown inside the box.
    pub code: String,
    /// Left edge, in the units of the box that holds this one.
    pub x: f64,
    /// Top edge, in the same units.
    pub y: f64,
    /// Width, in the same units.
    pub w: f64,
    /// Height, in the same units.
    pub h: f64,
    /// Outline, when it is not a plain box.
    pub shape: Option<Shape>,
    /// Name of a built-in icon.
    pub icon: Option<String>,
    /// Id of an imported picture in the diagram's assets.
    pub image: Option<String>,
    /// Picked colour.
    pub color: Option<Color>,
    /// Text size, for text only.
    pub font_size: Option<f64>,
    /// Pen width, for ink only.
    pub stroke_width: Option<f64>,
    /// Points from 0 to 1000 across the drawing, `x, y, x, y`, for ink only.
    pub points: Option<Arc<[f64]>>,
    pub(crate) order: Order,
    pub(crate) extra: Extras,
}

impl BoxData {
    /// A box with a size and a place and nothing else.
    pub fn new(id: impl Into<Id>, kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Self {
        let mut data = Self::blank(id.into());
        data.kind = kind;
        (data.x, data.y, data.w, data.h) = (x, y, w, h);
        for code in [
            BoxCode::Id,
            BoxCode::Kind,
            BoxCode::Name,
            BoxCode::Description,
            BoxCode::Code,
            BoxCode::Kids,
            BoxCode::X,
            BoxCode::Y,
            BoxCode::W,
            BoxCode::H,
        ] {
            data.order.push(code);
        }
        data
    }

    /// Nothing at all, as a reader starts out.
    pub(crate) fn blank(id: Id) -> Self {
        Self {
            id,
            kind: Kind::Other,
            name: String::new(),
            description: String::new(),
            code: String::new(),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            shape: None,
            icon: None,
            image: None,
            color: None,
            font_size: None,
            stroke_width: None,
            points: None,
            order: Order::default(),
            extra: None,
        }
    }

    /// Height of the inside of this box, in its own units.
    #[must_use]
    pub fn interior_h(&self) -> f64 {
        (UNIT * self.h) / self.w
    }

    /// A field that this version does not know, or a value it cannot read.
    #[must_use]
    pub fn extra(&self, key: &str) -> Option<&Value> {
        raw(&self.extra, key)
    }
}

pub(crate) fn raw<'a>(extra: &'a Extras, key: &str) -> Option<&'a Value> {
    extra
        .as_ref()?
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

/// A box with all that is in it, on its own: what gets added to a diagram, and what deleting one gives back.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    /// The box itself. Its fields can be reached straight from the tree.
    pub data: BoxData,
    /// The boxes in it.
    pub kids: Vec<Self>,
}

impl Tree {
    /// Writes `kids` after the size, as new files and suggested boxes have it.
    #[must_use]
    pub fn kids_last(mut self) -> Self {
        self.data.order.remove(BoxCode::Kids);
        self.data.order.push(BoxCode::Kids);
        self
    }

    /// A box with nothing in it.
    pub fn new(id: impl Into<Id>, kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            data: BoxData::new(id, kind, x, y, w, h),
            kids: Vec::new(),
        }
    }
}

impl Deref for Tree {
    type Target = BoxData;
    fn deref(&self) -> &BoxData {
        &self.data
    }
}

impl DerefMut for Tree {
    fn deref_mut(&mut self) -> &mut BoxData {
        &mut self.data
    }
}

/// Everything a file says about one arrow.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeData {
    /// The id used in files.
    pub id: Id,
    /// Id of the box it starts at, at any depth.
    pub from: Id,
    /// Id of the box it ends at.
    pub to: Id,
    /// Words on the line.
    pub label: Option<String>,
    /// Set for a dashed line.
    pub dash: Option<f64>,
    /// Picked colour.
    pub color: Option<Color>,
    /// What is drawn where it starts. See [`EdgeData::ends`].
    pub tail: Option<End>,
    /// What is drawn where it ends.
    pub head: Option<End>,
    /// Points the line has to pass, in order, in the units of the smallest box that holds both ends. Files give each as
    /// `[x, y]`.
    pub via: Option<Arc<[Pt]>>,
    /// Arrow ends as files from version 0.1 give them.
    pub heads: Option<Heads>,
    pub(crate) order: Order,
    pub(crate) extra: Extras,
}

impl EdgeData {
    /// A plain arrow from one box to another.
    pub fn new(id: impl Into<Id>, from: impl Into<Id>, to: impl Into<Id>) -> Self {
        let mut edge = Self::blank(id.into());
        edge.from = from.into();
        edge.to = to.into();
        for code in [EdgeCode::Id, EdgeCode::From, EdgeCode::To] {
            edge.order.push(code);
        }
        edge
    }

    pub(crate) fn blank(empty: Id) -> Self {
        Self {
            id: Arc::clone(&empty),
            from: Arc::clone(&empty),
            to: empty,
            label: None,
            dash: None,
            color: None,
            tail: None,
            head: None,
            via: None,
            heads: None,
            order: Order::default(),
            extra: None,
        }
    }

    /// A field that this version does not know, or a value it cannot read.
    #[must_use]
    pub fn extra(&self, key: &str) -> Option<&Value> {
        raw(&self.extra, key)
    }
}

/// An imported picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    /// What it is called.
    pub name: String,
    /// The picture itself, as a data URL.
    pub src: Arc<str>,
    /// Height over width.
    pub ratio: Option<f64>,
    pub(crate) order: Order,
    pub(crate) extra: Extras,
    /// Set when a file had something other than an object here.
    pub(crate) odd: Option<Box<Value>>,
}

impl Asset {
    /// A picture.
    pub fn new(name: impl Into<String>, src: impl Into<Arc<str>>, ratio: Option<f64>) -> Self {
        let mut picture = Self::blank();
        picture.name = name.into();
        picture.src = src.into();
        picture.ratio = ratio;
        picture.order.push(AssetCode::Name);
        picture.order.push(AssetCode::Src);
        if ratio.is_some() {
            picture.order.push(AssetCode::Ratio);
        }
        picture
    }

    pub(crate) fn blank() -> Self {
        Self {
            name: String::new(),
            src: Arc::from(""),
            ratio: None,
            order: Order::default(),
            extra: None,
            odd: None,
        }
    }
}

/// The imported pictures of a diagram, by id, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assets {
    list: Vec<(String, Asset)>,
    at: HashMap<String, usize>,
}

impl Assets {
    /// The picture with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Asset> {
        self.at.get(id).map(|&i| &self.list[i].1)
    }

    /// Ids and pictures, in file order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Asset)> {
        self.list.iter().map(|(k, a)| (k.as_str(), a))
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Adds a picture, or replaces the one with this id where it is. Gives back the old one.
    pub fn insert(&mut self, id: impl Into<String>, asset: Asset) -> Option<Asset> {
        let id = id.into();
        if let Some(&i) = self.at.get(&id) {
            Some(mem::replace(&mut self.list[i].1, asset))
        } else {
            self.at.insert(id.clone(), self.list.len());
            self.list.push((id, asset));
            None
        }
    }

    /// Takes a picture out.
    pub fn remove(&mut self, id: &str) -> Option<Asset> {
        let i = self.at.remove(id)?;
        let (_, asset) = self.list.remove(i);
        for (j, (k, _)) in self.list.iter().enumerate().skip(i) {
            if let Some(at) = self.at.get_mut(k) {
                *at = j;
            }
        }
        Some(asset)
    }
}

impl EdgeData {
    /// The arrow with words on it. Unlike setting `label`, this also fixes where they come in the file.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self.order.push(EdgeCode::Label);
        self
    }
}
