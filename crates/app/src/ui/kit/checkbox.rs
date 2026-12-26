//! The tick box.

use super::face::BODY;
use super::kit::Kit;
use super::paint;
use super::pal;
use super::text;
use egui::accesskit::Role;
use egui::{Color32, Id, Rect, Response, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};

impl Kit {
    /// A tick box with words beside it. `rect` is the whole row.
    pub fn checkbox(&mut self, ui: &Ui, rect: Rect, id: Id, on: bool, text: &str) -> Response {
        let r = self.control(ui, rect, id, false, false);
        let pal = self.pal;
        let painter = ui.painter();
        let tick = Rect::from_min_size(
            pos2(rect.left() + 4.0, rect.center().y - 10.0),
            Vec2::splat(20.0),
        );
        let (light, night) = (on && !pal.dark, on && pal.dark);
        let fill = if light {
            pal::hex(0x0075ff)
        } else if night {
            pal::hex(0x99c8ff)
        } else if pal.dark {
            pal::hex(0x3b3b3b)
        } else {
            Color32::WHITE
        };
        let border = if on {
            fill
        } else if r.hovered() {
            pal::hex(0x4f4f4f)
        } else if pal.dark {
            pal::hex(0x858585)
        } else {
            pal::hex(0x767676)
        };
        paint::boxed(painter, tick, 3, fill, border, 1.0);
        if on {
            let stroke = Stroke::new(
                2.6,
                if pal.dark {
                    pal::hex(0x3b3b3b)
                } else {
                    Color32::WHITE
                },
            );
            let p = |x: f32, y: f32| tick.min + vec2(x, y);
            painter.add(egui::Shape::line(
                vec![p(4.5, 10.5), p(8.5, 14.5), p(15.5, 6.0)],
                stroke,
            ));
        }
        let galley = text::galley(ui, text, BODY, pal.ink, f32::INFINITY);
        painter.galley(
            pos2(tick.right() + 4.0 + 9.0, rect.center().y - BODY.line / 2.0),
            galley,
            pal.ink,
        );
        if self.ringed(&r) {
            paint::ring(painter, tick, 3, pal.hot);
        }
        r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, text));
        r
    }
}
