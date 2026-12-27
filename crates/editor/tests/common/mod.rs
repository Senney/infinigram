//! What the tests of the editor share: an editor that measures text as the recordings did, pointer and key helpers,
//! and ways to make diagrams. Reading the recordings and comparing SVG comes from the scene's tests.
#![allow(dead_code, unused_imports, reason = "each test uses its own part")]

#[path = "../../../scene/tests/common/mod.rs"]
mod scene_common;

pub(crate) use scene_common::{
    Report, compare_svg, diagram, json, list, measured, num, pretty, save, str, text, updating,
};

use infinigram_core::model::{BoxId, Diagram};
use infinigram_draw::svg::SvgSurface;
use infinigram_editor::{Button, Camera, Command, Editor, Effect, Key, Mods, Pointer, Theme};
use serde_json::{Value, json};

/// An editor in a window, with what it asked the window to do.
pub(crate) struct App {
    pub editor: Editor,
    pub time: f64,
    pub mods: Mods,
    pub mouse: (f64, f64),
    pub notices: Vec<String>,
    pub copied: Option<String>,
    pub effects: Vec<Effect>,
    pub field_focus: bool,
}

impl App {
    pub(crate) fn new(diagram: Diagram, w: f64, h: f64) -> Self {
        Self {
            editor: Editor::new(diagram, w, h, Box::new(scene_common::measured())),
            time: 1000.0,
            mods: Mods::default(),
            mouse: (w / 2.0, h / 2.0),
            notices: Vec::new(),
            copied: None,
            effects: Vec::new(),
            field_focus: false,
        }
    }

    /// Does what a window would with what the editor asks for.
    pub(crate) fn drain(&mut self) {
        for effect in self.editor.take_effects() {
            match &effect {
                Effect::Notice(text) => self.notices.push(text.clone()),
                Effect::CopyText(text) => self.copied = Some(text.clone()),
                Effect::FocusArrowLabel => {
                    self.field_focus = true;
                    self.editor.set_field_focus(true);
                }
                Effect::FocusCanvas => {
                    self.field_focus = false;
                    self.editor.set_field_focus(false);
                }
                _ => {}
            }
            self.effects.push(effect);
        }
        // As a window paints after each event, which also lays out arrows for the next one.
        self.editor.overlay(Theme::Light);
    }

    fn pointer(&self, x: f64, y: f64, button: Button) -> Pointer {
        Pointer {
            button,
            mods: self.mods,
            ..Pointer::new(x, y, self.time)
        }
    }

    pub(crate) fn move_to(&mut self, x: f64, y: f64) {
        self.mouse = (x, y);
        self.time += 1.0;
        let p = self.pointer(x, y, Button::Left);
        self.editor.pointer_move(p, &[]);
        self.drain();
    }

    pub(crate) fn down(&mut self, x: f64, y: f64, button: Button) {
        self.move_to(x, y);
        let p = self.pointer(x, y, button);
        self.editor.pointer_down(p);
        self.drain();
    }

    pub(crate) fn up(&mut self, button: Button) {
        self.time += 1.0;
        let p = self.pointer(self.mouse.0, self.mouse.1, button);
        self.editor.pointer_up(p);
        self.drain();
    }

    pub(crate) fn click(&mut self, x: f64, y: f64) {
        self.down(x, y, Button::Left);
        self.up(Button::Left);
    }

    pub(crate) fn double_click(&mut self, x: f64, y: f64) {
        self.wait(400.0);
        self.click(x, y);
        self.click(x, y);
    }

