//! Makes one change to the copy of the diagram.

use std::sync::Arc;

use super::look::{self, Look};
use super::refusal::Refusal;
use super::work::{PendingPath, Work};
use super::{Edit, Mark};
use crate::model::{BoxField, BoxPatch, EdgeData, EdgePatch, Heads, Id, Kind, Op, Tree, UNIT};
use crate::{ask, kinds, library, shapes};

impl Work<'_> {
    pub(super) fn one(&mut self, edit: &Edit) -> Result<(), Refusal> {
        match edit {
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
                let home = self.home(into)?;
                let look = match kind.as_deref().filter(|text| !text.is_empty()) {
                    Some(text) => look::look_of(text)?,
                    None => Look {
                        kind: Some(
                            library::next_kind(self.diagram[home].kind).unwrap_or(Kind::Component),
                        ),
                        ..Look::default()
                    },
                };
                let kind = look.kind.unwrap_or(Kind::Component);
                let name = ask::clip(name, 2000);
                if ask::js_trim(&name).is_empty() {
                    return Err(Refusal::NameNeeded);
                }
                let w = self.width(home, kind, look.shape);
                let h = w * look
                    .ratio
                    .or_else(|| kinds::kind_of(kind).ratio)
                    .unwrap_or(0.76);
                let x = (UNIT - w) / 2.0;
                let y = (self.diagram[home].interior_h() - h) / 2.0;
                let id = self.id();
                let mut tree = Tree::new(id.as_str(), kind, x, y, w, h).kids_last();
                tree.data.name = name;
                tree.data.description = ask::clip(description.as_deref().unwrap_or(""), 4000);
                tree.data.code = ask::clip(code.as_deref().unwrap_or(""), 40000);
                let near = near.as_deref();
                if kinds::is_row(kind) {
                    let row = self.row_in(home, near)?;
                    (tree.data.x, tree.data.y, tree.data.w, tree.data.h) =
                        (row.x, row.y, row.w, row.h);
                }
                tree.data.shape = look.shape;
                tree.data.icon = look::icon_name(icon.as_deref().unwrap_or(""))?
                    .or_else(|| look.icon.map(str::to_owned));
                tree.data.color = look::colour(color.as_deref().unwrap_or(""))?.or(look.color);
                let key = key.as_deref().filter(|k| !k.is_empty());
                if let Some(key) = key {
                    if self.keys.contains_key(key) {
                        return Err(Refusal::KeyTwice(key.to_owned()));
                    }
                    // A box cannot go next to itself.
                    let own = near.is_some_and(|near| {
                        let near = ask::js_trim(near);
                        near.strip_prefix('#').unwrap_or(near) == key
                    });
                    if own {
                        return Err(
                            self.not_beside(format!("{} #{id}", ask::flat(&tree.name)), home)
                        );
                    }
                }
                let beside = self.beside(home, None, near)?;
                let parent = Arc::clone(&self.diagram[home].id);
                self.run(vec![Op::add(parent, tree)])?;
                let node = self.diagram.find(&id).ok_or(Refusal::NotAdded)?;
                if let Some(key) = key {
                    self.keys.insert(key.to_owned(), node);
                }
                self.settle(home, node, beside);
                self.mark(Arc::clone(&self.diagram[node].id), Mark::Add);
                self.visit(home);
                self.lines.push(format!(
                    "Add {} ({}) in {}",
                    ask::tag(&self.diagram, node),
                    ask::type_label(&self.diagram[node]).to_lowercase(),
                    ask::path_of(&self.diagram, home)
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
                let target_box = self.get(target)?;
                if !look::suggestable(self.diagram[target_box].kind) {
                    return Err(Refusal::CannotChange(ask::tag(&self.diagram, target_box)));
                }
                let mut patch = BoxPatch::new();
                let mut new_name = None;
                if let Some(name) = name {
                    if ask::js_trim(name).is_empty() {
                        return Err(Refusal::EmptyName);
                    }
                    let name = ask::clip(name, 2000);
                    new_name = Some(name.clone());
                    patch = patch.name(name);
                }
                if let Some(desc) = description {
                    patch = patch.description(ask::clip(desc, 4000));
                }
                if let Some(value) = code {
                    patch = patch.code(ask::clip(value, 40000));
                }
                let mut new_icon = None;
                if let Some(type_name) = kind {
                    let look = look::look_of(type_name)?;
                    let kind = look.kind.unwrap_or(Kind::Component);
                    let old = &self.diagram[target_box];
                    if target_box == self.diagram.root()
                        || kinds::is_leaf(kind) != kinds::is_leaf(old.kind)
                    {
                        return Err(Refusal::CannotBecome {
                            name: ask::tag(&self.diagram, target_box),
                            type_name: type_name.clone(),
                        });
                    }
                    patch = patch.kind(kind);
                    if !shapes::shape_of(old.shape).bare && !shapes::shape_of(look.shape).bare {
                        patch = patch.shape(look.shape);
                    }
                    new_icon = look.icon.map(|icon| Some(icon.to_owned()));
                }
                if let Some(icon) = icon {
                    new_icon = Some(look::icon_name(icon)?);
                }
                if let Some(icon) = new_icon {
                    patch = patch.with(BoxField::Icon(icon));
                }
                if let Some(value) = color {
                    patch = patch.color(look::colour(value)?);
                }
                if patch.is_empty() {
                    return Err(Refusal::NothingToChange(ask::tag(
                        &self.diagram,
                        target_box,
                    )));
                }
                let was = ask::tag(&self.diagram, target_box);
                let id = Arc::clone(&self.diagram[target_box].id);
                self.run(vec![Op::set(Arc::clone(&id), patch)])?;
                self.mark(id, Mark::Change);
                self.visit(self.diagram.up(target_box).unwrap_or(target_box));
                let what = given.join(", ");
                self.lines.push(match new_name.filter(|name| *name != was) {
                    Some(_) => format!(
                        "Change {was}: {what} (now {})",
                        ask::label(&self.diagram, target_box)
                    ),
                    None => format!("Change {was}: {what}"),
                });
            }
            Edit::Move { target, into, near } => {
                let node = self.get(target)?;
                let home = self.home(into)?;
                let Some(from) = self
                    .diagram
                    .up(node)
                    .filter(|_| !self.diagram.inside(home, node))
                else {
                    return Err(Refusal::InsideItself(ask::tag(&self.diagram, node)));
                };
                let data = &self.diagram[node];
                let (kind, shape) = (data.kind, data.shape);
                let w = if from == home {
                    data.w
                } else {
                    self.width(home, kind, shape)
                };
                let data = &self.diagram[node];
                let scale = w / data.w;
                let mut place = [w, data.h * scale];
                let font_size = data.font_size.filter(|&v| v != 0.0).map(|v| v * scale);
                let stroke_width = data.stroke_width.filter(|&v| v != 0.0).map(|v| v * scale);
                let mut at = None;
                let near = near.as_deref();
                if kinds::is_row(kind) {
                    let row = self.row_in(home, near)?;
                    place = [row.w, row.h];
                    at = Some([row.x, row.y]);
                }
                if let Some(loose) = self.loose.iter_mut().find(|loose| loose.home == from) {
                    loose.newcomers.retain(|newcomer| newcomer.id != node);
                }
                let beside = self.beside(home, Some(node), near)?;
                self.settle(home, node, beside);
                let id = Arc::clone(&self.diagram[node].id);
                if from == home {
                    self.mark(id, Mark::Move);
                } else {
                    let mut patch = BoxPatch::new().w(place[0]).h(place[1]);
                    if font_size.is_some() {
                        patch = patch.font_size(font_size);
                    }
                    if stroke_width.is_some() {
                        patch = patch.stroke_width(stroke_width);
                    }
                    if let Some([x, y]) = at {
                        patch = patch.x(x).y(y);
                    }
                    let parent = Arc::clone(&self.diagram[home].id);
                    self.run(vec![Op::mv(Arc::clone(&id), parent, None, patch)])?;
                    self.mark(id, Mark::Move);
                    // An arrow cannot join a box to one that now holds it.
                    for &edge in self.diagram.edges() {
                        if let Some((x, y)) = self.diagram.ends(edge)
                            && (self.diagram.inside(x, y) || self.diagram.inside(y, x))
                        {
                            self.gone_arrows.add(Arc::clone(&self.diagram[edge].id));
                        }
                    }
                }
                self.visit(home);
                self.lines.push(format!(
                    "Move {} to {}",
                    ask::tag(&self.diagram, node),
                    ask::path_of(&self.diagram, home)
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
                let start = self.get(from)?;
                let end = self.get(to)?;
                if start == end
                    || self.diagram.inside(start, end)
                    || self.diagram.inside(end, start)
                {
                    return Err(Refusal::OneHoldsTheOther {
                        from: ask::tag(&self.diagram, start),
                        to: ask::tag(&self.diagram, end),
                    });
                }
                let text = ask::clip(label.as_deref().unwrap_or(""), 400);
                let (from, to) = (
                    Arc::clone(&self.diagram[start].id),
                    Arc::clone(&self.diagram[end].id),
                );
                let twice = self.diagram.edges().iter().any(|&other| {
                    let other = &self.diagram[other];
                    other.from == from
                        && other.to == to
                        && other.label.as_deref().unwrap_or("") == text
                        && !self.gone_arrows.has.contains(&other.id)
                });
                if twice {
                    return Err(Refusal::ArrowTwice {
                        from: ask::tag(&self.diagram, start),
                        to: ask::tag(&self.diagram, end),
                    });
                }
                let id: Id = Arc::from(self.id());
                let mut edge = EdgeData::new(Arc::clone(&id), from, to).with_label(text.clone());
                if *dashed == Some(true) {
                    edge.dash = Some(1.0);
                }
                let set =
                    |value: &Option<String>| value.as_deref().is_some_and(|text| !text.is_empty());
                if set(tail) || set(head) {
                    edge.tail = Some(look::arrow_end(tail.as_deref().unwrap_or("none"))?);
                    edge.head = Some(look::arrow_end(head.as_deref().unwrap_or("arrow"))?);
                }
                self.run(vec![Op::eadd(edge)])?;
                if let Some(path) = path.as_ref().filter(|p| !p.is_empty()) {
                    self.paths.push(PendingPath {
                        edge: Arc::clone(&id),
                        stops: path.clone(),
                        change: self.change,
                    });
                }
                self.mark(id, Mark::Add);
                self.visit(self.diagram.shared(start, end));
                let words = if text.is_empty() {
                    String::new()
                } else {
                    format!(": \"{text}\"")
                };
                self.lines.push(format!(
                    "Connect {} to {}{words}",
                    ask::tag(&self.diagram, start),
                    ask::tag(&self.diagram, end)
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
                let found = ask::locate_arrow(&self.diagram, arrow).map_err(Refusal::Lookup)?;
                let edge = &self.diagram[found];
                let id = Arc::clone(&edge.id);
                let mut patch = EdgePatch::new();
                if let Some(words) = label {
                    patch = patch.label(Some(ask::clip(words, 400)));
                }
                if let Some(dashed) = dashed {
                    patch = patch.dash(dashed.then_some(1.0));
                }
                let set = |patch: &Option<String>| patch.as_deref().is_some_and(|s| !s.is_empty());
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
                            .or_else(|| ask::end_text(edge, "tail", edge.tail))
                            .unwrap_or(was_tail),
                    )?;
                    let head = look::arrow_end(
                        head.as_deref()
                            .or_else(|| ask::end_text(edge, "head", edge.head))
                            .unwrap_or(was_head),
                    )?;
                    patch = patch.tail(Some(tail)).head(Some(head)).heads(None);
                }
                if patch.is_empty() && path.is_none() {
                    return Err(Refusal::NothingToChangeOnArrow);
                }
                if let Some(path) = path {
                    self.paths.retain(|p| p.edge != id);
                    if path.is_empty() {
                        patch = patch.via(None);
                    } else {
                        self.paths.push(PendingPath {
                            edge: Arc::clone(&id),
                            stops: path.clone(),
                            change: self.change,
                        });
                    }
                }
                self.run(vec![Op::eset(Arc::clone(&id), patch)])?;
                self.mark(id, Mark::Change);
                let (start, end) = self.ends(found)?;
                self.visit(self.diagram.shared(start, end));
                self.lines.push(format!(
                    "Change the arrow from {} to {}",
                    ask::tag(&self.diagram, start),
                    ask::tag(&self.diagram, end)
                ));
            }
            Edit::Delete { target, arrow } => {
                let target = target.as_deref().filter(|text| !text.is_empty());
                let arrow = arrow.as_deref().filter(|text| !text.is_empty());
                let target = match (target, arrow) {
                    (None, Some(arrow)) => {
                        let found =
                            ask::locate_arrow(&self.diagram, arrow).map_err(Refusal::Lookup)?;
                        let (start, end) = self.ends(found)?;
                        self.gone_arrows.add(Arc::clone(&self.diagram[found].id));
                        self.visit(self.diagram.shared(start, end));
                        let words = match self.diagram[found]
                            .label
                            .as_deref()
                            .filter(|words| !words.is_empty())
                        {
                            Some(words) => format!(" \"{words}\""),
                            None => String::new(),
                        };
                        self.lines.push(format!(
                            "Delete the arrow from {} to {}{words}",
                            ask::tag(&self.diagram, start),
                            ask::tag(&self.diagram, end)
                        ));
                        return Ok(());
                    }
                    (Some(target), None) => target,
                    _ => return Err(Refusal::BoxOrArrow),
                };
                let node = self.get(target)?;
                let Some(home) = self.diagram.up(node) else {
                    return Err(Refusal::OutermostBox);
                };
                let mut inside = 0;
                for held in self.diagram.walk(node) {
                    if self.marks.get(&self.diagram[held].id) == Some(Mark::Add) {
                        return Err(Refusal::HoldsAdded(ask::tag(&self.diagram, node)));
                    }
                    inside += 1;
                }
                inside -= 1;
                self.gone.add(node);
                self.visit(home);
                let rest = if inside > 0 {
                    format!(" and the {inside} inside it")
                } else {
                    String::new()
                };
                self.lines
                    .push(format!("Delete {}{rest}", ask::tag(&self.diagram, node)));
            }
            Edit::Tidy { into } => {
                let home = self.home(into)?;
                self.tidied.add(home);
                self.visit(home);
                self.lines
                    .push(format!("Tidy {}", ask::path_of(&self.diagram, home)));
            }
            Edit::Unknown(what) => return Err(Refusal::UnknownChange(what.clone())),
        }
        Ok(())
    }
}
