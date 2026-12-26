//! What the controls share during a frame.

use super::face::Face;
use super::face::Type;
use super::keys;
use super::layer;
use super::paint;
use super::pal::Pal;
use super::text;
use crate::ui::Ask;
use crate::ui::icons::Icons;
use egui::{
    Color32, Context, CornerRadius, Id, Order, Painter, Pos2, Rect, Response, Sense, Shadow, Ui,
    Vec2, pos2, vec2,
};

/// What the controls share during a frame.
pub(crate) struct Kit {
    pub pal: Pal,
    /// Today, in milliseconds.
    pub now: f64,
    /// The keyboard was used last, so focus is shown, as browsers do.
    pub keyboard: bool,
    /// Where panels are, so that the pointer there is not for the canvas.
    pub covered: Vec<Rect>,
    /// The text fields of panels on screen.
    pub fields: Vec<Id>,
    /// Controls on screen that Enter and Space press, and whether they also use the arrow keys.
    pub controls: Vec<(Id, bool)>,
    /// Ids to give the keyboard to once they are on screen.
    pub focus_next: Option<Id>,
    /// A dialog is open: only it scrolls.
    pub modal: bool,
    /// How many times fonts were added.
    pub font_changes: u32,
    /// The wheel was used by a panel this frame.
    wheel_taken: bool,
    /// The open drop-down list: which select, and the marked row.
    pub list: Option<(Id, usize)>,
    tip: Option<Tip>,
    tip_seen: bool,
    pub icons: Icons,
    pub asks: Vec<Ask>,
}

struct Tip {
    id: Id,
    since: f64,
    text: String,
    at: Pos2,
}

/// How long the pointer rests before a title shows.
const TIP_AFTER: f64 = 600.0;

impl Kit {
    /// Changes when letters may come out another size, so that nothing measured before is kept.
    pub fn letters(&self, ctx: &Context) -> u64 {
        u64::from(ctx.pixels_per_point().to_bits()) << 32 | u64::from(self.font_changes)
    }

    pub fn new(icons: Icons) -> Kit {
        Kit {
            pal: Pal::new(false),
            now: 0.0,
            keyboard: true,
            covered: Vec::new(),
            fields: Vec::new(),
            controls: Vec::new(),
            focus_next: None,
            modal: false,
            font_changes: 0,
            wheel_taken: false,
            list: None,
            tip: None,
            tip_seen: false,
            icons,
            asks: Vec::new(),
        }
    }

    pub fn begin(&mut self, now: f64) {
        self.now = now;
        self.covered.clear();
        self.fields.clear();
        self.controls.clear();
        self.wheel_taken = false;
        self.tip_seen = false;
    }

    /// Draws the title the pointer is resting on.
    pub fn end(&mut self, ctx: &Context) {
        if !self.tip_seen {
            self.tip = None;
        }
        let Some(tip) = &self.tip else { return };
        if self.now - tip.since < TIP_AFTER {
            return;
        }
        let ui = layer::layer(ctx, Order::Debug, "tip");
        let ty = Type::new(Face::Sans, 12.0, 16.0);
        let galley = text::galley(&ui, &tip.text, ty, self.pal.ink, 320.0);
        let size = galley.size() + vec2(16.0, 8.0);
        let screen = ctx.content_rect();
        let x = tip.at.x.min(screen.right() - size.x - 4.0).max(4.0);
        let mut y = tip.at.y + 20.0;
        if y + size.y > screen.bottom() - 4.0 {
            y = tip.at.y - size.y - 8.0;
        }
        let r = Rect::from_min_size(pos2(x.round(), y.round()), size);
        let shadow = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_black_alpha(40),
        };
        ui.painter().add(shadow.as_shape(r, CornerRadius::same(4)));
        paint::boxed(ui.painter(), r, 4, self.pal.panel, self.pal.line, 1.0);
        ui.painter()
            .galley(r.min + vec2(8.0, 4.0), galley, self.pal.ink);
    }

    /// When a title is due.
    pub fn next_wake(&self) -> Option<f64> {
        let due = self.tip.as_ref()?.since + TIP_AFTER;
        (due > self.now).then_some(due)
    }

    /// Remembers that the pointer rests on something with a title.
    pub fn title(&mut self, r: &Response, text: &str) {
        if !r.hovered() || text.is_empty() || r.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.tip_seen = true;
        if self
            .tip
            .as_ref()
            .is_none_or(|t| t.id != r.id || t.text != text)
        {
            self.tip = Some(Tip {
                id: r.id,
                since: self.now,
                text: text.to_owned(),
                at: r.hover_pos().unwrap_or(r.rect.left_bottom()),
            });
        }
    }

    /// Whether to show that this has the keyboard.
    pub fn ringed(&self, r: &Response) -> bool {
        self.keyboard && r.has_focus()
    }

    /// Takes the turn of the wheel over `view`, unless something above has had it.
    pub fn wheel(&mut self, ctx: &Context, view: Rect, in_dialog: bool) -> Vec2 {
        if self.wheel_taken || (self.modal && !in_dialog) {
            return Vec2::ZERO;
        }
        let (over, delta) = ctx.input(|i| {
            (
                i.pointer.hover_pos().is_some_and(|p| view.contains(p)),
                i.smooth_scroll_delta(),
            )
        });
        if !over {
            return Vec2::ZERO;
        }
        self.wheel_taken = true;
        delta
    }

    /// Makes an interaction of `rect` that Tab reaches, and gives it the keyboard if that was asked for.
    pub fn control(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        disabled: bool,
        arrows: bool,
    ) -> Response {
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let r = ui.interact(rect, id, sense);
        if !disabled {
            self.controls.push((id, arrows));
            if self.focus_next == Some(id) {
                self.focus_next = None;
                r.request_focus();
            }
            if r.has_focus() {
                keys::lock(ui.ctx(), id, arrows);
            }
        }
        r
    }

    /// A box that panels sit on: it covers the canvas and takes the pointer.
    pub fn panel(&mut self, ui: &Ui, rect: Rect, radius: u8, name: &str, shadow: bool) -> Response {
        let r = ui.interact(rect, Id::unique(("ig-panel", name)), Sense::hover());
        if shadow {
            paint::drop_shadow(ui.painter(), rect, radius);
        }
        paint::boxed(
            ui.painter(),
            rect,
            radius,
            self.pal.panel,
            self.pal.line,
            1.0,
        );
        self.covered.push(rect);
        r
    }

    /// Draws a built-in icon by name.
    pub fn icon(&mut self, painter: &Painter, at: Rect, name: &str, color: Color32) {
        self.icons.paint(painter, at, name, color);
    }
}
