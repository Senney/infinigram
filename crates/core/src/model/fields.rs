//! The fields of boxes, arrows and pictures by name: their order in the file, reading them, writing them, changing them.

use std::borrow::Cow;
use std::sync::Arc;

use serde_json::Value;

use super::codes::{AssetCode, BoxCode, EdgeCode, FieldCode};
use super::data;
use super::data::{Asset, BoxData, Color, EdgeData, End, Extras, Heads, Id, Kind, Pt, Shape};
use super::order::{EXTRA, Order};
use crate::json;

/// One field's value, borrowed for writing.
pub(crate) enum FieldRef<'a> {
    Str(&'a str),
    Num(f64),
    Nums(&'a [f64]),
    Points(&'a [Pt]),
    Json(&'a Value),
    /// The boxes inside come here.
    Kids,
}

/// Something with named fields.
pub(crate) trait Record {
    /// The known fields.
    type Code: FieldCode;
    fn order(&self) -> Order;
    fn extras(&self) -> &Extras;
    /// The typed value of a known field, if it has one.
    fn typed(&self, code: Self::Code) -> Option<FieldRef<'_>>;
    /// Whether a field that the file did not mention has been given a value.
    fn set_since(&self, code: Self::Code) -> bool;
}

impl Record for BoxData {
    type Code = BoxCode;
    fn order(&self) -> Order {
        self.order
    }
    fn extras(&self) -> &Extras {
        &self.extra
    }
    fn typed(&self, code: BoxCode) -> Option<FieldRef<'_>> {
        use FieldRef::{Num, Str};
        match code {
            BoxCode::Id => Some(Str(&self.id)),
            BoxCode::Kind => Some(Str(self.kind.as_str())),
            BoxCode::Name => Some(Str(&self.name)),
            BoxCode::Desc => Some(Str(&self.desc)),
            BoxCode::Code => Some(Str(&self.code)),
            BoxCode::X => Some(Num(self.x)),
            BoxCode::Y => Some(Num(self.y)),
            BoxCode::W => Some(Num(self.w)),
            BoxCode::H => Some(Num(self.h)),
            BoxCode::Kids => Some(FieldRef::Kids),
            BoxCode::Shape => self.shape.map(|v| Str(v.as_str())),
            BoxCode::Icon => self.icon.as_deref().map(Str),
            BoxCode::Img => self.img.as_deref().map(Str),
            BoxCode::Color => self.color.map(|v| Str(v.as_str())),
            BoxCode::Fs => self.fs.map(Num),
            BoxCode::Sw => self.sw.map(Num),
            BoxCode::Pts => self.pts.as_deref().map(FieldRef::Nums),
        }
    }
    fn set_since(&self, code: BoxCode) -> bool {
        match code {
            BoxCode::Id => !self.id.is_empty(),
            BoxCode::Kind => self.kind != Kind::Other,
            BoxCode::Name => !self.name.is_empty(),
            BoxCode::Desc => !self.desc.is_empty(),
            BoxCode::Code => !self.code.is_empty(),
            BoxCode::X => self.x != 0.0,
            BoxCode::Y => self.y != 0.0,
            BoxCode::W => self.w != 0.0,
            BoxCode::H => self.h != 0.0,
            BoxCode::Kids => false,
            _ => self.typed(code).is_some(),
        }
    }
}

impl Record for EdgeData {
    type Code = EdgeCode;
    fn order(&self) -> Order {
        self.order
    }
    fn extras(&self) -> &Extras {
        &self.extra
    }
    fn typed(&self, code: EdgeCode) -> Option<FieldRef<'_>> {
        use FieldRef::Str;
        match code {
            EdgeCode::Id => Some(Str(&self.id)),
            EdgeCode::From => Some(Str(&self.from)),
            EdgeCode::To => Some(Str(&self.to)),
            EdgeCode::Label => self.label.as_deref().map(Str),
            EdgeCode::Dash => self.dash.map(FieldRef::Num),
            EdgeCode::Color => self.color.map(|v| Str(v.as_str())),
            EdgeCode::Tail => self.tail.map(|v| Str(v.as_str())),
            EdgeCode::Head => self.head.map(|v| Str(v.as_str())),
            EdgeCode::Via => self.via.as_deref().map(FieldRef::Points),
            EdgeCode::Heads => self.heads.map(|v| Str(v.as_str())),
        }
    }
    fn set_since(&self, code: EdgeCode) -> bool {
        !matches!(code, EdgeCode::Id | EdgeCode::From | EdgeCode::To) && self.typed(code).is_some()
    }
}

impl Record for Asset {
    type Code = AssetCode;
    fn order(&self) -> Order {
        self.order
    }
    fn extras(&self) -> &Extras {
        &self.extra
    }
    fn typed(&self, code: AssetCode) -> Option<FieldRef<'_>> {
        match code {
            AssetCode::Name => Some(FieldRef::Str(&self.name)),
            AssetCode::Src => Some(FieldRef::Str(&self.src)),
            AssetCode::Ratio => self.ratio.map(FieldRef::Num),
        }
    }
    fn set_since(&self, code: AssetCode) -> bool {
        match code {
            AssetCode::Name => !self.name.is_empty(),
            AssetCode::Src => !self.src.is_empty(),
            AssetCode::Ratio => self.ratio.is_some(),
        }
    }
}

