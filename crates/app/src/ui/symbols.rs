//! The app's own symbols that the bundled fonts lack, drawn as small shapes, and a note of the other characters
//! that no font in use has.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use egui::Context;
use egui::epaint::text::{FontPriority, GlyphBitmap, GlyphRasterizer, RasterizedGlyph};

use super::icons;

/// Characters that were asked for and that nothing could draw. Its clones share them: the fonts note them from
/// inside `egui`.
#[derive(Clone, Default)]
pub(crate) struct Missing(Arc<Mutex<BTreeSet<char>>>);

impl Missing {
    pub fn chars(&self) -> Vec<char> {
        self.0
            .lock()
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut set) = self.0.lock() {
            set.clear();
        }
    }
}

/// A symbol in a square of 1000 units to the size of the font, with the baseline at 0.
struct Symbol {
    advance: f64,
    /// The width of its lines, or 0 to fill.
    pen: f64,
    path: &'static str,
}

fn shape(c: char) -> Option<Symbol> {
    let (advance, pen, path) = match c {
        '→' => (1000.0, 68.0, "M90 -330H890M640 -560L890 -330L640 -100"),
        '←' => (1000.0, 68.0, "M890 -330H90M340 -560L90 -330L340 -100"),
        '⌘' => (
            1000.0,
            64.0,
            "M350 -480H650V-220H350ZM350 -480H250A115 115 0 1 1 350 -580ZM650 -480V-580\
             A115 115 0 1 1 750 -480ZM650 -220H750A115 115 0 1 1 650 -120ZM350 -220V-120\
             A115 115 0 1 1 250 -220Z",
        ),
        '⌥' => (1000.0, 68.0, "M110 -620H340L640 -100H880M560 -620H880"),
        '⇧' => (1000.0, 64.0, "M500 -700L880 -350H680V-80H320V-350H120Z"),
        '✓' => (900.0, 90.0, "M110 -340L350 -100L800 -650"),
        '▾' => (640.0, 0.0, "M90 -480H550L320 -150Z"),
        '▸' => (640.0, 0.0, "M160 -560L500 -330L160 -100Z"),
        '▼' => (1000.0, 0.0, "M100 -620H900L500 -60Z"),
        '▶' => (1000.0, 0.0, "M180 -720L900 -340L180 40Z"),
        '⌫' => (
            1000.0,
            64.0,
            "M320 -600H900V-100H320L90 -350ZM460 -470L700 -230M700 -470L460 -230",
        ),
        '⏎' | '↵' => (
            1000.0,
            68.0,
            "M860 -660V-310H150M360 -510L150 -310L360 -110",
        ),
        // Raised digits, for "10⁶×". ¹²³ are in the fonts.
        '⁰' => (
            380.0,
            62.0,
            "M190 -720C110 -720 70 -640 70 -530S110 -340 190 -340S310 -420 310 -530S270 -720 190 -720Z",
        ),
        '⁴' => (380.0, 62.0, "M250 -340V-720L60 -450H340"),
        '⁵' => (
            380.0,
            62.0,
            "M300 -720H100L85 -545C120 -570 155 -575 185 -575C265 -575 310 -525 310 -458\
             C310 -388 260 -340 185 -340C130 -340 90 -362 68 -400",
        ),
        '⁶' => (
            380.0,
            62.0,
            "M285 -705C260 -718 235 -720 210 -720C110 -720 68 -625 68 -505C68 -405 112 -340 190 -340\
             C262 -340 312 -390 312 -455C312 -520 265 -565 202 -565C140 -565 92 -535 72 -482",
        ),
        '⁷' => (380.0, 62.0, "M60 -720H320L140 -340"),
        '⁸' => (
            380.0,
            62.0,
            "M190 -545A87 87 0 1 0 190 -720A87 87 0 1 0 190 -545A102 102 0 1 0 190 -340\
             A102 102 0 1 0 190 -545Z",
        ),
        '⁹' => (
            380.0,
            62.0,
            "M95 -355C120 -342 145 -340 170 -340C270 -340 312 -435 312 -555C312 -655 268 -720 190 -720\
             C118 -720 68 -670 68 -605C68 -540 115 -495 178 -495C240 -495 288 -525 308 -578",
        ),
        _ => return None,
    };
    Some(Symbol { advance, pen, path })
}

/// Draws the symbol for one character at a size of `px` pixels.
fn draw(c: char, px: f32) -> Option<RasterizedGlyph> {
    let Symbol { advance, pen, path } = shape(c)?;
    let k = f64::from(px) / 1000.0;
    let up = (800.0 * k).ceil() + 1.0;
    let w = (advance * k).ceil() as u32 + 2;
    let h = up as u32 + (120.0 * k).ceil() as u32 + 1;
    let mask = icons::coverage(&icons::commands(path, k, 1.0, up), (pen * k) as f32, w, h);
    Some(RasterizedGlyph {
        bitmap: GlyphBitmap {
            image: icons::white(&mask, w as usize, h as usize),
            offset_px: egui::vec2(-1.0, -up as f32),
            is_color: false,
        },
        advance_px: (advance * k) as f32,
    })
}

/// Adds the symbols to the fonts of `ctx`, and notes in `missing` what nothing draws.
pub(crate) fn install(ctx: &Context, missing: &Missing) {
    let symbols = GlyphRasterizer::new("infinigram::symbols", |r| {
        draw(r.cluster.chars().next()?, r.font_size_px)
    })
    .with_priority(FontPriority::Highest);
    ctx.add_glyph_rasterizer(symbols);
    let missing = missing.clone();
    ctx.add_glyph_rasterizer(GlyphRasterizer::new("infinigram::missing", move |r| {
        if let Ok(mut set) = missing.0.lock() {
            set.extend(
                r.cluster
                    .chars()
                    // Joiners and the like have no shape of their own.
                    .filter(|&c| {
                        !c.is_control()
                            && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}')
                    }),
            );
        }
        None
    }));
}
