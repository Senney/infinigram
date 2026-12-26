//! Whose a press, a turn of the wheel or a key is: the panels' or the canvas's.

use infinigram_draw::Pt;
use infinigram_editor::{Key, Mods, Pointer, Wheel};

use super::App;
use crate::shell::host::Host;

impl<H: Host> App<H> {
    fn on_canvas(&self, at: Pt) -> Pt {
        Pt {
            x: at.x - self.origin.x,
            y: at.y - self.origin.y,
        }
    }

    /// Whether the panels have this point of the window.
    pub fn covered(&self, at: Pt) -> bool {
        self.ui.in_dialog() || self.ui.covers(&self.ctx, at.x, at.y)
    }

    pub(super) fn pointer_down(&mut self, mut p: Pointer) -> bool {
        if self.native.is_some() || self.covered(p.at) {
            return false;
        }
        p.at = self.on_canvas(p.at);
        self.pointer = p.at;
        self.editor.pointer_down(p);
        true
    }

    pub(super) fn pointer_moved(&mut self, mut p: Pointer, trail: &[Pt]) -> bool {
        let covered = self.covered(p.at);
        p.at = self.on_canvas(p.at);
        self.pointer = p.at;
        // A press that began on the canvas goes on wherever it gets to.
        if self.native.is_some() || (covered && !self.editor.pressed()) {
            return false;
        }
        if self.origin.y == 0.0 {
            self.editor.pointer_move(p, trail);
        } else {
            let trail: Vec<Pt> = trail.iter().map(|&at| self.on_canvas(at)).collect();
            self.editor.pointer_move(p, &trail);
        }
        true
    }

    pub(super) fn pointer_up(&mut self, mut p: Pointer) -> bool {
        p.at = self.on_canvas(p.at);
        self.editor.pointer_up(p);
        true
    }

    pub(super) fn context_menu(&mut self, at: Pt) -> bool {
        if self.native.is_some() || self.covered(at) {
            return false;
        }
        let at = self.on_canvas(at);
        self.ui.open_context_menu(&mut self.editor, at.x, at.y);
        self.changed = true;
        true
    }

    pub(super) fn wheel(&mut self, turn: Wheel, at: Pt) -> bool {
        if self.native.is_some() || self.covered(at) {
            return false;
        }
        let at = self.on_canvas(at);
        self.editor.wheel(turn, at);
        true
    }

    /// A key. True when nothing else is to see it.
    pub(super) fn key_down(&mut self, key: Key, mods: Mods) -> bool {
        if self.native.is_some() {
            return true;
        }
        // Menus, pop-ups and dialogs close first.
        if key == Key::Escape && self.ui.escape() {
            self.changed = true;
            return true;
        }
        if self.ui.takes_key(&self.ctx, key, mods) {
            return false;
        }
        let typing = self.ui.typing(&self.ctx);
        self.editor.set_field_focus(typing);
        self.editor.set_dialog_open(self.ui.in_dialog());
        self.editor.key(key, mods)
    }
}
