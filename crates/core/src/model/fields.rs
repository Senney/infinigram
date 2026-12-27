//! The fields of boxes, arrows and pictures by name: their order in the file, reading them, writing them, changing them.

use std::borrow::Cow;
use std::sync::Arc;

use infinigram_draw::{Pt, pt};
use serde_json::Value;

use super::codes::{AssetCode, BoxCode, EdgeCode, FieldCode};
use super::data;
use super::data::{Asset, BoxData, Color, EdgeData, End, Extras, Heads, Id, Kind, Shape};
use super::order::{EXTRA, Order};
use crate::json;

/// One field's value, borrowed for writing.
#[derive(Clone, Copy)]
pub(crate) enum FieldRef<'record> {
    Str(&'record str),
    Num(f64),
    Nums(&'record [f64]),
    Points(&'record [Pt]),
    Json(&'record Value),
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
            BoxCode::Description => Some(Str(&self.description)),
            BoxCode::Code => Some(Str(&self.code)),
            BoxCode::X => Some(Num(self.x)),
            BoxCode::Y => Some(Num(self.y)),
            BoxCode::W => Some(Num(self.w)),
            BoxCode::H => Some(Num(self.h)),
            BoxCode::Kids => Some(FieldRef::Kids),
            BoxCode::Shape => self.shape.map(|value| Str(value.as_str())),
            BoxCode::Icon => self.icon.as_deref().map(Str),
            BoxCode::Image => self.image.as_deref().map(Str),
            BoxCode::Color => self.color.map(|value| Str(value.as_str())),
            BoxCode::FontSize => self.font_size.map(Num),
            BoxCode::StrokeWidth => self.stroke_width.map(Num),
            BoxCode::Points => self.points.as_deref().map(FieldRef::Nums),
        }
    }
    fn set_since(&self, code: BoxCode) -> bool {
        match code {
            BoxCode::Id => !self.id.is_empty(),
            BoxCode::Kind => self.kind != Kind::Other,
            BoxCode::Name => !self.name.is_empty(),
            BoxCode::Description => !self.description.is_empty(),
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
            EdgeCode::Color => self.color.map(|value| Str(value.as_str())),
            EdgeCode::Tail => self.tail.map(|value| Str(value.as_str())),
            EdgeCode::Head => self.head.map(|value| Str(value.as_str())),
            EdgeCode::Via => self.via.as_deref().map(FieldRef::Points),
            EdgeCode::Heads => self.heads.map(|value| Str(value.as_str())),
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
pub(crate) struct Fields<'record, R> {
    of: &'record R,
    order: u128,
    /// Fields given a value since the file was read, one bit per code.
    added: u32,
    /// Next of the unknown fields.
    extra: usize,
}

impl<'record, R: Record> Fields<'record, R> {
    pub(super) fn new(of: &'record R) -> Self {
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

    fn known(&self, number: u8) -> Option<(&'record str, FieldRef<'record>)> {
        let code = R::Code::from_number(number)?;
        let key = code.name();
        match data::raw(self.of.extras(), key) {
            Some(value) => Some((key, FieldRef::Json(value))),
            None => self.of.typed(code).map(|value| (key, value)),
        }
    }

    fn unknown(&mut self) -> Option<(&'record str, FieldRef<'record>)> {
        let list = self.of.extras().as_ref()?;
        while let Some((k, value)) = list.get(self.extra) {
            self.extra += 1;
            if R::Code::of(k).is_none() {
                return Some((k, FieldRef::Json(value)));
            }
        }
        None
    }
}

impl<'record, R: Record> Iterator for Fields<'record, R> {
    type Item = (&'record str, FieldRef<'record>);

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

/// Whether the field that is kept as it came has a code, and so a place in the order already.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Known,
    Unknown,
}

fn set_raw(extra: &mut Extras, order: &mut Order, field: Field, key: &str, value: Value) {
    let list = extra.get_or_insert_default();
    if let Some(found) = list.iter_mut().find(|(k, _)| k == key) {
        found.1 = value;
    } else {
        list.push((key.to_owned(), value));
        if field == Field::Unknown {
            order.push_extra();
        }
    }
}

pub(super) fn drop_raw<R: Record>(extra: &mut Extras, order: &mut Order, key: &str) {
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
fn to_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s.trim().is_empty() => 0.0,
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// A value as JavaScript would make it a string, near enough for ids and names that are not strings.
fn to_text(value: &Value) -> String {
    match value {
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
fn text(value: Value) -> Result<String, Value> {
    match value {
        Value::String(s) => Ok(s),
        other => Err(other),
    }
}

fn numbers(value: &Value) -> Option<Arc<[f64]>> {
    value.as_array()?.iter().map(Value::as_f64).collect()
}

pub(crate) fn points(value: &Value) -> Option<Arc<[Pt]>> {
    value
        .as_array()?
        .iter()
        .map(|p| match p.as_array()?.as_slice() {
            [x, y] => Some(pt(x.as_f64()?, y.as_f64()?)),
            _ => None,
        })
        .collect()
}

impl BoxData {
    /// Forgets how the file had a field, because it has a new value.
    pub(crate) fn forget(&mut self, key: &str) {
        drop_raw::<Self>(&mut self.extra, &mut self.order, key);
    }

    /// `read` for a number, without making a value of it first.
    pub(crate) fn read_num(&mut self, key: &str, value: f64) {
        let (code, field) = match BoxCode::of(key) {
            Some(code @ BoxCode::X) => (code, &mut self.x),
            Some(code @ BoxCode::Y) => (code, &mut self.y),
            Some(code @ BoxCode::W) => (code, &mut self.w),
            Some(code @ BoxCode::H) => (code, &mut self.h),
            _ => return self.read(key, json::number(value)),
        };
        if !value.is_finite() {
            return self.read(key, Value::Null);
        }
        *field = value;
        self.known(key, code);
    }

    /// `read` for a string.
    pub(crate) fn read_str(&mut self, key: &str, value: Cow<'_, str>) {
        let Some(code) = BoxCode::of(key) else {
            return self.read(key, Value::String(value.into_owned()));
        };
        match code {
            BoxCode::Id => self.id = Arc::from(&*value),
            BoxCode::Name => self.name = value.into_owned(),
            BoxCode::Description => self.description = value.into_owned(),
            BoxCode::Code => self.code = value.into_owned(),
            BoxCode::Kind if Kind::parse(&value) != Kind::Other => self.kind = Kind::parse(&value),
            _ => return self.read(key, Value::String(value.into_owned())),
        }
        self.known(key, code);
    }

    /// A known field now has a value of the right type.
    fn known(&mut self, key: &str, code: BoxCode) {
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<Self>(&mut self.extra, &mut self.order, key);
        }
    }

    /// Takes a field as a file gives it. `kids` is handled by the caller.
    pub(crate) fn read(&mut self, key: &str, value: Value) {
        let Some(code) = BoxCode::of(key) else {
            set_raw(&mut self.extra, &mut self.order, Field::Unknown, key, value);
            return;
        };
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<Self>(&mut self.extra, &mut self.order, key);
        }
        // Set when the value has to be written back as it came.
        let mut keep = None;
        match code {
            BoxCode::Id => match text(value) {
                Ok(s) => self.id = s.into(),
                Err(value) => {
                    self.id = to_text(&value).into();
                    keep = Some(value);
                }
            },
            BoxCode::Kind => {
                let kind = value.as_str().map(Kind::parse);
                self.kind = kind.unwrap_or(Kind::Other);
                if self.kind == Kind::Other {
                    keep = Some(value);
                }
            }
            BoxCode::Name | BoxCode::Description | BoxCode::Code => {
                let s = match text(value) {
                    Ok(s) => s,
                    Err(Value::Null) => String::new(),
                    Err(value) => {
                        let s = to_text(&value);
                        keep = Some(value);
                        s
                    }
                };
                match code {
                    BoxCode::Name => self.name = s,
                    BoxCode::Description => self.description = s,
                    _ => self.code = s,
                }
            }
            BoxCode::X | BoxCode::Y | BoxCode::W | BoxCode::H => {
                let n = value.as_f64().unwrap_or_else(|| {
                    let n = to_number(&value);
                    keep = Some(value);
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
                self.shape = value.as_str().map(Shape::parse);
                if matches!(self.shape, None | Some(Shape::Other)) {
                    keep = Some(value);
                }
            }
            BoxCode::Color => {
                self.color = value.as_str().map(Color::parse);
                if matches!(self.color, None | Some(Color::Other)) {
                    keep = Some(value);
                }
            }
            BoxCode::Icon | BoxCode::Image => {
                let s = text(value).map_err(|value| keep = Some(value)).ok();
                if code == BoxCode::Icon {
                    self.icon = s;
                } else {
                    self.image = s;
                }
            }
            BoxCode::FontSize | BoxCode::StrokeWidth => {
                let n = value.as_f64();
                if n.is_none() {
                    keep = Some(value);
                }
                if code == BoxCode::FontSize {
                    self.font_size = n;
                } else {
                    self.stroke_width = n;
                }
            }
            BoxCode::Points => {
                self.points = numbers(&value);
                if self.points.is_none() {
                    keep = Some(value);
                }
            }
            BoxCode::Kids => keep = Some(value),
        }
        if let Some(value) = keep {
            set_raw(&mut self.extra, &mut self.order, Field::Known, key, value);
        }
    }

    /// Adds what every box has, when a file left it out.
    pub(crate) fn defaults(&mut self) {
        for code in [
            BoxCode::Kids,
            BoxCode::Name,
            BoxCode::Description,
            BoxCode::Code,
        ] {
            self.order.push(code);
        }
    }
}

impl EdgeData {
    pub(crate) fn read(&mut self, key: &str, value: Value) {
        let Some(code) = EdgeCode::of(key) else {
            set_raw(&mut self.extra, &mut self.order, Field::Unknown, key, value);
            return;
        };
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<Self>(&mut self.extra, &mut self.order, key);
        }
        let mut keep = None;
        match code {
            EdgeCode::Id | EdgeCode::From | EdgeCode::To => {
                let s: Id = match text(value) {
                    Ok(s) => s.into(),
                    Err(value) => {
                        let s = to_text(&value).into();
                        keep = Some(value);
                        s
                    }
                };
                match code {
                    EdgeCode::Id => self.id = s,
                    EdgeCode::From => self.from = s,
                    _ => self.to = s,
                }
            }
            EdgeCode::Label => self.label = text(value).map_err(|value| keep = Some(value)).ok(),
            EdgeCode::Dash => {
                self.dash = value.as_f64();
                if self.dash.is_none() {
                    keep = Some(value);
                }
            }
            EdgeCode::Color => {
                self.color = value.as_str().map(Color::parse);
                if matches!(self.color, None | Some(Color::Other)) {
                    keep = Some(value);
                }
            }
            EdgeCode::Tail | EdgeCode::Head => {
                let end = value.as_str().map(End::parse);
                // Null counts as missing. Anything else that is not known is still something drawn there.
                let end = end.or_else(|| (!value.is_null()).then_some(End::Other));
                if matches!(end, None | Some(End::Other)) {
                    keep = Some(value);
                }
                if code == EdgeCode::Tail {
                    self.tail = end;
                } else {
                    self.head = end;
                }
            }
            EdgeCode::Via => {
                self.via = points(&value);
                if self.via.is_none() {
                    keep = Some(value);
                }
            }
            EdgeCode::Heads => {
                self.heads = value.as_str().map(Heads::parse);
                if matches!(self.heads, None | Some(Heads::Other)) {
                    keep = Some(value);
                }
            }
        }
        if let Some(value) = keep {
            set_raw(&mut self.extra, &mut self.order, Field::Known, key, value);
        }
    }

    /// Points that are not a list of pairs of numbers are dropped, as are empty lists.
    pub(crate) fn check_via(&mut self) {
        let bad = match data::raw(&self.extra, "via") {
            Some(value) => {
                !matches!(value, Value::Null | Value::Bool(false))
                    && value.as_f64() != Some(0.0)
                    && value.as_str() != Some("")
            }
            None => self.via.as_ref().is_some_and(|value| value.is_empty()),
        };
        if bad {
            self.via = None;
            self.remove_key("via");
        }
    }

    pub(crate) fn remove_key(&mut self, key: &str) {
        drop_raw::<Self>(&mut self.extra, &mut self.order, key);
        if let Some(code) = EdgeCode::of(key) {
            self.order.remove(code);
        }
    }
}

impl Asset {
    pub(crate) fn read(&mut self, key: &str, value: Value) {
        let Some(code) = AssetCode::of(key) else {
            set_raw(&mut self.extra, &mut self.order, Field::Unknown, key, value);
            return;
        };
        self.order.push(code);
        let mut keep = None;
        match code {
            AssetCode::Name => {
                self.name = text(value)
                    .map_err(|value| keep = Some(value))
                    .unwrap_or_default();
            }
            AssetCode::Src => match text(value) {
                Ok(s) => self.src = s.into(),
                Err(value) => keep = Some(value),
            },
            AssetCode::Ratio => {
                self.ratio = value.as_f64();
                if self.ratio.is_none() {
                    keep = Some(value);
                }
            }
        }
        if let Some(value) = keep {
            set_raw(&mut self.extra, &mut self.order, Field::Known, key, value);
        }
    }

    pub(crate) fn from_json(value: Value) -> Self {
        let mut a = Self::blank();
        match value {
            Value::Object(map) => {
                for (k, value) in map {
                    a.read(&k, value);
                }
            }
            other => a.odd = Some(Box::new(other)),
        }
        a
    }
}
