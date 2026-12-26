//! Makes one change to the copy of the diagram.

use std::sync::Arc;

use super::look::{self, Look};
use super::work::{Path, Work};
use super::{Edit, Mark};
use crate::model::{BoxField, BoxPatch, EdgeData, EdgePatch, Heads, Id, Kind, Op, Tree, UNIT};
use crate::{ask, kinds, library, shapes};

impl Work<'_> {
    pub(super) fn one(&mut self, e: &Edit) -> Result<(), String> {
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
                    Some(t) => look::look_of(t)?,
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
                n.data.icon = look::icon_name(icon.as_deref().unwrap_or(""))?
                    .or_else(|| look.icon.map(str::to_owned));
                n.data.color = look::colour(color.as_deref().unwrap_or(""))?.or(look.color);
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
                if !look::suggestable(self.d[n].kind) {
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
                    let look = look::look_of(t)?;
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
                    new_icon = Some(look::icon_name(i)?);
                }
                if let Some(i) = new_icon {
                    v = v.with(BoxField::Icon(i));
                }
                if let Some(c) = color {
                    v = v.color(look::colour(c)?);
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
                    edge.tail = Some(look::arrow_end(tail.as_deref().unwrap_or("none"))?);
                    edge.head = Some(look::arrow_end(head.as_deref().unwrap_or("arrow"))?);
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
                    let tail = look::arrow_end(
                        tail.as_deref()
                            .or(ask::end_text(edge, "tail", edge.tail))
                            .unwrap_or(was_tail),
                    )?;
                    let head = look::arrow_end(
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
}
