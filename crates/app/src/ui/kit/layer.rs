//! Places to draw in: layers, parts of them, and what screen readers are told of them.

use egui::accesskit::Role;
use egui::{
    Align2, AreaState, Context, Id, LayerId, Order, Pos2, Rect, Sense, Ui, UiBuilder, Vec2,
};

/// A `Ui` on a layer of its own that covers the window and takes no room, so that only its controls are in the way.
pub(crate) fn layer(ctx: &Context, order: Order, name: &str) -> Ui {
    let id = Id::unique(("ig-layer", name));
    let layer = LayerId::new(order, id);
    ctx.memory_mut(|m| {
        m.areas_mut().set_state(
            layer,
            AreaState {
                pivot_pos: Some(Pos2::ZERO),
                pivot: Align2::LEFT_TOP,
                size: Some(Vec2::ZERO),
                interactable: true,
                last_became_visible_at: None,
            },
        );
    });
    let screen = ctx.content_rect();
    let mut ui = Ui::new(
        ctx.clone(),
        id,
        UiBuilder::new().layer_id(layer).max_rect(screen),
    );
    ui.set_clip_rect(screen);
    ui
}

/// A `Ui` for part of another one, without taking room in it.
pub(crate) fn child(ui: &Ui, rect: Rect, id: Id) -> Ui {
    let builder = UiBuilder::new().layer_id(ui.layer_id()).max_rect(rect);
    let mut child = Ui::new(ui.ctx().clone(), id, builder);
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}

/// Tells screen readers about a part of the window that is not a control.
pub(crate) fn describe(ui: &Ui, rect: Rect, name: &str, role: Role, label: &str) -> Id {
    let response = ui.interact(rect, Id::unique(("ig-node", name)), Sense::hover());
    ui.ctx().accesskit_node_builder(response.id, |n| {
        n.set_role(role);
        n.set_label(label);
        n.set_bounds(egui::accesskit::Rect {
            x0: rect.min.x.into(),
            y0: rect.min.y.into(),
            x1: rect.max.x.into(),
            y1: rect.max.y.into(),
        });
    });
    response.id
}
