//! Turns what a model asks for ("put Cache in Orders service, next to Checkout") into changes with positions.
//! It works on a copy, so nothing here touches the person's diagram.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use crate::library::{COLORS, KINDS, LIBRARY};
use crate::model::{
    BoxField, BoxId, BoxPatch, Color, Diagram, EdgeData, EdgeId, EdgePatch, End, Heads, Id, Kind,
    Op, Shape, Tree, UNIT,
};
use crate::{ask, convert, icons, kinds, library, model, shapes, steer, tidy, util};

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
    fn parse(s: &str) -> Side {
        match s {
            "above" => Side::Above,
            "below" => Side::Below,
            "left" => Side::Left,
            "right" => Side::Right,
            other => Side::Other(other.to_owned()),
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
    pub fn action(&self) -> &str {
        match self {
            Edit::Add { .. } => "add",
            Edit::Set { .. } => "set",
            Edit::Move { .. } => "move",
            Edit::Connect { .. } => "connect",
            Edit::SetArrow { .. } => "set_arrow",
            Edit::Delete { .. } => "delete",
            Edit::Tidy { .. } => "tidy",
            Edit::Unknown(s) => s,
        }
    }
}

struct Fields<'a>(&'a Map<String, Value>);

impl Fields<'_> {
    fn text(&self, key: &str) -> Result<Option<String>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("\"{key}\" has to be text.")),
        }
    }

    fn needed(&self, key: &str) -> Result<String, String> {
        self.text(key)?
            .ok_or_else(|| format!("\"{key}\" is missing."))
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(format!("\"{key}\" has to be true or false.")),
        }
    }

    fn path(&self) -> Result<Option<Vec<Stop>>, String> {
        match self.0.get("path") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(list)) => list.iter().map(stop).collect::<Result<_, _>>().map(Some),
            Some(_) => Err("\"path\" has to be a list of places.".to_owned()),
        }
    }
}

fn stop(v: &Value) -> Result<Stop, String> {
    let map = v
        .as_object()
        .ok_or("A point on a path needs either x and y, or beside and side.")?;
    let fields = Fields(map);
    if map.contains_key("beside") {
        let side = match map.get("side") {
            Some(Value::String(s)) => Side::parse(s),
            Some(other) => Side::Other(other.to_string()),
            None => Side::Other("undefined".to_owned()),
        };
        return Ok(Stop::Beside {
            beside: fields.needed("beside")?,
            side,
        });
    }
    let number = |key: &str| map.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN);
    Ok(Stop::At {
        x: number("x"),
        y: number("y"),
    })
}

fn edit(map: &Map<String, Value>) -> Result<Edit, String> {
    let f = Fields(map);
    Ok(match map.get("do").and_then(Value::as_str) {
        Some("add") => Edit::Add {
            into: f.needed("in")?,
            name: f.text("name")?.unwrap_or_default(),
            key: f.text("key")?,
            kind: f.text("type")?,
            description: f.text("description")?,
            code: f.text("code")?,
            color: f.text("color")?,
            icon: f.text("icon")?,
            near: f.text("near")?,
        },
        Some("set") => Edit::Set {
            target: f.needed("box")?,
            name: f.text("name")?,
            kind: f.text("type")?,
            description: f.text("description")?,
            code: f.text("code")?,
            color: f.text("color")?,
            icon: f.text("icon")?,
            given: map
                .iter()
                .filter(|(k, v)| {
                    !v.is_null()
                        && matches!(
                            k.as_str(),
                            "name" | "type" | "description" | "code" | "color" | "icon"
                        )
                })
                .map(|(k, _)| k.clone())
                .collect(),
        },
        Some("move") => Edit::Move {
            target: f.needed("box")?,
            into: f.needed("in")?,
            near: f.text("near")?,
        },
        Some("connect") => Edit::Connect {
            from: f.needed("from")?,
            to: f.needed("to")?,
            label: f.text("label")?,
            dashed: f.flag("dashed")?,
            tail: f.text("tail")?,
            head: f.text("head")?,
            path: f.path()?,
        },
        Some("set_arrow") => Edit::SetArrow {
            arrow: f.needed("arrow")?,
            label: f.text("label")?,
            dashed: f.flag("dashed")?,
            tail: f.text("tail")?,
            head: f.text("head")?,
            path: f.path()?,
        },
        Some("delete") => Edit::Delete {
            target: f.text("box")?,
            arrow: f.text("arrow")?,
        },
        Some("tidy") => Edit::Tidy {
            into: f.needed("in")?,
        },
        Some(other) => Edit::Unknown(other.to_owned()),
        None => Edit::Unknown(
            map.get("do")
                .map_or_else(|| "undefined".to_owned(), Value::to_string),
        ),
    })
}

impl<'de> Deserialize<'de> for Edit {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;

        match Value::deserialize(d)? {
            Value::Object(map) => edit(&map).map_err(D::Error::custom),
            _ => Err(D::Error::custom("A change has to be an object.")),
        }
    }
}

fn refused(i: usize, action: &str, why: &str) -> String {
    format!(
        "Change {} ({action}) does not work, so nothing was suggested. {why}",
        i + 1
    )
}

/// Reads the list of changes as AI apps send it, with a message a model can act on when it does not fit.
pub fn parse_edits(v: &Value) -> Result<Vec<Edit>, String> {
    let list = v.as_array().ok_or("The changes have to be a list.")?;
    list.iter()
        .enumerate()
        .map(|(i, v)| {
            let map = v
                .as_object()
                .ok_or_else(|| refused(i, "?", "A change has to be an object."))?;
            edit(map).map_err(|why| {
                let action = map.get("do").and_then(Value::as_str).unwrap_or("?");
                refused(i, action, &why)
            })
        })
        .collect()
}

