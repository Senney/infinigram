//! What the panels, the breadcrumbs, the zoom label and the find box show. Ported from `src/browse.ts` and
//! `src/panels.ts`.

use std::sync::Arc;

use std::collections::HashSet;

use infinigram_core::library::KINDS;
use infinigram_core::links::{Link, Way};
use infinigram_core::model::{BoxId, Color, Diagram, EdgeData, End, Id, Kind, UNIT};
use infinigram_core::{library, links};

use crate::field::Typed;
use crate::{Editor, Effect, Panel, Tool};

/// What an arrow can end in, with what that is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndName {
    /// The end.
    pub end: End,
    /// Its name.
    pub name: &'static str,
}

const fn end_name(end: End, name: &'static str) -> EndName {
    EndName { end, name }
}

/// The choices for the end of an arrow, with what they are called.
pub const END_NAMES: [EndName; 9] = [
    end_name(End::Nothing, "Nothing"),
    end_name(End::Arrow, "Arrow"),
    end_name(End::Open, "Open arrow"),
    end_name(End::Triangle, "Inherits (triangle)"),
    end_name(End::Diamond, "Made of (diamond)"),
    end_name(End::One, "Exactly one"),
    end_name(End::ZeroOne, "None or one"),
    end_name(End::Many, "One or many"),
    end_name(End::ZeroMany, "None, one or many"),
];

/// The kinds that the properties panel offers, with what they are called.
pub fn kind_options() -> impl Iterator<Item = (Kind, &'static str)> {
    KINDS
        .iter()
        .filter(|listed| !listed.kind.is_leaf())
        .map(|listed| (listed.kind, listed.label))
}

/// One step of the way down to where the view is.
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    /// The box to fly to, or `None` for the levels left out, which cannot be picked.
    pub to: Option<BoxId>,
    /// What it says.
    pub label: String,
}

/// The single selected box, when it can have things in it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxProps {
    /// Which box.
    pub node: BoxId,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Its description.
    pub description: String,
    /// The code or notes in it.
    pub code: String,
}

/// The selected arrow.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrowProps {
    /// Its label.
    pub label: String,
    /// Whether it is dashed.
    pub dashed: bool,
    /// What is drawn where it starts.
    pub tail: End,
    /// What is drawn where it ends.
    pub head: End,
    /// The title of the choice for the start, such as "At Orders".
    pub tail_title: String,
    /// The title of the choice for the end.
    pub head_title: String,
    /// It has points to pass, so "Automatic path" is offered.
    pub steered: bool,
}

/// The properties panel. Fields that are `None` or false are not shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Properties {
    /// The one selected box that can have things in it.
    pub one: Option<BoxProps>,
    /// The selected arrow.
    pub arrow: Option<ArrowProps>,
    /// Such as "3 things selected", with more than one box.
    pub many: Option<String>,
    /// Such as "2 inbound, 1 outbound": the button that opens the list of links.
    pub links: Option<String>,
    /// Whether "Zoom in" and "Icon" are offered.
    pub zoom_and_icon: bool,
    /// Whether "Duplicate" and the wrap button are offered.
    pub duplicate_and_wrap: bool,
    /// What the wrap button says.
    pub wrap_label: &'static str,
    /// The colour shown as picked: that of the arrow or of the first selected box. `None` is the default colour.
    pub color: Option<Color>,
    /// The selected boxes do not all have that colour.
    pub mixed_color: bool,
}

/// One line of the outline.
#[derive(Clone, Debug, PartialEq)]
pub enum OutlineRow {
    /// A box.
    Box {
        /// Which. Clicking it is [`Editor::go_to`]; a double-click is that and [`crate::Command::Rename`].
        node: BoxId,
        /// How deep it is, the whole diagram at 0. Indented by at most 9 levels.
        depth: usize,
        /// Its name, or its kind.
        name: String,
        /// Its kind.
        kind: &'static str,
        /// Whether what is in it shows. `None` when there is nothing to show. See [`Editor::toggle_row`].
        open: Option<bool>,
        /// It is selected.
        selected: bool,
        /// It is where the view is.
        current: bool,
    },
    /// Words where rows were left out.
    More {
        /// How deep they would be.
        depth: usize,
        /// What to say.
        text: String,
    },
}

/// The outline of the diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    /// Its lines, from the top.
    pub rows: Vec<OutlineRow>,
}

/// One arrow in the list of links.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkRow {
    /// The box at the other end. Clicking the row is [`Editor::follow_link`] with it.
    pub other: BoxId,
    /// Its name.
    pub name: String,
    /// The label, where it is, and which part of the selected box it joins.
    pub about: String,
    /// The whole way to it, for a tooltip.
    pub path: String,
}

