//! Changes to the fields of a box or an arrow, each of which gives back the change that undoes it.

use std::sync::Arc;

use serde_json::Value;

use super::codes::{BoxCode, EdgeCode, FieldCode};
use super::data;
use super::data::{BoxData, Color, EdgeData, End, Heads, Id, Kind, Pt, Shape};
use super::fields::{Record, drop_raw};

/// One new value for a box, or `None` to take the field away.
#[derive(Clone, Debug)]
pub enum BoxField {
    /// `kind`
    Kind(Option<Kind>),
    /// `name`
    Name(Option<String>),
    /// `desc`
    Desc(Option<String>),
    /// `code`
    Code(Option<String>),
    /// `x`
    X(Option<f64>),
    /// `y`
    Y(Option<f64>),
    /// `w`
    W(Option<f64>),
    /// `h`
    H(Option<f64>),
    /// `shape`
    Shape(Option<Shape>),
    /// `icon`
    Icon(Option<String>),
    /// `img`
    Img(Option<String>),
    /// `color`
    Color(Option<Color>),
    /// `fs`
    Fs(Option<f64>),
    /// `sw`
    Sw(Option<f64>),
    /// `pts`
    Pts(Option<Arc<[f64]>>),
    /// A field this version does not know, or a value it cannot read.
    Other(String, Option<Value>),
}

/// One new value for an arrow, or `None` to take the field away.
#[derive(Clone, Debug)]
pub enum EdgeField {
    /// `from`
    From(Id),
    /// `to`
    To(Id),
    /// `label`
    Label(Option<String>),
    /// `dash`
    Dash(Option<f64>),
    /// `color`
    Color(Option<Color>),
    /// `tail`
    Tail(Option<End>),
    /// `head`
    Head(Option<End>),
    /// `via`
    Via(Option<Arc<[Pt]>>),
    /// `heads`
    Heads(Option<Heads>),
    /// A field this version does not know, or a value it cannot read.
    Other(String, Option<Value>),
}

/// New values for some fields of a box, applied in order. Fields not named stay as they are.
#[derive(Clone, Debug, Default)]
pub struct BoxPatch(pub Vec<BoxField>);

/// New values for some fields of an arrow.
#[derive(Clone, Debug, Default)]
pub struct EdgePatch(pub Vec<EdgeField>);

