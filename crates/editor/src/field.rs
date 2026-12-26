//! Typing straight onto the canvas: what is being typed over, where its text field goes, and what happens with what
//! was typed. The window has the text field itself.

use std::sync::Arc;

use infinigram_core::kinds::Leaf;
use infinigram_core::model::{BoxId, BoxPatch, Id, Kind, Op, Tree};
use infinigram_core::{kinds, util};
use infinigram_draw::{Align, Pt, Rect, rect};

use crate::{Editor, Effect, make};

/// The text field to show on the canvas. It has a 2 pixel border, 2 by 6 pixels of padding and lines 1.3 times the
/// text size apart. The window may let it grow downwards as long lines wrap.
#[derive(Clone, Debug, PartialEq)]
pub struct TextField {
    /// Where it goes on the canvas, border included. The height is that of the lines in [`TextField::text`].
    pub rect: Rect,
    /// Text size in pixels.
    pub font_px: f64,
    /// How the text sits in it.
    pub align: Align,
    /// Whether Shift+Enter starts a new line.
    pub multiline: bool,
    /// What is in it.
    pub text: String,
}

/// What becomes of what was typed when the text field closes.
#[derive(Clone, Copy)]
pub(crate) enum Typed {
    Keep,
    Forget,
}

/// The size of a text, in the units it is in.
struct TextSize {
    w: f64,
    h: f64,
}

enum Target {
    /// The name of a box, or the words of a text.
    Rename(BoxId),
    /// A text that does not exist yet, at a place in box `p`.
    New {
        parent: Id,
        x: f64,
        y: f64,
        font_size: f64,
    },
}

pub(crate) struct Editing {
    target: Target,
    field: TextField,
}

impl Editing {
    /// The box whose words are not to be drawn while they are typed over.
    pub(crate) fn hides(&self) -> Option<BoxId> {
        match self.target {
            Target::Rename(node) => Some(node),
            Target::New { .. } => None,
        }
    }
}

fn tall(text: &str, px: f64) -> f64 {
    text.split('\n').count() as f64 * 1.3 * px + 8.0
}

impl Editor {
    /// The text field that is open on the canvas.
    pub fn text_field(&self) -> Option<&TextField> {
        self.field.as_ref().map(|editing| &editing.field)
    }

    /// Tells the editor what is in the text field now.
    pub fn set_text(&mut self, text: &str) {
        if let Some(editing) = &mut self.field {
            text.clone_into(&mut editing.field.text);
            editing.field.rect.h = tall(text, editing.field.font_px);
        }
    }

    /// Closes the text field and keeps what is in it, as when it loses the keyboard.
    pub fn commit_text(&mut self) {
        self.close_edit(Typed::Keep);
    }

    /// Closes the text field and forgets what is in it.
    pub fn cancel_text(&mut self) {
        self.close_edit(Typed::Forget);
    }

    fn open_edit(&mut self, target: Target, x: f64, y: f64, w: f64, px: f64, text: String) {
        self.close_edit(Typed::Keep);
        let multiline = match &target {
            Target::Rename(n) => kinds::is_leaf(self.store.diagram()[*n].kind),
            Target::New { .. } => true,
        };
        let field = TextField {
            rect: rect(x, y, w, tall(&text, px)),
            font_px: px,
            align: Align::Left,
            multiline,
            text,
        };
        self.field = Some(Editing {
            target,
            field: field.clone(),
        });
        self.effect(Effect::StartRename(field));
        self.redraw();
    }