/// The arrows that run one way.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkGroup {
    /// Which way.
    pub way: Way,
    /// Such as "Inbound (3)".
    pub title: String,
    /// The first 200.
    pub rows: Vec<LinkRow>,
    /// Such as "12 more links.".
    pub more: Option<String>,
}

/// What the selected box is joined to.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkList {
    /// Such as "Links of Orders".
    pub title: String,
    /// The ways that there are.
    pub groups: Vec<LinkGroup>,
    /// Said when there are none.
    pub none: Option<&'static str>,
}

/// A box that the find box offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Which box. Picking it is [`Editor::go_to`].
    pub node: BoxId,
    /// Its name, or its kind.
    pub name: String,
    /// Its kind and where it is.
    pub about: String,
}

/// What is still to be listed in the outline.
enum Unlisted {
    Box {
        node: BoxId,
        depth: usize,
    },
    /// A line about rows left out.
    More {
        text: String,
        depth: usize,
    },
}

/// What the outline remembers.
#[derive(Default, Debug)]
pub(crate) struct Places {
    open: HashSet<Id>,
    /// The way to where the view was, the last time.
    way: String,
}

impl Places {
    /// Another diagram is open, so start afresh.
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }

    fn reveal(&mut self, diagram: &Diagram, node: BoxId) {
        self.open.extend(
            std::iter::once(node)
                .chain(diagram.ancestors(node))
                .map(|q| Arc::clone(&diagram[q].id)),
        );
    }
}

fn called(diagram: &Diagram, node: BoxId) -> String {
    let data = &diagram[node];
    if data.name.is_empty() {
        data.kind.label().to_owned()
    } else {
        data.name.clone()
    }
}

/// Such as "3 inbound, 2 outbound".
fn count_links(links: &[Link]) -> String {
    [
        (Way::In, "inbound"),
        (Way::Out, "outbound"),
        (Way::Both, "both ways"),
    ]
    .iter()
    .filter_map(|&(way, title)| {
        let count = links.iter().filter(|l| l.way == way).count();
        (count > 0).then(|| format!("{count} {title}"))
    })
    .collect::<Vec<_>>()
    .join(", ")
}

fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Editor {
    /// The diagram's name.
    pub fn diagram_name(&self) -> &str {
        let diagram = self.store.diagram();
        &diagram[diagram.root()].name
    }

    /// The words at the bottom that say what can be done now.
    pub fn hint(&self) -> String {
        let text = match self.tool {
            Tool::Box => "Drag inside any box, at any depth, to draw a new one.",
            Tool::Arrow => "Drag from one box to another.",
            Tool::Text => "Click where the text should go.",
            Tool::Pen => "Draw freehand, at any depth. Press V when done.",
            Tool::Move => {
                let selected = self.store.selected().len();
                if selected > 1 {
                    "Drag to move them together."
                } else if selected == 1 {
                    "Pull a dot to draw an arrow. Double-click to zoom in."
                } else if let Some(e) = self.store.selected_edge() {
                    return if self.store.diagram()[e].via.is_some() {
                        "Pull the line to steer it. Double-click a dot to remove it.".into()
                    } else {
                        "Pull the line to steer it.".into()
                    };
                } else if self.wheel_pans {
                    let modifier = if self.mac { "⌘" } else { "Ctrl+" };
                    return format!(
                        "Scroll to pan, pinch or {modifier}scroll to zoom. Double-click to fly in."
                    );
                } else {
                    "Scroll to zoom, drag to pan, double-click to fly in."
                }
            }
        };
        text.into()
    }

    /// The properties panel, or `None` when nothing is selected and it is not shown.
    pub fn properties(&self) -> Option<Properties> {
        let diagram = self.store.diagram();
        let selected = self.store.selected();
        let edge = self.store.selected_edge();
        if selected.is_empty() && edge.is_none() {
            return None;
        }
        let node = self.single_selected();
        let holder = node.filter(|&node| !diagram[node].kind.is_leaf());
        let links = node.map_or_default(|node| links::links_of(diagram, node));
        let color = match edge {
            Some(e) => diagram[e].color,
            None => selected.first().and_then(|&node| diagram[node].color),
        };
        Some(Properties {
            one: holder.map(|node| {
                let data = &diagram[node];
                BoxProps {
                    node,
                    name: data.name.clone(),
                    kind: data.kind,
                    description: data.description.clone(),
                    code: data.code.clone(),
                }
            }),
            arrow: edge.and_then(|e| {
                let data: &EdgeData = &diagram[e];
                let links::Ends { tail, head } = data.ends();
                let (start, end) = diagram.ends(e)?;
                let at = |node: BoxId, or: &str| {
                    let name = &diagram[node].name;
                    format!("At {}", if name.is_empty() { or } else { name })
                };
                Some(ArrowProps {
                    label: data.label.clone().unwrap_or_default(),
                    dashed: data.dash.is_some_and(|dash| dash != 0.0),
                    tail,
                    head,
                    tail_title: at(start, "the start"),
                    head_title: at(end, "the end"),
                    steered: data.via.is_some(),
                })
            }),
            many: (selected.len() > 1).then(|| format!("{} things selected", selected.len())),
            links: (!links.is_empty()).then(|| count_links(&links)),
            zoom_and_icon: holder.is_some(),
            duplicate_and_wrap: edge.is_none(),
            wrap_label: if node
                .is_some_and(|node| diagram[node].kind.is_frame() && !diagram.kids(node).is_empty())
            {
                "Remove this boundary"
            } else {
                "Wrap in a box"
            },
            color,
            mixed_color: edge.is_none()
                && selected.iter().any(|&node| diagram[node].color != color),
        })
    }

    /// The way from the whole diagram down to where the view is.
    pub fn breadcrumbs(&self) -> Vec<Crumb> {
        let diagram = self.store.diagram();
        let path = diagram.path(self.here());
        let crumb = |&node: &BoxId| Crumb {
            to: Some(node),
            label: called(diagram, node),
        };
        if path.len() <= 9 {
            return path.iter().map(crumb).collect();
        }
        let left_out = Crumb {
            to: None,
            label: format!("… {} levels", path.len() - 7),
        };
        std::iter::once(crumb(&path[0]))
            .chain([left_out])
            .chain(path[path.len() - 6..].iter().map(crumb))
            .collect()
    }

    /// How far in the view is, against the whole diagram, such as "3.5×".
    pub fn zoom_label(&self) -> String {
        let diagram = self.store.diagram();
        let mut lg = self.view.camera.scale.log10();
        let mut level = self.view.camera.box_id;
        while let Some(parent) = diagram.up(level) {
            lg -= (diagram[level].w / UNIT).log10();
            level = parent;
        }
        lg -= self.view.frame(diagram, diagram.root()).scale.log10();
        let factor = 10f64.powf(lg);
        if lg < 1.0 {
            format!("{factor:.1}×")
        } else if lg < 6.0 {
            format!("{}×", thousands((factor + 0.5).floor() as u64))
        } else {
            let power: String = (lg.floor() as u64)
                .to_string()
                .chars()
                .filter_map(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().nth(c.to_digit(10)? as usize))
                .collect();
            format!("10{power}×")
        }
    }

    /// Opens or closes a row of the outline.
    pub fn toggle_row(&mut self, node: BoxId) {
        let diagram = self.store.diagram();
        if !diagram.contains(node) {
            return;
        }
        let id = Arc::clone(&diagram[node].id);
        if !self.places.open.remove(&id) {
            self.places.open.insert(id);
        }
        self.redraw();
    }

    /// Opens the rows that lead to where the view is, as when the outline is opened.
    pub fn reveal_here(&mut self) {
        let here = self.here();
        self.places.reveal(self.store.diagram(), here);
        self.redraw();
    }

    /// The outline. Call it while it is shown: it opens rows as the view moves.
    pub fn outline(&mut self) -> Outline {
        use std::fmt::Write as _;

        const MAX: usize = 400;
        let here = self.here();
        let diagram = self.store.diagram();
        let mut way = String::new();
        for &level in &diagram.path(here) {
            let b = &diagram[level];
            write!(way, "{}{}/", b.id, b.name).expect("writing to a string cannot fail");
        }
        if way != self.places.way {
            self.places.way = way;
            self.places.reveal(diagram, here);
        }
        let selected: HashSet<BoxId> = self.store.selected().iter().copied().collect();
        let mut rows = Vec::new();
        // What is still to be listed, the next one last.
        let mut left = vec![Unlisted::Box {
            node: diagram.root(),
            depth: 0,
        }];
        while let Some(next) = left.pop() {
            let (node, depth) = match next {
                Unlisted::Box { node, depth } => (node, depth),
                Unlisted::More { text, depth } => {
                    rows.push(OutlineRow::More { depth, text });
                    continue;
                }
            };
            let kids: Vec<BoxId> = diagram
                .kids(node)
                .iter()
                .copied()
                .filter(|&k| !diagram[k].kind.is_leaf())
                .collect();
            let open = self.places.open.contains(&diagram[node].id);
            rows.push(OutlineRow::Box {
                node,
                depth,
                name: called(diagram, node),
                kind: diagram[node].kind.label(),
                open: (!kids.is_empty()).then_some(open),
                selected: selected.contains(&node),
                current: node == here,
            });
            if !open {
                continue;
            }
            if kids.len() > MAX {
                let text = format!("{} more. Use Find to reach them.", kids.len() - MAX);
                left.push(Unlisted::More {
                    text,
                    depth: depth + 1,
                });
            }
            let listed = kids.iter().take(MAX).rev();
            left.extend(listed.map(|&node| Unlisted::Box {
                node,
                depth: depth + 1,
            }));
        }
        Outline { rows }
    }

    /// What the one selected box is joined to, or `None` when that list is not shown.
    pub fn links(&self) -> Option<LinkList> {
        const MAX: usize = 200;
        let diagram = self.store.diagram();
        let node = self.single_selected()?;
        diagram.up(node)?;
        let links = links::links_of(diagram, node);
        let groups = [
            (Way::In, "Inbound", "to"),
            (Way::Out, "Outbound", "from"),
            (Way::Both, "Both ways", "at"),
        ]
        .into_iter()
        .filter_map(|(way, title, side)| {
            let some: Vec<&Link> = links.iter().filter(|l| l.way == way).collect();
            if some.is_empty() {
                return None;
            }
            let rows = some
                .iter()
                .take(MAX)
                .map(|l| {
                    let mut path: Vec<String> = diagram
                        .path(l.other)
                        .into_iter()
                        .map(|level| called(diagram, level))
                        .collect();
                    path.pop();
                    if !path.is_empty() {
                        path.remove(0);
                    }
                    let label = diagram[l.edge].label.as_deref().filter(|s| !s.is_empty());
                    let about = [
                        label.map(|s| format!("“{s}”")),
                        path.last().map(|parent| format!("in {parent}")),
                        (l.own != node).then(|| format!("{side} {}", called(diagram, l.own))),
                    ];
                    path.push(called(diagram, l.other));
                    LinkRow {
                        other: l.other,
                        name: called(diagram, l.other),
                        about: about.into_iter().flatten().collect::<Vec<_>>().join(", "),
                        path: path.join(" / "),
                    }
                })
                .collect();
            let over = some.len().saturating_sub(MAX);
            Some(LinkGroup {
                way,
                title: format!("{title} ({})", some.len()),
                rows,
                more: (over > 0).then(|| format!("{over} more {}.", library::plural("link", over))),
            })
        })
        .collect();
        Some(LinkList {
            title: format!("Links of {}", called(diagram, node)),
            groups,
            none: links.is_empty().then_some("No lines go in or out."),
        })
    }

    /// Goes to the other end of a link.
    pub fn follow_link(&mut self, other: BoxId) {
        let diagram = self.store.diagram();
        if !diagram.contains(other) {
            return;
        }
        let Some(parent) = diagram.up(other) else {
            return;
        };
        // One column or method says little on its own, so stay with the table or class around it.
        let to = if diagram[other].kind.is_row() {
            parent
        } else {
            other
        };
        self.stop();
        self.places.reveal(self.store.diagram(), parent);
        self.select(&[other], None);
        self.fly_to(to);
        self.effect(Effect::RevealSelected);
    }

    /// Selects a box and flies to it, as a click in the outline or the find box does.
    pub fn go_to(&mut self, node: BoxId) {
        self.close_edit(Typed::Keep);
        self.stop();
        self.select(&[node], None);
        self.fly_to(node);
        self.effect(Effect::FocusCanvas);
        self.effect(Effect::ClosePanel(Panel::Find));
    }

    /// The boxes that fit what was typed in the find box, best first. Nothing found is "Nothing with that name.".
    pub fn find(&self, query: &str) -> Vec<Found> {
        let diagram = self.store.diagram();
        let wanted = query.trim().to_lowercase();
        let hits: Vec<BoxId> = if wanted.is_empty() {
            diagram
                .kids(diagram.root())
                .iter()
                .copied()
                .take(30)
                .collect()
        } else {
            let mut hits = Vec::new();
            for node in diagram.by_age() {
                let data = &diagram[node];
                let text = format!("{} {}", data.name, data.kind.label()).to_lowercase();
                if diagram.up(node).is_none() || !text.contains(&wanted) {
                    continue;
                }
                hits.push(node);
                if hits.len() > 500 {
                    break;
                }
            }
            hits.sort_by_cached_key(|&node| {
                (
                    !diagram[node].name.to_lowercase().starts_with(&wanted),
                    diagram.depth(node),
                )
            });
            hits.truncate(30);
            hits
        };
        hits.into_iter()
            .map(|node| {
                let mut path = diagram.path(node);
                path.pop();
                let inside: Vec<&str> = path
                    .iter()
                    .map(|&parent| diagram[parent].name.as_str())
                    .collect();
                Found {
                    node,
                    name: called(diagram, node),
                    about: format!("{} in {}", diagram[node].kind.label(), inside.join(" / ")),
                }
            })
            .collect()
    }
}
