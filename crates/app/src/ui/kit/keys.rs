//! The keyboard and the ids of controls.

use egui::{Context, EventFilter, Id, Key, Modifiers};

/// Keeps `egui` from moving the focus with keys that the focused control uses itself.
pub(crate) fn lock(ctx: &Context, id: Id, arrows: bool) {
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            EventFilter {
                tab: false,
                horizontal_arrows: arrows,
                vertical_arrows: arrows,
                escape: true,
            },
        );
    });
}

/// Whether this key went down, taking it away from everything after.
pub(crate) fn key(ctx: &Context, key: Key) -> bool {
    ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
}

/// The id of a control by a name of its own.
pub(crate) fn id(name: &str) -> Id {
    Id::unique(("ig", name))
}