/// What a suggestion does to one box or arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// It is new.
    Add,
    /// Its words or looks change.
    Change,
    /// It goes elsewhere.
    Move,
    /// It goes.
    Delete,
}

impl Mark {
    /// `"add"`, `"change"`, `"move"` or `"delete"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Mark::Add => "add",
            Mark::Change => "change",
            Mark::Move => "move",
            Mark::Delete => "delete",
        }
    }
}

/// Marks by the text id of a box or arrow, in the order they were first given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    list: Vec<(Id, Mark)>,
    at: HashMap<Id, usize>,
}

impl Marks {
    /// The mark on this box or arrow.
    pub fn get(&self, id: &str) -> Option<Mark> {
        self.at.get(id).map(|&i| self.list[i].1)
    }

    /// Gives a mark, in place of any there is.
    pub fn set(&mut self, id: Id, mark: Mark) {
        match self.at.get(&id) {
            Some(&i) => self.list[i].1 = mark,
            None => {
                self.at.insert(id.clone(), self.list.len());
                self.list.push((id, mark));
            }
        }
    }

    /// Ids and marks, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Mark)> {
        self.list.iter().map(|(id, m)| (&**id, *m))
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// A suggestion, worked out.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// What accepting it does.
    pub ops: Vec<Op>,
    /// The diagram as it would be, except that what would be deleted is still there, marked.
    pub diagram: Diagram,
    /// By the id of a box or an arrow.
    pub marks: Marks,
    /// Ids of boxes to look inside to see all the changes.
    pub places: Vec<Id>,
    /// One line for each change.
    pub lines: Vec<String>,
    /// Things worth knowing about the result, for the model.
    pub notes: Vec<String>,
}

#[derive(Default)]
struct Look {
    kind: Option<Kind>,
    icon: Option<&'static str>,
    shape: Option<Shape>,
    color: Option<Color>,
    ratio: Option<f64>,
}

fn suggestable(kind: Kind) -> bool {
    !matches!(kind, Kind::Text | Kind::Ink)
}

fn look_of(text: &str) -> Result<Look, String> {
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
        .ok_or_else(|| format!("\"{text}\" is not a type of box. The tool lists them."))
}

fn colour(c: &str) -> Result<Option<Color>, String> {
    if c.is_empty() || c == "none" {
        return Ok(None);
    }
    match Color::parse(c) {
        Color::Other => {
            let all: Vec<&str> = COLORS.iter().map(|(c, _)| c.as_str()).collect();
            Err(format!(
                "\"{c}\" is not a colour. Use {} or none.",
                all.join(", ")
            ))
        }
        found => Ok(Some(found)),
    }
}

fn icon_name(i: &str) -> Result<Option<String>, String> {
    if !i.is_empty() && icons::get(i).is_none() {
        return Err(format!(
            "There is no icon \"{i}\". Icons are named as in Lucide, such as \"shield-check\"."
        ));
    }
    Ok((!i.is_empty()).then(|| i.to_owned()))
}

fn arrow_end(e: &str) -> Result<End, String> {
    match End::parse(e) {
        End::Other => {
            let all: Vec<&str> = End::ALL.iter().map(|e| e.as_str()).collect();
            Err(format!(
                "\"{e}\" is not an arrow end. Use {}.",
                all.join(", ")
            ))
        }
        found => Ok(found),
    }
}

/// A set that keeps the order things were added in.
struct Ordered<T> {
    list: Vec<T>,
    has: HashSet<T>,
}

impl<T: Clone + Eq + Hash> Ordered<T> {
    fn new() -> Self {
        Ordered {
            list: Vec::new(),
            has: HashSet::new(),
        }
    }

    fn add(&mut self, v: T) {
        if self.has.insert(v.clone()) {
            self.list.push(v);
        }
    }
}

struct Path {
    edge: Id,
    path: Vec<Stop>,
    change: usize,
}

/// New boxes in one box, each with the box it should be next to.
type Fresh = Vec<(BoxId, Option<BoxId>)>;

struct Work<'a> {
    d: Diagram,
    ops: Vec<Op>,
    marks: Marks,
    lines: Vec<String>,
    keys: HashMap<String, BoxId>,
    gone: Ordered<BoxId>,
    gone_arrows: Ordered<Id>,
    /// Boxes that need a position, by the box they are in, and what they should be next to.
    loose: Vec<(BoxId, Fresh)>,
    tidied: Ordered<BoxId>,
    places: Ordered<Id>,
    /// Paths wait until every box has its place.
    paths: Vec<Path>,
    ids: &'a mut Vec<String>,
    made: usize,
    /// The change being worked on.
    at: usize,
}

