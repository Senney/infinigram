//! The drop-down list.

use super::face::BODY;
use super::kit::{Kit, OpenList, Reach, Shade};
use super::{keys, layer, paint, text};
use egui::accesskit::Role;
use egui::{
    Color32, CornerRadius, Event, Id, Key, Modifiers, Order, PointerButton, Rect, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};

impl Kit {
    /// A `select`: the choice, and a list of the others when pressed. Gives back a newly picked one.
    pub(crate) fn select(
        &mut self,
        ui: &Ui,
        rect: Rect,
        id: Id,
        items: &[&str],
        current: usize,
        name: &str,
    ) -> Option<usize> {
        let r = self.control(ui, rect, id, Reach::Arrows);
        let palette = self.palette;
        let painter = ui.painter();
        paint::boxed(painter, rect, 5, palette.bg, palette.line, 1.0);
        let shown = items.get(current).copied().unwrap_or("");
        let layer = text::elided(ui, shown, BODY, palette.ink, rect.width() - 30.0);
        painter.galley(
            pos2(rect.left() + 10.0, rect.center().y - BODY.line / 2.0),
            layer,
            palette.ink,
        );
        let centre = pos2(rect.right() - 10.0, rect.center().y + 0.5);
        painter.add(Shape::line(
            vec![
                centre + vec2(-4.0, -2.25),
                centre + vec2(0.0, 1.75),
                centre + vec2(4.0, -2.25),
            ],
            Stroke::new(1.75, palette.ink),
        ));
        if self.ringed(&r) {
            paint::ring(painter, rect, 5, palette.hot);
        }
        r.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
            info.current_text_value = Some(shown.to_owned());
            info
        });

        let mut picked = None;
        let ctx = ui.ctx().clone();
        let open = self.list.filter(|list| list.of == id);
        // Enter and Space click too, but over an open list they choose.
        let pressed = r.clicked() && (open.is_none() || r.clicked_by(PointerButton::Primary));
        // Keys typed fast arrive together, and each of them counts.
        let presses = |key| ctx.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key));
        let last = items.len().saturating_sub(1);
        if pressed {
            self.list = match open {
                Some(_) => None,
                None => Some(OpenList {
                    of: id,
                    marked: current,
                }),
            };
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        } else if r.has_focus() && open.is_none() {
            // Arrows change a closed select, as they do in a browser.
            let down = presses(Key::ArrowDown);
            let to = (current + down)
                .min(last)
                .saturating_sub(presses(Key::ArrowUp));
            picked = Some(to);
        }
        if let Some(OpenList { mut marked, .. }) = self.list.filter(|list| list.of == id) {
            marked = (marked + presses(Key::ArrowDown))
                .min(last)
                .saturating_sub(presses(Key::ArrowUp));
            if keys::key(&ctx, Key::Home) {
                marked = 0;
            }
            if keys::key(&ctx, Key::End) {
                marked = items.len().saturating_sub(1);
            }
            // A letter goes to the next choice that starts with it.
            let typed = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Text(t) => t.chars().next(),
                    _ => None,
                })
            });
            if let Some(centre) = typed {
                let centre = centre.to_lowercase().next();
                let found = (1..=items.len())
                    .map(|i| (marked + i) % items.len())
                    .find(|&i| {
                        items[i]
                            .chars()
                            .next()
                            .and_then(|f| f.to_lowercase().next())
                            == centre
                    });
                marked = found.unwrap_or(marked);
            }
            let row = 24.0;
            let h = row * items.len() as f32 + 6.0;
            let screen = ctx.content_rect();
            let y = if rect.bottom() + h > screen.bottom() - 4.0 {
                (rect.top() - h).max(4.0)
            } else {
                rect.bottom()
            };
            let list = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), h));
            let top = layer::layer(&ctx, Order::Tooltip, "list");
            self.panel(&top, list, 5, "list", Shade::Cast);
            paint::boxed(top.painter(), list, 5, palette.bg, palette.line, 1.0);
            let mut closed = false;
            for (i, item) in items.iter().enumerate() {
                let line = Rect::from_min_size(
                    pos2(list.left() + 1.0, list.top() + 3.0 + row * i as f32),
                    vec2(list.width() - 2.0, row),
                );
                let response = top.interact(line, id.with(("item", i)), Sense::CLICK);
                if response.hovered() && ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    marked = i;
                }
                let ink = if marked == i {
                    Color32::WHITE
                } else {
                    palette.ink
                };
                if marked == i {
                    top.painter()
                        .rect_filled(line, CornerRadius::ZERO, palette.selection);
                }
                let layer = text::elided(ui, item, BODY, ink, line.width() - 18.0);
                top.painter().galley(
                    pos2(line.left() + 9.0, line.center().y - BODY.line / 2.0),
                    layer,
                    ink,
                );
                response.widget_info(|| {
                    WidgetInfo::selected(Role::ListBoxOption, true, i == current, *item)
                });
                ctx.accesskit_node_builder(response.id, |n| n.set_role(Role::ListBoxOption));
                if response.clicked() {
                    picked = Some(i);
                    closed = true;
                }
            }
            let chose = keys::key(&ctx, Key::Enter) | keys::key(&ctx, Key::Space);
            if chose && !pressed {
                picked = Some(marked);
                closed = true;
            }
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !list.contains(p) && !rect.contains(p))
            });
            let left = self.keyboard && !r.has_focus() && !r.clicked();
            self.list = (!closed && !outside && !left).then_some(OpenList { of: id, marked });
        }
        picked.filter(|&i| i != current)
    }
}
