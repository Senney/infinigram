//! Fonts, shaping and drawing single letters.
//!
//! A text is shaped once per face, in units of the font size, so it serves every size. Only the five bundled fonts are
//! read at the start. The system's fonts are looked for the first time a character is missing from those.

use std::sync::Arc;

use cosmic_text::{
    Attrs, AttrsList, CacheKey, CacheKeyFlags, Command, Family, FeatureTag, FontFeatures,
    FontSystem, Hinting, ShapeLine, Shaping, SwashCache, SwashImage, Weight, Wrap, fontdb, skrifa,
};
use infinigram_draw::Face;
use rustc_hash::FxHashMap;
use skrifa::raw::TableProvider;

/// Shaping is done at this size. Positions are kept divided by it.
const REFERENCE: f32 = 1000.0;
/// Shaped texts not used for this many frames are dropped, once there are many.
const KEEP_FRAMES: u64 = 600;

const SANS: &str = "Schibsted Grotesk";
const MONO: &str = "JetBrains Mono";

macro_rules! font {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/fonts/", $name, ".ttf"))
    };
}

const FILES: [&[u8]; 5] = [
    font!("schibsted-grotesk-latin-400-normal"),
    font!("schibsted-grotesk-latin-500-normal"),
    font!("schibsted-grotesk-latin-700-normal"),
    font!("jetbrains-mono-latin-400-normal"),
    font!("jetbrains-mono-latin-600-normal"),
];