/// The fields to write, in order.
pub(crate) struct Fields<'a, R> {
    of: &'a R,
    order: u128,
    /// Fields given a value since the file was read, one bit per code.
    added: u32,
    /// Next of the unknown fields.
    extra: usize,
}

impl<'a, R: Record> Fields<'a, R> {
    pub fn new(of: &'a R) -> Self {
        let order = of.order();
        let mut present = 0u32;
        for c in order.codes() {
            present |= 1 << c;
        }
        let mut added = 0;
        for &code in R::Code::ALL {
            let bit = 1 << code.number();
            if present & bit == 0 && of.set_since(code) {
                added |= bit;
            }
        }
        Fields {
            of,
            order: order.0,
            added,
            extra: 0,
        }
    }

    fn known(&self, number: u8) -> Option<(&'a str, FieldRef<'a>)> {
        let code = R::Code::from_number(number)?;
        let key = code.name();
        match data::raw(self.of.extras(), key) {
            Some(v) => Some((key, FieldRef::Json(v))),
            None => self.of.typed(code).map(|v| (key, v)),
        }
    }

    fn unknown(&mut self) -> Option<(&'a str, FieldRef<'a>)> {
        let list = self.of.extras().as_ref()?;
        while let Some((k, v)) = list.get(self.extra) {
            self.extra += 1;
            if R::Code::of(k).is_none() {
                return Some((k, FieldRef::Json(v)));
            }
        }
        None
    }
}

impl<'a, R: Record> Iterator for Fields<'a, R> {
    type Item = (&'a str, FieldRef<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        while self.order != 0 {
            let code = (self.order & 31) as u8;
            self.order >>= 5;
            let found = if code == EXTRA {
                self.unknown()
            } else {
                self.known(code)
            };
            if found.is_some() {
                return found;
            }
        }
        while self.added != 0 {
            let code = self.added.trailing_zeros() as u8;
            self.added &= self.added - 1;
            if let Some(found) = self.known(code) {
                return Some(found);
            }
        }
        self.unknown()
    }
}

fn set_raw(extra: &mut Extras, order: &mut Order, known: bool, key: &str, value: Value) {
    let list = extra.get_or_insert_default();
    match list.iter_mut().find(|(k, _)| k == key) {
        Some(found) => found.1 = value,
        None => {
            list.push((key.to_owned(), value));
            if !known {
                order.push_extra();
            }
        }
    }
}