impl Work<'_> {
    fn id(&mut self) -> String {
        if self.made == self.ids.len() {
            self.ids.push(model::uid());
        }
        self.made += 1;
        self.ids[self.made - 1].clone()
    }

    fn run(&mut self, list: Vec<Op>) -> Result<(), String> {
        if !list.is_empty() {
            self.ops.extend(list.iter().cloned());
            self.d.apply(list).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn get(&self, reference: &str) -> Result<BoxId, String> {
        let trimmed = ask::js_trim(reference);
        let key = trimmed.strip_prefix('#').unwrap_or(trimmed);
        let n = match self.keys.get(key) {
            Some(&n) => n,
            None => ask::locate(&self.d, reference)?,
        };
        if self.d.ancestors(n).any(|p| self.gone.has.contains(&p)) {
            return Err(format!(
                "{} is being deleted, so nothing else can use it.",
                ask::tag(&self.d, n)
            ));
        }
        Ok(n)
    }

    fn home(&self, reference: &str) -> Result<BoxId, String> {
        let p = self.get(reference)?;
        let n = &self.d[p];
        if kinds::is_leaf(n.kind) {
            return Err(format!(
                "{} is a {}, which cannot hold boxes.",
                ask::tag(&self.d, p),
                ask::type_label(n).to_lowercase()
            ));
        }
        Ok(p)
    }

    fn mark(&mut self, id: Id, m: Mark) {
        if self.marks.get(&id).is_none() {
            self.marks.set(id, m);
        }
    }

    fn visit(&mut self, mut p: BoxId) {
        // New boxes are seen from the place they were added to.
        while self.marks.get(&self.d[p].id) == Some(Mark::Add) {
            let Some(up) = self.d.up(p) else { break };
            p = up;
        }
        self.places.add(self.d[p].id.clone());
    }

    fn not_in(&self, beside: &str, p: BoxId) -> String {
        format!(
            "{beside} is not in {}, so nothing in there can go next to it.",
            ask::tag(&self.d, p)
        )
    }

    /// The box that `near` names, which has to be in `p`, and not be the box itself.
    fn beside(
        &self,
        p: BoxId,
        n: Option<BoxId>,
        near: Option<&str>,
    ) -> Result<Option<BoxId>, String> {
        let Some(near) = near.filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let beside = self.get(near)?;
        if self.d.up(beside) != Some(p) || Some(beside) == n {
            return Err(self.not_in(&ask::tag(&self.d, beside), p));
        }
        Ok(Some(beside))
    }

    fn settle(&mut self, p: BoxId, n: BoxId, beside: Option<BoxId>) {
        let at = match self.loose.iter().position(|(q, _)| *q == p) {
            Some(at) => at,
            None => {
                self.loose.push((p, Vec::new()));
                self.loose.len() - 1
            }
        };
        let fresh = &mut self.loose[at].1;
        match fresh.iter_mut().find(|(q, _)| *q == n) {
            Some(found) => found.1 = beside,
            None => fresh.push((n, beside)),
        }
    }

    /// How wide a new box should be, going by the ones around it.
    fn width(&self, p: BoxId, kind: Kind, shape: Option<Shape>) -> f64 {
        if kinds::is_row(kind) {
            return 920.0;
        }
        let fresh: HashSet<BoxId> = self
            .loose
            .iter()
            .find(|(q, _)| *q == p)
            .map(|(_, list)| list.iter().map(|f| f.0).collect())
            .unwrap_or_default();
        let mut ws: Vec<f64> = self
            .d
            .kids(p)
            .iter()
            .filter(|&&k| {
                let n = &self.d[k];
                let solid = !kinds::is_leaf(n.kind) && n.kind != Kind::Group;
                !fresh.contains(&k)
                    && solid
                    && !kinds::is_row(n.kind)
                    && !shapes::shape_of(n.shape).bare
            })
            .map(|&k| self.d[k].w)
            .collect();
        ws.sort_by(f64::total_cmp);
        let w = ws.get(ws.len() / 2).copied().unwrap_or(240.0);
        let scale = kinds::kind_of(kind)
            .scale
            .or(shapes::shape_of(shape).scale)
            .unwrap_or(1.0);
        f64::min(w * scale, 600.0)
    }

    /// Rows keep their order from top to bottom, so a new one starts below the others, or below the one it goes next
    /// to. Gives `[w, h, x, y]`.
    fn row_in(&self, p: BoxId, near: Option<&str>) -> Result<[f64; 4], String> {
        let rows: Vec<BoxId> = self
            .d
            .kids(p)
            .iter()
            .copied()
            .filter(|&k| kinds::is_row(self.d[k].kind))
            .collect();
        let beside = match near.filter(|s| !s.is_empty()) {
            Some(near) => Some(self.get(near)?),
            None => None,
        };
        let mut hs: Vec<f64> = rows.iter().map(|&k| self.d[k].h).collect();
        hs.sort_by(f64::total_cmp);
        let h = hs.get(hs.len() / 2).copied().unwrap_or(72.0);
        let y = match beside {
            Some(b) => self.d[b].y + self.d[b].h / 2.0,
            None => rows
                .iter()
                .map(|&k| self.d[k].y + self.d[k].h)
                .reduce(f64::max)
                .unwrap_or(0.0),
        };
        Ok([920.0, h, 40.0, y])
    }

    fn one(&mut self, e: &Edit) -> Result<(), String> {
        match e {
            Edit::Add {
                into,
                name,
                key,
                kind,
                description,
                code,
                color,
                icon,
                near,
            } => {
                let p = self.home(into)?;
                let look = match kind.as_deref().filter(|t| !t.is_empty()) {
                    Some(t) => look_of(t)?,
                    None => Look {
                        kind: Some(library::next_kind(self.d[p].kind).unwrap_or(Kind::Component)),
                        ..Look::default()
                    },
                };
                let kind = look.kind.unwrap_or(Kind::Component);
                let name = ask::clip(name, 2000);
                if ask::js_trim(&name).is_empty() {
                    return Err("Every new box needs a name.".to_owned());
                }
                let w = self.width(p, kind, look.shape);
                let h = w * look.ratio.or(kinds::kind_of(kind).ratio).unwrap_or(0.76);
                let x = (UNIT - w) / 2.0;
                let y = (self.d[p].interior_h() - h) / 2.0;
                let id = self.id();
                let mut n = Tree::new(id.as_str(), kind, x, y, w, h).kids_last();
                n.data.name = name;
                n.data.desc = ask::clip(description.as_deref().unwrap_or(""), 4000);
                n.data.code = ask::clip(code.as_deref().unwrap_or(""), 40000);
                let near = near.as_deref();
                if kinds::is_row(kind) {
                    [n.data.w, n.data.h, n.data.x, n.data.y] = self.row_in(p, near)?;
                }
                n.data.shape = look.shape;
                n.data.icon = icon_name(icon.as_deref().unwrap_or(""))?
                    .or_else(|| look.icon.map(str::to_owned));
                n.data.color = colour(color.as_deref().unwrap_or(""))?.or(look.color);
                let key = key.as_deref().filter(|k| !k.is_empty());
                if let Some(key) = key {
                    if self.keys.contains_key(key) {
                        return Err(format!("Two new boxes have the key \"{key}\"."));
                    }
                    // A box cannot go next to itself.
                    let own = near.is_some_and(|near| {
                        let near = ask::js_trim(near);
                        near.strip_prefix('#').unwrap_or(near) == key
                    });
                    if own {
                        return Err(self.not_in(&format!("{} #{id}", ask::flat(&n.name)), p));
                    }
                }
                let beside = self.beside(p, None, near)?;
                let parent = self.d[p].id.clone();
                self.run(vec![Op::add(parent, n)])?;
                let n = self.d.find(&id).ok_or("The new box was not added.")?;
                if let Some(key) = key {
                    self.keys.insert(key.to_owned(), n);
                }
                self.settle(p, n, beside);
                self.mark(self.d[n].id.clone(), Mark::Add);
                self.visit(p);
                self.lines.push(format!(
                    "Add {} ({}) in {}",
                    ask::tag(&self.d, n),
                    ask::type_label(&self.d[n]).to_lowercase(),
                    ask::path_of(&self.d, p)
                ));
            }
            Edit::Set {
                target,
                name,
                kind,
                description,
                code,
                color,
                icon,
                given,
            } => {
                let n = self.get(target)?;
                if !suggestable(self.d[n].kind) {
                    return Err(format!(
                        "{} cannot be changed this way.",
                        ask::tag(&self.d, n)
                    ));
                }
                let mut v = BoxPatch::new();
                let mut new_name = None;
                if let Some(name) = name {
                    if ask::js_trim(name).is_empty() {
                        return Err("A name cannot be empty.".to_owned());
                    }
                    let name = ask::clip(name, 2000);
                    new_name = Some(name.clone());
                    v = v.name(name);
                }
                if let Some(d) = description {
                    v = v.desc(ask::clip(d, 4000));
                }
                if let Some(c) = code {
                    v = v.code(ask::clip(c, 40000));
                }
                let mut new_icon = None;
                if let Some(t) = kind {
                    let look = look_of(t)?;
                    let kind = look.kind.unwrap_or(Kind::Component);
                    let old = &self.d[n];
                    if n == self.d.root() || kinds::is_leaf(kind) != kinds::is_leaf(old.kind) {
                        return Err(format!("{} cannot become a {t}.", ask::tag(&self.d, n)));
                    }
                    v = v.kind(kind);
                    if !shapes::shape_of(old.shape).bare && !shapes::shape_of(look.shape).bare {
                        v = v.shape(look.shape);
                    }
                    new_icon = look.icon.map(|i| Some(i.to_owned()));
                }
                if let Some(i) = icon {
                    new_icon = Some(icon_name(i)?);
                }
                if let Some(i) = new_icon {
                    v = v.with(BoxField::Icon(i));
                }
                if let Some(c) = color {
                    v = v.color(colour(c)?);
                }
                if v.is_empty() {
                    return Err(format!("Nothing to change on {}.", ask::tag(&self.d, n)));
                }
                let was = ask::tag(&self.d, n);
                let id = self.d[n].id.clone();
                self.run(vec![Op::set(id.clone(), v)])?;
                self.mark(id, Mark::Change);
                self.visit(self.d.up(n).unwrap_or(n));
                let what = given.join(", ");
                self.lines.push(match new_name.filter(|name| *name != was) {
                    Some(_) => format!("Change {was}: {what} (now {})", ask::label(&self.d, n)),
                    None => format!("Change {was}: {what}"),
                });
            }
            Edit::Move { target, into, near } => {
                let n = self.get(target)?;
                let p = self.home(into)?;
                let Some(from) = self.d.up(n).filter(|_| !self.d.inside(p, n)) else {
                    return Err(format!("{} cannot go inside itself.", ask::tag(&self.d, n)));
                };
                let node = &self.d[n];
                let (kind, shape) = (node.kind, node.shape);
                let w = if from == p {
                    node.w
                } else {
                    self.width(p, kind, shape)
                };
                let node = &self.d[n];
                let k = w / node.w;
                let mut place = [w, node.h * k];
                let fs = node.fs.filter(|&v| v != 0.0).map(|v| v * k);
                let sw = node.sw.filter(|&v| v != 0.0).map(|v| v * k);
                let mut at = None;
                let near = near.as_deref();
                if kinds::is_row(kind) {
                    let [w, h, x, y] = self.row_in(p, near)?;
                    place = [w, h];
                    at = Some([x, y]);
                }
                if let Some((_, fresh)) = self.loose.iter_mut().find(|(q, _)| *q == from) {
                    fresh.retain(|f| f.0 != n);
                }
                let beside = self.beside(p, Some(n), near)?;
                self.settle(p, n, beside);
                let id = self.d[n].id.clone();
                if from == p {
                    self.mark(id, Mark::Move);
                } else {
                    let mut v = BoxPatch::new().w(place[0]).h(place[1]);
                    if fs.is_some() {
                        v = v.fs(fs);
                    }
                    if sw.is_some() {
                        v = v.sw(sw);
                    }
                    if let Some([x, y]) = at {
                        v = v.x(x).y(y);
                    }
                    let parent = self.d[p].id.clone();
                    self.run(vec![Op::mv(id.clone(), parent, None, v)])?;
                    self.mark(id, Mark::Move);
                    // An arrow cannot join a box to one that now holds it.
                    for &a in self.d.edges() {
                        if let Some((x, y)) = self.d.ends(a)
                            && (self.d.inside(x, y) || self.d.inside(y, x))
                        {
                            self.gone_arrows.add(self.d[a].id.clone());
                        }
                    }
                }
                self.visit(p);
                self.lines.push(format!(
                    "Move {} to {}",
                    ask::tag(&self.d, n),
                    ask::path_of(&self.d, p)
                ));
            }
            Edit::Connect {
                from,
                to,
                label,
                dashed,
                tail,
                head,
                path,
            } => {
                let a = self.get(from)?;
                let b = self.get(to)?;
                if a == b || self.d.inside(a, b) || self.d.inside(b, a) {
                    return Err(format!(
                        "{} and {} cannot be joined, because one holds the other.",
                        ask::tag(&self.d, a),
                        ask::tag(&self.d, b)
                    ));
                }
                let text = ask::clip(label.as_deref().unwrap_or(""), 400);
                let (from, to) = (self.d[a].id.clone(), self.d[b].id.clone());
                let twice = self.d.edges().iter().any(|&q| {
                    let q = &self.d[q];
                    q.from == from
                        && q.to == to
                        && q.label.as_deref().unwrap_or("") == text
                        && !self.gone_arrows.has.contains(&q.id)
                });
                if twice {
                    return Err(format!(
                        "{} already has that arrow to {}.",
                        ask::tag(&self.d, a),
                        ask::tag(&self.d, b)
                    ));
                }
                let id: Id = Arc::from(self.id());
                let mut edge = EdgeData::new(id.clone(), from, to).with_label(text.clone());
                if *dashed == Some(true) {
                    edge.dash = Some(1.0);
                }
                let set = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.is_empty());
                if set(tail) || set(head) {
                    edge.tail = Some(arrow_end(tail.as_deref().unwrap_or("none"))?);
                    edge.head = Some(arrow_end(head.as_deref().unwrap_or("arrow"))?);
                }
                self.run(vec![Op::eadd(edge)])?;
                if let Some(path) = path.as_ref().filter(|p| !p.is_empty()) {
                    self.paths.push(Path {
                        edge: id.clone(),
                        path: path.clone(),
                        change: self.at,
                    });
                }
                self.mark(id, Mark::Add);
                self.visit(self.d.shared(a, b));
                let words = if text.is_empty() {
                    String::new()
                } else {
                    format!(": \"{text}\"")
                };
                self.lines.push(format!(
                    "Connect {} to {}{words}",
                    ask::tag(&self.d, a),
                    ask::tag(&self.d, b)
                ));
            }
            Edit::SetArrow {
                arrow,
                label,
                dashed,
                tail,
                head,
                path,
            } => {
                let a = ask::locate_arrow(&self.d, arrow)?;
                let edge = &self.d[a];
                let id = edge.id.clone();
                let mut v = EdgePatch::new();
                if let Some(l) = label {
                    v = v.label(Some(ask::clip(l, 400)));
                }
                if let Some(d) = dashed {
                    v = v.dash(d.then_some(1.0));
                }
                let set = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.is_empty());
                if set(tail) || set(head) {
                    let was_tail = if edge.heads == Some(Heads::Both) {
                        "arrow"
                    } else {
                        "none"
                    };
                    let was_head = if edge.heads == Some(Heads::Neither) {
                        "none"
                    } else {
                        "arrow"
                    };
                    let tail = arrow_end(
                        tail.as_deref()
                            .or(ask::end_text(edge, "tail", edge.tail))
                            .unwrap_or(was_tail),
                    )?;
                    let head = arrow_end(
                        head.as_deref()
                            .or(ask::end_text(edge, "head", edge.head))
                            .unwrap_or(was_head),
                    )?;
                    v = v.tail(Some(tail)).head(Some(head)).heads(None);
                }
                if v.is_empty() && path.is_none() {
                    return Err("Nothing to change on that arrow.".to_owned());
                }
                if let Some(path) = path {
                    self.paths.retain(|p| p.edge != id);
                    if path.is_empty() {
                        v = v.via(None);
                    } else {
                        self.paths.push(Path {
                            edge: id.clone(),
                            path: path.clone(),
                            change: self.at,
                        });
                    }
                }
                self.run(vec![Op::eset(id.clone(), v)])?;
                self.mark(id, Mark::Change);
                let (x, y) = self.ends(a)?;
                self.visit(self.d.shared(x, y));
                self.lines.push(format!(
                    "Change the arrow from {} to {}",
                    ask::tag(&self.d, x),
                    ask::tag(&self.d, y)
                ));
            }
            Edit::Delete { target, arrow } => {
                let target = target.as_deref().filter(|s| !s.is_empty());
                let arrow = arrow.as_deref().filter(|s| !s.is_empty());
                let target = match (target, arrow) {
                    (None, Some(arrow)) => {
                        let a = ask::locate_arrow(&self.d, arrow)?;
                        let (x, y) = self.ends(a)?;
                        self.gone_arrows.add(self.d[a].id.clone());
                        self.visit(self.d.shared(x, y));
                        let words = match self.d[a].label.as_deref().filter(|l| !l.is_empty()) {
                            Some(l) => format!(" \"{l}\""),
                            None => String::new(),
                        };
                        self.lines.push(format!(
                            "Delete the arrow from {} to {}{words}",
                            ask::tag(&self.d, x),
                            ask::tag(&self.d, y)
                        ));
                        return Ok(());
                    }
                    (Some(target), None) => target,
                    _ => return Err("Delete needs either a box or an arrow.".to_owned()),
                };
                let n = self.get(target)?;
                let Some(p) = self.d.up(n) else {
                    return Err("The outermost box cannot be deleted.".to_owned());
                };
                let mut inside = 0;
                for q in self.d.walk(n) {
                    if self.marks.get(&self.d[q].id) == Some(Mark::Add) {
                        return Err(format!(
                            "{} holds something this same suggestion adds.",
                            ask::tag(&self.d, n)
                        ));
                    }
                    inside += 1;
                }
                inside -= 1;
                self.gone.add(n);
                self.visit(p);
                let rest = if inside > 0 {
                    format!(" and the {inside} inside it")
                } else {
                    String::new()
                };
                self.lines
                    .push(format!("Delete {}{rest}", ask::tag(&self.d, n)));
            }
            Edit::Tidy { into } => {
                let p = self.home(into)?;
                self.tidied.add(p);
                self.visit(p);
                self.lines
                    .push(format!("Tidy {}", ask::path_of(&self.d, p)));
            }
            Edit::Unknown(what) => return Err(format!("\"{what}\" is not a kind of change.")),
        }
        Ok(())
    }

    fn ends(&self, a: EdgeId) -> Result<(BoxId, BoxId), String> {
        self.d
            .ends(a)
            .ok_or_else(|| "That arrow has lost an end.".to_owned())
    }

    /// Works out where the new boxes go.
    fn place_boxes(&mut self) -> Result<(), String> {
        // A new table or class is as tall as its rows need.
        for n in self.d.by_age() {
            let node = &self.d[n];
            if self.marks.get(&node.id) == Some(Mark::Add) && kinds::kind_of(node.kind).list {
                let kids = node.kids();
                let rows = kids
                    .iter()
                    .filter(|&&k| kinds::is_row(self.d[k].kind))
                    .count();
                if rows > 0 && rows == kids.len() {
                    let h = (node.w * f64::max(108.0 + 72.0 * rows as f64, 300.0)) / UNIT;
                    let id = node.id.clone();
                    self.run(vec![Op::set(id, BoxPatch::new().h(h))])?;
                }
            }
        }
        for (p, fresh) in std::mem::take(&mut self.loose) {
            if self.tidied.has.contains(&p) {
                continue;
            }
            let solid: Vec<BoxId> = self
                .d
                .kids(p)
                .iter()
                .copied()
                .filter(|&k| !kinds::is_leaf(self.d[k].kind))
                .collect();
            let new: HashSet<BoxId> = fresh.iter().map(|f| f.0).collect();
            let settled = solid.iter().any(|k| !new.contains(k));
            let mut unplaced = new;
            let rows = solid.iter().all(|&k| kinds::is_row(self.d[k].kind));
            if solid.len() > 1 && (!settled || rows) {
                self.run(tidy::tidy_ops(&self.d, p, &solid, false))?;
                for k in &solid {
                    unplaced.remove(k);
                }
            }
            let joins = self.d.links_between_kids(p);
            // The joins of each box, so that many new boxes do not each go through all of them.
            let mut joined: HashMap<BoxId, Vec<BoxId>> = HashMap::new();
            for (a, b) in joins {
                joined.entry(a).or_default().push(b);
                if a != b {
                    joined.entry(b).or_default().push(a);
                }
            }
            for &(n, near) in &fresh {
                if !unplaced.contains(&n) {
                    continue;
                }
                let mates: Vec<BoxId> = match near {
                    Some(near) => vec![near],
                    None => joined
                        .get(&n)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|k| !unplaced.contains(k))
                        .collect(),
                };
                let others: Vec<BoxId> = self
                    .d
                    .kids(p)
                    .iter()
                    .copied()
                    .filter(|&k| k != n && !unplaced.contains(&k))
                    .collect();
                let v = spot(&self.d, p, n, &others, &mates);
                unplaced.remove(&n);
                match v {
                    Some(v) => {
                        let id = self.d[n].id.clone();
                        self.run(vec![Op::set(id, v)])?;
                    }
                    None => {
                        self.run(tidy::tidy_ops(&self.d, p, &solid, false))?;
                        self.lines.push(format!(
                            "Rearrange {} to make room",
                            ask::path_of(&self.d, p)
                        ));
                        break;
                    }
                }
            }
        }
        for p in std::mem::take(&mut self.tidied.list) {
            let mut list: Vec<BoxId> = self
                .d
                .kids(p)
                .iter()
                .copied()
                .filter(|&k| !kinds::is_leaf(self.d[k].kind) && !self.gone.has.contains(&k))
                .collect();
            if list.len() > 1 && list.iter().all(|&k| kinds::is_row(self.d[k].kind)) {
                // The same height for every row, and in a class, fields above methods.
                let first = kinds::kind_of(self.d[p].kind).first;
                let after = |k: BoxId| first.is_some_and(|f| self.d[k].kind != f);
                list.sort_by(|&a, &b| {
                    after(a)
                        .cmp(&after(b))
                        .then(self.d[a].y.total_cmp(&self.d[b].y))
                });
                let ops = list
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| {
                        let v = BoxPatch::new().y(i as f64 * 72.0).h(72.0);
                        Op::set(self.d[k].id.clone(), v)
                    })
                    .collect();
                self.run(ops)?;
            }
            self.run(tidy::tidy_ops(&self.d, p, &list, false))?;
        }
        Ok(())
    }

    /// Works out where the lines go, and notes what still passes behind something.
    fn route_lines(&mut self, edits: &[Edit]) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        for Path { edge, path, change } in std::mem::take(&mut self.paths) {
            if self.gone_arrows.has.contains(&edge) {
                continue;
            }
            let Some(e) = self.d.find_edge(&edge) else {
                continue;
            };
            let Some((a, b)) = self.d.ends(e) else {
                continue;
            };
            let lost = [a, b]
                .iter()
                .any(|&n| self.d.ancestors(n).any(|q| self.gone.has.contains(&q)));
            if lost {
                continue;
            }
            path.iter()
                .map(|s| self.stop_at(e, s))
                .collect::<Result<Vec<_>, _>>()
                .and_then(|via| {
                    let v = EdgePatch::new().via(Some(via.into()));
                    self.run(vec![Op::eset(edge.clone(), v)])
                })
                .map_err(|why| refused(change, edits[change].action(), &why))?;
            let over: Vec<String> = steer::behind(&self.d, e)
                .into_iter()
                .filter(|n| !self.gone.has.contains(n))
                .map(|n| ask::tag(&self.d, n))
                .collect();
            if !over.is_empty() {
                notes.push(format!(
                    "The arrow from {} to {} still passes behind {}.",
                    ask::tag(&self.d, a),
                    ask::tag(&self.d, b),
                    over.join(", ")
                ));
            }
        }
        Ok(notes)
    }

    /// A place on the way of an arrow, in the units its points are in.
    fn stop_at(&self, e: EdgeId, s: &Stop) -> Result<[f64; 2], String> {
        let top = self.d.edge_top(e).ok_or("That arrow has lost an end.")?;
        let (beside, side) = match s {
            Stop::At { x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(
                        "A point on a path needs either x and y, or beside and side.".to_owned(),
                    );
                }
                return Ok([*x, *y]);
            }
            Stop::Beside { beside, side } => (beside, side),
        };
        let d = &self.d;
        let n = self.get(beside)?;
        let Some(p) = d.up(n).filter(|_| n != top && d.inside(n, top)) else {
            return Err(format!(
                "{} is not in {}, which holds both ends of the arrow, so it cannot pass beside it.",
                ask::tag(d, n),
                ask::tag(d, top)
            ));
        };
        let away: [f64; 2] = match side {
            Side::Above => [0.0, -1.0],
            Side::Below => [0.0, 1.0],
            Side::Left => [-1.0, 0.0],
            Side::Right => [1.0, 0.0],
            Side::Other(s) => {
                return Err(format!(
                    "\"{s}\" is not a side. Use above, below, left or right."
                ));
            }
        };
        let of = &d[n];
        // Halfway to whatever is next to it on that side, or a little way off.
        let mut room = UNIT * 0.026;
        for &k in d.kids(p) {
            let other = &d[k];
            if k == n || kinds::is_leaf(other.kind) {
                continue;
            }
            let (gap, apart) = if away[0] != 0.0 {
                (
                    if away[0] > 0.0 {
                        other.x - of.x - of.w
                    } else {
                        of.x - other.x - other.w
                    },
                    other.y >= of.y + of.h || of.y >= other.y + other.h,
                )
            } else {
                (
                    if away[1] > 0.0 {
                        other.y - of.y - of.h
                    } else {
                        of.y - other.y - other.h
                    },
                    other.x >= of.x + of.w || of.x >= other.x + other.w,
                )
            };
            if !apart && gap > 0.0 {
                room = f64::min(room, gap / 2.0);
            }
        }
        let at = [
            of.x + of.w / 2.0 + away[0] * (of.w / 2.0 + room),
            of.y + of.h / 2.0 + away[1] * (of.h / 2.0 + room),
        ];
        Ok(d.convert(at, p, top).map(|v| convert::to_fixed(v, 3)))
    }
}

