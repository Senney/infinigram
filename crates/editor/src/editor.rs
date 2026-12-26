//! The [`Editor`] itself: what it holds, changing the diagram through it, the camera, time and drawing.

use std::sync::Arc;

use infinigram_core::model::{Assets, BoxId, BoxPatch, Diagram, EdgeId, Id, Kind, Op, Tree};
use infinigram_core::store::{Changes, EditError, Event, Store};
use infinigram_draw::{Face, Pt, Ruler, Surface};
use infinigram_scene::{
    Camera, Drag, Flight, Motion, Overlay, Painter, Style, Theme, Typing, View, Wheel, Wheeling,
};

use crate::field::{self, Typed};
use crate::tour::Tour;
use crate::{Cursor, Effect, Tool, answer, input, panels, review};

/// Said when someone tries to edit while suggested changes are shown.
pub(crate) const BLOCKED: &str =
    "Accept or reject the suggested changes first, or press Hide to keep editing.";

/// Which way through the history.
#[derive(Clone, Copy)]
pub(crate) enum History {
    Undo,
    Redo,
}

/// The editor. All that it knows is in this value.
pub struct Editor {
    pub(crate) store: Store,
    pub(crate) view: View,
    pub(crate) painter: Painter,
    pub(crate) ruler: Box<dyn Ruler>,
    pub(crate) flight: Option<Flight>,
    pub(crate) tour: Option<Tour>,
    pub(crate) tool: Tool,
    pub(crate) drag: Option<input::Press>,
    /// What takes back the gesture that is shown.
    pub(crate) preview: Vec<Op>,
    pub(crate) touches: Vec<input::Touch>,
    pub(crate) pinch: Option<input::Pinch>,
    /// The last single click, for telling a double-click.
    pub(crate) tap: Option<input::Tap>,
    /// Where the pointer last was, for pasting.
    pub(crate) pointer: Pt,
    pub(crate) space: bool,
    pub(crate) cursor: Cursor,
    pub(crate) field: Option<field::Editing>,
    /// A text field of a panel has the keyboard.
    pub(crate) in_field: bool,
    /// A dialog is open.
    pub(crate) dialog: bool,
    pub(crate) calm: bool,
    pub(crate) wheel_pans: bool,
    pub(crate) mac: bool,
    pub(crate) review: review::Review,
    pub(crate) waiting: Vec<answer::Waiting>,
    pub(crate) tickets: u64,
    pub(crate) places: panels::Places,
    /// The box for which an icon is being picked.
    pub(crate) icon_for: Option<BoxId>,
    pub(crate) effects: Vec<Effect>,
    /// Something to paint.
    pub(crate) dirty: bool,
    /// The layout is older than what would be drawn.
    pub(crate) stale: bool,
    /// The changes made, for tests.
    pub(crate) log: Option<Vec<Vec<Op>>>,
}

