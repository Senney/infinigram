//! The fields of boxes, arrows and pictures by name: their order in the file, reading them, writing them, changing them.

use std::borrow::Cow;
use std::iter;
use std::sync::Arc;

use serde_json::Value;

use super::data;
use super::data::{Asset, BoxData, Color, EdgeData, End, Extras, Heads, Id, Kind, Pt, Shape};
use crate::json;

/// Five bits for each field that is present, in the order the file has them, so that saving keeps that order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Order(u128);

/// Stands for the next field this version does not know.
pub(crate) const EXTRA: u8 = 31;
const SLOTS: u32 = 25;
/// Leaves room for every known field.
const EXTRA_SLOTS: usize = 8;

impl Order {
    fn len(self) -> u32 {
        (128 - self.0.leading_zeros()).div_ceil(5)
    }

    pub fn codes(self) -> impl Iterator<Item = u8> {
        let mut rest = self.0;
        iter::from_fn(move || {
            (rest != 0).then(|| {
                let code = (rest & 31) as u8;
                rest >>= 5;
                code
            })
        })
    }

    pub fn has(self, code: u8) -> bool {
        // All 25 slots are compared at once: a slot equal to `code` becomes zero.
        const ONES: u128 = {
            let mut v = 0;
            let mut i = 0;
            while i < SLOTS {
                v |= 1 << (i * 5);
                i += 1;
            }
            v
        };
        let x = self.0 ^ (ONES * u128::from(code));
        x.wrapping_sub(ONES) & !x & (ONES << 4) != 0
    }

    /// Adds a field at the end, unless it is there already.
    pub fn push(&mut self, code: u8) {
        let full = match code {
            EXTRA => self.codes().filter(|&c| c == EXTRA).count() >= EXTRA_SLOTS,
            _ => self.has(code),
        };
        if !full && self.len() < SLOTS {
            self.0 |= u128::from(code) << (self.len() * 5);
        }
    }

    fn remove_slot(&mut self, at: usize) {
        let below = (1u128 << (at * 5)) - 1;
        self.0 = (self.0 & below) | ((self.0 >> 5) & !below);
    }

    pub fn remove(&mut self, code: u8) {
        if let Some(at) = self.codes().position(|c| c == code) {
            self.remove_slot(at);
        }
    }

    /// Removes the place of the nth unknown field.
    fn remove_extra(&mut self, nth: usize) {
        let at = self
            .codes()
            .enumerate()
            .filter(|(_, c)| *c == EXTRA)
            .nth(nth);
        if let Some((at, _)) = at {
            self.remove_slot(at);
        }
    }
}

macro_rules! codes {
    ($module:ident: $($name:ident = $code:literal $text:literal),+ $(,)?) => {
        pub(crate) mod $module {
            $(pub const $name: u8 = $code;)+
            pub const NAMES: &[&str] = &[$($text),+];

            pub fn of(key: &str) -> Option<u8> {
                match key {
                    $($text => Some($code),)+
                    _ => None,
                }
            }

            pub fn name(code: u8) -> &'static str {
                NAMES[code as usize - 1]
            }
        }
    };
}

codes!(box_code: ID = 1 "id", KIND = 2 "kind", NAME = 3 "name", DESC = 4 "desc", CODE = 5 "code", X = 6 "x", Y = 7 "y",
    W = 8 "w", H = 9 "h", KIDS = 10 "kids", SHAPE = 11 "shape", ICON = 12 "icon", IMG = 13 "img", COLOR = 14 "color",
    FS = 15 "fs", SW = 16 "sw", PTS = 17 "pts");
codes!(edge_code: ID = 1 "id", FROM = 2 "from", TO = 3 "to", LABEL = 4 "label", DASH = 5 "dash", COLOR = 6 "color",
    TAIL = 7 "tail", HEAD = 8 "head", VIA = 9 "via", HEADS = 10 "heads");
