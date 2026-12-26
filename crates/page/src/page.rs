//! What the page holds and can be asked: the diagram, the view, the selection and what the panels list. Ported from
//! `src/viewer/main.ts` and `src/browse.ts`. Nothing here changes the diagram.

use std::collections::{HashMap, HashSet};

use infinigram_core::links::{self, Link, Way};
use infinigram_core::model::{BoxId, Diagram, EdgeId, Kind, UNIT};
use infinigram_core::{kinds, library};
use infinigram_scene::{Flight, Overlay, Painter, Style, Theme, View, Wheel};
use serde_json::{Value, json};

use crate::canvas_surface::{CanvasSurface, Host};

/// Most boxes listed inside one box in the outline, and most arrows of one direction below it.
const MOST_ROWS: usize = 400;
const MOST_LINKS: usize = 200;
const PANEL: f64 = 276.0;

/// An open diagram, looked at. Boxes are named to JavaScript by small numbers, from 1; 0 is none.
pub struct Page<H> {
    d: Diagram,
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
    pub fn new(d: Diagram, (w, h): (f64, f64), start: Option<&str>, host: H) -> Self {
        let mut view = View::new(&d, w, h);
        if let Some(n) = start.and_then(|id| d.find(id)) {
            let to = view.frame(&d, n);
            view.look(&d, to);
        }
        Page {
            d,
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
        &self.d
    }

    /// The window and camera.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The number that stands for a box.
    pub fn number(&mut self, n: BoxId) -> u32 {
        let Page { boxes, numbers, .. } = self;
        *numbers.entry(n).or_insert_with(|| {
            boxes.push(n);
            boxes.len() as u32
        })
    }

    fn at(&self, number: u32) -> Option<BoxId> {
        self.boxes.get((number as usize).checked_sub(1)?).copied()
    }

    /// The box with this file id.
    pub fn find(&mut self, id: &str) -> u32 {
        self.d.find(id).map_or(0, |n| self.number(n))
    }

    /// The outermost box.
    pub fn root(&mut self) -> u32 {
        self.number(self.d.root())
    }

    /// The box around this one.
    pub fn up(&mut self, n: u32) -> u32 {
        let p = self.at(n).and_then(|n| self.d.up(n));
        p.map_or(0, |p| self.number(p))
    }

    /// The box that fills most of the window.
    pub fn here(&mut self) -> u32 {
        self.number(self.view.here(&self.d))
    }

    /// Where a box is on screen.
    pub fn rect(&mut self, n: u32) -> Value {
        let Some(n) = self.at(n) else {
            return Value::Null;
        };
        let r = self.view.rect(&self.d, n);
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
        let fitted = self.view.is_fitted(&self.d);
        (self.view.w, self.view.h) = (w, h);
        if w <= 900.0 {
            self.view.inset = 0.0;
        }
        if fitted {
            self.view.cam = self.view.frame(&self.d, self.d.root());
        }
        self.view.rebase(&self.d);
    }

    /// Makes room for the outline, or takes it back.
    pub fn show_tree(&mut self, on: bool) {
        let fitted = self.view.is_fitted(&self.d);
        self.view.inset = if on && self.view.w > 900.0 {
            PANEL
        } else {
            0.0
        };
        if on {
            let here = self.view.here(&self.d);
            self.reveal(here);
        }
        if fitted {
            let to = self.view.frame(&self.d, self.d.root());
            self.view.look(&self.d, to);
        }
    }

    /// Moves the diagram by a distance on screen.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.view.pan(&self.d, dx, dy);
    }

    /// Zooms while a point stays where it is.
    pub fn zoom_at(&mut self, x: f64, y: f64, z: f64) {
        self.view.zoom_at(&self.d, x, y, z);
    }

    /// Scrolling and trackpad pinches.
    pub fn wheel(&mut self, e: Wheel, x: f64, y: f64) {
        self.view.wheel(&self.d, e, x, y, false);
    }

    /// Starts a flight to a box. True when it is there already, as with reduced motion.
    pub fn fly(&mut self, n: u32, calm: bool) -> bool {
        let Some(n) = self.at(n) else {
            self.flight = None;
            return true;
        };
        let flight = Flight::new(&self.d, &mut self.view, n, calm);
        let done = flight.done();
        self.flight = (!done).then_some(flight);
        done
    }

    /// Moves the view to where the flight is at this time, in milliseconds. True once it has arrived.
    pub fn tick(&mut self, t: f64) -> bool {
        let done = self
            .flight
            .as_mut()
            .is_none_or(|f| f.tick(&self.d, &mut self.view, t));
        if done {
            self.flight = None;
        }
        done
    }

