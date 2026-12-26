//! What the controls share during a frame.

use super::face::{Face, Type};
use super::palette::Palette;
use super::{keys, layer, paint, text};
use crate::ui::Ask;
use crate::ui::icons::Icons;
use egui::{
    Color32, Context, CornerRadius, Id, Order, Painter, Pos2, Rect, Response, Sense, Shadow, Ui,
    Vec2, pos2, vec2,
};

/// What the controls share during a frame.
pub(crate) struct Kit {
    pub palette: Palette,
    /// Today, in milliseconds.
    pub now: f64,
    /// The keyboard was used last, so focus is shown, as browsers do.
    pub keyboard: bool,
    /// Where panels are, so that the pointer there is not for the canvas.
    pub covered: Vec<Rect>,
    /// The text fields of panels on screen.
    pub fields: Vec<Id>,
    /// Controls on screen that Enter and Space press.
    pub controls: Vec<Control>,
    /// Ids to give the keyboard to once they are on screen.
    pub focus_next: Option<Id>,
    /// A dialog is open: only it scrolls.
    pub modal: bool,
    /// How many times fonts were added.
    pub font_changes: u32,
    /// The wheel was used by a panel this frame.
    wheel_taken: bool,
    pub list: Option<OpenList>,
    tip: Option<Tip>,
    tip_seen: bool,
    pub icons: Icons,
    pub asks: Vec<Ask>,
}

/// A control that is on screen.
#[derive(Debug)]
pub(crate) struct Control {
    pub id: Id,
    /// It also uses the arrow keys.
    pub arrows: bool,
}

/// The open drop-down list.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenList {
    /// Which select it is of.
    pub of: Id,
    /// The marked row.
    pub marked: usize,
}

/// Which keys a control takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// It cannot be used now.
    Off,
    /// Enter and Space press it.
    Press,
    /// The arrow keys are its too.
    Arrows,
}

/// What something that scrolls is part of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scrolls {
    /// A window that takes over: it scrolls although one is open.
    Dialog,
    /// Anything else.
    Panel,
}

/// Whether a panel stands out from what is under it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shade {
    Cast,
    Flat,
}

#[derive(Debug)]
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
    pub(crate) fn letters(&self, ctx: &Context) -> u64 {
        u64::from(ctx.pixels_per_point().to_bits()) << 32 | u64::from(self.font_changes)
    }

    pub(crate) fn new(icons: Icons) -> Self {
        Self {
            palette: Palette::new(/* dark */ false),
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

    pub(crate) fn begin(&mut self, now: f64) {
        self.now = now;
        self.covered.clear();
        self.fields.clear();
        self.controls.clear();
        self.wheel_taken = false;
        self.tip_seen = false;
    }

    /// Draws the title the pointer is resting on.
    pub(crate) fn end(&mut self, ctx: &Context) {
        if !self.tip_seen {
            self.tip = None;
        }
        let Some(tip) = &self.tip else { return };
        if self.now - tip.since < TIP_AFTER {
            return;
        }
        let ui = layer::layer(ctx, Order::Debug, "tip");
        let font = Type::new(Face::Sans, 12.0, 16.0);
        let galley = text::galley(&ui, &tip.text, font, self.palette.ink, 320.0);
        let size = galley.size() + vec2(16.0, 8.0);
        let screen = ctx.content_rect();
        let x = tip.at.x.min(screen.right() - size.x - 4.0).max(4.0);
        let mut y = tip.at.y + 20.0;
        if y + size.y > screen.bottom() - 4.0 {
            y = tip.at.y - size.y - 8.0;
        }
        let rect = Rect::from_min_size(pos2(x.round(), y.round()), size);
        let shadow = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_black_alpha(40),
        };
        ui.painter()
            .add(shadow.as_shape(rect, CornerRadius::same(4)));
        paint::boxed(
            ui.painter(),
            rect,
            4,
            self.palette.panel,
            self.palette.line,
            1.0,
        );
        ui.painter()
            .galley(rect.min + vec2(8.0, 4.0), galley, self.palette.ink);
    }

    /// When a title is due.
    pub(crate) fn next_wake(&self) -> Option<f64> {
        let due = self.tip.as_ref()?.since + TIP_AFTER;
        (due > self.now).then_some(due)
    }

    /// Remembers that the pointer rests on something with a title.
    pub(crate) fn title(&mut self, response: &Response, text: &str) {
        if !response.hovered() || text.is_empty() || response.ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.tip_seen = true;
        if self
            .tip
            .as_ref()
            .is_none_or(|t| t.id != response.id || t.text != text)
        {
            self.tip = Some(Tip {
                id: response.id,
                since: self.now,
                text: text.to_owned(),
                at: response
                    .hover_pos()
                    .unwrap_or_else(|| response.rect.left_bottom()),
            });
        }
    }

    /// Whether to show that this has the keyboard.
    pub(crate) fn ringed(&self, response: &Response) -> bool {
        self.keyboard && response.has_focus()
    }

    /// Takes the turn of the wheel over `view`, unless something above has had it.
    pub(crate) fn wheel(&mut self, ctx: &Context, view: Rect, part_of: Scrolls) -> Vec2 {
        if self.wheel_taken || (self.modal && part_of != Scrolls::Dialog) {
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
    pub(crate) fn control(&mut self, ui: &Ui, rect: Rect, id: Id, reach: Reach) -> Response {
        let disabled = reach == Reach::Off;
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let response = ui.interact(rect, id, sense);
        if !disabled {
            let arrows = reach == Reach::Arrows;
            self.controls.push(Control { id, arrows });
            if self.focus_next == Some(id) {
                self.focus_next = None;
                response.request_focus();
            }
            if response.has_focus() {
                keys::lock(ui.ctx(), id, arrows);
            }
        }
        response
    }

    /// A box that panels sit on: it covers the canvas and takes the pointer.
    pub(crate) fn panel(
        &mut self,
        ui: &Ui,
        rect: Rect,
        radius: u8,
        name: &str,
        shade: Shade,
    ) -> Response {
        let response = ui.interact(rect, Id::unique(("ig-panel", name)), Sense::hover());
        if shade == Shade::Cast {
            paint::drop_shadow(ui.painter(), rect, radius);
        }
        paint::boxed(
            ui.painter(),
            rect,
            radius,
            self.palette.panel,
            self.palette.line,
            1.0,
        );
        self.covered.push(rect);
        response
    }

    /// Draws a built-in icon by name.
    pub(crate) fn icon(&mut self, painter: &Painter, at: Rect, name: &str, color: Color32) {
        self.icons.paint(painter, at, name, color);
    }
}