fn drop_raw<R: Record>(extra: &mut Extras, order: &mut Order, key: &str) {
    let Some(list) = extra else { return };
    let Some(at) = list.iter().position(|(k, _)| k == key) else {
        return;
    };
    if R::Code::of(key).is_none() {
        let nth = list[..at]
            .iter()
            .filter(|(k, _)| R::Code::of(k).is_none())
            .count();
        order.remove_extra(nth);
    }
    list.remove(at);
    if list.is_empty() {
        *extra = None;
    }
}

/// A value as JavaScript would make it a number.
fn to_number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s.trim().is_empty() => 0.0,
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// A value as JavaScript would make it a string, near enough for ids and names that are not strings.
fn to_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            let mut out = String::new();
            json::write_number(&mut out, n.as_f64().unwrap_or(f64::NAN));
            out
        }
        other => other.to_string(),
    }
}

/// A typed value, or the value back when it is not of this type.
fn text(v: Value) -> Result<String, Value> {
    match v {
        Value::String(s) => Ok(s),
        other => Err(other),
    }
}

fn numbers(v: &Value) -> Option<Arc<[f64]>> {
    v.as_array()?.iter().map(Value::as_f64).collect()
}

pub(crate) fn points(v: &Value) -> Option<Arc<[Pt]>> {
    v.as_array()?
        .iter()
        .map(|p| match p.as_array()?.as_slice() {
            [x, y] => Some([x.as_f64()?, y.as_f64()?]),
            _ => None,
        })
        .collect()
}

impl BoxData {
    /// Forgets how the file had a field, because it has a new value.
    pub(crate) fn forget(&mut self, key: &str) {
        drop_raw::<BoxData>(&mut self.extra, &mut self.order, key);
    }

    /// `read` for a number, without making a value of it first.
    pub(crate) fn read_num(&mut self, key: &str, v: f64) {
        let (code, field) = match BoxCode::of(key) {
            Some(code @ BoxCode::X) => (code, &mut self.x),
            Some(code @ BoxCode::Y) => (code, &mut self.y),
            Some(code @ BoxCode::W) => (code, &mut self.w),
            Some(code @ BoxCode::H) => (code, &mut self.h),
            _ => return self.read(key, json::number(v)),
        };
        if !v.is_finite() {
            return self.read(key, Value::Null);
        }
        *field = v;
        self.known(key, code);
    }

    /// `read` for a string.
    pub(crate) fn read_str(&mut self, key: &str, v: Cow<str>) {
        let Some(code) = BoxCode::of(key) else {
            return self.read(key, Value::String(v.into_owned()));
        };
        match code {
            BoxCode::Id => self.id = Arc::from(&*v),
            BoxCode::Name => self.name = v.into_owned(),
            BoxCode::Desc => self.desc = v.into_owned(),
            BoxCode::Code => self.code = v.into_owned(),
            BoxCode::Kind if Kind::parse(&v) != Kind::Other => self.kind = Kind::parse(&v),
            _ => return self.read(key, Value::String(v.into_owned())),
        }
        self.known(key, code);
    }

