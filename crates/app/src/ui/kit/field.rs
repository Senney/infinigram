//! Fields for one line of text and for several.

use super::face::BODY;
use super::face::Type;
use super::kit::Kit;
use super::layer;
use super::paint;
use super::text;
use egui::{Context, Id, Rect, Response, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};

/// Selects all of the field `id`, which holds `len` characters, for when it next has the keyboard.
pub(crate) fn select_all(ctx: &Context, id: Id, len: usize) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(len));
    state.cursor.set_char_range(Some(all));
    state.store(ctx, id);
}

impl Kit {
    /// A box for one line of text, as `input` looks today.
    pub fn field(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        text: &mut String,
        hint: &str,
        name: &str,
    ) -> Response {
        let pal = self.pal;
        // A click on the padding is a click in the field.
        let around = ui.interact(rect, id.with("box"), Sense::CLICK);
        if around.on_hover_cursor(egui::CursorIcon::Text).clicked() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        paint::boxed(ui.painter(), rect, 5, pal.bg, pal.line, 1.0);
        let line = 20.0;
        let inner = Rect::from_min_size(
            pos2(rect.left() + 10.0, rect.center().y - line / 2.0),
            vec2(rect.width() - 20.0, line),
        );
        let mut child = layer::child(ui, inner, id.with("in"));
        child.set_clip_rect(inner.expand2(vec2(1.0, 2.0)).intersect(ui.clip_rect()));
        let edit = egui::TextEdit::singleline(text)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(inner.width())
            .font(BODY.id())
            .text_color(pal.ink)
            .hint_text(
                egui::RichText::new(hint)
                    .font(BODY.id())
                    .color(pal.placeholder),
            );
        let r = child.add(edit);
        self.after_field(ui, &r, rect, id);
        r.widget_info(|| {
            let mut info = WidgetInfo::text_edit(true, "", text.as_str(), hint);
            info.label = Some(name.to_owned());
            info
        });
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        r
    }

    fn after_field(&mut self, ui: &Ui, r: &Response, rect: Rect, id: Id) {
        self.fields.push(id);
        if self.focus_next == Some(id) {
            self.focus_next = None;
            r.request_focus();
            ui.ctx().request_repaint();
        }
        // Fields show their focus whichever way they got it.
        if r.has_focus() {
            paint::ring(ui.painter(), rect, 5, self.pal.hot);
        }
    }

    /// A box for several lines, as `textarea` looks today. Its lower right corner can be dragged to make it
    /// taller: `height` is the height it is drawn at. With `wrap` off, long lines scroll sideways.
    #[allow(clippy::too_many_arguments)]
    pub fn area(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        text: &mut String,
        hint: &str,
        name: &str,
        ty: Type,
        wrap: bool,
    ) -> Response {
        let pal = self.pal;
        let around = ui.interact(rect, id.with("box"), Sense::CLICK);
        if around.on_hover_cursor(egui::CursorIcon::Text).clicked() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        paint::boxed(ui.painter(), rect, 5, pal.bg, pal.line, 1.0);
        let inner = Rect::from_min_max(rect.min + vec2(10.0, 8.0), rect.max - vec2(10.0, 8.0));
        let mut child = layer::child(ui, inner, id.with("in"));
        child.set_clip_rect(inner.expand(1.0).intersect(ui.clip_rect()));
        let ink = pal.ink;
        let mut layout = |ui: &Ui, buf: &dyn egui::TextBuffer, width: f32| {
            let max = if wrap { width } else { f32::INFINITY };
            text::galley(ui, buf.as_str(), ty, ink, max)
        };
        let r = egui::ScrollArea::new([!wrap, true])
            .id_salt(id.with("scroll"))
            .auto_shrink(false)
            .max_height(inner.height())
            .max_width(inner.width())
            .show(&mut child, |ui| {
                let edit = egui::TextEdit::multiline(text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(if wrap { inner.width() } else { f32::INFINITY })
                    .desired_rows(1)
                    .min_size(vec2(inner.width(), inner.height()))
                    .font(ty.id())
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(ty.id())
                            .color(pal.placeholder),
                    )
                    .layouter(&mut layout);
                ui.add(edit)
            })
            .inner;
        // The two strokes of the corner that resizes.
        let corner = rect.max - vec2(2.0, 2.0);
        let stroke = Stroke::new(1.0, pal.dim);
        for d in [8.0, 4.0] {
            ui.painter()
                .line_segment([corner - vec2(d, 0.0), corner - vec2(0.0, d)], stroke);
        }
        self.after_field(ui, &r, rect, id);
        r.widget_info(|| {
            let mut info = WidgetInfo::text_edit(true, "", text.as_str(), hint);
            info.label = Some(name.to_owned());
            info
        });
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        r
    }

    /// The corner of a text area, which changes its height by dragging.
    pub fn grip(&mut self, ui: &Ui, rect: Rect, id: Id) -> f32 {
        let corner = Rect::from_min_max(rect.max - vec2(14.0, 14.0), rect.max);
        let r = ui
            .interact(corner, id.with("grip"), Sense::DRAG)
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if r.dragged() { r.drag_delta().y } else { 0.0 }
    }
}