    /// Writes the frame down: the diagram, and a ring around what is selected. Gives the list of calls.
    pub fn paint(&mut self) -> &[f64] {
        let boxes = self.selected.as_slice();
        let scene = self.view.scene(&self.d, boxes, self.edge, None);
        let style = Style {
            read_only: true,
            ..Style::new(self.theme)
        };
        self.surface.begin();
        self.painter.paint(&mut self.surface, &scene, &style);
        let mut over = Overlay::default();
        for &n in boxes {
            let r = self.view.rect(&self.d, n);
            if r.w > 3.0 {
                over.rings.push(r);
            }
        }
        infinigram_scene::paint_overlay(&mut self.surface, &over, self.theme, scene.w, scene.h);
        self.surface.list()
    }

    // ---------- selection ----------

    /// Selects one box, or nothing. The outermost box cannot be selected.
    pub fn select(&mut self, n: u32) {
        self.selected = self.at(n).filter(|&n| self.d.up(n).is_some());
        self.edge = None;
    }

    /// 1 when a box is selected, 2 when it can be flown into, 4 when an arrow is selected.
    pub fn selection(&self) -> u32 {
        let fly = self
            .selected
            .is_some_and(|n| !kinds::is_leaf(self.d[n].kind));
        u32::from(self.selected.is_some()) + 2 * u32::from(fly) + 4 * u32::from(self.edge.is_some())
    }

    /// The selected box.
    pub fn selected(&mut self) -> u32 {
        self.selected.map_or(0, |n| self.number(n))
    }

    /// A click that was not a drag. `again` says it was the second of two. Gives the box to fly into, or 0.
    pub fn click(&mut self, x: f64, y: f64, again: bool) -> u32 {
        let d = &self.d;
        let n = self.view.hit(d, x, y);
        if again && !kinds::is_leaf(d[n].kind) {
            self.select(0);
            return self.number(n);
        }
        let open = d.up(n).is_none() || self.view.openness(d, n) >= 0.5;
        let edge = open
            .then(|| self.view.hit_edge(self.painter.layout(), x, y))
            .flatten();
        if edge.is_some() {
            self.selected = None;
            self.edge = edge;
        } else {
            let pick = self.view.movable(d, n) && d[n].kind != Kind::Ink;
            self.selected = pick.then_some(n);
            self.edge = None;
        }
        0
    }

    // ---------- what the panels list ----------

    fn label(&self, n: BoxId) -> &str {
        let b = &self.d[n];
        match b.kind {
            // A type from a later version goes by what the file calls it.
            Kind::Other => b.extra("kind").and_then(Value::as_str).unwrap_or(""),
            k => kinds::kind_of(k).label,
        }
    }

    fn called(&self, n: BoxId) -> &str {
        let name = &self.d[n].name;
        if name.is_empty() { self.label(n) } else { name }
    }

    /// What is selected, in full. Null when nothing is.
    pub fn details(&self) -> Value {
        if let Some(n) = self.selected {
            let b = &self.d[n];
            let links = links::links_of(&self.d, n);
            return json!({
                "kind": self.label(n), "name": b.name, "desc": b.desc, "code": b.code,
                "links": count_links(&links), "fly": !kinds::is_leaf(b.kind),
            });
        }
        let Some((e, (a, b))) = self.edge.and_then(|e| Some((e, self.d.ends(e)?))) else {
            return Value::Null;
        };
        json!({
            "kind": "Arrow", "name": self.d[e].label.as_deref().unwrap_or(""),
            "desc": format!("From {} to {}", self.called(a), self.called(b)), "code": "",
            "links": "", "fly": false,
        })
    }

    fn reveal(&mut self, n: BoxId) {
        self.expanded.insert(n);
        self.expanded.extend(self.d.ancestors(n));
    }

    /// Opens or closes a row of the outline.
    pub fn twist(&mut self, n: u32) {
        let Some(n) = self.at(n) else { return };
        if !self.expanded.remove(&n) {
            self.expanded.insert(n);
        }
    }

