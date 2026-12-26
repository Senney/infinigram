//! Mouse, pen and touch on the canvas: which gesture a press starts, pinching, and clicks. What each gesture does is
//! in `gesture.rs`.

use infinigram_core::kinds;
use infinigram_core::model::{BoxId, EdgeId};
use infinigram_draw::Pt;
use infinigram_scene::Dot;

use crate::field::Typed;
use crate::gesture::{Gesture, To};
use crate::{Cursor, Editor, Effect, Item, Mods, Tool};

/// What is pressing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerKind {
    /// A mouse or trackpad.
    #[default]
    Mouse,
    /// A pen.
    Pen,
    /// A finger.
    Touch,
}

/// Which button went down or up. A finger or a pen tip is `Left`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Button {
    /// The main button.
    #[default]
    Left,
    /// The wheel. It pans.
    Middle,
    /// It opens the menu: see [`Editor::context_menu`]. A press with it does nothing here.
    Right,
    /// Any other.
    Other,
}

/// One pointer at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// Tells fingers apart.
    pub id: u64,
    /// What it is.
    pub kind: PointerKind,
    /// Where, on the canvas.
    pub at: Pt,
    /// The button that went down or up. Ignored for moves.
    pub button: Button,
    /// The keys that are held.
    pub mods: Mods,
    /// When, in milliseconds.
    pub time: f64,
}

impl Pointer {
    /// The mouse at a place, with its main button and no keys.
    #[must_use]
    pub fn new(x: f64, y: f64, time: f64) -> Self {
        Self {
            id: 1,
            kind: PointerKind::Mouse,
            at: Pt { x, y },
            button: Button::Left,
            mods: Mods::default(),
            time,
        }
    }
}

/// A press on the canvas that has not ended.
pub(crate) struct Press {
    id: u64,
    button: Button,
    pub(crate) gesture: Gesture,
    /// Where it started.
    from: Pt,
    shift: bool,
    pub(crate) moved: bool,
}

/// A finger, or another pointer that is down.
pub(crate) struct Touch {
    id: u64,
    at: Pt,
}

/// A click: when and where.
pub(crate) struct Tap {
    time: f64,
    at: Pt,
}

/// How a press ends.
#[derive(Clone, Copy)]
enum Ending {
    /// Let go.
    Drop,
    /// Called off.
    Cancel,
}

/// Two fingers: how far apart they were and the point between them.
#[derive(Clone, Copy)]
pub(crate) struct Pinch {
    apart: f64,
    mid: Pt,
}

#[expect(
    clippy::manual_midpoint,
    reason = "the sum is rounded as it always was"
)]
fn pair(touches: &[Touch]) -> Pinch {
    let (a, b) = (touches[0].at, touches[1].at);
    Pinch {
        apart: (a.x - b.x).hypot(a.y - b.y),
        mid: Pt {
            x: (a.x + b.x) / 2.0,
            y: (a.y + b.y) / 2.0,
        },
    }
}

impl Editor {
    /// The one selected box, when it can be moved.
    pub(crate) fn single(&self) -> Option<BoxId> {
        match self.store.selected() {
            &[node] if self.view.movable(self.store.diagram(), node) => Some(node),
            _ => None,
        }
    }

    /// The single selected box, when one of its handles is near the point.
    fn on_handle(&self, at: Pt, near: f64) -> Option<BoxId> {
        let node = self.single()?;
        let diagram = self.store.diagram();
        let hit = self.view.shows_handles(diagram, node)
            && self
                .view
                .handles(diagram, node)
                .iter()
                .any(|h| (h.x - at.x).hypot(h.y - at.y) < near);
        hit.then_some(node)
    }

    /// The dot of the selected arrow near the point.
    fn grab_dot(&mut self, at: Pt, near: f64) -> Option<Dot> {
        let edge = self.store.selected_edge()?;
        self.arrange();
        infinigram_scene::grab(
            &self.view,
            self.store.diagram(),
            self.painter.layout(),
            edge,
            at.x,
            at.y,
            near,
        )
    }

    fn edge_at(&mut self, at: Pt) -> Option<EdgeId> {
        self.arrange();
        self.view.hit_edge(self.painter.layout(), at.x, at.y)
    }

    pub(crate) fn box_at(&self, at: Pt) -> BoxId {
        self.view.hit(self.store.diagram(), at.x, at.y)
    }

    /// A button went down, or a finger touched.
    pub fn pointer_down(&mut self, pointer: Pointer) {
        if matches!(pointer.button, Button::Right | Button::Other) {
            return;
        }
        self.stop();
        self.effect(Effect::ClosePopups);
        // As the focus moves to the canvas.
        self.close_edit(Typed::Keep);
        self.in_field = false;
        self.effect(Effect::FocusCanvas);
        self.pointer = pointer.at;
        match self.touches.iter_mut().find(|touch| touch.id == pointer.id) {
            Some(touch) => touch.at = pointer.at,
            None => self.touches.push(Touch {
                id: pointer.id,
                at: pointer.at,
            }),
        }
        if self.pinch.is_some() {
            return;
        }
        if self.touches.len() == 2 {
            self.finish(Ending::Cancel, pointer.time);
            self.pinch = Some(pair(&self.touches));
            return;
        }
        if self.drag.is_some() {
            return;
        }
        // Suggested changes can only be looked at, as can a diagram that is read only.
        let looking = pointer.button == Button::Middle
            || self.space
            || self.store.suggesting()
            || self.store.read_only();
        let gesture = if looking {
            Gesture::panning(pointer.at)
        } else {
            self.start(pointer)
        };
        self.drag = Some(Press {
            id: pointer.id,
            button: pointer.button,
            gesture,
            from: pointer.at,
            shift: pointer.mods.shift,
            moved: false,
        });
        self.redraw();
    }