    /// A known field now has a value of the right type.
    fn known(&mut self, key: &str, code: BoxCode) {
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<BoxData>(&mut self.extra, &mut self.order, key);
        }
    }

    /// Takes a field as a file gives it. `kids` is handled by the caller.
    pub(crate) fn read(&mut self, key: &str, v: Value) {
        let Some(code) = BoxCode::of(key) else {
            set_raw(&mut self.extra, &mut self.order, false, key, v);
            return;
        };
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<BoxData>(&mut self.extra, &mut self.order, key);
        }
        // Set when the value has to be written back as it came.
        let mut keep = None;
        match code {
            BoxCode::Id => match text(v) {
                Ok(s) => self.id = s.into(),
                Err(v) => {
                    self.id = to_text(&v).into();
                    keep = Some(v);
                }
            },
            BoxCode::Kind => {
                let kind = v.as_str().map(Kind::parse);
                self.kind = kind.unwrap_or(Kind::Other);
                if self.kind == Kind::Other {
                    keep = Some(v);
                }
            }
            BoxCode::Name | BoxCode::Desc | BoxCode::Code => {
                let s = match text(v) {
                    Ok(s) => s,
                    Err(Value::Null) => String::new(),
                    Err(v) => {
                        let s = to_text(&v);
                        keep = Some(v);
                        s
                    }
                };
                match code {
                    BoxCode::Name => self.name = s,
                    BoxCode::Desc => self.desc = s,
                    _ => self.code = s,
                }
            }
            BoxCode::X | BoxCode::Y | BoxCode::W | BoxCode::H => {
                let n = v.as_f64().unwrap_or_else(|| {
                    let n = to_number(&v);
                    keep = Some(v);
                    n
                });
                match code {
                    BoxCode::X => self.x = n,
                    BoxCode::Y => self.y = n,
                    BoxCode::W => self.w = n,
                    _ => self.h = n,
                }
            }
            BoxCode::Shape => {
                self.shape = v.as_str().map(Shape::parse);
                if matches!(self.shape, None | Some(Shape::Other)) {
                    keep = Some(v);
                }
            }
            BoxCode::Color => {
                self.color = v.as_str().map(Color::parse);
                if matches!(self.color, None | Some(Color::Other)) {
                    keep = Some(v);
                }
            }
            BoxCode::Icon | BoxCode::Img => {
                let s = text(v).map_err(|v| keep = Some(v)).ok();
                if code == BoxCode::Icon {
                    self.icon = s;
                } else {
                    self.img = s;
                }
            }
            BoxCode::Fs | BoxCode::Sw => {
                let n = v.as_f64();
                if n.is_none() {
                    keep = Some(v);
                }
                if code == BoxCode::Fs {
                    self.fs = n;
                } else {
                    self.sw = n;
                }
            }
            BoxCode::Pts => {
                self.pts = numbers(&v);
                if self.pts.is_none() {
                    keep = Some(v);
                }
            }
            BoxCode::Kids => keep = Some(v),
        }
        if let Some(v) = keep {
            set_raw(&mut self.extra, &mut self.order, true, key, v);
        }
    }

    /// Adds what every box has, when a file left it out.
    pub(crate) fn defaults(&mut self) {
        for code in [BoxCode::Kids, BoxCode::Name, BoxCode::Desc, BoxCode::Code] {
            self.order.push(code);
        }
    }
}

impl EdgeData {
    pub(crate) fn read(&mut self, key: &str, v: Value) {
        let Some(code) = EdgeCode::of(key) else {
            set_raw(&mut self.extra, &mut self.order, false, key, v);
            return;
        };
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<EdgeData>(&mut self.extra, &mut self.order, key);
        }
        let mut keep = None;
        match code {
            EdgeCode::Id | EdgeCode::From | EdgeCode::To => {
                let s: Id = match text(v) {
                    Ok(s) => s.into(),
                    Err(v) => {
                        let s = to_text(&v).into();
                        keep = Some(v);
                        s
                    }
                };
                match code {
                    EdgeCode::Id => self.id = s,
                    EdgeCode::From => self.from = s,
                    _ => self.to = s,
                }
            }
            EdgeCode::Label => self.label = text(v).map_err(|v| keep = Some(v)).ok(),
            EdgeCode::Dash => {
                self.dash = v.as_f64();
                if self.dash.is_none() {
                    keep = Some(v);
                }
            }
            EdgeCode::Color => {
                self.color = v.as_str().map(Color::parse);
                if matches!(self.color, None | Some(Color::Other)) {
                    keep = Some(v);
                }
            }
            EdgeCode::Tail | EdgeCode::Head => {
                let end = v.as_str().map(End::parse);
                // Null counts as missing. Anything else that is not known is still something drawn there.
                let end = end.or((!v.is_null()).then_some(End::Other));
                if matches!(end, None | Some(End::Other)) {
                    keep = Some(v);
                }
                if code == EdgeCode::Tail {
                    self.tail = end;
                } else {
                    self.head = end;
                }
            }
            EdgeCode::Via => {
                self.via = points(&v);
                if self.via.is_none() {
                    keep = Some(v);
                }
            }
            EdgeCode::Heads => {
                self.heads = v.as_str().map(Heads::parse);
                if matches!(self.heads, None | Some(Heads::Other)) {
                    keep = Some(v);
                }
            }
        }
        if let Some(v) = keep {
            set_raw(&mut self.extra, &mut self.order, true, key, v);
        }
    }

    /// Points that are not a list of pairs of numbers are dropped, as are empty lists.
    pub(crate) fn check_via(&mut self) {
        let bad = match data::raw(&self.extra, "via") {
            Some(v) => {
                !matches!(v, Value::Null | Value::Bool(false))
                    && v.as_f64() != Some(0.0)
                    && v.as_str() != Some("")
            }
            None => self.via.as_ref().is_some_and(|v| v.is_empty()),
        };
        if bad {
            self.via = None;
            self.remove_key("via");
        }
    }

    pub(crate) fn remove_key(&mut self, key: &str) {
        drop_raw::<EdgeData>(&mut self.extra, &mut self.order, key);
        if let Some(code) = EdgeCode::of(key) {
            self.order.remove(code);
        }
    }
}

