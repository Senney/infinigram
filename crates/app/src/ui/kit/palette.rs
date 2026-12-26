//! The colours.

use egui::Color32;

/// The colours of `style.css`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub ink: Color32,
    pub dim: Color32,
    pub panel: Color32,
    pub line: Color32,
    pub hot: Color32,
    pub inward: Color32,
    /// The ground of boxes, which the default colour shows as.
    pub white: Color32,
    pub onhot: Color32,
    pub placeholder: Color32,
    /// What Chromium paints behind selected text.
    pub selection: Color32,
}

pub(super) const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Palette {
    pub(crate) fn new(dark: bool) -> Self {
        let pick = |light: u32, night: u32| hex(if dark { night } else { light });
        Self {
            dark,
            bg: pick(0xe7e4df, 0x171513),
            ink: pick(0x171513, 0xf1eeea),
            dim: pick(0x5f5a54, 0xaaa39b),
            panel: pick(0xffffff, 0x26231f),
            line: pick(0xc9c4bc, 0x443f39),
            hot: pick(0xc8371e, 0xff7a5e),
            inward: pick(0x1a5fc4, 0x6db3ff),
            white: pick(0xffffff, 0x26231f),
            onhot: pick(0xffffff, 0x1c0f0b),
            placeholder: pick(0x757575, 0x8f8f8f),
            selection: pick(0x3367d1, 0x3367d1),
        }
    }
}