impl Editor {
    /// An editor with this diagram open in a window `w` by `h`. The ruler measures text as the window draws it.
    pub fn new(diagram: Diagram, w: f64, h: f64, ruler: Box<dyn Ruler>) -> Self {
        let view = View::new(&diagram, w, h);
        Self {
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
    pub fn open(&mut self, diagram: Diagram, changes: Changes) {
        self.close_edit(Typed::Keep);
        self.cancel_press();
        self.stop();
        let event = self.store.load(diagram, changes);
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
        self.open(diagram, Changes::Saved);
    }

    // ---------- changing ----------

    /// What follows from a change to the store.
    pub(crate) fn changed(&mut self, event: Event) {
        match event {
            Event::Load => {
                self.preview.clear();
                self.view.camera = self
                    .view
                    .frame(self.store.diagram(), self.store.diagram().root());
                self.painter.forget();
                self.places.forget();
                self.icon_for = None;
                self.load_ends_review();
            }
            Event::Edit | Event::Swap => {
                let diagram = self.store.diagram();
                if !diagram.contains(self.view.camera.box_id) {
                    self.view.camera = self.view.frame(diagram, diagram.root());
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
    pub(crate) fn change(&mut self, ops: Vec<Op>, tag: Option<&str>) {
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
            Err(EditError::Op(error)) => self.notice(error.to_string()),
        }
    }

    pub(crate) fn step(&mut self, way: History) {
        self.take_back();
        let step = match way {
            History::Undo => self.store.undo(),
            History::Redo => self.store.redo(),
        };
        match step {
            Ok(Some(event)) => self.changed(event),
            Ok(None) => {}
            Err(EditError::Blocked) => self.notice(BLOCKED),
            Err(EditError::Op(error)) => self.notice(error.to_string()),
        }
    }

    /// Selects boxes and, or, an arrow.
    pub fn select(&mut self, boxes: &[BoxId], edge: Option<EdgeId>) {
        let diagram = self.store.diagram();
        let boxes: Vec<BoxId> = boxes
            .iter()
            .copied()
            .filter(|&node| diagram.contains(node))
            .collect();
        if let Some(event) = self.store.select(&boxes, edge) {
            self.changed(event);
        }
    }

    /// The box that was added with this file id.
    fn id_of(&self, node: BoxId) -> Option<Id> {
        self.store.diagram().get(node).map(|b| Arc::clone(&b.id))
    }

    pub(crate) fn select_ids<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        let diagram = self.store.diagram();
        let boxes: Vec<BoxId> = ids.into_iter().filter_map(|id| diagram.find(id)).collect();
        self.select(&boxes, None);
    }

    /// Shows changes that are not made yet, in place of those shown before.
    pub(crate) fn show_preview(&mut self, ops: Vec<Op>) {
        self.take_back();
        if let Ok(back) = self.store.preview(ops) {
            self.preview = back;
        }
        self.redraw();
    }

    /// Puts back what a gesture showed.
    pub(crate) fn take_back(&mut self) {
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
    pub(crate) fn set_box(&mut self, node: BoxId, patch: BoxPatch, tag: Option<&str>) {
        if let Some(id) = self.id_of(node) {
            self.change(vec![Op::set(id, patch)], tag);
        }
    }

    // ---------- the camera ----------

    /// Flies to a box. A row or other leaf is shown in the box around it.
    pub fn fly_to(&mut self, node: BoxId) {
        self.stop();
        self.takeoff(node);
    }

    pub(crate) fn takeoff(&mut self, node: BoxId) {
        if !self.store.diagram().contains(node) {
            return;
        }
        let flight = Flight::new(
            self.store.diagram(),
            &mut self.view,
            node,
            if self.calm {
                Motion::Reduced
            } else {
                Motion::Animated
            },
        );
        self.flight = (!flight.done()).then_some(flight);
        self.redraw();
    }

    /// Stops a flight or tour under way.
    pub fn stop(&mut self) {
        self.flight = None;
        self.tour = None;
    }

    /// Zooms by `z` with the middle of the window staying put.
    pub(crate) fn zoom(&mut self, factor: f64) {
        self.stop();
        let (w, h) = (self.view.w, self.view.h);
        self.view
            .zoom_at(self.store.diagram(), w / 2.0, h / 2.0, factor);
        self.redraw();
    }

    /// Looks from here.
    pub fn look(&mut self, at: Camera) {
        self.stop();
        if self.store.diagram().contains(at.box_id) {
            self.view.look(self.store.diagram(), at);
            self.redraw();
        }
    }

    /// Scrolls or pinches at a point of the canvas.
    pub fn wheel(&mut self, turn: Wheel, at: Pt) {
        self.close_edit(Typed::Keep);
        self.effect(Effect::ClosePopups);
        self.stop();
        self.view.wheel(
            self.store.diagram(),
            turn,
            at.x,
            at.y,
            if self.wheel_pans {
                Wheeling::Pans
            } else {
                Wheeling::Zooms
            },
        );
        self.redraw();
    }

    /// Gives the canvas a new size, and says how much of its left side a panel covers. Narrow windows have the
    /// panel over everything, so it counts for nothing there.
    pub fn resize(&mut self, w: f64, h: f64, inset: f64) {
        let diagram = self.store.diagram();
        let fitted = self.view.is_fitted(diagram);
        let inset = if w > 900.0 { inset } else { 0.0 };
        if (w, h, inset) == (self.view.w, self.view.h, self.view.inset) {
            return;
        }
        (self.view.w, self.view.h, self.view.inset) = (w, h, inset);
        if fitted {
            self.view.camera = self.view.frame(diagram, diagram.root());
        }
        self.view.rebase(diagram);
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

    pub(crate) fn effect(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    pub(crate) fn notice(&mut self, text: impl Into<String>) {
        self.effect(Effect::Notice(text.into()));
    }

    pub(crate) fn redraw(&mut self) {
        (self.dirty, self.stale) = (true, true);
        if !self.effects.contains(&Effect::Redraw) {
            self.effects.push(Effect::Redraw);
        }
    }

    /// Works out where arrows and labels are, if that changed since it was last drawn.
    pub(crate) fn arrange(&mut self) {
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
    pub fn paint<S: Surface + ?Sized>(&mut self, surface: &mut S, theme: Theme) {
        let style = Style {
            typing: Typing {
                node: self.field.as_ref().and_then(field::Editing::hides),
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
        self.painter.paint(surface, &scene, &style);
        self.stale = false;
        let over = self.marks(theme);
        infinigram_scene::paint_overlay(surface, &over, theme, self.view.w, self.view.h);
        self.dirty = false;
    }

    /// What is drawn over the diagram: outlines, handles, dots, guides and what is being drawn.
    pub fn overlay(&mut self, theme: Theme) -> Overlay {
        self.arrange();
        self.marks(theme)
    }

    fn marks(&self, theme: Theme) -> Overlay {
        let diagram = self.store.diagram();
        let drag = self.drag.as_ref().map(|press| Drag {
            moved: press.moved,
            keeps_dots: press.gesture.keeps_dots(),
        });
        let mut over = self.view.marks(
            diagram,
            self.painter.layout(),
            self.store.selected(),
            self.store.selected_edge(),
            drag,
        );
        if let Some(press) = &self.drag {
            press.gesture.draw(&self.view, diagram, theme, &mut over);
        }
        over
    }

    /// The width of a line of words at size `px`, as they are on the canvas.
    pub(crate) fn measure(&mut self, line: &str, px: f64) -> f64 {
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
        self.log.as_mut().map_or_default(std::mem::take)
    }
}