/// A free place for a box, close to the ones it belongs with. `None` when there is no room.
fn spot(d: &Diagram, p: BoxId, n: BoxId, others: &[BoxId], mates: &[BoxId]) -> Option<BoxPatch> {
    let open = p == d.root();
    let height = d[p].interior_h();
    let n = &d[n];
    if others.is_empty() {
        // Alone in there: in the middle, below the title.
        let head = if open {
            0.0
        } else {
            f64::min(70.0, height * 0.2)
        };
        let k = if open {
            1.0
        } else {
            f64::min(
                1.0,
                f64::min((UNIT * 0.8) / n.w, ((height - head) * 0.75) / n.h),
            )
        };
        return Some(
            BoxPatch::new()
                .w(n.w * k)
                .h(n.h * k)
                .x((UNIT - n.w * k) / 2.0)
                .y(head + (height - head - n.h * k) / 2.0),
        );
    }
    let group = if mates.is_empty() { others } else { mates };
    let count = group.len() as f64;
    let cx = group.iter().fold(0.0, |s, &k| s + d[k].x + d[k].w / 2.0) / count;
    let cy = group.iter().fold(0.0, |s, &k| s + d[k].y + d[k].h / 2.0) / count;
    let shrink: &[f64] = if open {
        &[1.0]
    } else {
        &[1.0, 0.85, 0.7, 0.55]
    };
    let least_of =
        |f: &dyn Fn(BoxId) -> f64| others.iter().map(|&o| f(o)).fold(f64::INFINITY, f64::min);
    let most_of = |f: &dyn Fn(BoxId) -> f64| {
        others
            .iter()
            .map(|&o| f(o))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (left, top) = (least_of(&|o| d[o].x), least_of(&|o| d[o].y));
    let (right, bottom) = (most_of(&|o| d[o].x + d[o].w), most_of(&|o| d[o].y + d[o].h));
    // Looking at every box for every place is slow in a crowded box, so they are sorted by their left edges.
    let mut by_left: Vec<(f64, f64, f64, f64)> = others
        .iter()
        .map(|&o| (d[o].x, d[o].y, d[o].w, d[o].h))
        .collect();
    by_left.sort_by(|a, b| a.0.total_cmp(&b.0));
    let widest = by_left.iter().map(|o| o.2).fold(0.0, f64::max);
    for &k in shrink {
        let (w, h) = (n.w * k, n.h * k);
        let gap = f64::min(w, h) * 0.45;
        let least = gap * 0.5;
        let (x0, y0, x1, y1) = if open {
            (left - w - gap, top - h - gap, right + gap, bottom + gap)
        } else {
            (
                25.0,
                f64::min(70.0, height * 0.2) + 12.0,
                UNIT - 25.0 - w,
                height - 20.0 - h,
            )
        };
        if x1 < x0 || y1 < y0 {
            continue;
        }
        // x, y, and how much worse than its distance it is.
        let mut tries: Vec<(f64, f64, f64)> = Vec::new();
        for &m in mates {
            let m = &d[m];
            let mx = m.x + (m.w - w) / 2.0;
            let my = m.y + (m.h - h) / 2.0;
            tries.extend([
                (m.x + m.w + gap, my, 0.7),
                (mx, m.y + m.h + gap, 0.7),
                (m.x - w - gap, my, 0.75),
                (mx, m.y - h - gap, 0.75),
            ]);
        }
        for i in 0..=36 {
            for j in 0..=36 {
                tries.push((
                    x0 + ((x1 - x0) * f64::from(i)) / 36.0,
                    y0 + ((y1 - y0) * f64::from(j)) / 36.0,
                    1.0,
                ));
            }
        }
        let mut best: Option<(f64, f64, f64)> = None;
        for (x, y, worse) in tries {
            if x < x0 - 0.01 || y < y0 - 0.01 || x > x1 + 0.01 || y > y1 + 0.01 {
                continue;
            }
            let cost = convert::js_hypot(x + w / 2.0 - cx, y + h / 2.0 - cy) * worse;
            if best.is_some_and(|b| cost >= b.2) {
                continue;
            }
            // Boxes that start further left than this cannot reach the place.
            let from = by_left.partition_point(|o| o.0 < x - widest - least - 1.0);
            let taken = by_left[from..]
                .iter()
                .take_while(|o| o.0 < x + w + least)
                .any(|&(ox, oy, ow, oh)| {
                    x < ox + ow + least
                        && ox < x + w + least
                        && y < oy + oh + least
                        && oy < y + h + least
                });
            if !taken {
                best = Some((x, y, cost));
            }
        }
        if let Some((x, y, _)) = best {
            let mut v = BoxPatch::new()
                .x(util::clamp(x, x0, x1))
                .y(util::clamp(y, y0, y1))
                .w(w)
                .h(h);
            if let Some(fs) = n.fs.filter(|&v| v != 0.0) {
                v = v.fs(Some(fs * k));
            }
            if let Some(sw) = n.sw.filter(|&v| v != 0.0) {
                v = v.sw(Some(sw * k));
            }
            return Some(v);
        }
    }
    None
}

/// Works out a suggestion on a copy of the diagram. `ids` keeps the ids of new boxes and arrows the same when a
/// suggestion is worked out again: they are taken from it in order, and more are added to it as needed.
pub fn propose(truth: &Diagram, edits: &[Edit], ids: &mut Vec<String>) -> Result<Proposal, String> {
    if edits.is_empty() {
        return Err("There are no changes in that.".to_owned());
    }
    // A fresh copy, so that boxes are found in the order they are in.
    let arrows = truth
        .edges()
        .iter()
        .map(|&e| truth[e].data.clone())
        .collect();
    let d = Diagram::new(truth.tree(truth.root()), arrows, truth.assets().clone())
        .map_err(|e| e.to_string())?;
    let mut work = Work {
        d,
        ops: Vec::new(),
        marks: Marks::default(),
        lines: Vec::new(),
        keys: HashMap::new(),
        gone: Ordered::new(),
        gone_arrows: Ordered::new(),
        loose: Vec::new(),
        tidied: Ordered::new(),
        places: Ordered::new(),
        paths: Vec::new(),
        ids,
        made: 0,
        at: 0,
    };
    for (i, e) in edits.iter().enumerate() {
        work.at = i;
        work.one(e).map_err(|why| refused(i, e.action(), &why))?;
    }
    work.place_boxes()?;
    let notes = work.route_lines(edits)?;

    // Deletions come last, and are left out of the diagram so that the person can see what would go.
    let d = &work.d;
    let top: Vec<BoxId> = work
        .gone
        .list
        .iter()
        .copied()
        .filter(|&n| {
            !d.up(n)
                .is_some_and(|up| d.ancestors(up).any(|q| work.gone.has.contains(&q)))
        })
        .collect();
    for e in d.touching(&top) {
        work.gone_arrows.add(d[e].id.clone());
    }
    for a in work.gone_arrows.list {
        work.marks.set(a.clone(), Mark::Delete);
        work.ops.push(Op::edel(a));
    }
    for n in top {
        let id = work.d[n].id.clone();
        work.marks.set(id.clone(), Mark::Delete);
        work.ops.push(Op::del(id));
    }
    Ok(Proposal {
        ops: work.ops,
        diagram: work.d,
        marks: work.marks,
        places: work.places.list,
        lines: work.lines,
        notes,
    })
}
