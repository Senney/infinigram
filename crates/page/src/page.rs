//! What the page holds and can be asked: the diagram, the view, the selection and what the panels list. Ported from
//! `src/viewer/main.ts` and `src/browse.ts`. Nothing here changes the diagram.

use std::collections::{HashMap, HashSet};

use infinigram_core::library;
use infinigram_core::links::{self, Link, Way};
use infinigram_core::model::{BoxId, Diagram, EdgeId, Kind, UNIT};
use infinigram_draw::Size;
use infinigram_scene::{Flight, Motion, Overlay, Painter, Style, Theme, View, Wheel, Wheeling};
use serde_json::{Value, json};

use crate::canvas_surface::{CanvasSurface, Host};

/// Most boxes listed inside one box in the outline, and most arrows of one direction below it.
const MOST_ROWS: usize = 400;
const MOST_LINKS: usize = 200;
const PANEL: f64 = 276.0;

/// Which click of a pair one was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// A click on its own, or the first of two.
    Single,
    /// The second of two, close together.
    Double,
}

/// An open diagram, looked at. Boxes are named to JavaScript by small numbers, from 1; 0 is none.
#[derive(Debug)]
pub struct Page<H> {
    diagram: Diagram,
    view: View,
    painter: Painter,
    surface: CanvasSurface<H>,
    theme: Theme,
    selected: Option<BoxId>,
    edge: Option<EdgeId>,
    flight: Option<Flight>,
    /// Boxes open in the outline.
    expanded: HashSet<BoxId>,
    /// The way to where you are, as the breadcrumbs last showed it.
    crumbs: Vec<BoxId>,
    boxes: Vec<BoxId>,
    numbers: HashMap<BoxId, u32>,
    /// Boxes in the order they arrived, which is the order find goes through.
    order: Vec<BoxId>,
}

impl<H: Host> Page<H> {
    /// Opens a diagram in a window of this size, framed on the box with this file id, or on all of it.
    pub fn new(diagram: Diagram, Size { w, h }: Size, start: Option<&str>, host: H) -> Self {
        let mut view = View::new(&diagram, w, h);
        if let Some(node) = start.and_then(|id| diagram.find(id)) {
            let to = view.frame(&diagram, node);
            view.look(&diagram, to);
        }
        Self {
            diagram,
            view,
            painter: Painter::default(),
            surface: CanvasSurface::new(host),
            theme: Theme::Light,
            selected: None,
            edge: None,
            flight: None,
            expanded: HashSet::new(),
            crumbs: Vec::new(),
            boxes: Vec::new(),
            numbers: HashMap::new(),
            order: Vec::new(),
        }
    }

    /// The diagram.
    pub fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    /// The window and camera.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The number that stands for a box.
    pub fn number(&mut self, node: BoxId) -> u32 {
        let Self { boxes, numbers, .. } = self;
        *numbers.entry(node).or_insert_with(|| {
            boxes.push(node);
            boxes.len() as u32
        })
    }

    fn at(&self, number: u32) -> Option<BoxId> {
        self.boxes.get((number as usize).checked_sub(1)?).copied()
    }

    /// The box with this file id.
    pub fn find(&mut self, id: &str) -> u32 {
        self.diagram.find(id).map_or(0, |node| self.number(node))
    }

    /// The outermost box.
    pub fn root(&mut self) -> u32 {
        self.number(self.diagram.root())
    }

    /// The box around this one.
    pub fn up(&mut self, node: u32) -> u32 {
        let p = self.at(node).and_then(|node| self.diagram.up(node));
        p.map_or(0, |p| self.number(p))
    }

    /// The box that fills most of the window.
    pub fn here(&mut self) -> u32 {
        self.number(self.view.here(&self.diagram))
    }

    /// Where a box is on screen.
    pub fn rect(&mut self, node: u32) -> Value {
        let Some(node) = self.at(node) else {
            return Value::Null;
        };
        let r = self.view.rect(&self.diagram, node);
        json!({ "x": r.x, "y": r.y, "w": r.w, "h": r.h })
    }

