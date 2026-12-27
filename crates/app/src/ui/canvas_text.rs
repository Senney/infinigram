//! The text field that is typed in on the canvas, over the text it changes.

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Context, Event, EventFilter, Frame, Id, ImeEvent, Key, Margin, Modifiers, Order,
    Rect, Sense, TextBuffer, TextEdit, TextFormat, Ui as Egui, WidgetInfo, pos2, vec2,
};
use infinigram_draw::Align as Side;
use infinigram_editor::Editor;
use std::mem;

use super::Ui;
use super::kit::{self, Face, Type};

#[derive(Default, Debug)]
pub(crate) struct State {
    /// The field was just opened: it takes the keyboard.
    fresh: bool,
    /// All it holds stays selected until something is typed or pressed, so that typing replaces it.
    select: bool,
    held: bool,
}

fn field_id() -> Id {
    kit::id("edit")
}

impl State {
    pub(crate) fn start(&mut self) {
        self.fresh = true;
        self.select = true;
        self.held = false;
    }

    pub(crate) fn end(&mut self) {
        self.fresh = false;
        self.held = false;
    }

    /// The field has the keyboard, or is about to.
    pub(crate) fn focused(&self, ctx: &Context) -> bool {
        self.fresh || ctx.memory(|m| m.has_focus(field_id()))
    }
}

/// The person has started to work in the field.
fn uses_selection(e: &Event, field: Rect) -> bool {
    match e {
        Event::Text(_) | Event::Paste(_) | Event::Cut => true,
        Event::Ime(ime) => matches!(ime, ImeEvent::Preedit { .. } | ImeEvent::Commit(_)),
        Event::Key {
            key, pressed: true, ..
        } => matches!(
            key,
            Key::ArrowUp
                | Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::Home
                | Key::End
                | Key::Backspace
                | Key::Delete
        ),
        Event::PointerButton {
            pos, pressed: true, ..
        } => field.contains(*pos),
        _ => false,
    }
}

pub(crate) fn show(ui: &mut Ui, layer: &Egui, editor: &mut Editor) {
    let Some(field) = editor.text_field().cloned() else {
        ui.field.end();
        return;
    };
    let ctx = layer.ctx().clone();
    let key = field_id();
    let mut focused = ctx.memory(|m| m.has_focus(key));
    if !ui.field.fresh && !focused {
        if ui.field.held {
            // The keyboard went elsewhere, which keeps what was typed.
            ui.field.end();
            editor.commit_text();
            ctx.request_repaint();
            return;
        }
        ui.field.start();
    }
    if mem::take(&mut ui.field.fresh) {
        // Before the field is made, so that what was typed since it opened is not lost.
        ctx.memory_mut(|m| m.request_focus(key));
        // Keys that came with it are meant for it. An Enter alone may be what opened it.
        focused |= ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Text(_))));
        ctx.request_repaint();
    }
    if focused {
        let enter = ctx.input_mut(|i| {
            let plain = i.modifiers.shift && field.multiline;
            !plain && i.consume_key(Modifiers::NONE, Key::Enter)
        });
        let escape = kit::key(&ctx, Key::Escape);
        if enter || escape {
            ui.field.end();
            if enter {
                editor.commit_text();
            } else {
                editor.cancel_text();
            }
            ui.surrender = true;
            ctx.request_repaint();
            return;
        }
    }

    let palette = ui.kit.palette;
    let px = field.font_px as f32;
    let line = px * 1.3;
    let font = Type::new(Face::Sans, px, line);
    let halign = match field.align {
        Side::Left => Align::LEFT,
        Side::Center => Align::Center,
        Side::Right => Align::RIGHT,
    };
    let at = pos2(field.rect.x as f32, field.rect.y as f32);
    let width = field.rect.w as f32;
    let inner_w = (width - 16.0).max(1.0);
    let mut layout = move |layer: &Egui, buf: &dyn TextBuffer, wrap: f32| {
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap;
        job.halign = halign;
        job.keep_trailing_whitespace = true;
        job.append(
            buf.as_str(),
            0.0,
            TextFormat {
                font_id: font.id(),
                color: palette.ink,
                line_height: Some(line),
                ..Default::default()
            },
        );
        layer.fonts_mut(|f| f.layout_job(job))
    };
    // At least two rows, as a text area has.
    let rows = layout(layer, &field.text, inner_w).rows.len().max(2);
    let height = rows as f32 * line + 8.0;
    let outer = Rect::from_min_size(at, vec2(width, height));

    let top = kit::layer(&ctx, Order::Foreground, "edit");
    ui.kit.covered.push(outer);
    top.interact(outer, key.with("box"), Sense::CLICK);
    kit::boxed(top.painter(), outer, 5, palette.panel, palette.hot, 2.0);

    let inner = Rect::from_min_size(at + vec2(8.0, 4.0), vec2(inner_w, rows as f32 * line));
    let mut child = kit::child(&top, inner, key.with("in"));
    child.set_clip_rect(outer);
    let mut text = field.text;
    let used = ui.field.select && ctx.input(|i| i.events.iter().any(|e| uses_selection(e, outer)));
    if ui.field.select {
        kit::select_all(&ctx, key, text.chars().count());
    }
    let response = child.add(
        TextEdit::multiline(&mut text)
            .id(key)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .desired_width(inner_w)
            .desired_rows(1)
            .min_size(vec2(inner_w, 0.0))
            .align(Align2([halign, Align::TOP]))
            .event_filter(EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                tab: false,
                escape: true,
            })
            .font(font.id())
            .layouter(&mut layout),
    );
    kit::ring(top.painter(), outer, 5, palette.hot);
    if used {
        ui.field.select = false;
    }
    ui.field.held |= response.has_focus();
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, "", text.as_str(), "");
        info.label = Some("Edit text".to_owned());
        info
    });
    ctx.accesskit_node_builder(response.id, |n| n.set_label("Edit text"));
    if response.changed() {
        editor.set_text(&text);
        ctx.request_repaint();
    }
}
