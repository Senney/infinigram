//! The tick box.

use super::face::BODY;
use super::kit::{Kit, Reach};
use super::{paint, palette, text};
use egui::accesskit::Role;
use egui::{Color32, Id, Rect, Response, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};

impl Kit {
    /// A tick box with words beside it. `rect` is the whole row.
    pub(crate) fn checkbox(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        on: bool,
        text: &str,
    ) -> Response {
        let response = self.control(ui, rect, id, Reach::Press);
        let palette = self.palette;
        let painter = ui.painter();
        let tick = Rect::from_min_size(
            pos2(rect.left() + 4.0, rect.center().y - 10.0),
            Vec2::splat(20.0),
        );
        let (light, night) = (on && !palette.dark, on && palette.dark);
        let fill = if light {
            palette::hex(0x0075ff)
        } else if night {
            palette::hex(0x99c8ff)
        } else if palette.dark {
            palette::hex(0x3b3b3b)
        } else {
            Color32::WHITE
        };
        let border = if on {
            fill
        } else if response.hovered() {
            palette::hex(0x4f4f4f)
        } else if palette.dark {
            palette::hex(0x858585)
        } else {
            palette::hex(0x767676)
        };
        paint::boxed(painter, tick, 3, fill, border, 1.0);
        if on {
            let stroke = Stroke::new(
                2.6,
                if palette.dark {
                    palette::hex(0x3b3b3b)
                } else {
                    Color32::WHITE
                },
            );
            let p = |x: f32, y: f32| tick.min + vec2(x, y);
            painter.add(Shape::line(
                vec![p(4.5, 10.5), p(8.5, 14.5), p(15.5, 6.0)],
                stroke,
            ));
        }
        let galley = text::galley(ui, text, BODY, palette.ink, f32::INFINITY);
        painter.galley(
            pos2(tick.right() + 4.0 + 9.0, rect.center().y - BODY.line / 2.0),
            galley,
            palette.ink,
        );
        if self.ringed(&response) {
            paint::ring(painter, tick, 3, palette.hot);
        }
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, text));
        response
    }
}
