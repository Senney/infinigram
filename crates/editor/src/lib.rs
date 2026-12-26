//! The editor without a window or panels: a value [`Editor`] that is fed input and time, and gives back what to
//! draw and what the window should do.
//!
//! A window uses it like this. Pointer, wheel and key events go in through [`Editor::pointer_down`] and its
//! neighbours. After each, the window takes the [`Effect`]s with [`Editor::take_effects`] and does what they say.
//! While [`Editor::needs_frame`] is true it calls [`Editor::tick`] and [`Editor::paint`]; [`Editor::next_wake`] says
//! when something will happen with no input. Panels read [`Editor::properties`], [`Editor::outline`] and the other
//! data, and change things with [`Editor::run`].
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod answer;
mod clipboard;
mod command;
mod edit;
mod field;
mod gesture;
mod input;
mod library;
mod panels;
mod review;

use infinigram_core::model;
use infinigram_core::model::{
    Assets, BoxId, BoxPatch, Diagram, EdgeData, EdgeId, Id, Kind, Op, Pt as Point, Tree,
};
use infinigram_core::store::{EditError, Event, Store};
use infinigram_draw::{Face, Pt, Ruler, Surface};
use infinigram_scene::{Drag, Flight, Overlay, Painter, Style, Typing, View};

pub use answer::{Answer, ExportJob, PictureJob, Reply};
pub use command::{
    Align, BINDINGS, Chord, Command, Item, Key, Mods, ZOOM_BUTTON, ZOOM_KEY, shortcuts,
};
pub use field::TextField;
pub use infinigram_core::library::LibraryItem;
pub use infinigram_scene::{Camera, Theme, Wheel};
pub use input::{Button, Pointer, PointerKind};
pub use library::{Incoming, Section, Shelf};
pub use panels::{
    ArrowProps, BoxProps, Crumb, END_NAMES, Found, LinkGroup, LinkList, LinkRow, Outline,
    OutlineRow, Properties, kind_options,
};
pub use review::ReviewBar;

use field::Typed;

/// Said when someone tries to edit while suggested changes are shown.
const BLOCKED: &str =
    "Accept or reject the suggested changes first, or press Hide to keep editing.";

/// What a press on the canvas does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Selects, moves and pans.
    #[default]
    Move,
    /// Draws a new box.
    Box,
    /// Pulls an arrow.
    Arrow,
    /// Places words.
    Text,
    /// Draws by hand.
    Pen,
}

impl Tool {
    /// In the order of the toolbar.
    pub const ALL: [Tool; 5] = [Tool::Move, Tool::Box, Tool::Arrow, Tool::Text, Tool::Pen];

    /// The key that picks it.
    pub fn key(self) -> char {
        match self {
            Tool::Move => 'v',
            Tool::Box => 'b',
            Tool::Arrow => 'a',
            Tool::Text => 't',
            Tool::Pen => 'p',
        }
    }

    /// What the toolbar calls it.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Move => "Move",
            Tool::Box => "Box",
            Tool::Arrow => "Arrow",
            Tool::Text => "Text",
            Tool::Pen => "Pen",
        }
    }

    /// The name of its icon.
    pub fn icon(self) -> &'static str {
        match self {
            Tool::Move => "mouse-pointer-2",
            Tool::Box => "square",
            Tool::Arrow => "move-right",
            Tool::Text => "type",
            Tool::Pen => "pencil",
        }
    }
}

/// The shape of the pointer over the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    /// The usual arrow.
    #[default]
    Default,
    /// A text bar.
    Text,
    /// A cross, where something can be drawn or pulled out.
    Crosshair,
    /// An open hand.
    Grab,
    /// A closed hand, while panning.
    Grabbing,
    /// Arrows in four directions, over a dot of an arrow.
    Move,
}

