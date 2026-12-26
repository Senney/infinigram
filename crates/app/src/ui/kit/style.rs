//! Taking `egui`'s own look away.

use super::palette::Palette;
use egui::style::ScrollStyle;
use egui::{Color32, Context, Margin, Stroke, Vec2};

/// Takes every trace of `egui`'s own look off the parts of it that are used.
pub(crate) fn style(ctx: &Context, palette: Palette) {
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
        let visuals = &mut s.visuals;
        visuals.dark_mode = palette.dark;
        visuals.override_text_color = Some(palette.ink);
        visuals.weak_text_color = Some(palette.placeholder);
        visuals.selection.bg_fill = palette.selection;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.text_cursor.stroke = Stroke::new(1.5, palette.ink);
        visuals.text_cursor.on_duration = 0.5;
        visuals.text_cursor.off_duration = 0.5;
        visuals.extreme_bg_color = palette.bg;
        visuals.panel_fill = palette.panel;
        visuals.window_fill = palette.panel;
        visuals.text_options.font_hinting = false;
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.bg_fill = palette.dim;
            widget.weak_bg_fill = palette.line;
            widget.bg_stroke = Stroke::NONE;
            widget.fg_stroke = Stroke::new(1.0, palette.dim);
            widget.expansion = 0.0;
        }
    });
}