    // ---------- the window ----------

    /// Light or dark.
    pub fn set_dark(&mut self, dark: bool) {
        self.theme = if dark { Theme::Dark } else { Theme::Light };
    }

    /// Measures text again, as after a font has arrived.
    pub fn fonts_changed(&mut self) {
        self.surface.forget_widths();
        self.painter.reset();
    }

    /// Gives the window a new size. A view that showed the whole diagram goes on doing so.
    pub fn resize(&mut self, w: f64, h: f64) {
        let fitted = self.view.is_fitted(&self.diagram);
        (self.view.w, self.view.h) = (w, h);
        if w <= 900.0 {
            self.view.inset = 0.0;
        }
        if fitted {
            self.view.camera = self.view.frame(&self.diagram, self.diagram.root());
        }
        self.view.rebase(&self.diagram);
    }

    /// Makes room for the outline, or takes it back.
    pub fn show_tree(&mut self, on: bool) {
        let fitted = self.view.is_fitted(&self.diagram);
        self.view.inset = if on && self.view.w > 900.0 {
            PANEL
        } else {
            0.0
        };
        if on {
            let here = self.view.here(&self.diagram);
            self.reveal(here);
        }
        if fitted {
            let to = self.view.frame(&self.diagram, self.diagram.root());
            self.view.look(&self.diagram, to);
        }
    }

