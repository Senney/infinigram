//! Fields for one line of text and for several.

use super::face::{BODY, Type};
use super::kit::Kit;
use super::{layer, paint, text};
use egui::{
    Context, CursorIcon, Frame, Id, Margin, Rect, Response, RichText, ScrollArea, Sense, Stroke,
    TextBuffer, TextEdit, Ui, WidgetInfo, pos2, vec2,
};

/// Selects all of the field `id`, which holds `len` characters, for when it next has the keyboard.
pub(crate) fn select_all(ctx: &Context, id: Id, len: usize) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(len));
    state.cursor.set_char_range(Some(all));
    state.store(ctx, id);
}

/// What long lines of a text area do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lines {
    /// Break at its edge.
    Wrap,
    /// Go on, and scroll sideways.
    Scroll,
}

/// Which text area, and how it is written in.
pub(crate) struct Area<'label> {
    pub id: Id,
    pub hint: &'label str,
    /// The name for screen readers.
    pub name: &'label str,
    pub font: Type,
    pub lines: Lines,
}

impl Kit {
    /// A box for one line of text, as `input` looks today.
    pub(crate) fn field(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        text: &mut String,
        hint: &str,
        name: &str,
    ) -> Response {
        let palette = self.palette;
        // A click on the padding is a click in the field.
        let around = ui.interact(rect, id.with("box"), Sense::CLICK);
        if around.on_hover_cursor(CursorIcon::Text).clicked() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        paint::boxed(ui.painter(), rect, 5, palette.bg, palette.line, 1.0);
        let line = 20.0;
        let inner = Rect::from_min_size(
            pos2(rect.left() + 10.0, rect.center().y - line / 2.0),
            vec2(rect.width() - 20.0, line),
        );
        let mut child = layer::child(ui, inner, id.with("in"));
        child.set_clip_rect(inner.expand2(vec2(1.0, 2.0)).intersect(ui.clip_rect()));
        let edit = TextEdit::singleline(text)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .desired_width(inner.width())
            .font(BODY.id())
            .text_color(palette.ink)
            .hint_text(
                RichText::new(hint)
                    .font(BODY.id())
                    .color(palette.placeholder),
            );
        let response = child.add(edit);
        self.after_field(ui, &response, rect, id);
        response.widget_info(|| {
            let mut info = WidgetInfo::text_edit(true, "", text.as_str(), hint);
            info.label = Some(name.to_owned());
            info
        });
        ui.ctx()
            .accesskit_node_builder(response.id, |n| n.set_label(name));
        response
    }

    fn after_field(&mut self, ui: &Ui, response: &Response, rect: Rect, id: Id) {
        self.fields.push(id);
        if self.focus_next == Some(id) {
            self.focus_next = None;
            response.request_focus();
            ui.ctx().request_repaint();
        }
        // Fields show their focus whichever way they got it.
        if response.has_focus() {
            paint::ring(ui.painter(), rect, 5, self.palette.hot);
        }
    }

    /// A box for several lines, as `textarea` looks today. Its lower right corner can be dragged to make it
    /// taller: `rect` is as tall as it is drawn.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "an area is written out in the call"
    )]
    pub(crate) fn area(
        &mut self,
        ui: &Ui,
        rect: Rect,
        text: &mut String,
        area: Area<'_>,
    ) -> Response {
        let Area {
            id,
            hint,
            name,
            font,
            lines,
        } = area;
        let wrap = lines == Lines::Wrap;
        let palette = self.palette;
        let around = ui.interact(rect, id.with("box"), Sense::CLICK);
        if around.on_hover_cursor(CursorIcon::Text).clicked() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        paint::boxed(ui.painter(), rect, 5, palette.bg, palette.line, 1.0);
        let inner = Rect::from_min_max(rect.min + vec2(10.0, 8.0), rect.max - vec2(10.0, 8.0));
        let mut child = layer::child(ui, inner, id.with("in"));
        child.set_clip_rect(inner.expand(1.0).intersect(ui.clip_rect()));
        let ink = palette.ink;
        let mut layout = |ui: &Ui, buf: &dyn TextBuffer, width: f32| {
            let max = if wrap { width } else { f32::INFINITY };
            text::galley(ui, buf.as_str(), font, ink, max)
        };
        let response = ScrollArea::new([!wrap, true])
            .id_salt(id.with("scroll"))
            .auto_shrink(false)
            .max_height(inner.height())
            .max_width(inner.width())
            .show(&mut child, |ui| {
                let edit = TextEdit::multiline(text)
                    .id(id)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .desired_width(if wrap { inner.width() } else { f32::INFINITY })
                    .desired_rows(1)
                    .min_size(vec2(inner.width(), inner.height()))
                    .font(font.id())
                    .hint_text(
                        RichText::new(hint)
                            .font(font.id())
                            .color(palette.placeholder),
                    )
                    .layouter(&mut layout);
                ui.add(edit)
            })
            .inner;
        // The two strokes of the corner that resizes.
        let corner = rect.max - vec2(2.0, 2.0);
        let stroke = Stroke::new(1.0, palette.dim);
        for d in [8.0, 4.0] {
            ui.painter()
                .line_segment([corner - vec2(d, 0.0), corner - vec2(0.0, d)], stroke);
        }
        self.after_field(ui, &response, rect, id);
        response.widget_info(|| {
            let mut info = WidgetInfo::text_edit(true, "", text.as_str(), hint);
            info.label = Some(name.to_owned());
            info
        });
        ui.ctx()
            .accesskit_node_builder(response.id, |n| n.set_label(name));
        response
    }

    /// The corner of a text area, which changes its height by dragging.
    #[expect(clippy::unused_self, reason = "called on the kit, as the widgets are")]
    pub(crate) fn grip(&mut self, ui: &Ui, rect: Rect, id: Id) -> f32 {
        let corner = Rect::from_min_max(rect.max - vec2(14.0, 14.0), rect.max);
        let response = ui
            .interact(corner, id.with("grip"), Sense::DRAG)
            .on_hover_cursor(CursorIcon::ResizeVertical);
        if response.dragged() {
            response.drag_delta().y
        } else {
            0.0
        }
    }
}