    /// What a press with the tool in hand starts.
    fn start(&mut self, pointer: Pointer) -> Gesture {
        let at = pointer.at;
        match self.tool {
            Tool::Box => Gesture::drawing(at),
            Tool::Pen => Gesture::inking(
                at,
                self.view.room(self.store.diagram(), at.x, at.y, |_| false),
            ),
            Tool::Text => Gesture::Writing { at },
            Tool::Arrow => {
                let node = self.box_at(at);
                if self.store.diagram().up(node).is_some() {
                    Gesture::Linking { at, from: node }
                } else {
                    Gesture::panning(at)
                }
            }
            Tool::Move => self.start_move(pointer),
        }
    }

    /// With the pointer tool, it depends on what is there.
    fn start_move(&mut self, pointer: Pointer) -> Gesture {
        let at = pointer.at;
        let touch = pointer.kind == PointerKind::Touch;
        let near = if touch { 24.0 } else { 13.0 };
        let dot = self.grab_dot(at, if touch { 24.0 } else { 10.0 });
        if let (Some(dot), Some(edge)) = (dot, self.store.selected_edge()) {
            return Gesture::steering(at, self.store.diagram(), edge, dot);
        }
        let node = self.box_at(at);
        let diagram = self.store.diagram();
        if let Some(one) = self.single() {
            let area = self.view.rect(diagram, one);
            if !kinds::is_ink(diagram[one].kind)
                && (area.right() - at.x).hypot(area.bottom() - at.y) < near
            {
                return Gesture::resizing(&self.view, diagram, at, one);
            }
        }
        if let Some(from) = self.on_handle(at, near) {
            return Gesture::Linking { at, from };
        }
        if pointer.mods.shift {
            return Gesture::framing(at);
        }
        let on_selection = self
            .store
            .selected()
            .iter()
            .any(|&s| diagram.inside(node, s) && self.view.movable(diagram, s));
        if on_selection {
            return Gesture::moving(&self.view, diagram, at, self.roots(), None);
        }
        // A closed box moves straight away. An open one pans until it is selected.
        let closed = diagram.up(node).is_some()
            && self.view.openness(diagram, node) < 0.5
            && self.view.movable(diagram, node);
        if closed && self.edge_at(at).is_none() {
            return Gesture::moving(&self.view, self.store.diagram(), at, vec![node], Some(node));
        }
        Gesture::panning(at)
    }

    /// The pointer moved. `trail` holds the places it passed since the last call, the newest last, when the system
    /// gives more than one: drawing by hand uses them all. It can be empty.
    pub fn pointer_move(&mut self, pointer: Pointer, trail: &[Pt]) {
        self.pointer = pointer.at;
        let Some(touch) = self.touches.iter_mut().find(|touch| touch.id == pointer.id) else {
            self.hover(pointer.at);
            return;
        };
        touch.at = pointer.at;
        if let Some(was) = self.pinch {
            if self.touches.len() >= 2 {
                let now = pair(&self.touches);
                let diagram = self.store.diagram();
                self.view
                    .pan(diagram, now.mid.x - was.mid.x, now.mid.y - was.mid.y);
                if was.apart > 0.0 && now.apart > 0.0 {
                    self.view
                        .zoom_at(diagram, now.mid.x, now.mid.y, now.apart / was.apart);
                }
                self.pinch = Some(now);
                self.redraw();
            }
            return;
        }
        let Some(press) = &self.drag else { return };
        if press.id != pointer.id {
            return;
        }
        // The first few pixels do not count, so that a click is not a move.
        if !press.moved && (pointer.at.x - press.from.x).hypot(pointer.at.y - press.from.y) < 4.0 {
            return;
        }
        self.arrange();
        let Some(mut press) = self.drag.take() else {
            return;
        };
        press.moved = true;
        let one = [pointer.at];
        let to = To {
            at: pointer.at,
            trail: if trail.is_empty() { &one } else { trail },
            shift: pointer.mods.shift,
            alt: pointer.mods.alt,
        };
        self.move_gesture(&mut press.gesture, to);
        if let Some(cursor) = press.gesture.cursor() {
            self.cursor = cursor;
        }
        self.drag = Some(press);
        self.redraw();
    }

    /// The pointer moved with no button down.
    fn hover(&mut self, at: Pt) {
        if self.tool != Tool::Move {
            return;
        }
        self.cursor = if self.space {
            Cursor::Grab
        } else if self.on_handle(at, 13.0).is_some() {
            Cursor::Crosshair
        } else if self.grab_dot(at, 10.0).is_some() {
            Cursor::Move
        } else {
            Cursor::Default
        };
    }