impl Cursor {
    /// The CSS name.
    pub fn css(self) -> &'static str {
        match self {
            Cursor::Default => "default",
            Cursor::Text => "text",
            Cursor::Crosshair => "crosshair",
            Cursor::Grab => "grab",
            Cursor::Grabbing => "grabbing",
            Cursor::Move => "move",
        }
    }
}

/// A part of the window that the editor can ask to be opened or closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// The box that searches names.
    Find,
    /// Shapes and icons, on the left.
    Library,
    /// The outline and links, on the left.
    Outline,
}

/// A picture or page of the diagram for the window to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    /// A vector picture of what is on screen.
    Svg,
    /// A bitmap of what is on screen.
    Png,
    /// The whole diagram as a page that opens in a browser.
    Html,
}

/// Something for the window to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Something changed: paint again, and read the panel data again.
    Redraw,
    /// Put this on the clipboard.
    CopyText(String),
    /// Read the clipboard, then call [`Editor::paste_text`] or [`Editor::add_pictures`].
    RequestPaste,
    /// Show a text field on the canvas, filled, focused and with all of it selected.
    StartRename(TextField),
    /// Take that text field away.
    EndRename,
    /// Focus the field for the selected arrow's label, in the properties panel.
    FocusArrowLabel,
    /// Give the keyboard to the canvas.
    FocusCanvas,
    /// Open a panel.
    OpenPanel(Panel),
    /// Close a panel.
    ClosePanel(Panel),
    /// Close menus, such as the right-click menu.
    ClosePopups,
    /// Show these words to the person for a few seconds.
    Notice(String),
    /// Save the diagram ([`Editor::to_json`]), asking for a name if `as_new`.
    Save {
        /// Always ask where.
        as_new: bool,
    },
    /// Ask for a diagram to open, then call [`Editor::open`].
    Open,
    /// Start a new diagram, such as with [`Editor::new_diagram`].
    New,
    /// Make a picture or page.
    Export(ExportKind),
    /// The answer to a request that was waiting. See [`Reply::Later`].
    Answer {
        /// The number that [`Reply::Later`] gave.
        ticket: u64,
        /// What to send.
        answer: Answer,
    },
    /// Scroll the outline so that the selected row shows.
    RevealSelected,
}

/// Which way through the history.
#[derive(Clone, Copy)]
pub(crate) enum History {
    Undo,
    Redo,
}

/// A level-by-level visit that is under way.
struct Tour {
    /// Boxes still to visit, the next one last.
    stops: Vec<String>,
    /// When to set off again. `None` while flying.
    at: Option<f64>,
}

/// The editor. All that it knows is in this value.
pub struct Editor {
    store: Store,
    view: View,
    painter: Painter,
    ruler: Box<dyn Ruler>,
    flight: Option<Flight>,
    tour: Option<Tour>,
    tool: Tool,
    drag: Option<input::Press>,
    /// What takes back the gesture that is shown.
    preview: Vec<Op>,
    touches: Vec<input::Touch>,
    pinch: Option<input::Pinch>,
    /// The last single click, for telling a double-click.
    tap: Option<input::Tap>,
    /// Where the pointer last was, for pasting.
    pointer: Pt,
    space: bool,
    cursor: Cursor,
    field: Option<field::Editing>,
    /// A text field of a panel has the keyboard.
    in_field: bool,
    /// A dialog is open.
    dialog: bool,
    calm: bool,
    wheel_pans: bool,
    mac: bool,
    review: review::Review,
    waiting: Vec<answer::Waiting>,
    tickets: u64,
    places: panels::Places,
    /// The box for which an icon is being picked.
    icon_for: Option<BoxId>,
    effects: Vec<Effect>,
    /// Something to paint.
    dirty: bool,
    /// The layout is older than what would be drawn.
    stale: bool,
    /// The changes made, for tests.
    log: Option<Vec<Vec<Op>>>,
}