    /// The rows of the outline, as they are open now.
    pub fn tree(&mut self) -> Value {
        enum Todo {
            Row(BoxId, usize),
            More(usize),
        }
        let at = self.view.here(&self.d);
        let mut out = Vec::new();
        // A list rather than calls, as a diagram can be any depth.
        let mut todo = vec![Todo::Row(self.d.root(), 0)];
        while let Some(next) = todo.pop() {
            let (n, depth) = match next {
                Todo::Row(n, depth) => (n, depth),
                Todo::More(more) => {
                    out.push(json!({ "more": more }));
                    continue;
                }
            };
            let kids: Vec<BoxId> = self
                .d
                .kids(n)
                .iter()
                .copied()
                .filter(|&k| !kinds::is_leaf(self.d[k].kind))
                .collect();
            let open = self.expanded.contains(&n);
            let number = self.number(n);
            out.push(json!({
                "n": number, "depth": depth, "name": self.d[n].name, "kind": self.label(n),
                "kids": !kids.is_empty(), "open": open, "sel": self.selected == Some(n), "cur": n == at,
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
        let Some(n) = self.selected.filter(|&n| self.d.up(n).is_some()) else {
            return Value::Null;
        };
        let links = links::links_of(&self.d, n);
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
            for l in some.iter().take(MOST_LINKS) {
                let other = self.number(l.other);
                let mut path = self.d.path(l.other);
                path.pop();
                let path: Vec<BoxId> = path.into_iter().skip(1).collect();
                let mut about = Vec::new();
                if let Some(label) = self.d[l.edge].label.as_deref().filter(|s| !s.is_empty()) {
                    about.push(format!("“{label}”"));
                }
                if let Some(&p) = path.last() {
                    about.push(format!("in {}", self.called(p)));
                }
                if l.own != n {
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
        json!({ "title": format!("Links of {}", self.called(n)), "groups": groups })
    }

    /// Selects the box at the other end of an arrow. Gives the box to fly to.
    pub fn follow(&mut self, n: u32) -> u32 {
        let Some(other) = self.at(n) else { return 0 };
        let Some(p) = self.d.up(other) else { return 0 };
        self.reveal(p);
        self.select(n);
        // One column or method says little on its own, so stay with the table or class around it.
        if kinds::is_row(self.d[other].kind) {
            self.number(p)
        } else {
            n
        }
    }

    /// The breadcrumbs, if they differ from those last given; null otherwise.
    pub fn crumbs(&mut self) -> Value {
        let here = self.view.here(&self.d);
        let path = self.d.path(here);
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
                    let n = self.number(q);
                    json!({ "n": n, "name": self.called(q) })
                }
                None => json!({ "n": 0, "name": format!("… {} levels", len - 7) }),
            })
            .collect();
        Value::Array(list)
    }

    /// Reveals where you are in the outline, after the breadcrumbs changed.
    pub fn reveal_here(&mut self) {
        let here = self.view.here(&self.d);
        self.reveal(here);
    }

    /// How far in the view is, as the logarithm to base 10 of how many times bigger than "Fit".
    pub fn zoom_lg(&self) -> f64 {
        let d = &self.d;
        let mut lg = self.view.cam.k.log10();
        let mut q = self.view.cam.f;
        while let Some(p) = d.up(q) {
            lg -= (d[q].w / UNIT).log10();
            q = p;
        }
        lg - self.view.frame(d, d.root()).k.log10()
    }

    /// Boxes whose name or type holds the words, the best first, 30 at most.
    pub fn search(&mut self, words: &str) -> Value {
        let q = words.trim().to_lowercase();
        let mut hits: Vec<BoxId> = Vec::new();
        if q.is_empty() {
            hits.extend(self.d.kids(self.d.root()).iter().take(30));
        } else {
            if self.order.is_empty() {
                self.order = self.d.by_age();
            }
            for &n in &self.order {
                if self.d.up(n).is_none() {
                    continue;
                }
                let text = format!("{} {}", self.d[n].name, self.label(n)).to_lowercase();
                if text.contains(&q) {
                    hits.push(n);
                    if hits.len() > 500 {
                        break;
                    }
                }
            }
            // Names that begin with the words first, then those nearest the top.
            hits.sort_by_cached_key(|&n| {
                let starts = self.d[n].name.to_lowercase().starts_with(&q);
                (!starts, self.d.depth(n))
            });
        }
        hits.truncate(30);
        let list: Vec<Value> = hits
            .into_iter()
            .map(|n| {
                let number = self.number(n);
                let mut path = self.d.path(n);
                path.pop();
                let path: Vec<&str> = path.iter().map(|&p| self.d[p].name.as_str()).collect();
                let about = format!("{} in {}", self.label(n), path.join(" / "));
                json!({ "n": number, "name": self.called(n), "about": about })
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
        let d = &self.d;
        let mut list: Vec<BoxId> = SAMPLE.iter().filter_map(|id| d.find(id)).collect();
        if list.len() < SAMPLE.len() {
            list = vec![d.root()];
            let mut n = d.root();
            loop {
                // The fullest box in it, the first of equals.
                let next = d
                    .kids(n)
                    .iter()
                    .rev()
                    .filter(|&&k| !kinds::is_leaf(d[k].kind))
                    .max_by_key(|&&k| d.kids(k).len());
                let Some(&next) = next else { break };
                list.push(next);
                n = next;
            }
            list.push(d.root());
        }
        Value::Array(list.into_iter().map(|n| self.number(n).into()).collect())
    }

    /// The diagram and the selection, for tests and the console.
    pub fn state(&self) -> String {
        let id = |n: BoxId| &*self.d[n].id;
        let selected: Vec<&str> = self.selected.into_iter().map(id).collect();
        let edge = self.edge.map(|e| &*self.d[e].id);
        format!(
            "{{\"selected\":{},\"edge\":{},\"diagram\":{}}}",
            json!(selected),
            json!(edge),
            self.d.to_json()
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
        .filter(|&(n, _)| n > 0)
        .map(|(n, title)| format!("{n} {title}"))
        .collect::<Vec<_>>()
        .join(", ")
}
