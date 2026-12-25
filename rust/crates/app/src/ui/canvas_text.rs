//! The text field that is typed in on the canvas, over the text it changes.

use egui::{
    Align, Align2, Context, EventFilter, Id, Modifiers, Order, Rect, Ui as Egui, pos2, vec2,
};
use infinigram_draw::Align as Side;
use infinigram_editor::Editor;

use super::kit::{self, Face, Type};
use super::{Ui, id};

#[derive(Default)]
pub(crate) struct State {
    /// The field was just opened: it takes the keyboard and selects what it holds.
    fresh: bool,
    held: bool,
}

fn field_id() -> Id {
    id("edit")
}

impl State {
    pub fn start(&mut self) {
        self.fresh = true;
        self.held = false;
    }

    pub fn end(&mut self) {
        self.fresh = false;
        self.held = false;
    }

    /// The field has the keyboard, or is about to.
    pub fn focused(&self, ctx: &Context) -> bool {
        self.fresh || ctx.memory(|m| m.has_focus(field_id()))
    }
}

pub(crate) fn show(ui: &mut Ui, g: &Egui, ed: &mut Editor) {
    let Some(field) = ed.text_field().cloned() else {
        ui.field.end();
        return;
    };
    let ctx = g.ctx().clone();
    let key = field_id();
    let focused = ctx.memory(|m| m.has_focus(key));
    if !ui.field.fresh && !focused {
        if ui.field.held {
            // The keyboard went elsewhere, which keeps what was typed.
            ui.field.end();
            ed.commit_text();
            ctx.request_repaint();
            return;
        }
        ui.field.start();
    }
    if focused {
        let enter = ctx.input_mut(|i| {
            let plain = i.modifiers.shift && field.multiline;
            !plain && i.consume_key(Modifiers::NONE, egui::Key::Enter)
        });
        let escape = super::key(&ctx, egui::Key::Escape);
        if enter || escape {
            ui.field.end();
            if enter {
                ed.commit_text();
            } else {
                ed.cancel_text();
            }
            ui.surrender = true;
            ctx.request_repaint();
            return;
        }
    }

    let pal = ui.kit.pal;
    let px = field.font_px as f32;
    let line = px * 1.3;
    let ty = Type::new(Face::Sans, px, line);
    let halign = match field.align {
        Side::Left => Align::LEFT,
        Side::Center => Align::Center,
        Side::Right => Align::RIGHT,
    };
    let at = pos2(field.rect.x as f32, field.rect.y as f32);
    let width = field.rect.w as f32;
    let inner_w = (width - 16.0).max(1.0);
    let mut layout = move |g: &Egui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap;
        job.halign = halign;
        job.keep_trailing_whitespace = true;
        job.append(
            buf.as_str(),
            0.0,
            egui::TextFormat {
                font_id: ty.id(),
                color: pal.ink,
                line_height: Some(line),
                ..Default::default()
            },
        );
        g.fonts_mut(|f| f.layout_job(job))
    };
    // At least two rows, as a text area has.
    let rows = layout(g, &field.text, inner_w).rows.len().max(2);
    let height = rows as f32 * line + 8.0;
    let outer = Rect::from_min_size(at, vec2(width, height));

    let top = kit::layer(&ctx, Order::Foreground, "edit");
    ui.kit.covered.push(outer);
    top.interact(outer, key.with("box"), egui::Sense::CLICK);
    kit::boxed(top.painter(), outer, 5, pal.panel, pal.hot, 2.0);

    let inner = Rect::from_min_size(at + vec2(8.0, 4.0), vec2(inner_w, rows as f32 * line));
    let mut child = kit::child(&top, inner, key.with("in"));
    child.set_clip_rect(outer);
    let mut text = field.text.clone();
    if ui.field.fresh {
        kit::select_all(&ctx, key, text.chars().count());
    }
    let res = child.add(
        egui::TextEdit::multiline(&mut text)
            .id(key)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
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
            .font(ty.id())
            .layouter(&mut layout),
    );
    kit::ring(top.painter(), outer, 5, pal.hot);
    if ui.field.fresh {
        ui.field.fresh = false;
        res.request_focus();
        ctx.request_repaint();
    }
    ui.field.held |= res.has_focus();
    res.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(true, "", text.as_str(), "");
        info.label = Some("Edit text".to_owned());
        info
    });
    ctx.accesskit_node_builder(res.id, |n| n.set_label("Edit text"));
    if res.changed() {
        ed.set_text(&text);
        ctx.request_repaint();
    }
}