impl Editor {
    /// An editor with this diagram open in a window `w` by `h`. The ruler measures text as the window draws it.
    pub fn new(diagram: Diagram, w: f64, h: f64, ruler: Box<dyn Ruler>) -> Editor {
        let view = View::new(&diagram, w, h);
        Editor {
            store: Store::new(diagram),
            view,
            painter: Painter::default(),
            ruler,
            flight: None,
            tour: None,
            tool: Tool::Move,
            drag: None,
            preview: Vec::new(),
            touches: Vec::new(),
            pinch: None,
            tap: None,
            pointer: Pt { x: 400.0, y: 300.0 },
            space: false,
            cursor: Cursor::Default,
            field: None,
            in_field: false,
            dialog: false,
            calm: false,
            wheel_pans: false,
            mac: cfg!(target_os = "macos"),
            review: review::Review::default(),
            waiting: Vec::new(),
            tickets: 0,
            places: panels::Places::default(),
            icon_for: None,
            effects: Vec::new(),
            dirty: true,
            stale: true,
            log: None,
        }
    }

    // ---------- what there is ----------

    /// The diagram, the selection and the history.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The diagram on screen. While suggested changes are shown, a copy with them in it.
    pub fn diagram(&self) -> &Diagram {
        self.store.diagram()
    }

    /// The person's own diagram as a file.
    pub fn to_json(&self) -> String {
        self.store.real().to_json()
    }

    /// The window and camera.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The tool in hand.
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// The shape the pointer should have.
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Whether a press on the canvas has not ended.
    pub fn pressed(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether the wheel pans rather than zooms. The window keeps this as a preference.
    pub fn wheel_pans(&self) -> bool {
        self.wheel_pans
    }

    /// Sets what the wheel does.
    pub fn set_wheel_pans(&mut self, pans: bool) {
        self.wheel_pans = pans;
        self.redraw();
    }

    /// Sets that the person asked for less movement, so that flights arrive at once.
    pub fn set_reduced_motion(&mut self, calm: bool) {
        self.calm = calm;
    }

    /// Sets which keys shortcuts are written with. Starts as the system it was built for.
    pub fn set_mac(&mut self, mac: bool) {
        self.mac = mac;
    }

    /// Says whether a text field in a panel has the keyboard, so that keys are left to it.
    pub fn set_field_focus(&mut self, focused: bool) {
        self.in_field = focused;
    }

    /// Says whether a dialog is open: keys are ignored and suggestions wait.
    pub fn set_dialog_open(&mut self, open: bool) {
        self.dialog = open;
    }

    /// Records that the diagram was saved.
    pub fn mark_saved(&mut self) {
        self.store.set_dirty(false);
        self.redraw();
    }

    /// Sets that the diagram can only be looked at.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.store.set_read_only(read_only);
        self.redraw();
    }

    // ---------- opening ----------

    /// Opens another diagram. Read it with `Diagram::from_json` first, so that a bad file loses nothing.
    pub fn open(&mut self, diagram: Diagram, dirty: bool) {
        self.close_edit(Typed::Keep);
        self.cancel_press();
        self.stop();
        let event = self.store.load(diagram, dirty);
        self.changed(event);
    }

    /// Opens an empty diagram that keeps the pictures of this one.
    pub fn new_diagram(&mut self) {
        let mut assets = Assets::default();
        for (id, asset) in self.store.real().assets().iter() {
            assets.insert(id, asset.clone());
        }
        let mut root = Tree::new("root", Kind::System, 0.0, 0.0, 1000.0, 640.0);
        root.name = "Untitled".into();
        let diagram = Diagram::new(root, Vec::new(), assets).unwrap_or_else(|_| Diagram::blank());
        self.open(diagram, false);
    }

    // ---------- changing ----------

