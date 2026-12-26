//! Typing straight onto the canvas: what is being typed over, where its text field goes, and what happens with what
//! was typed. The window has the text field itself.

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
    New { p: Id, x: f64, y: f64, fs: f64 },
}

pub(crate) struct Editing {
    target: Target,
    field: TextField,
}

impl Editing {
    /// The box whose words are not to be drawn while they are typed over.
    pub fn hides(&self) -> Option<BoxId> {
        match self.target {
            Target::Rename(n) => Some(n),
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
        self.field.as_ref().map(|e| &e.field)
    }

    /// Tells the editor what is in the text field now.
    pub fn set_text(&mut self, text: &str) {
        if let Some(e) = &mut self.field {
            text.clone_into(&mut e.field.text);
            e.field.rect.h = tall(text, e.field.font_px);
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
    pub(crate) fn rename(&mut self, n: BoxId) {
        let d = self.store.diagram();
        if !d.contains(n) || self.store.read_only() {
            return;
        }
        let r = self.view.rect(d, n);
        let (view_w, view_h) = (self.view.w, self.view.h);
        let x = util::clamp(r.x, 8.0, view_w - 140.0);
        let b = &d[n];
        let name = b.name.clone();
        if kinds::is_words(b.kind) {
            let px = util::clamp(b.fs.unwrap_or(18.0) * r.w / b.w, 14.0, 60.0);
            let y = util::clamp(r.y, 64.0, view_h - 140.0) - 4.0;
            let w = (r.w + px * 2.0).max(160.0);
            self.open_edit(Target::Rename(n), x - 8.0, y, w, px, name);
        } else if !kinds::is_ink(b.kind) {
            let below = if kinds::kind_of(b.kind).leaf == Some(Leaf::Card) {
                0.0
            } else {
                (r.h * 0.2).min(60.0)
            };
            let y = util::clamp(r.y + below, 64.0, view_h - 140.0);
            let w = util::clamp(r.w, 160.0, 420.0);
            self.open_edit(Target::Rename(n), x, y, w, 16.0, name);
        }
    }

    /// Opens an empty text field for a new text in box `p`.
    pub(crate) fn type_at(&mut self, p: BoxId, at: Pt) {
        if self.store.read_only() {
            return;
        }
        let d = self.store.diagram();
        let s = self.view.space(d, p);
        let target = Target::New {
            p: d[p].id.clone(),
            x: (at.x - s.x) / s.k,
            y: (at.y - s.y) / s.k - 10.0 / s.k,
            fs: 20.0 / s.k,
        };
        self.open_edit(target, at.x - 8.0, at.y - 16.0, 260.0, 20.0, String::new());
    }

    /// The width and height of a text of these words at text size `fs`, in the units it is in.
    fn size_text(&mut self, text: &str, fs: f64) -> TextSize {
        let (mut widest, mut lines) = (20f64, 0);
        for line in text.split('\n') {
            widest = widest.max(self.measure(line, 100.0));
            lines += 1;
        }
        TextSize {
            w: widest / 100.0 * fs,
            h: f64::from(lines) * 1.3 * fs,
        }
    }

    /// A new text with these words.
    pub(crate) fn text_box(&mut self, text: &str, x: f64, y: f64, fs: f64) -> Tree {
        let TextSize { w, h } = self.size_text(text, fs);
        let mut n = make::tree(Kind::Text, x, y, w, h);
        n.name = text.to_owned();
        n.fs = Some(fs);
        n
    }

    pub(crate) fn close_edit(&mut self, typed: Typed) {
        let Some(e) = self.field.take() else { return };
        self.effect(Effect::EndRename);
        self.redraw();
        if matches!(typed, Typed::Forget) {
            return;
        }
        let t = e.field.text.trim_end();
        match e.target {
            Target::Rename(n) => {
                let d = self.store.diagram();
                if !d.contains(n) || t == d[n].name {
                    return;
                }
                let (words, fs, id) = (kinds::is_words(d[n].kind), d[n].fs, d[n].id.clone());
                if t.is_empty() && words {
                    self.select(&[n], None);
                    self.remove();
                    return;
                }
                let mut v = BoxPatch::new().name(t);
                if words {
                    let fs = fs.unwrap_or(18.0);
                    let TextSize { w, h } = self.size_text(t, fs);
                    v = v.fs(Some(fs)).w(w).h(h);
                }
                self.change(vec![Op::set(id, v)], None);
            }
            Target::New { p, x, y, fs } => {
                if t.is_empty() || self.store.diagram().find(&p).is_none() {
                    return;
                }
                let n = self.text_box(t, x, y, fs);
                let id = n.id.clone();
                self.change(vec![Op::add(p, n)], None);
                self.select_ids([&*id]);
            }
        }
    }
}