codes!(asset_code: NAME = 1 "name", SRC = 2 "src", RATIO = 3 "ratio");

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
    /// Number of known fields. Their codes run from 1.
    const KNOWN: u8;
    fn order(&self) -> Order;
    fn extras(&self) -> &Extras;
    fn key(code: u8) -> &'static str;
    fn code_of(key: &str) -> Option<u8>;
    /// The typed value of a known field, if it has one.
    fn typed(&self, code: u8) -> Option<FieldRef<'_>>;
    /// Whether a field that the file did not mention has been given a value.
    fn set_since(&self, code: u8) -> bool;
}

impl Record for BoxData {
    const KNOWN: u8 = box_code::PTS;
    fn order(&self) -> Order {
        self.order
    }
    fn extras(&self) -> &Extras {
        &self.extra
    }
    fn key(code: u8) -> &'static str {
        box_code::name(code)
    }
    fn code_of(key: &str) -> Option<u8> {
        box_code::of(key)
    }
    fn typed(&self, code: u8) -> Option<FieldRef<'_>> {
        use FieldRef::{Num, Str};
        use box_code::{
            CODE, COLOR, DESC, FS, H, ICON, ID, IMG, KIDS, KIND, NAME, PTS, SHAPE, SW, W, X, Y,
        };
        match code {
            ID => Some(Str(&self.id)),
            KIND => Some(Str(self.kind.as_str())),
            NAME => Some(Str(&self.name)),
            DESC => Some(Str(&self.desc)),
            CODE => Some(Str(&self.code)),
            X => Some(Num(self.x)),
            Y => Some(Num(self.y)),
            W => Some(Num(self.w)),
            H => Some(Num(self.h)),
            KIDS => Some(FieldRef::Kids),
            SHAPE => self.shape.map(|v| Str(v.as_str())),
            ICON => self.icon.as_deref().map(Str),
            IMG => self.img.as_deref().map(Str),
            COLOR => self.color.map(|v| Str(v.as_str())),
            FS => self.fs.map(Num),
            SW => self.sw.map(Num),
            PTS => self.pts.as_deref().map(FieldRef::Nums),
            _ => None,
        }
    }
    fn set_since(&self, code: u8) -> bool {
        use box_code::{CODE, DESC, H, ID, KIDS, KIND, NAME, W, X, Y};
        match code {
            ID => !self.id.is_empty(),
            KIND => self.kind != Kind::Other,
            NAME => !self.name.is_empty(),
            DESC => !self.desc.is_empty(),
            CODE => !self.code.is_empty(),
            X => self.x != 0.0,
            Y => self.y != 0.0,
            W => self.w != 0.0,
            H => self.h != 0.0,
            KIDS => false,
            _ => self.typed(code).is_some(),
        }
    }
}

impl Record for EdgeData {
    const KNOWN: u8 = edge_code::HEADS;
    fn order(&self) -> Order {
        self.order
    }
    fn extras(&self) -> &Extras {
        &self.extra
    }
    fn key(code: u8) -> &'static str {
        edge_code::name(code)
    }
    fn code_of(key: &str) -> Option<u8> {
        edge_code::of(key)
    }
    fn typed(&self, code: u8) -> Option<FieldRef<'_>> {
        use FieldRef::Str;
        use edge_code::{COLOR, DASH, FROM, HEAD, HEADS, ID, LABEL, TAIL, TO, VIA};
        match code {
            ID => Some(Str(&self.id)),
            FROM => Some(Str(&self.from)),
            TO => Some(Str(&self.to)),
            LABEL => self.label.as_deref().map(Str),
            DASH => self.dash.map(FieldRef::Num),
            COLOR => self.color.map(|v| Str(v.as_str())),
            TAIL => self.tail.map(|v| Str(v.as_str())),
            HEAD => self.head.map(|v| Str(v.as_str())),
            VIA => self.via.as_deref().map(FieldRef::Points),
            HEADS => self.heads.map(|v| Str(v.as_str())),
            _ => None,
        }
    }
    fn set_since(&self, code: u8) -> bool {
        code > edge_code::TO && self.typed(code).is_some()
    }
}

