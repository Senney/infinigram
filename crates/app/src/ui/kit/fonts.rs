//! What `egui` is given to draw letters with.

use std::sync::Arc;

use super::face::Face;
use egui::{FontData, FontDefinitions, FontFamily};

/// The font files that come with the app, by name.
const FONTS: [(&str, &[u8]); 5] = [
    (
        "s4",
        include_bytes!("../../../../../assets/fonts/schibsted-grotesk-latin-400-normal.ttf"),
    ),
    (
        "s5",
        include_bytes!("../../../../../assets/fonts/schibsted-grotesk-latin-500-normal.ttf"),
    ),
    (
        "s7",
        include_bytes!("../../../../../assets/fonts/schibsted-grotesk-latin-700-normal.ttf"),
    ),
    (
        "m4",
        include_bytes!("../../../../../assets/fonts/jetbrains-mono-latin-400-normal.ttf"),
    ),
    (
        "m6",
        include_bytes!("../../../../../assets/fonts/jetbrains-mono-latin-600-normal.ttf"),
    ),
];

/// A font the shell added.
#[derive(Debug)]
pub(crate) struct Added {
    pub name: String,
    pub bytes: Vec<u8>,
    pub index: u32,
}

/// The bundled fonts, then those of `egui` for other alphabets and emoji, then any that were added.
pub(crate) fn fonts(added: &[Added]) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in FONTS {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    for font in added {
        let mut data = FontData::from_owned(font.bytes.clone());
        data.index = font.index;
        defs.font_data.insert(font.name.clone(), Arc::new(data));
    }
    let chain = |first: &[&str]| -> Vec<String> {
        first
            .iter()
            .map(|s| (*s).to_owned())
            .chain(fallbacks.iter().cloned())
            .chain(added.iter().map(|f| f.name.clone()))
            .collect()
    };
    for (family, first) in [
        (Face::Sans.family(), ["s4", "m4"]),
        (Face::Medium.family(), ["s5", "m4"]),
        (Face::Bold.family(), ["s7", "m6"]),
        (Face::Mono.family(), ["m4", "s4"]),
        (FontFamily::Proportional, ["s4", "m4"]),
        (FontFamily::Monospace, ["m4", "s4"]),
    ] {
        defs.families.insert(family, chain(&first));
    }
    defs
}