    /// Moves the diagram by a distance on screen.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.view.pan(&self.diagram, dx, dy);
    }

    /// Zooms while a point stays where it is.
    pub fn zoom_at(&mut self, x: f64, y: f64, z: f64) {
        self.view.zoom_at(&self.diagram, x, y, z);
    }

    /// Scrolling and trackpad pinches.
    pub fn wheel(&mut self, wheel: Wheel, x: f64, y: f64) {
        self.view.wheel(&self.diagram, wheel, x, y, Wheeling::Zooms);
    }

    /// Starts a flight to a box. True when it is there already, as with reduced motion.
    pub fn fly(&mut self, node: u32, motion: Motion) -> bool {
        let Some(node) = self.at(node) else {
            self.flight = None;
            return true;
        };
        let flight = Flight::new(&self.diagram, &mut self.view, node, motion);
        let done = flight.done();
        self.flight = (!done).then_some(flight);
        done
    }

    /// Moves the view to where the flight is at this time, in milliseconds. True once it has arrived.
    pub fn tick(&mut self, t: f64) -> bool {
        let done = self
            .flight
            .as_mut()
            .is_none_or(|f| f.tick(&self.diagram, &mut self.view, t));
        if done {
            self.flight = None;
        }
        done
    }

    /// Writes the frame down: the diagram, and a ring around what is selected. Gives the list of calls.
    pub fn paint(&mut self) -> &[f64] {
        let boxes = self.selected.as_slice();
        let scene = self.view.scene(&self.diagram, boxes, self.edge, None);
        let style = Style {
            read_only: true,
            ..Style::new(self.theme)
        };
        self.surface.begin();
        self.painter.paint(&mut self.surface, &scene, &style);
        let mut over = Overlay::default();
        for &node in boxes {
            let r = self.view.rect(&self.diagram, node);
            if r.w > 3.0 {
                over.rings.push(r);
            }
        }
        infinigram_scene::paint_overlay(&mut self.surface, &over, self.theme, scene.w, scene.h);
        self.surface.list()
    }

    // ---------- selection ----------

    /// Selects one box, or nothing. The outermost box cannot be selected.
    pub fn select(&mut self, node: u32) {
        self.selected = self
            .at(node)
            .filter(|&node| self.diagram.up(node).is_some());
        self.edge = None;
    }

    /// 1 when a box is selected, 2 when it can be flown into, 4 when an arrow is selected.
    pub fn selection(&self) -> u32 {
        let fly = self
            .selected
            .is_some_and(|node| !self.diagram[node].kind.is_leaf());
        u32::from(self.selected.is_some()) + 2 * u32::from(fly) + 4 * u32::from(self.edge.is_some())
    }

    /// The selected box.
    pub fn selected(&mut self) -> u32 {
        self.selected.map_or(0, |node| self.number(node))
    }

    /// A click that was not a drag. Gives the box to fly into, or 0.
    pub fn click(&mut self, x: f64, y: f64, click: Click) -> u32 {
        let diagram = &self.diagram;
        let node = self.view.hit(diagram, x, y);
        if click == Click::Double && !diagram[node].kind.is_leaf() {
            self.select(0);
            return self.number(node);
        }
        let open = diagram.up(node).is_none() || self.view.openness(diagram, node) >= 0.5;
        let edge = open
            .then(|| self.view.hit_edge(self.painter.layout(), x, y))
            .flatten();
        if edge.is_some() {
            self.selected = None;
            self.edge = edge;
        } else {
            let pick = self.view.movable(diagram, node) && diagram[node].kind != Kind::Ink;
            self.selected = pick.then_some(node);
            self.edge = None;
        }
        0
    }

    // ---------- what the panels list ----------

    fn label(&self, node: BoxId) -> &str {
        let b = &self.diagram[node];
        match b.kind {
            // A type from a later version goes by what the file calls it.
            Kind::Other => b.extra("kind").and_then(Value::as_str).unwrap_or(""),
            k => k.definition().label,
        }
    }

    fn called(&self, node: BoxId) -> &str {
        let name = &self.diagram[node].name;
        if name.is_empty() {
            self.label(node)
        } else {
            name
        }
    }

    /// What is selected, in full. Null when nothing is.
    pub fn details(&self) -> Value {
        if let Some(node) = self.selected {
            let b = &self.diagram[node];
            let links = links::links_of(&self.diagram, node);
            return json!({
                "kind": self.label(node), "name": b.name, "desc": b.description, "code": b.code,
                "links": count_links(&links), "fly": !b.kind.is_leaf(),
            });
        }
        let Some((e, (a, b))) = self.edge.and_then(|e| Some((e, self.diagram.ends(e)?))) else {
            return Value::Null;
        };
        json!({
            "kind": "Arrow", "name": self.diagram[e].label.as_deref().unwrap_or(""),
            "desc": format!("From {} to {}", self.called(a), self.called(b)), "code": "",
            "links": "", "fly": false,
        })
    }

    fn reveal(&mut self, node: BoxId) {
        self.expanded.insert(node);
        self.expanded.extend(self.diagram.ancestors(node));
    }

    /// Opens or closes a row of the outline.
    pub fn twist(&mut self, node: u32) {
        let Some(node) = self.at(node) else { return };
        if !self.expanded.remove(&node) {
            self.expanded.insert(node);
        }
    }

    /// The rows of the outline, as they are open now.
    pub fn tree(&mut self) -> Value {
        enum Todo {
            Row(BoxId, usize),
            More(usize),
        }
        let at = self.view.here(&self.diagram);
        let mut out = Vec::new();
        // A list rather than calls, as a diagram can be any depth.
        let mut todo = vec![Todo::Row(self.diagram.root(), 0)];
        while let Some(next) = todo.pop() {
            let (node, depth) = match next {
                Todo::Row(node, depth) => (node, depth),
                Todo::More(more) => {
                    out.push(json!({ "more": more }));
                    continue;
                }
            };
            let kids: Vec<BoxId> = self
                .diagram
                .kids(node)
                .iter()
                .copied()
                .filter(|&k| !self.diagram[k].kind.is_leaf())
                .collect();
            let open = self.expanded.contains(&node);
            let number = self.number(node);
            out.push(json!({
                "n": number, "depth": depth, "name": self.diagram[node].name, "kind": self.label(node),
                "kids": !kids.is_empty(), "open": open, "sel": self.selected == Some(node), "cur": node == at,
            }));
            if !open {
                continue;
            }
            if kids.len() > MOST_ROWS {
                todo.push(Todo::More(kids.len() - MOST_ROWS));
            }
            todo.extend(
                kids.iter()
                    .take(MOST_ROWS)
                    .rev()
                    .map(|&k| Todo::Row(k, depth + 1)),
            );
        }
        Value::Array(out)
    }

    /// What the selected box is joined to. Null when there is no such list to show.
    pub fn links(&mut self) -> Value {
        let Some(node) = self
            .selected
            .filter(|&node| self.diagram.up(node).is_some())
        else {
            return Value::Null;
        };
        let links = links::links_of(&self.diagram, node);
        let mut groups = Vec::new();
        for (way, title, side) in [
            (Way::In, "Inbound", "to"),
            (Way::Out, "Outbound", "from"),
            (Way::Both, "Both ways", "at"),
        ] {
            let some: Vec<&Link> = links.iter().filter(|l| l.way == way).collect();
            if some.is_empty() {
                continue;
            }
            let mut rows = Vec::new();
            let listed = some.iter().take(MOST_LINKS);
            for l in listed {
                let other = self.number(l.other);
                let mut path = self.diagram.path(l.other);
                path.pop();
                let path: Vec<BoxId> = path.into_iter().skip(1).collect();
                let mut about = Vec::new();
                if let Some(label) = self.diagram[l.edge]
                    .label
                    .as_deref()
                    .filter(|s| !s.is_empty())
                {
                    about.push(format!("“{label}”"));
                }
                if let Some(&p) = path.last() {
                    about.push(format!("in {}", self.called(p)));
                }
                if l.own != node {
                    about.push(format!("{side} {}", self.called(l.own)));
                }
                let title: Vec<&str> = path
                    .iter()
                    .chain([&l.other])
                    .map(|&q| self.called(q))
                    .collect();
                rows.push(json!({
                    "n": other, "name": self.called(l.other), "title": title.join(" / "),
                    "about": about.join(", "),
                }));
            }
            let more = some.len().saturating_sub(MOST_LINKS);
            let more =
                (more > 0).then(|| format!("{more} more {}.", library::plural("link", more)));
            groups.push(json!({
                "way": way.as_str(), "title": format!("{title} ({})", some.len()), "rows": rows, "more": more,
            }));
        }
        json!({ "title": format!("Links of {}", self.called(node)), "groups": groups })
    }

    /// Selects the box at the other end of an arrow. Gives the box to fly to.
    pub fn follow(&mut self, node: u32) -> u32 {
        let Some(other) = self.at(node) else { return 0 };
        let Some(p) = self.diagram.up(other) else {
            return 0;
        };
        self.reveal(p);
        self.select(node);
        // One column or method says little on its own, so stay with the table or class around it.
        if self.diagram[other].kind.is_row() {
            self.number(p)
        } else {
            node
        }
    }

    /// The breadcrumbs, if they differ from those last given; null otherwise.
    pub fn crumbs(&mut self) -> Value {
        let here = self.view.here(&self.diagram);
        let path = self.diagram.path(here);
        if path == self.crumbs {
            return Value::Null;
        }
        self.crumbs.clone_from(&path);
        let len = path.len();
        let shown: Vec<Option<BoxId>> = if len > 9 {
            let tail = path[len - 6..].iter().copied().map(Some);
            [Some(path[0]), None].into_iter().chain(tail).collect()
        } else {
            path.iter().copied().map(Some).collect()
        };
        let list: Vec<Value> = shown
            .into_iter()
            .map(|q| match q {
                Some(q) => {
                    let node = self.number(q);
                    json!({ "n": node, "name": self.called(q) })
                }
                None => json!({ "n": 0, "name": format!("… {} levels", len - 7) }),
            })
            .collect();
        Value::Array(list)
    }

    /// Reveals where you are in the outline, after the breadcrumbs changed.
    pub fn reveal_here(&mut self) {
        let here = self.view.here(&self.diagram);
        self.reveal(here);
    }

    /// How far in the view is, as the logarithm to base 10 of how many times bigger than "Fit".
    pub fn zoom_lg(&self) -> f64 {
        let diagram = &self.diagram;
        let mut lg = self.view.camera.scale.log10();
        let mut q = self.view.camera.box_id;
        while let Some(p) = diagram.up(q) {
            lg -= (diagram[q].w / UNIT).log10();
            q = p;
        }
        lg - self.view.frame(diagram, diagram.root()).scale.log10()
    }

    /// Boxes whose name or type holds the words, the best first, 30 at most.
    pub fn search(&mut self, words: &str) -> Value {
        let q = words.trim().to_lowercase();
        let mut hits: Vec<BoxId> = Vec::new();
        if q.is_empty() {
            hits.extend(self.diagram.kids(self.diagram.root()).iter().take(30));
        } else {
            if self.order.is_empty() {
                self.order = self.diagram.by_age();
            }
            for &node in &self.order {
                if self.diagram.up(node).is_none() {
                    continue;
                }
                let text =
                    format!("{} {}", self.diagram[node].name, self.label(node)).to_lowercase();
                if text.contains(&q) {
                    hits.push(node);
                    if hits.len() > 500 {
                        break;
                    }
                }
            }
            // Names that begin with the words first, then those nearest the top.
            hits.sort_by_cached_key(|&node| {
                let starts = self.diagram[node].name.to_lowercase().starts_with(&q);
                (!starts, self.diagram.depth(node))
            });
        }
        hits.truncate(30);
        let list: Vec<Value> = hits
            .into_iter()
            .map(|node| {
                let number = self.number(node);
                let mut path = self.diagram.path(node);
                path.pop();
                let path: Vec<&str> = path
                    .iter()
                    .map(|&p| self.diagram[p].name.as_str())
                    .collect();
                let about = format!("{} in {}", self.label(node), path.join(" / "));
                json!({ "n": number, "name": self.called(node), "about": about })
            })
            .collect();
        Value::Array(list)
    }

    /// The boxes a tour visits.
    pub fn tour(&mut self) -> Value {
        /// The way through the sample, deepest first where it is fullest.
        const SAMPLE: [&str; 11] = [
            "root",
            "orders",
            "checkout",
            "OrderService",
            "place",
            "st3",
            "root",
            "ordersdb",
            "t_orders",
            "status",
            "root",
        ];
        let diagram = &self.diagram;
        let mut list: Vec<BoxId> = SAMPLE.iter().filter_map(|id| diagram.find(id)).collect();
        if list.len() < SAMPLE.len() {
            list = vec![diagram.root()];
            let mut node = diagram.root();
            loop {
                // The fullest box in it, the first of equals.
                let next = diagram
                    .kids(node)
                    .iter()
                    .rev()
                    .filter(|&&k| !diagram[k].kind.is_leaf())
                    .max_by_key(|&&k| diagram.kids(k).len());
                let Some(&next) = next else { break };
                list.push(next);
                node = next;
            }
            list.push(diagram.root());
        }
        Value::Array(
            list.into_iter()
                .map(|node| self.number(node).into())
                .collect(),
        )
    }

    /// The diagram and the selection, for tests and the console.
    pub fn state(&self) -> String {
        let id = |node: BoxId| &*self.diagram[node].id;
        let selected: Vec<&str> = self.selected.into_iter().map(id).collect();
        let edge = self.edge.map(|e| &*self.diagram[e].id);
        format!(
            "{{\"selected\":{},\"edge\":{},\"diagram\":{}}}",
            json!(selected),
            json!(edge),
            self.diagram.to_json()
        )
    }
}

/// Such as "3 inbound, 2 outbound".
fn count_links(links: &[Link]) -> String {
    let counts = [
        (Way::In, "inbound"),
        (Way::Out, "outbound"),
        (Way::Both, "both ways"),
    ];
    counts
        .iter()
        .map(|&(way, title)| (links.iter().filter(|l| l.way == way).count(), title))
        .filter(|&(node, _)| node > 0)
        .map(|(node, title)| format!("{node} {title}"))
        .collect::<Vec<_>>()
        .join(", ")
}