/// Gives a patch `new`, `with`, `is_empty` and one method for each field, so that the list of methods of each patch
/// is just the list of its fields.
macro_rules! builders {
    ($patch:ident, $field:ident, $($(#[$doc:meta])* $method:ident($type:ty) = $variant:ident;)+) => {
        impl $patch {
            /// No changes yet.
            pub fn new() -> Self {
                Self::default()
            }

            /// Adds one change.
            pub fn with(mut self, field: $field) -> Self {
                self.0.push(field);
                self
            }

            /// Whether nothing is changed.
            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }

            $(
                $(#[$doc])*
                pub fn $method(self, value: $type) -> Self {
                    self.with($field::$variant(value.into()))
                }
            )+
        }
    };
}

builders!(BoxPatch, BoxField,
    /// Sets the kind.
    kind(Kind) = Kind;
    /// Sets the left edge.
    x(f64) = X;
    /// Sets the top edge.
    y(f64) = Y;
    /// Sets the width.
    w(f64) = W;
    /// Sets the height.
    h(f64) = H;
    /// Sets or removes the shape.
    shape(Option<Shape>) = Shape;
    /// Sets or removes the icon.
    icon(Option<String>) = Icon;
    /// Sets or removes the picture.
    img(Option<String>) = Img;
    /// Sets or removes the colour.
    color(Option<Color>) = Color;
    /// Sets or removes the text size.
    fs(Option<f64>) = Fs;
    /// Sets or removes the pen width.
    sw(Option<f64>) = Sw;
);

builders!(EdgePatch, EdgeField,
    /// Moves the start to another box.
    from(impl Into<Id>) = From;
    /// Moves the end to another box.
    to(impl Into<Id>) = To;
    /// Sets or removes the label.
    label(Option<String>) = Label;
    /// Sets or removes dashes.
    dash(Option<f64>) = Dash;
    /// Sets or removes the colour.
    color(Option<Color>) = Color;
    /// Sets or removes what is drawn at the start.
    tail(Option<End>) = Tail;
    /// Sets or removes what is drawn at the end.
    head(Option<End>) = Head;
    /// Sets or removes the points the line passes.
    via(Option<Arc<[Pt]>>) = Via;
    /// Sets or removes the ends of version 0.1.
    heads(Option<Heads>) = Heads;
);

impl BoxPatch {
    /// Sets the name.
    pub fn name(self, value: impl Into<String>) -> Self {
        self.with(BoxField::Name(Some(value.into())))
    }

    /// Sets the description.
    pub fn desc(self, value: impl Into<String>) -> Self {
        self.with(BoxField::Desc(Some(value.into())))
    }

    /// Sets the code.
    pub fn code(self, value: impl Into<String>) -> Self {
        self.with(BoxField::Code(Some(value.into())))
    }
}

impl BoxField {
    /// The name of the field in files.
    pub fn key(&self) -> &str {
        let code = match self {
            BoxField::Kind(_) => BoxCode::Kind,
            BoxField::Name(_) => BoxCode::Name,
            BoxField::Desc(_) => BoxCode::Desc,
            BoxField::Code(_) => BoxCode::Code,
            BoxField::X(_) => BoxCode::X,
            BoxField::Y(_) => BoxCode::Y,
            BoxField::W(_) => BoxCode::W,
            BoxField::H(_) => BoxCode::H,
            BoxField::Shape(_) => BoxCode::Shape,
            BoxField::Icon(_) => BoxCode::Icon,
            BoxField::Img(_) => BoxCode::Img,
            BoxField::Color(_) => BoxCode::Color,
            BoxField::Fs(_) => BoxCode::Fs,
            BoxField::Sw(_) => BoxCode::Sw,
            BoxField::Pts(_) => BoxCode::Pts,
            BoxField::Other(key, _) => return key,
        };
        code.name()
    }

    /// Reads one entry of a change. Null takes the field away.
    pub(crate) fn from_json(key: &str, value: Value) -> BoxField {
        let gone = value.is_null();
        let mut probe = BoxData::blank(Arc::from(""));
        if !gone {
            probe.read(key, value.clone());
        }
        match BoxCode::of(key) {
            Some(code) if (code != BoxCode::Id && code != BoxCode::Kids) => {
                if !gone && data::raw(&probe.extra, key).is_some() {
                    BoxField::Other(key.into(), Some(value))
                } else {
                    probe.field(key, !gone)
                }
            }
            _ => BoxField::Other(key.into(), (!gone).then_some(value)),
        }
    }
}

impl EdgeField {
    /// The name of the field in files.
    pub fn key(&self) -> &str {
        let code = match self {
            EdgeField::From(_) => EdgeCode::From,
            EdgeField::To(_) => EdgeCode::To,
            EdgeField::Label(_) => EdgeCode::Label,
            EdgeField::Dash(_) => EdgeCode::Dash,
            EdgeField::Color(_) => EdgeCode::Color,
            EdgeField::Tail(_) => EdgeCode::Tail,
            EdgeField::Head(_) => EdgeCode::Head,
            EdgeField::Via(_) => EdgeCode::Via,
            EdgeField::Heads(_) => EdgeCode::Heads,
            EdgeField::Other(key, _) => return key,
        };
        code.name()
    }

    pub(crate) fn from_json(key: &str, value: Value) -> EdgeField {
        let gone = value.is_null();
        let mut probe = EdgeData::blank(Arc::from(""));
        if !gone {
            probe.read(key, value.clone());
        }
        match EdgeCode::of(key) {
            Some(code) if code != EdgeCode::Id => {
                if !gone && data::raw(&probe.extra, key).is_some() {
                    EdgeField::Other(key.into(), Some(value))
                } else if gone && (code == EdgeCode::From || code == EdgeCode::To) {
                    EdgeField::Other(key.into(), None)
                } else {
                    probe.field(key, !gone)
                }
            }
            _ => EdgeField::Other(key.into(), (!gone).then_some(value)),
        }
    }
}

impl BoxData {
    /// The field with this name as a change would set it. `present` says whether to give its value or take it away.
    fn field(&self, key: &str, present: bool) -> BoxField {
        let some = |s: &String| present.then(|| s.clone());
        let n = |value: f64| present.then_some(value);
        match BoxCode::of(key) {
            Some(BoxCode::Kind) => BoxField::Kind(present.then_some(self.kind)),
            Some(BoxCode::Name) => BoxField::Name(some(&self.name)),
            Some(BoxCode::Desc) => BoxField::Desc(some(&self.desc)),
            Some(BoxCode::Code) => BoxField::Code(some(&self.code)),
            Some(BoxCode::X) => BoxField::X(n(self.x)),
            Some(BoxCode::Y) => BoxField::Y(n(self.y)),
            Some(BoxCode::W) => BoxField::W(n(self.w)),
            Some(BoxCode::H) => BoxField::H(n(self.h)),
            Some(BoxCode::Shape) => BoxField::Shape(self.shape.filter(|_| present)),
            Some(BoxCode::Icon) => BoxField::Icon(self.icon.clone().filter(|_| present)),
            Some(BoxCode::Img) => BoxField::Img(self.img.clone().filter(|_| present)),
            Some(BoxCode::Color) => BoxField::Color(self.color.filter(|_| present)),
            Some(BoxCode::Fs) => BoxField::Fs(self.fs.filter(|_| present)),
            Some(BoxCode::Sw) => BoxField::Sw(self.sw.filter(|_| present)),
            Some(BoxCode::Pts) => BoxField::Pts(self.pts.clone().filter(|_| present)),
            _ => BoxField::Other(key.into(), None),
        }
    }

    /// What a change would have to say to put a field back as it is now.
    fn was(&self, key: &str) -> BoxField {
        if let Some(value) = data::raw(&self.extra, key) {
            return BoxField::Other(key.into(), Some(value.clone()));
        }
        let present = BoxCode::of(key).is_some_and(|c| self.order.has(c) || self.set_since(c));
        self.field(key, present)
    }

    fn put(&mut self, field: BoxField) {
        let code = BoxCode::of(field.key());
        let gone = match &field {
            BoxField::Kind(value) => value.is_none(),
            BoxField::Name(value) | BoxField::Desc(value) | BoxField::Code(value) => {
                value.is_none()
            }
            BoxField::Icon(value) | BoxField::Img(value) => value.is_none(),
            BoxField::X(value) | BoxField::Y(value) | BoxField::W(value) | BoxField::H(value) => {
                value.is_none()
            }
            BoxField::Fs(value) | BoxField::Sw(value) => value.is_none(),
            BoxField::Shape(value) => value.is_none(),
            BoxField::Color(value) => value.is_none(),
            BoxField::Pts(value) => value.is_none(),
            BoxField::Other(_, value) => value.is_none(),
        };
        if let BoxField::Other(key, value) = field {
            match (code, value) {
                (_, Some(value)) => self.read(&key, value),
                (None, None) => drop_raw::<BoxData>(&mut self.extra, &mut self.order, &key),
                (Some(code), None) => self.put(self.empty(code)),
            }
            return;
        }
        if self.extra.is_some() {
            drop_raw::<BoxData>(&mut self.extra, &mut self.order, field.key());
        }
        match field {
            BoxField::Kind(value) => self.kind = value.unwrap_or(Kind::Other),
            BoxField::Name(value) => self.name = value.unwrap_or_default(),
            BoxField::Desc(value) => self.desc = value.unwrap_or_default(),
            BoxField::Code(value) => self.code = value.unwrap_or_default(),
            BoxField::X(value) => self.x = value.unwrap_or_default(),
            BoxField::Y(value) => self.y = value.unwrap_or_default(),
            BoxField::W(value) => self.w = value.unwrap_or_default(),
            BoxField::H(value) => self.h = value.unwrap_or_default(),
            BoxField::Shape(value) => self.shape = value,
            BoxField::Icon(value) => self.icon = value,
            BoxField::Img(value) => self.img = value,
            BoxField::Color(value) => self.color = value,
            BoxField::Fs(value) => self.fs = value,
            BoxField::Sw(value) => self.sw = value,
            BoxField::Pts(value) => self.pts = value,
            BoxField::Other(..) => {}
        }
        if let Some(code) = code.filter(|&c| c != BoxCode::Kids) {
            if gone {
                self.order.remove(code);
            } else {
                self.order.push(code);
            }
        }
    }

    /// The change that takes a known field away.
    fn empty(&self, code: BoxCode) -> BoxField {
        self.field(code.name(), false)
    }

    /// Applies the changes. Gives back the changes that undo them, in the same order.
    pub(crate) fn swap(&mut self, patch: BoxPatch) -> BoxPatch {
        let mut was: Vec<BoxField> = Vec::with_capacity(patch.0.len());
        for field in patch.0 {
            let key = field.key();
            if key == "id" || key == "kids" {
                continue;
            }
            if !was.iter().any(|w| w.key() == key) {
                was.push(self.was(key));
            }
            self.put(field);
        }
        BoxPatch(was)
    }
}

impl EdgeData {
    fn field(&self, key: &str, present: bool) -> EdgeField {
        match EdgeCode::of(key) {
            Some(EdgeCode::From) => EdgeField::From(self.from.clone()),
            Some(EdgeCode::To) => EdgeField::To(self.to.clone()),
            Some(EdgeCode::Label) => EdgeField::Label(self.label.clone().filter(|_| present)),
            Some(EdgeCode::Dash) => EdgeField::Dash(self.dash.filter(|_| present)),
            Some(EdgeCode::Color) => EdgeField::Color(self.color.filter(|_| present)),
            Some(EdgeCode::Tail) => EdgeField::Tail(self.tail.filter(|_| present)),
            Some(EdgeCode::Head) => EdgeField::Head(self.head.filter(|_| present)),
            Some(EdgeCode::Via) => EdgeField::Via(self.via.clone().filter(|_| present)),
            Some(EdgeCode::Heads) => EdgeField::Heads(self.heads.filter(|_| present)),
            _ => EdgeField::Other(key.into(), None),
        }
    }

    fn was(&self, key: &str) -> EdgeField {
        if let Some(value) = data::raw(&self.extra, key) {
            return EdgeField::Other(key.into(), Some(value.clone()));
        }
        let present = EdgeCode::of(key).is_some_and(|c| self.order.has(c) || self.set_since(c));
        self.field(key, present)
    }

    fn put(&mut self, field: EdgeField) {
        let code = EdgeCode::of(field.key());
        if let EdgeField::Other(key, value) = field {
            match value {
                Some(value) => self.read(&key, value),
                None if key != "from" && key != "to" => {
                    if let Some(code) = code {
                        self.clear(code);
                    }
                    self.remove_key(&key);
                }
                None => {}
            }
            return;
        }
        if self.extra.is_some() {
            drop_raw::<EdgeData>(&mut self.extra, &mut self.order, field.key());
        }
        let gone = match &field {
            EdgeField::From(_) | EdgeField::To(_) => false,
            EdgeField::Label(value) => value.is_none(),
            EdgeField::Dash(value) => value.is_none(),
            EdgeField::Color(value) => value.is_none(),
            EdgeField::Tail(value) | EdgeField::Head(value) => value.is_none(),
            EdgeField::Via(value) => value.is_none(),
            EdgeField::Heads(value) => value.is_none(),
            EdgeField::Other(..) => false,
        };
        match field {
            EdgeField::From(value) => self.from = value,
            EdgeField::To(value) => self.to = value,
            EdgeField::Label(value) => self.label = value,
            EdgeField::Dash(value) => self.dash = value,
            EdgeField::Color(value) => self.color = value,
            EdgeField::Tail(value) => self.tail = value,
            EdgeField::Head(value) => self.head = value,
            EdgeField::Via(value) => self.via = value,
            EdgeField::Heads(value) => self.heads = value,
            EdgeField::Other(..) => {}
        }
        if let Some(code) = code {
            if gone {
                self.order.remove(code);
            } else {
                self.order.push(code);
            }
        }
    }

    fn clear(&mut self, code: EdgeCode) {
        match code {
            EdgeCode::Label => self.label = None,
            EdgeCode::Dash => self.dash = None,
            EdgeCode::Color => self.color = None,
            EdgeCode::Tail => self.tail = None,
            EdgeCode::Head => self.head = None,
            EdgeCode::Via => self.via = None,
            EdgeCode::Heads => self.heads = None,
            _ => {}
        }
    }

    pub(crate) fn swap(&mut self, patch: EdgePatch) -> EdgePatch {
        let mut was: Vec<EdgeField> = Vec::with_capacity(patch.0.len());
        for field in patch.0 {
            let key = field.key();
            if key == "id" {
                continue;
            }
            if !was.iter().any(|w| w.key() == key) {
                was.push(self.was(key));
            }
            self.put(field);
        }
        EdgePatch(was)
    }
}