impl Record for Asset {
    const KNOWN: u8 = asset_code::RATIO;
    fn order(&self) -> Order {
        self.order
    }
    fn extras(&self) -> &Extras {
        &self.extra
    }
    fn key(code: u8) -> &'static str {
        asset_code::name(code)
    }
    fn code_of(key: &str) -> Option<u8> {
        asset_code::of(key)
    }
    fn typed(&self, code: u8) -> Option<FieldRef<'_>> {
        use asset_code::{NAME, RATIO, SRC};
        match code {
            NAME => Some(FieldRef::Str(&self.name)),
            SRC => Some(FieldRef::Str(&self.src)),
            RATIO => self.ratio.map(FieldRef::Num),
            _ => None,
        }
    }
    fn set_since(&self, code: u8) -> bool {
        match code {
            asset_code::NAME => !self.name.is_empty(),
            asset_code::SRC => !self.src.is_empty(),
            _ => self.ratio.is_some(),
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
        for code in 1..=R::KNOWN {
            if present & (1 << code) == 0 && of.set_since(code) {
                added |= 1 << code;
            }
        }
        Fields {
            of,
            order: order.0,
            added,
            extra: 0,
        }
    }

    fn known(&self, code: u8) -> Option<(&'a str, FieldRef<'a>)> {
        let key = R::key(code);
        match data::raw(self.of.extras(), key) {
            Some(v) => Some((key, FieldRef::Json(v))),
            None => self.of.typed(code).map(|v| (key, v)),
        }
    }

    fn unknown(&mut self) -> Option<(&'a str, FieldRef<'a>)> {
        let list = self.of.extras().as_ref()?;
        while let Some((k, v)) = list.get(self.extra) {
            self.extra += 1;
            if R::code_of(k).is_none() {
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

fn set_raw(extra: &mut Extras, order: &mut Order, code: Option<u8>, key: &str, value: Value) {
    let list = extra.get_or_insert_default();
    match list.iter_mut().find(|(k, _)| k == key) {
        Some(found) => found.1 = value,
        None => {
            list.push((key.to_owned(), value));
            if code.is_none() {
                order.push(EXTRA);
            }
        }
    }
}

fn drop_raw<R: Record>(extra: &mut Extras, order: &mut Order, key: &str) {
    let Some(list) = extra else { return };
    let Some(at) = list.iter().position(|(k, _)| k == key) else {
        return;
    };
    if R::code_of(key).is_none() {
        let nth = list[..at]
            .iter()
            .filter(|(k, _)| R::code_of(k).is_none())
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

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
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

macro_rules! named {
    ($v:ident, $kind:ident) => {
        match $v.as_str() {
            Some(s) => Some($kind::parse(s)),
            None => None,
        }
    };
}

impl BoxData {
    /// Forgets how the file had a field, because it has a new value.
    pub(crate) fn forget(&mut self, key: &str) {
        drop_raw::<BoxData>(&mut self.extra, &mut self.order, key);
    }

    /// `read` for a number, without making a value of it first.
    pub(crate) fn read_num(&mut self, key: &str, v: f64) {
        use box_code::{H, W, X, Y};
        let code = box_code::of(key);
        let field = match code {
            Some(X) => &mut self.x,
            Some(Y) => &mut self.y,
            Some(W) => &mut self.w,
            Some(H) => &mut self.h,
            _ => return self.read(key, json::number(v)),
        };
        if !v.is_finite() {
            return self.read(key, Value::Null);
        }
        *field = v;
        self.known(key, code.unwrap_or_default());
    }

    /// `read` for a string.
    pub(crate) fn read_str(&mut self, key: &str, v: Cow<str>) {
        use box_code::{CODE, DESC, ID, KIND, NAME};
        let code = box_code::of(key);
        match code {
            Some(ID) => self.id = Arc::from(&*v),
            Some(NAME) => self.name = v.into_owned(),
            Some(DESC) => self.desc = v.into_owned(),
            Some(CODE) => self.code = v.into_owned(),
            Some(KIND) if Kind::parse(&v) != Kind::Other => self.kind = Kind::parse(&v),
            _ => return self.read(key, Value::String(v.into_owned())),
        }
        self.known(key, code.unwrap_or_default());
    }

    /// A known field now has a value of the right type.
    fn known(&mut self, key: &str, code: u8) {
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<BoxData>(&mut self.extra, &mut self.order, key);
        }
    }

    /// Takes a field as a file gives it. `kids` is handled by the caller.
    pub(crate) fn read(&mut self, key: &str, v: Value) {
        use box_code::{
            CODE, COLOR, DESC, FS, H, ICON, ID, IMG, KIND, NAME, PTS, SHAPE, SW, W, X, Y,
        };
        let Some(code) = box_code::of(key) else {
            set_raw(&mut self.extra, &mut self.order, None, key, v);
            return;
        };
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<BoxData>(&mut self.extra, &mut self.order, key);
        }
        // Set when the value has to be written back as it came.
        let mut keep = None;
        match code {
            ID => match text(v) {
                Ok(s) => self.id = s.into(),
                Err(v) => {
                    self.id = to_text(&v).into();
                    keep = Some(v);
                }
            },
            KIND => {
                let kind = named!(v, Kind);
                self.kind = kind.unwrap_or(Kind::Other);
                if self.kind == Kind::Other {
                    keep = Some(v);
                }
            }
            NAME | DESC | CODE => {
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
                    NAME => self.name = s,
                    DESC => self.desc = s,
                    _ => self.code = s,
                }
            }
            X | Y | W | H => {
                let n = number(&v).unwrap_or_else(|| {
                    let n = to_number(&v);
                    keep = Some(v);
                    n
                });
                match code {
                    X => self.x = n,
                    Y => self.y = n,
                    W => self.w = n,
                    _ => self.h = n,
                }
            }
            SHAPE => {
                self.shape = named!(v, Shape);
                if matches!(self.shape, None | Some(Shape::Other)) {
                    keep = Some(v);
                }
            }
            COLOR => {
                self.color = named!(v, Color);
                if matches!(self.color, None | Some(Color::Other)) {
                    keep = Some(v);
                }
            }
            ICON | IMG => {
                let s = text(v).map_err(|v| keep = Some(v)).ok();
                if code == ICON {
                    self.icon = s;
                } else {
                    self.img = s;
                }
            }
            FS | SW => {
                let n = number(&v);
                if n.is_none() {
                    keep = Some(v);
                }
                if code == FS {
                    self.fs = n;
                } else {
                    self.sw = n;
                }
            }
            PTS => {
                self.pts = numbers(&v);
                if self.pts.is_none() {
                    keep = Some(v);
                }
            }
            _ => keep = Some(v),
        }
        if let Some(v) = keep {
            set_raw(&mut self.extra, &mut self.order, Some(code), key, v);
        }
    }

    /// Adds what every box has, when a file left it out.
    pub(crate) fn defaults(&mut self) {
        use box_code::{CODE, DESC, KIDS, NAME};
        for code in [KIDS, NAME, DESC, CODE] {
            self.order.push(code);
        }
    }
}

impl EdgeData {
    pub(crate) fn read(&mut self, key: &str, v: Value) {
        use edge_code::{COLOR, DASH, FROM, HEAD, HEADS, ID, LABEL, TAIL, TO, VIA};
        let Some(code) = edge_code::of(key) else {
            set_raw(&mut self.extra, &mut self.order, None, key, v);
            return;
        };
        self.order.push(code);
        if self.extra.is_some() {
            drop_raw::<EdgeData>(&mut self.extra, &mut self.order, key);
        }
        let mut keep = None;
        match code {
            ID | FROM | TO => {
                let s: Id = match text(v) {
                    Ok(s) => s.into(),
                    Err(v) => {
                        let s = to_text(&v).into();
                        keep = Some(v);
                        s
                    }
                };
                match code {
                    ID => self.id = s,
                    FROM => self.from = s,
                    _ => self.to = s,
                }
            }
            LABEL => self.label = text(v).map_err(|v| keep = Some(v)).ok(),
            DASH => {
                self.dash = number(&v);
                if self.dash.is_none() {
                    keep = Some(v);
                }
            }
            COLOR => {
                self.color = named!(v, Color);
                if matches!(self.color, None | Some(Color::Other)) {
                    keep = Some(v);
                }
            }
            TAIL | HEAD => {
                let end = named!(v, End);
                // Null counts as missing. Anything else that is not known is still something drawn there.
                let end = end.or((!v.is_null()).then_some(End::Other));
                if matches!(end, None | Some(End::Other)) {
                    keep = Some(v);
                }
                if code == TAIL {
                    self.tail = end;
                } else {
                    self.head = end;
                }
            }
            VIA => {
                self.via = points(&v);
                if self.via.is_none() {
                    keep = Some(v);
                }
            }
            HEADS => {
                self.heads = named!(v, Heads);
                if matches!(self.heads, None | Some(Heads::Other)) {
                    keep = Some(v);
                }
            }
            _ => keep = Some(v),
        }
        if let Some(v) = keep {
            set_raw(&mut self.extra, &mut self.order, Some(code), key, v);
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
        if let Some(code) = edge_code::of(key) {
            self.order.remove(code);
        }
    }
}

impl Asset {
    pub(crate) fn read(&mut self, key: &str, v: Value) {
        use asset_code::{NAME, SRC};
        let Some(code) = asset_code::of(key) else {
            set_raw(&mut self.extra, &mut self.order, None, key, v);
            return;
        };
        self.order.push(code);
        let mut keep = None;
        match code {
            NAME => self.name = text(v).map_err(|v| keep = Some(v)).unwrap_or_default(),
            SRC => match text(v) {
                Ok(s) => self.src = s.into(),
                Err(v) => keep = Some(v),
            },
            _ => {
                self.ratio = number(&v);
                if self.ratio.is_none() {
                    keep = Some(v);
                }
            }
        }
        if let Some(v) = keep {
            set_raw(&mut self.extra, &mut self.order, Some(code), key, v);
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
        use box_code::{CODE, COLOR, DESC, FS, H, ICON, IMG, KIND, NAME, PTS, SHAPE, SW, W, X, Y};
        let code = match self {
            BoxField::Kind(_) => KIND,
            BoxField::Name(_) => NAME,
            BoxField::Desc(_) => DESC,
            BoxField::Code(_) => CODE,
            BoxField::X(_) => X,
            BoxField::Y(_) => Y,
            BoxField::W(_) => W,
            BoxField::H(_) => H,
            BoxField::Shape(_) => SHAPE,
            BoxField::Icon(_) => ICON,
            BoxField::Img(_) => IMG,
            BoxField::Color(_) => COLOR,
            BoxField::Fs(_) => FS,
            BoxField::Sw(_) => SW,
            BoxField::Pts(_) => PTS,
            BoxField::Other(key, _) => return key,
        };
        box_code::name(code)
    }

    /// Reads one entry of a change. Null takes the field away.
    pub(crate) fn from_json(key: &str, v: Value) -> BoxField {
        let gone = v.is_null();
        let mut probe = BoxData::blank(Arc::from(""));
        if !gone {
            probe.read(key, v.clone());
        }
        match box_code::of(key) {
            Some(code) if (code != box_code::ID && code != box_code::KIDS) => {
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
        use edge_code::{COLOR, DASH, FROM, HEAD, HEADS, LABEL, TAIL, TO, VIA};
        let code = match self {
            EdgeField::From(_) => FROM,
            EdgeField::To(_) => TO,
            EdgeField::Label(_) => LABEL,
            EdgeField::Dash(_) => DASH,
            EdgeField::Color(_) => COLOR,
            EdgeField::Tail(_) => TAIL,
            EdgeField::Head(_) => HEAD,
            EdgeField::Via(_) => VIA,
            EdgeField::Heads(_) => HEADS,
            EdgeField::Other(key, _) => return key,
        };
        edge_code::name(code)
    }

    pub(crate) fn from_json(key: &str, v: Value) -> EdgeField {
        let gone = v.is_null();
        let mut probe = EdgeData::blank(Arc::from(""));
        if !gone {
            probe.read(key, v.clone());
        }
        match edge_code::of(key) {
            Some(code) if code != edge_code::ID => {
                if !gone && data::raw(&probe.extra, key).is_some() {
                    EdgeField::Other(key.into(), Some(v))
                } else if gone && (code == edge_code::FROM || code == edge_code::TO) {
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
        use box_code::{CODE, COLOR, DESC, FS, H, ICON, IMG, KIND, NAME, PTS, SHAPE, SW, W, X, Y};
        let some = |s: &String| present.then(|| s.clone());
        let n = |v: f64| present.then_some(v);
        match box_code::of(key) {
            Some(KIND) => BoxField::Kind(present.then_some(self.kind)),
            Some(NAME) => BoxField::Name(some(&self.name)),
            Some(DESC) => BoxField::Desc(some(&self.desc)),
            Some(CODE) => BoxField::Code(some(&self.code)),
            Some(X) => BoxField::X(n(self.x)),
            Some(Y) => BoxField::Y(n(self.y)),
            Some(W) => BoxField::W(n(self.w)),
            Some(H) => BoxField::H(n(self.h)),
            Some(SHAPE) => BoxField::Shape(self.shape.filter(|_| present)),
            Some(ICON) => BoxField::Icon(self.icon.clone().filter(|_| present)),
            Some(IMG) => BoxField::Img(self.img.clone().filter(|_| present)),
            Some(COLOR) => BoxField::Color(self.color.filter(|_| present)),
            Some(FS) => BoxField::Fs(self.fs.filter(|_| present)),
            Some(SW) => BoxField::Sw(self.sw.filter(|_| present)),
            Some(PTS) => BoxField::Pts(self.pts.clone().filter(|_| present)),
            _ => BoxField::Other(key.into(), None),
        }
    }

    /// What a change would have to say to put a field back as it is now.
    fn was(&self, key: &str) -> BoxField {
        if let Some(v) = data::raw(&self.extra, key) {
            return BoxField::Other(key.into(), Some(v.clone()));
        }
        let present = box_code::of(key).is_some_and(|c| self.order.has(c) || self.set_since(c));
        self.field(key, present)
    }

    fn put(&mut self, field: BoxField) {
        use box_code::KIDS;
        let code = box_code::of(field.key());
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
        if let Some(code) = code.filter(|&c| c != KIDS) {
            if gone {
                self.order.remove(code);
            } else {
                self.order.push(code);
            }
        }
    }

    /// The change that takes a known field away.
    fn empty(&self, code: u8) -> BoxField {
        self.field(box_code::name(code), false)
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
        use edge_code::{COLOR, DASH, FROM, HEAD, HEADS, LABEL, TAIL, TO, VIA};
        match edge_code::of(key) {
            Some(FROM) => EdgeField::From(self.from.clone()),
            Some(TO) => EdgeField::To(self.to.clone()),
            Some(LABEL) => EdgeField::Label(self.label.clone().filter(|_| present)),
            Some(DASH) => EdgeField::Dash(self.dash.filter(|_| present)),
            Some(COLOR) => EdgeField::Color(self.color.filter(|_| present)),
            Some(TAIL) => EdgeField::Tail(self.tail.filter(|_| present)),
            Some(HEAD) => EdgeField::Head(self.head.filter(|_| present)),
            Some(VIA) => EdgeField::Via(self.via.clone().filter(|_| present)),
            Some(HEADS) => EdgeField::Heads(self.heads.filter(|_| present)),
            _ => EdgeField::Other(key.into(), None),
        }
    }

    fn was(&self, key: &str) -> EdgeField {
        if let Some(v) = data::raw(&self.extra, key) {
            return EdgeField::Other(key.into(), Some(v.clone()));
        }
        let present = edge_code::of(key).is_some_and(|c| self.order.has(c) || self.set_since(c));
        self.field(key, present)
    }

    fn put(&mut self, field: EdgeField) {
        let code = edge_code::of(field.key());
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

    fn clear(&mut self, code: u8) {
        use edge_code::{COLOR, DASH, HEAD, HEADS, LABEL, TAIL, VIA};
        match code {
            LABEL => self.label = None,
            DASH => self.dash = None,
            COLOR => self.color = None,
            TAIL => self.tail = None,
            HEAD => self.head = None,
            VIA => self.via = None,
            HEADS => self.heads = None,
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