    #[expect(
        clippy::manual_midpoint,
        reason = "the sum is rounded as it always was"
    )]
    pub(crate) fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.down(from.0, from.1, Button::Left);
        self.move_to((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        self.move_to(to.0, to.1);
        self.up(Button::Left);
    }

    pub(crate) fn key(&mut self, key: Key) -> bool {
        let used = self.editor.key(key, self.mods);
        self.drain();
        used
    }

    pub(crate) fn ch(&mut self, c: char) -> bool {
        self.key(Key::Char(c))
    }

    /// With Control held.
    pub(crate) fn command(&mut self, c: char) -> bool {
        let held = Mods {
            ctrl: true,
            ..self.mods
        };
        let used = self.editor.key(Key::Char(c), held);
        self.drain();
        used
    }

    pub(crate) fn run(&mut self, command: Command) {
        self.editor.run(command);
        self.drain();
    }

    /// Lets time pass, as frames do.
    pub(crate) fn wait(&mut self, ms: f64) {
        let end = self.time + ms;
        while self.time < end {
            self.time = (self.time + 16.0).min(end);
            self.editor.tick(self.time);
            self.drain();
        }
    }

    /// Lets flights arrive.
    pub(crate) fn land(&mut self) {
        for _ in 0..2000 {
            if !self.editor.needs_frame() {
                return;
            }
            self.time += 16.0;
            self.editor.tick(self.time);
            self.drain();
            if !self.flying() {
                return;
            }
        }
        panic!("still flying");
    }

    /// Whether the view still moves. The first frame of each stage of a flight may stand still, so it takes two.
    fn flying(&mut self) -> bool {
        let before = self.editor.view().camera;
        for _ in 0..2 {
            self.time += 16.0;
            self.editor.tick(self.time);
            self.drain();
        }
        before != self.editor.view().camera
    }

    pub(crate) fn box_of(&self, id: &str) -> BoxId {
        self.editor
            .diagram()
            .find(id)
            .unwrap_or_else(|| panic!("no box {id}"))
    }

    pub(crate) fn select(&mut self, ids: &[&str]) {
        let boxes: Vec<BoxId> = ids.iter().map(|id| self.box_of(id)).collect();
        self.editor.select(&boxes, None);
        self.drain();
    }

    pub(crate) fn pick(&mut self, edge: &str) {
        let e = self.editor.diagram().find_edge(edge);
        self.editor.select(&[], e);
        self.drain();
    }

    pub(crate) fn selected(&self) -> Vec<String> {
        let diagram = self.editor.diagram();
        self.editor
            .store()
            .selected()
            .iter()
            .map(|&n| diagram[n].id.to_string())
            .collect()
    }

    /// Looks from here: a box and a camera in its units.
    pub(crate) fn look(&mut self, id: &str, x: f64, y: f64, k: f64) {
        let f = self.box_of(id);
        self.editor.look(Camera {
            box_id: f,
            x,
            y,
            scale: k,
        });
        self.drain();
    }

    /// The middle of a box on screen.
    pub(crate) fn middle(&self, id: &str) -> (f64, f64) {
        let r = self
            .editor
            .view()
            .rect(self.editor.diagram(), self.box_of(id));
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    /// What is drawn, as SVG.
    pub(crate) fn picture(&mut self) -> String {
        let (w, h) = (self.editor.view().w, self.editor.view().h);
        let mut surface = SvgSurface::new(w, h, scene_common::measured());
        self.editor.paint(&mut surface, Theme::Light);
        surface.into_svg("")
    }
}

/// A box for a diagram written in a test, with the things in it.
pub(crate) fn node(id: &str, kind: &str, at: [f64; 4], more: Value) -> Value {
    let [x, y, w, h] = at;
    let mut v = json!({"id": id, "kind": kind, "name": id, "desc": "", "code": "", "kids": [], "x": x, "y": y, "w": w, "h": h});
    if let Value::Object(more) = more {
        for (k, value) in more {
            v[k] = value;
        }
    }
    v
}

#[expect(clippy::needless_pass_by_value, reason = "made where it is passed")]
pub(crate) fn diagram_of(kids: Vec<Value>, edges: Value, w: f64, h: f64) -> Diagram {
    let v = json!({
        "version": 3,
        "root": {"id": "root", "kind": "system", "name": "Test", "desc": "", "code": "", "x": 0, "y": 0, "w": w, "h": h, "kids": kids},
        "edges": edges,
    });
    Diagram::from_json(&v.to_string()).expect("the test's diagram is sound")
}

pub(crate) fn sample() -> Diagram {
    Diagram::from_json(infinigram_core::sample()).expect("the test's diagram is sound")
}
