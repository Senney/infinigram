//! Lists that scroll.

use super::kit::{Kit, Scrolls};
use super::{keys, layer};
use egui::{Context, CornerRadius, Id, Key, Rect, Response, Sense, Ui, pos2, vec2};

/// Where a scrolled list is.
#[derive(Clone, Copy, Default)]
struct Scroll {
    offset: f32,
}

/// How far down list `id` is.
pub(crate) fn scrolled(ctx: &Context, id: Id) -> f32 {
    ctx.data_mut(|d| d.get_temp::<Scroll>(id).unwrap_or_default())
        .offset
}

impl Kit {
    /// Scrolls content `height` tall in `view`: by the wheel, a finger or the bar. Gives a `Ui` that shows only
    /// what is in `view`, and how far down it is.
    pub(crate) fn scroll(
        &mut self,
        ui: &Ui,
        view: Rect,
        id: Id,
        height: f32,
        part_of: Scrolls,
    ) -> (Ui, f32) {
        let ctx = ui.ctx().clone();
        let max = (height - view.height()).max(0.0);
        let mut at: Scroll = ctx.data_mut(|d| d.get_temp(id).unwrap_or_default());
        let turn = self.wheel(&ctx, view, part_of);
        at.offset -= turn.y;
        let finger = ctx.input(|i| {
            (i.any_touches() && i.pointer.press_origin().is_some_and(|p| view.contains(p)))
                .then(|| i.pointer.delta().y)
        });
        at.offset -= finger.unwrap_or(0.0);
        at.offset = at.offset.clamp(0.0, max);
        ctx.data_mut(|d| d.insert_temp(id, at));
        let mut child = layer::child(ui, view, id.with("view"));
        child.set_clip_rect(view.intersect(ui.clip_rect()));
        (child, at.offset)
    }

    /// The thin bar of a scrolled list, over its right edge while the pointer is there.
    pub(crate) fn scrollbar(&mut self, ui: &Ui, view: Rect, id: Id, height: f32) {
        let ctx = ui.ctx();
        let max = height - view.height();
        if max <= 0.5 {
            return;
        }
        let mut at: Scroll = ctx.data_mut(|d| d.get_temp(id).unwrap_or_default());
        let thumb = (view.height() * view.height() / height).max(24.0);
        let run = view.height() - thumb;
        let y = view.top() + run * (at.offset / max).clamp(0.0, 1.0);
        let bar = Rect::from_min_size(pos2(view.right() - 6.0, y), vec2(6.0, thumb));
        let response = ui.interact(bar, id.with("bar"), Sense::DRAG);
        if response.dragged() && run > 0.0 {
            at.offset = (at.offset + response.drag_delta().y * max / run).clamp(0.0, max);
            ctx.data_mut(|d| d.insert_temp(id, at));
            ctx.request_repaint();
        }
        // Not while something else lies over the list.
        let over = ui.rect_contains_pointer(view);
        if over || response.dragged() {
            let strength = if response.hovered() || response.dragged() {
                0.45
            } else {
                0.25
            };
            ui.painter().rect_filled(
                bar.shrink2(vec2(1.0, 0.0)),
                CornerRadius::same(2),
                self.palette.ink.gamma_multiply(strength),
            );
        }
    }

    /// Scrolls list `id` so that `item`, in window coordinates, shows in `view`.
    #[expect(clippy::unused_self, reason = "called on the kit, as the widgets are")]
    pub(crate) fn reveal(&mut self, ctx: &Context, id: Id, view: Rect, item: Rect) {
        let by = if item.top() < view.top() {
            item.top() - view.top()
        } else if item.bottom() > view.bottom() {
            item.bottom() - view.bottom()
        } else {
            return;
        };
        let mut at: Scroll = ctx.data_mut(|d| d.get_temp(id).unwrap_or_default());
        at.offset += by;
        ctx.data_mut(|d| d.insert_temp(id, at));
        ctx.request_repaint();
    }

    /// Keeps a control that the keyboard has just moved to in view.
    pub(crate) fn follow(&mut self, ctx: &Context, id: Id, view: Rect, response: &Response) {
        if self.keyboard && response.gained_focus() {
            self.reveal(ctx, id, view, response.rect.expand(5.0));
        }
    }

    /// Starts a list from the top again.
    #[expect(clippy::unused_self, reason = "called on the kit, as the widgets are")]
    pub(crate) fn rewind(&mut self, ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.insert_temp(id, Scroll::default()));
    }

    /// Up and Down move along these controls while one of them has the keyboard.
    #[expect(clippy::unused_self, reason = "called on the kit, as the widgets are")]
    pub(crate) fn walk(&mut self, ctx: &Context, ids: &[Id]) {
        let focused = ctx.memory(egui::Memory::focused);
        let Some(at) = ids.iter().position(|&i| Some(i) == focused) else {
            return;
        };
        let to = if keys::key(ctx, Key::ArrowDown) {
            (at + 1) % ids.len()
        } else if keys::key(ctx, Key::ArrowUp) {
            (at + ids.len() - 1) % ids.len()
        } else {
            return;
        };
        ctx.memory_mut(|m| m.request_focus(ids[to]));
        ctx.request_repaint();
    }
}