pub(crate) fn face_index(face: Face) -> usize {
    match face {
        Face::Sans => 0,
        Face::SansMedium => 1,
        Face::SansBold => 2,
        Face::Mono => 3,
        Face::MonoSemi => 4,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    /// The number of the font and weight, among those used so far.
    pub font: u16,
    /// Whether it is a picture, such as a colour emoji, with no usable outline.
    pub colored: bool,
    pub id: u16,
    /// From the start of the line, in units of the font size.
    pub x: f32,
    /// Below the baseline, in units of the font size.
    pub y: f32,
}

struct Shaped {
    glyphs: Arc<[Glyph]>,
    /// In units of the font size.
    width: f32,
    used: u64,
}

pub(crate) struct Fonts {
    system: FontSystem,
    swash: SwashCache,
    primary: [(fontdb::ID, Weight); 5],
    /// The share of the font size that is above the baseline.
    ascent: [f32; 5],
    system_loaded: bool,
    cache: [FxHashMap<Box<str>, Shaped>; 5],
    /// The fonts glyphs have come from, with whether each draws in colour.
    used: Vec<(fontdb::ID, Weight, bool)>,
    frame: u64,
}

impl Fonts {
    pub fn new() -> Self {
        let mut db = fontdb::Database::new();
        let primary = FILES.map(|data| {
            let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(data)));
            let id = *ids.first().expect("a bundled font");
            (id, db.face(id).expect("just loaded").weight)
        });
        let system = FontSystem::new_with_locale_and_db("en-US".into(), db);
        let mut fonts = Self {
            system,
            swash: SwashCache::new(),
            primary,
            ascent: [0.0; 5],
            system_loaded: false,
            cache: Default::default(),
            used: Vec::new(),
            frame: 0,
        };
        for i in 0..5 {
            fonts.ascent[i] = fonts.ascent_of(fonts.primary[i]);
        }
        fonts
    }

    /// The font size is split between ascent and descent in the proportion of the typographic ascender and descender.
    fn ascent_of(&mut self, (id, weight): (fontdb::ID, Weight)) -> f32 {
        let font = self.system.get_font(id, weight).expect("a bundled font");
        let os2 = skrifa::FontRef::new(font.data())
            .ok()
            .and_then(|f| f.os2().ok());
        let (up, down) = match os2 {
            Some(t) => (
                f32::from(t.s_typo_ascender()),
                -f32::from(t.s_typo_descender()),
            ),
            None => (font.metrics().ascent, -font.metrics().descent),
        };
        up / (up + down)
    }

    /// How far below the middle of the line the baseline is, for a font size in points: the canvas rule for
    /// `textBaseline = "middle"`, with the ascent rounded to 1/64 as Chromium rounds it.
    pub fn middle(&self, face: Face, px: f64) -> f64 {
        let ascent = f64::from(self.ascent[face_index(face)]) * px;
        ((ascent * 64.0 + 0.5) as i64) as f64 / 64.0 - px / 2.0
    }

    pub fn has_system_fonts(&self) -> bool {
        self.system_loaded
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
        if self.frame.is_multiple_of(128) {
            let old = self.frame.saturating_sub(KEEP_FRAMES);
            for map in &mut self.cache {
                if map.len() > 2000 {
                    map.retain(|_, s| s.used >= old);
                }
            }
        }
    }

    /// The glyphs of a text and its width in units of the font size.
    pub fn shaped(&mut self, text: &str, face: Face) -> (Arc<[Glyph]>, f32) {
        let i = face_index(face);
        if let Some(s) = self.cache[i].get_mut(text) {
            s.used = self.frame;
            return (s.glyphs.clone(), s.width);
        }
        let s = self.shape(text, i);
        let out = (s.glyphs.clone(), s.width);
        self.cache[i].insert(text.into(), s);
        out
    }

    fn shape(&mut self, text: &str, face: usize) -> Shaped {
        // A canvas draws line breaks and tabs as spaces.
        let line_break = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        let cleaned;
        let text = if text.contains(line_break) {
            cleaned = text.replace(line_break, " ");
            &cleaned
        } else {
            text
        };
        let (mut glyphs, mut width, missing) = self.layout(text, face);
        if missing && !self.system_loaded {
            self.load_system_fonts();
            (glyphs, width, _) = self.layout(text, face);
        }
        Shaped {
            glyphs: glyphs.into(),
            width,
            used: self.frame,
        }
    }

    /// The glyphs, the width, and whether a character was not in the face asked for.
    fn layout(&mut self, text: &str, face: usize) -> (Vec<Glyph>, f32, bool) {
        let (family, weight) = match face {
            0 => (SANS, 400),
            1 => (SANS, 500),
            2 => (SANS, 700),
            3 => (MONO, 400),
            _ => (MONO, 600),
        };
        let mut features = FontFeatures::new();
        if family == MONO {
            features
                .disable(FeatureTag::CONTEXTUAL_ALTERNATES)
                .disable(FeatureTag::STANDARD_LIGATURES)
                .disable(FeatureTag::CONTEXTUAL_LIGATURES)
                .disable(FeatureTag::new(b"dlig"));
        }
        let attrs = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight(weight))
            .font_features(features);
        let line = ShapeLine::new(
            &mut self.system,
            text,
            &AttrsList::new(&attrs),
            Shaping::Advanced,
            8,
        );
        let lines = line.layout(REFERENCE, None, Wrap::None, None, None, Hinting::Disabled);
        let Some(laid) = lines.first() else {
            return (Vec::new(), 0.0, false);
        };
        let primary = self.primary[face].0;
        let mut missing = false;
        let glyphs = laid
            .glyphs
            .iter()
            .map(|g| {
                if (g.glyph_id == 0 || g.font_id != primary)
                    && !text[g.start..g.end].chars().all(char::is_whitespace)
                {
                    missing = true;
                }
                let (font, colored) = self.number(g.font_id, g.font_weight);
                Glyph {
                    font,
                    colored,
                    id: g.glyph_id,
                    x: g.x / REFERENCE + g.x_offset,
                    y: g.y / REFERENCE - g.y_offset,
                }
            })
            .collect();
        (glyphs, laid.w / REFERENCE, missing)
    }

    fn number(&mut self, id: fontdb::ID, weight: Weight) -> (u16, bool) {
        if let Some(i) = self.used.iter().position(|u| u.0 == id && u.1 == weight) {
            return (i as u16, self.used[i].2);
        }
        let colored = self.system.get_font(id, weight).is_some_and(|f| {
            skrifa::FontRef::new(f.data()).ok().is_some_and(|f| {
                [b"CBDT", b"COLR", b"sbix"]
                    .iter()
                    .any(|t| f.table_data(skrifa::Tag::new(t)).is_some())
            })
        });
        self.used.push((id, weight, colored));
        (self.used.len() as u16 - 1, colored)
    }

    fn load_system_fonts(&mut self) {
        self.system_loaded = true;
        let bundled: Vec<fontdb::ID> = self.primary.iter().map(|p| p.0).collect();
        let db = self.system.db_mut();
        db.load_system_fonts();
        // Installed copies of the bundled families would take their place.
        let doubles: Vec<fontdb::ID> = db
            .faces()
            .filter(|f| {
                !bundled.contains(&f.id) && f.families.iter().any(|(n, _)| n == SANS || n == MONO)
            })
            .map(|f| f.id)
            .collect();
        for id in doubles {
            db.remove_face(id);
        }
        // Texts shaped before this may have had gaps.
        for map in &mut self.cache {
            map.clear();
        }
    }

    fn key(&self, g: &Glyph, px: f32, bin: u8) -> CacheKey {
        let (font, weight, _) = self.used[usize::from(g.font)];
        CacheKey::new(
            font,
            g.id,
            px,
            (f32::from(bin) * 0.25, 0.0),
            weight,
            CacheKeyFlags::DISABLE_HINTING,
        )
        .0
    }

    /// The pixels of one glyph, shifted right by `bin` quarters of a pixel.
    pub fn rasterize(&mut self, g: &Glyph, px: f32, bin: u8) -> Option<SwashImage> {
        let key = self.key(g, px, bin);
        self.swash.get_image_uncached(&mut self.system, key)
    }

    /// The outline of a glyph at a font size of `px`, with y up.
    pub fn outline(&mut self, g: &Glyph, px: f32) -> Option<Box<[Command]>> {
        let key = self.key(g, px, 0);
        self.swash
            .get_outline_commands_uncached(&mut self.system, key)
    }
}