    /// Opens the text field over a box's name. Ink has none.
    pub(crate) fn rename(&mut self, node: BoxId) {
        let diagram = self.store.diagram();
        if !diagram.contains(node) || self.store.read_only() {
            return;
        }
        let area = self.view.rect(diagram, node);
        let (view_w, view_h) = (self.view.w, self.view.h);
        let x = util::clamp(area.x, 8.0, view_w - 140.0);
        let data = &diagram[node];
        let name = data.name.clone();
        if kinds::is_words(data.kind) {
            let px = util::clamp(data.font_size.unwrap_or(18.0) * area.w / data.w, 14.0, 60.0);
            let y = util::clamp(area.y, 64.0, view_h - 140.0) - 4.0;
            let w = (area.w + px * 2.0).max(160.0);
            self.open_edit(Target::Rename(node), x - 8.0, y, w, px, name);
        } else if !kinds::is_ink(data.kind) {
            let below = if kinds::kind_of(data.kind).leaf == Some(Leaf::Card) {
                0.0
            } else {
                (area.h * 0.2).min(60.0)
            };
            let y = util::clamp(area.y + below, 64.0, view_h - 140.0);
            let w = util::clamp(area.w, 160.0, 420.0);
            self.open_edit(Target::Rename(node), x, y, w, 16.0, name);
        }
    }

    /// Opens an empty text field for a new text in box `p`.
    pub(crate) fn type_at(&mut self, parent: BoxId, at: Pt) {
        if self.store.read_only() {
            return;
        }
        let diagram = self.store.diagram();
        let space = self.view.space(diagram, parent);
        let target = Target::New {
            parent: Arc::clone(&diagram[parent].id),
            x: (at.x - space.x) / space.scale,
            y: (at.y - space.y) / space.scale - 10.0 / space.scale,
            font_size: 20.0 / space.scale,
        };
        self.open_edit(target, at.x - 8.0, at.y - 16.0, 260.0, 20.0, String::new());
    }

    /// The width and height of a text of these words at text size `fs`, in the units it is in.
    fn size_text(&mut self, text: &str, font_size: f64) -> TextSize {
        let (mut widest, mut lines) = (20f64, 0);
        for line in text.split('\n') {
            widest = widest.max(self.measure(line, 100.0));
            lines += 1;
        }
        TextSize {
            w: widest / 100.0 * font_size,
            h: f64::from(lines) * 1.3 * font_size,
        }
    }

    /// A new text with these words.
    pub(crate) fn text_box(&mut self, text: &str, x: f64, y: f64, font_size: f64) -> Tree {
        let TextSize { w, h } = self.size_text(text, font_size);
        let mut node = make::tree(Kind::Text, x, y, w, h);
        text.clone_into(&mut node.name);
        node.font_size = Some(font_size);
        node
    }

    pub(crate) fn close_edit(&mut self, typed: Typed) {
        let Some(editing) = self.field.take() else {
            return;
        };
        self.effect(Effect::EndRename);
        self.redraw();
        if matches!(typed, Typed::Forget) {
            return;
        }
        let typed_text = editing.field.text.trim_end();
        match editing.target {
            Target::Rename(node) => {
                let diagram = self.store.diagram();
                if !diagram.contains(node) || typed_text == diagram[node].name {
                    return;
                }
                let (words, font_size, id) = (
                    kinds::is_words(diagram[node].kind),
                    diagram[node].font_size,
                    Arc::clone(&diagram[node].id),
                );
                if typed_text.is_empty() && words {
                    self.select(&[node], None);
                    self.remove();
                    return;
                }
                let mut patch = BoxPatch::new().name(typed_text);
                if words {
                    let font_size = font_size.unwrap_or(18.0);
                    let TextSize { w, h } = self.size_text(typed_text, font_size);
                    patch = patch.font_size(Some(font_size)).w(w).h(h);
                }
                self.change(vec![Op::set(id, patch)], None);
            }
            Target::New {
                parent,
                x,
                y,
                font_size,
            } => {
                if typed_text.is_empty() || self.store.diagram().find(&parent).is_none() {
                    return;
                }
                let node = self.text_box(typed_text, x, y, font_size);
                let id = Arc::clone(&node.id);
                self.change(vec![Op::add(parent, node)], None);
                self.select_ids([&*id]);
            }
        }
    }
}