    /// What follows from a change to the store.
    fn changed(&mut self, event: Event) {
        match event {
            Event::Load => {
                self.preview.clear();
                self.view.cam = self
                    .view
                    .frame(self.store.diagram(), self.store.diagram().root());
                self.painter.forget();
                self.places.forget();
                self.icon_for = None;
                self.load_ends_review();
            }
            Event::Edit | Event::Swap => {
                let d = self.store.diagram();
                if !d.contains(self.view.cam.f) {
                    self.view.cam = self.view.frame(d, d.root());
                }
            }
            Event::Select => {}
        }
        if event != Event::Select {
            self.view.rebase(self.store.diagram());
        }
        self.redraw();
    }

    /// Makes a change as one step to undo. Steps with the same tag are one.
    fn change(&mut self, ops: Vec<Op>, tag: Option<&str>) {
        if ops.is_empty() {
            return;
        }
        self.take_back();
        if let Some(log) = &mut self.log {
            log.push(ops.clone());
        }
        match self.store.change(ops, tag) {
            Ok(Some(event)) => self.changed(event),
            Ok(None) => {}
            Err(EditError::Blocked) => self.notice(BLOCKED),
            // Every change is made from what is there, so this would be a fault here. Nothing was changed.
            Err(EditError::Op(e)) => self.notice(e.to_string()),
        }
    }

    fn step(&mut self, way: History) {
        self.take_back();
        let step = match way {
            History::Undo => self.store.undo(),
            History::Redo => self.store.redo(),
        };
        match step {
            Ok(Some(event)) => self.changed(event),
            Ok(None) => {}
            Err(EditError::Blocked) => self.notice(BLOCKED),
            Err(EditError::Op(e)) => self.notice(e.to_string()),
        }
    }

    /// Selects boxes and, or, an arrow.
    pub fn select(&mut self, boxes: &[BoxId], edge: Option<EdgeId>) {
        let d = self.store.diagram();
        let boxes: Vec<BoxId> = boxes.iter().copied().filter(|&n| d.contains(n)).collect();
        if let Some(event) = self.store.select(&boxes, edge) {
            self.changed(event);
        }
    }

    /// The box that was added with this file id.
    fn id_of(&self, n: BoxId) -> Option<Id> {
        self.store.diagram().get(n).map(|b| b.id.clone())
    }

