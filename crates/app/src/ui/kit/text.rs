//! Words, laid out with the line spacing of CSS.

use std::sync::Arc;

use super::face::Type;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, Galley, Pos2, Ui, Vec2, pos2};

/// Words laid out with CSS line spacing, wrapping at `wrap`.
pub(crate) fn galley(ui: &Ui, text: &str, font: Type, color: Color32, wrap: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font.id(),
            color,
            line_height: Some(font.line),
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap;
    job.round_output_to_gui = false;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// One line of words, cut with "…" when it does not fit.
pub(crate) fn elided(ui: &Ui, text: &str, font: Type, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font.id(),
            color,
            line_height: Some(font.line),
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job.round_output_to_gui = false;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The width of one line of words.
pub(crate) fn width(ui: &Ui, text: &str, font: Type) -> f32 {
    galley(ui, text, font, Color32::PLACEHOLDER, f32::INFINITY)
        .size()
        .x
}

/// Writes words with their top left corner at `at`. Gives back the room they took.
pub(crate) fn text(ui: &Ui, at: Pos2, words: &str, font: Type, color: Color32, wrap: f32) -> Vec2 {
    let layer = galley(ui, words, font, color, wrap);
    let size = layer.size();
    ui.painter().galley(at, layer, color);
    size
}

/// As much of the end of `text` as fits in `room`, with "…" for what was cut off.
pub(crate) fn tail(ui: &Ui, text: &str, font: Type, room: f32) -> String {
    if width(ui, text, font) <= room {
        return text.to_owned();
    }
    let cuts: Vec<usize> = text.char_indices().map(|c| c.0).skip(1).collect();
    let shown = |i: usize| format!("…{}", &text[cuts[i]..]);
    let (mut low, mut high) = (0, cuts.len());
    while low < high {
        let mid = usize::midpoint(low, high);
        if width(ui, &shown(mid), font) <= room {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    if low < cuts.len() {
        shown(low)
    } else {
        "…".to_owned()
    }
}

/// Words about `middle` with every figure and stop as wide as the others, as `tabular-nums` sets this font, so
/// that a number does not move while it changes.
pub(crate) fn tabular(ui: &Ui, middle: Pos2, words: &str, font: Type, color: Color32) {
    // The font's tabular figures are 1300 of its 2048 units wide.
    let cell = font.size * 1300.0 / 2048.0;
    let glyphs: Vec<_> = words
        .chars()
        .map(|c| {
            let glyph = galley(ui, &c.to_string(), font, color, f32::INFINITY);
            let fixed = c.is_ascii_digit() || c == '.' || c == '×';
            let advance = if fixed { cell } else { glyph.size().x };
            (glyph, advance)
        })
        .collect();
    let mut x = middle.x - glyphs.iter().map(|layer| layer.1).sum::<f32>() / 2.0;
    for (glyph, advance) in glyphs {
        let at = pos2(
            x + (advance - glyph.size().x) / 2.0,
            middle.y - glyph.size().y / 2.0,
        );
        ui.painter().galley(at, glyph, color);
        x += advance;
    }
}

/// The height of laid out text as a page gives it: whole lines, not rounded to pixels.
pub(crate) fn tall(galley: &Galley, font: Type) -> f32 {
    galley.rows.len().max(1) as f32 * font.line
}

/// Text that may break anywhere, as a long command does.
pub(crate) fn galley_anywhere(
    ui: &Ui,
    text: &str,
    font: Type,
    color: Color32,
    wrap: f32,
) -> Arc<Galley> {
    let format = TextFormat {
        font_id: font.id(),
        color,
        line_height: Some(font.line),
        ..Default::default()
    };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap = TextWrapping {
        max_width: wrap,
        break_anywhere: false,
        ..Default::default()
    };
    ui.fonts_mut(|f| f.layout_job(job))
}