    /// A button came up, or a finger left.
    pub fn pointer_up(&mut self, pointer: Pointer) {
        let Some(i) = self.touches.iter().position(|touch| touch.id == pointer.id) else {
            return;
        };
        // Another button than the one that is dragging.
        if self
            .drag
            .as_ref()
            .is_some_and(|press| press.id == pointer.id && press.button != pointer.button)
        {
            return;
        }
        self.touches.remove(i);
        if self.pinch.is_some() {
            if self.touches.len() < 2 {
                self.pinch = None;
                self.touches.clear();
            }
            return;
        }
        self.finish(Ending::Drop, pointer.time);
    }

    /// The system took the pointer away.
    pub fn pointer_cancel(&mut self, id: u64) {
        self.touches.retain(|t| t.id != id);
        self.pinch = None;
        self.finish(Ending::Cancel, 0.0);
    }

    /// Calls off a press, leaving nothing changed.
    pub(crate) fn cancel_press(&mut self) {
        self.touches.clear();
        self.pinch = None;
        self.finish(Ending::Cancel, 0.0);
    }

    fn finish(&mut self, ending: Ending, time: f64) {
        let press = self.drag.take();
        self.set_tool(self.tool);
        let Some(press) = press else { return };
        let Press {
            gesture,
            from,
            shift,
            moved,
            ..
        } = press;
        if moved {
            match ending {
                Ending::Cancel => self.take_back(),
                Ending::Drop => self.drop_gesture(gesture),
            }
            return;
        }
        if matches!(ending, Ending::Cancel) {
            return;
        }
        match gesture {
            Gesture::Steering(s) => {
                if self.doubled(from, time) {
                    self.remove_tapped(&s);
                }
            }
            Gesture::Writing { at } => self.start_text(at),
            _ => {
                if self.tool == Tool::Move || self.store.suggesting() {
                    let again = self.doubled(from, time);
                    self.clicked(from, shift, again);
                }
            }
        }
    }

    /// Whether a click here follows another one closely enough to make a double-click.
    fn doubled(&mut self, at: Pt, time: f64) -> bool {
        let again = self.tap.as_ref().is_some_and(|last| {
            time - last.time < 380.0 && (at.x - last.at.x).hypot(at.y - last.at.y) < 24.0
        });
        self.tap = (!again).then_some(Tap { time, at });
        again
    }

    fn clicked(&mut self, at: Pt, shift: bool, again: bool) {
        let node = self.box_at(at);
        let diagram = self.store.diagram();
        let root = node == diagram.root();
        let leaf = kinds::is_leaf(diagram[node].kind);
        let child = diagram.up(node).is_some();
        let movable = self.view.movable(diagram, node);
        let edge = if root || self.view.openness(diagram, node) >= 0.5 {
            self.edge_at(at)
        } else {
            None
        };
        if again && leaf {
            if !self.store.suggesting() {
                self.select(&[node], None);
                self.rename(node);
            }
        } else if again {
            self.select(&[], None);
            self.fly_to(node);
        } else if shift && child {
            let mut picked = self.store.selected().to_vec();
            match picked.iter().position(|&q| q == node) {
                Some(i) => {
                    picked.remove(i);
                }
                None => picked.push(node),
            }
            self.select(&picked, None);
        } else if edge.is_some() {
            self.select(&[], edge);
        } else if movable {
            self.select(&[node], None);
        } else {
            self.select(&[], None);
        }
    }

    /// The menu for a right-click at a point. Call it when the system would open a menu there; what is pointed at
    /// becomes selected. Each entry's command goes to [`Editor::run`].
    pub fn context_menu(&mut self, at: Pt) -> Vec<Item> {
        self.close_edit(Typed::Keep);
        self.stop();
        self.pointer = at;
        let node = self.box_at(at);
        let dot = self.grab_dot(at, 10.0);
        let edge = if dot.is_some() {
            self.store.selected_edge()
        } else if self.view.openness(self.store.diagram(), node) >= 0.5 {
            self.edge_at(at)
        } else {
            None
        };
        let diagram = self.store.diagram();
        if edge.is_some() {
            self.select(&[], edge);
        } else if !self
            .store
            .selected()
            .iter()
            .any(|&s| diagram.inside(node, s))
        {
            if node != self.here() && self.view.movable(diagram, node) {
                self.select(&[node], None);
            } else {
                self.select(&[], None);
            }
        }
        let dot = edge.and_then(|_| self.grab_dot(at, 10.0));
        self.redraw();
        self.menu_items(dot)
    }

    /// A key that was held for panning came up.
    pub(crate) fn release_space(&mut self) {
        self.space = false;
        self.set_tool(self.tool);
    }

    /// Picks a tool.
    pub(crate) fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.cursor = match tool {
            Tool::Move => Cursor::Default,
            Tool::Text => Cursor::Text,
            _ => Cursor::Crosshair,
        };
        self.redraw();
    }

    /// The window lost the keyboard.
    pub fn blur(&mut self) {
        self.space = false;
    }
}
