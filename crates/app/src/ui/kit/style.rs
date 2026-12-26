//! Taking `egui`'s own look away.

use super::pal::Pal;
use egui::style::ScrollStyle;
use egui::{Color32, Context, Margin, Stroke, Vec2};

/// Takes every trace of `egui`'s own look off the parts of it that are used.
pub(crate) fn style(ctx: &Context, pal: Pal) {
    ctx.all_styles_mut(|s| {
        s.animation_time = 0.0;
        s.interaction.interact_radius = 0.0;
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = Vec2::ZERO;
        s.spacing.window_margin = Margin::ZERO;
        s.spacing.icon_width = 0.0;
        s.spacing.scroll = ScrollStyle::floating();
        s.spacing.scroll.floating_width = 6.0;
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.bar_inner_margin = 2.0;
        let v = &mut s.visuals;
        v.dark_mode = pal.dark;
        v.override_text_color = Some(pal.ink);
        v.weak_text_color = Some(pal.placeholder);
        v.selection.bg_fill = pal.selection;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.text_cursor.stroke = Stroke::new(1.5, pal.ink);
        v.text_cursor.on_duration = 0.5;
        v.text_cursor.off_duration = 0.5;
        v.extreme_bg_color = pal.bg;
        v.panel_fill = pal.panel;
        v.window_fill = pal.panel;
        v.text_options.font_hinting = false;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.bg_fill = pal.dim;
            w.weak_bg_fill = pal.line;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.0, pal.dim);
            w.expansion = 0.0;
        }
    });
}