    fn select_ids<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        let d = self.store.diagram();
        let boxes: Vec<BoxId> = ids.into_iter().filter_map(|id| d.find(id)).collect();
        self.select(&boxes, None);
    }

    /// Shows changes that are not made yet, in place of those shown before.
    fn show_preview(&mut self, ops: Vec<Op>) {
        self.take_back();
        if let Ok(back) = self.store.preview(ops) {
            self.preview = back;
        }
        self.redraw();
    }

    /// Puts back what a gesture showed.
    fn take_back(&mut self) {
        if self.preview.is_empty() {
            return;
        }
        for op in std::mem::take(&mut self.preview) {
            // One at a time, so that something deleted meanwhile does not keep the rest from going back.
            let _ = self.store.preview(vec![op]);
        }
        self.redraw();
    }

    /// Changes one box's fields as one step.
    fn set_box(&mut self, n: BoxId, v: BoxPatch, tag: Option<&str>) {
        if let Some(id) = self.id_of(n) {
            self.change(vec![Op::set(id, v)], tag);
        }
    }

    // ---------- the camera ----------

    /// Flies to a box. A row or other leaf is shown in the box around it.
    pub fn fly_to(&mut self, n: BoxId) {
        self.stop();
        self.takeoff(n);
    }

    fn takeoff(&mut self, n: BoxId) {
        if !self.store.diagram().contains(n) {
            return;
        }
        let flight = Flight::new(self.store.diagram(), &mut self.view, n, self.calm);
        self.flight = (!flight.done()).then_some(flight);
        self.redraw();
    }

    /// Stops a flight or tour under way.
    pub fn stop(&mut self) {
        self.flight = None;
        self.tour = None;
    }

    /// Zooms by `z` with the middle of the window staying put.
    fn zoom(&mut self, z: f64) {
        self.stop();
        let (w, h) = (self.view.w, self.view.h);
        self.view.zoom_at(self.store.diagram(), w / 2.0, h / 2.0, z);
        self.redraw();
    }

    /// Looks from here.
    pub fn look(&mut self, at: Camera) {
        self.stop();
        if self.store.diagram().contains(at.f) {
            self.view.look(self.store.diagram(), at);
            self.redraw();
        }
    }

    /// Scrolls or pinches at a point of the canvas.
    pub fn wheel(&mut self, turn: Wheel, at: Pt) {
        self.close_edit(Typed::Keep);
        self.effect(Effect::ClosePopups);
        self.stop();
        self.view
            .wheel(self.store.diagram(), turn, at.x, at.y, self.wheel_pans);
        self.redraw();
    }

    /// Gives the canvas a new size, and says how much of its left side a panel covers. Narrow windows have the
    /// panel over everything, so it counts for nothing there.
    pub fn resize(&mut self, w: f64, h: f64, inset: f64) {
        let d = self.store.diagram();
        let fitted = self.view.is_fitted(d);
        let inset = if w > 900.0 { inset } else { 0.0 };
        if (w, h, inset) == (self.view.w, self.view.h, self.view.inset) {
            return;
        }
        (self.view.w, self.view.h, self.view.inset) = (w, h, inset);
        if fitted {
            self.view.cam = self.view.frame(d, d.root());
        }
        self.view.rebase(d);
        self.redraw();
    }

    // ---------- time and drawing ----------

    /// Moves flights and tours on, and answers requests that have waited long enough. `now` is in milliseconds,
    /// on the clock of the pointer events.
    pub fn tick(&mut self, now: f64) {
        if let Some(flight) = &mut self.flight {
            let done = flight.tick(self.store.diagram(), &mut self.view, now);
            if done {
                self.flight = None;
            }
            self.redraw();
        }
        self.tour_on(now);
        self.answer_due(now);
    }

    fn tour_on(&mut self, now: f64) {
        if self.flight.is_some() {
            return;
        }
        let Some(tour) = &mut self.tour else { return };
        match tour.at {
            None => tour.at = Some(now + 1100.0),
            Some(at) if now >= at => {
                tour.at = None;
                match tour.stops.pop() {
                    Some(id) => match self.store.diagram().find(&id) {
                        Some(n) => self.takeoff(n),
                        None => self.tour = None,
                    },
                    None => self.tour = None,
                }
            }
            Some(_) => {}
        }
    }

    /// Visits a few levels, deepest first where the diagram is fullest.
    fn start_tour(&mut self) {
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
        self.stop();
        self.select(&[], None);
        let d = self.store.diagram();
        let mut stops: Vec<String> = SAMPLE
            .iter()
            .filter(|id| d.find(id).is_some())
            .map(|&id| id.to_owned())
            .collect();
        if stops.len() < SAMPLE.len() {
            let id = |n: BoxId| d[n].id.to_string();
            stops = vec![id(d.root())];
            let mut n = d.root();
            loop {
                let mut busiest: Option<BoxId> = None;
                for &k in d.kids(n) {
                    let wider = busiest.is_none_or(|b| d.kids(k).len() > d.kids(b).len());
                    if !infinigram_core::kinds::is_leaf(d[k].kind) && wider {
                        busiest = Some(k);
                    }
                }
                let Some(k) = busiest else { break };
                n = k;
                stops.push(id(n));
            }
            stops.push(id(d.root()));
        }
        stops.reverse();
        let Some(first) = stops.pop().and_then(|id| d.find(&id)) else {
            return;
        };
        self.takeoff(first);
        self.tour = Some(Tour { stops, at: None });
    }

    /// Whether there is something to paint, or something is moving. When false, no frame is needed.
    pub fn needs_frame(&self) -> bool {
        self.dirty || self.flight.is_some()
    }

    /// When [`Editor::tick`] will next have something to do although nothing is moving.
    pub fn next_wake(&self) -> Option<f64> {
        let tour = self.tour.as_ref().and_then(|t| t.at);
        let asked = self.waiting.iter().map(|w| w.until);
        tour.into_iter().chain(asked).reduce(f64::min)
    }

    /// Takes what the window has to do.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    fn effect(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.effect(Effect::Notice(text.into()));
    }

    fn redraw(&mut self) {
        (self.dirty, self.stale) = (true, true);
        if !self.effects.contains(&Effect::Redraw) {
            self.effects.push(Effect::Redraw);
        }
    }

    /// Works out where arrows and labels are, if that changed since it was last drawn.
    fn arrange(&mut self) {
        if !self.stale {
            return;
        }
        let scene = self.view.scene(
            self.store.diagram(),
            self.store.selected(),
            self.store.selected_edge(),
            self.review.marks(&self.store),
        );
        self.painter.arrange(&scene, self.ruler.as_mut());
        self.stale = false;
    }

    /// Draws the diagram, the marks on what is selected and what the gesture under way shows.
    pub fn paint<S: Surface + ?Sized>(&mut self, g: &mut S, theme: Theme) {
        let style = Style {
            typing: Typing {
                n: self.field.as_ref().and_then(field::Editing::hides),
                open: self.field.is_some(),
            },
            read_only: self.store.read_only(),
            ..Style::new(theme)
        };
        let scene = self.view.scene(
            self.store.diagram(),
            self.store.selected(),
            self.store.selected_edge(),
            self.review.marks(&self.store),
        );
        self.painter.paint(g, &scene, &style);
        self.stale = false;
        let over = self.marks(theme);
        infinigram_scene::paint_overlay(g, &over, theme, self.view.w, self.view.h);
        self.dirty = false;
    }

    /// What is drawn over the diagram: outlines, handles, dots, guides and what is being drawn.
    pub fn overlay(&mut self, theme: Theme) -> Overlay {
        self.arrange();
        self.marks(theme)
    }

    fn marks(&self, theme: Theme) -> Overlay {
        let d = self.store.diagram();
        let drag = self.drag.as_ref().map(|press| Drag {
            moved: press.moved,
            keeps_dots: press.gesture.keeps_dots(),
        });
        let mut over = self.view.marks(
            d,
            self.painter.layout(),
            self.store.selected(),
            self.store.selected_edge(),
            drag,
        );
        if let Some(press) = &self.drag {
            press.gesture.draw(&self.view, d, theme, &mut over);
        }
        over
    }

    /// The width of a line of words at size `px`, as they are on the canvas.
    fn measure(&mut self, line: &str, px: f64) -> f64 {
        self.ruler.width(line, Face::SansMedium, px)
    }

    /// Keeps a list of the changes made, for tests.
    #[doc(hidden)]
    pub fn record_changes(&mut self) {
        self.log = Some(Vec::new());
    }

    /// Applies changes as one undo step, as the editor's own actions do.
    #[doc(hidden)]
    pub fn apply_for_tests(&mut self, ops: Vec<Op>) {
        self.change(ops, None);
    }

    /// The changes made since the last call.
    #[doc(hidden)]
    pub fn take_changes(&mut self) -> Vec<Vec<Op>> {
        self.log.as_mut().map(std::mem::take).unwrap_or_default()
    }
}

/// A new box of this kind, with nothing in it yet.
fn make(kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Tree {
    Tree::new(model::uid(), kind, x, y, w, h)
}

/// A new arrow with an empty label.
fn arrow(from: &str, to: &str) -> EdgeData {
    EdgeData::new(model::uid(), from, to).with_label("")
}

/// A point on screen as the diagram writes points.
fn point(p: Pt) -> Point {
    [p.x, p.y]
}