impl Asset {
    pub(crate) fn read(&mut self, key: &str, v: Value) {
        let Some(code) = AssetCode::of(key) else {
            set_raw(&mut self.extra, &mut self.order, false, key, v);
            return;
        };
        self.order.push(code);
        let mut keep = None;
        match code {
            AssetCode::Name => self.name = text(v).map_err(|v| keep = Some(v)).unwrap_or_default(),
            AssetCode::Src => match text(v) {
                Ok(s) => self.src = s.into(),
                Err(v) => keep = Some(v),
            },
            AssetCode::Ratio => {
                self.ratio = v.as_f64();
                if self.ratio.is_none() {
                    keep = Some(v);
                }
            }
        }
        if let Some(v) = keep {
            set_raw(&mut self.extra, &mut self.order, true, key, v);
        }
    }

    pub(crate) fn from_json(v: Value) -> Asset {
        let mut a = Asset::blank();
        match v {
            Value::Object(map) => map.into_iter().for_each(|(k, v)| a.read(&k, v)),
            other => a.odd = Some(Box::new(other)),
        }
        a
    }
}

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
    pub(crate) fn from_json(key: &str, v: Value) -> BoxField {
        let gone = v.is_null();
        let mut probe = BoxData::blank(Arc::from(""));
        if !gone {
            probe.read(key, v.clone());
        }
        match BoxCode::of(key) {
            Some(code) if (code != BoxCode::Id && code != BoxCode::Kids) => {
                if !gone && data::raw(&probe.extra, key).is_some() {
                    BoxField::Other(key.into(), Some(v))
                } else {
                    probe.field(key, !gone)
                }
            }
            _ => BoxField::Other(key.into(), (!gone).then_some(v)),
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

    pub(crate) fn from_json(key: &str, v: Value) -> EdgeField {
        let gone = v.is_null();
        let mut probe = EdgeData::blank(Arc::from(""));
        if !gone {
            probe.read(key, v.clone());
        }
        match EdgeCode::of(key) {
            Some(code) if code != EdgeCode::Id => {
                if !gone && data::raw(&probe.extra, key).is_some() {
                    EdgeField::Other(key.into(), Some(v))
                } else if gone && (code == EdgeCode::From || code == EdgeCode::To) {
                    EdgeField::Other(key.into(), None)
                } else {
                    probe.field(key, !gone)
                }
            }
            _ => EdgeField::Other(key.into(), (!gone).then_some(v)),
        }
    }
}

impl BoxData {
    /// The field with this name as a change would set it. `present` says whether to give its value or take it away.
    fn field(&self, key: &str, present: bool) -> BoxField {
        let some = |s: &String| present.then(|| s.clone());
        let n = |v: f64| present.then_some(v);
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
        if let Some(v) = data::raw(&self.extra, key) {
            return BoxField::Other(key.into(), Some(v.clone()));
        }
        let present = BoxCode::of(key).is_some_and(|c| self.order.has(c) || self.set_since(c));
        self.field(key, present)
    }

    fn put(&mut self, field: BoxField) {
        let code = BoxCode::of(field.key());
        let gone = match &field {
            BoxField::Kind(v) => v.is_none(),
            BoxField::Name(v) | BoxField::Desc(v) | BoxField::Code(v) => v.is_none(),
            BoxField::Icon(v) | BoxField::Img(v) => v.is_none(),
            BoxField::X(v) | BoxField::Y(v) | BoxField::W(v) | BoxField::H(v) => v.is_none(),
            BoxField::Fs(v) | BoxField::Sw(v) => v.is_none(),
            BoxField::Shape(v) => v.is_none(),
            BoxField::Color(v) => v.is_none(),
            BoxField::Pts(v) => v.is_none(),
            BoxField::Other(_, v) => v.is_none(),
        };
        if let BoxField::Other(key, value) = field {
            match (code, value) {
                (_, Some(v)) => self.read(&key, v),
                (None, None) => drop_raw::<BoxData>(&mut self.extra, &mut self.order, &key),
                (Some(code), None) => self.put(self.empty(code)),
            }
            return;
        }
        if self.extra.is_some() {
            drop_raw::<BoxData>(&mut self.extra, &mut self.order, field.key());
        }
        match field {
            BoxField::Kind(v) => self.kind = v.unwrap_or(Kind::Other),
            BoxField::Name(v) => self.name = v.unwrap_or_default(),
            BoxField::Desc(v) => self.desc = v.unwrap_or_default(),
            BoxField::Code(v) => self.code = v.unwrap_or_default(),
            BoxField::X(v) => self.x = v.unwrap_or_default(),
            BoxField::Y(v) => self.y = v.unwrap_or_default(),
            BoxField::W(v) => self.w = v.unwrap_or_default(),
            BoxField::H(v) => self.h = v.unwrap_or_default(),
            BoxField::Shape(v) => self.shape = v,
            BoxField::Icon(v) => self.icon = v,
            BoxField::Img(v) => self.img = v,
            BoxField::Color(v) => self.color = v,
            BoxField::Fs(v) => self.fs = v,
            BoxField::Sw(v) => self.sw = v,
            BoxField::Pts(v) => self.pts = v,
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
        if let Some(v) = data::raw(&self.extra, key) {
            return EdgeField::Other(key.into(), Some(v.clone()));
        }
        let present = EdgeCode::of(key).is_some_and(|c| self.order.has(c) || self.set_since(c));
        self.field(key, present)
    }

    fn put(&mut self, field: EdgeField) {
        let code = EdgeCode::of(field.key());
        if let EdgeField::Other(key, value) = field {
            match value {
                Some(v) => self.read(&key, v),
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
            EdgeField::Label(v) => v.is_none(),
            EdgeField::Dash(v) => v.is_none(),
            EdgeField::Color(v) => v.is_none(),
            EdgeField::Tail(v) | EdgeField::Head(v) => v.is_none(),
            EdgeField::Via(v) => v.is_none(),
            EdgeField::Heads(v) => v.is_none(),
            EdgeField::Other(..) => false,
        };
        match field {
            EdgeField::From(v) => self.from = v,
            EdgeField::To(v) => self.to = v,
            EdgeField::Label(v) => self.label = v,
            EdgeField::Dash(v) => self.dash = v,
            EdgeField::Color(v) => self.color = v,
            EdgeField::Tail(v) => self.tail = v,
            EdgeField::Head(v) => self.head = v,
            EdgeField::Via(v) => self.via = v,
            EdgeField::Heads(v) => self.heads = v,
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
