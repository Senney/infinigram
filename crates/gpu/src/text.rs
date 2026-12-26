//! Fonts, shaping and drawing single letters.
//!
//! A text is shaped once per face, in units of the font size, so it serves every size. Only the five bundled fonts are
//! read at the start. The system's fonts are looked for the first time a character is missing from all of those, on
//! another thread: until they arrive the character is left blank, and no frame waits.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use cosmic_text::{
    Attrs, AttrsList, CacheKey, CacheKeyFlags, Command, Family, FeatureTag, FontFeatures,
    FontSystem, Hinting, ShapeLine, Shaping, SwashCache, SwashImage, Weight, Wrap, fontdb, skrifa,
};
use harfrust::{Feature, Tag, UnicodeBuffer};
use infinigram_draw::Face;
use rustc_hash::FxHashMap;

use crate::pictures::Notify;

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

/// A bundled face, as the font database numbers it.
#[derive(Clone, Copy)]
struct BundledFace {
    id: fontdb::ID,
    weight: Weight,
}

/// The five bundled faces, in the order of [`face_index`].
type Primary = [BundledFace; 5];

/// A font system, and where the bundled faces are in it.
struct Loaded {
    system: FontSystem,
    primary: Primary,
}

/// A font that glyphs have come from.
#[derive(Clone, Copy)]
struct UsedFont {
    id: fontdb::ID,
    weight: Weight,
    /// Whether it draws in colour.
    colored: bool,
}

/// A text that waits for the system's fonts.
struct Wanted {
    text: Box<str>,
    face: Face,
}

/// Where the system's fonts are.
enum SystemFonts {
    NotAsked,
    /// Being read. What arrives takes the place of the fonts in use.
    Coming(Mutex<Receiver<Loaded>>),
    Here,
}

/// A font system with the bundled fonts only. They are numbered alike every time.
fn bundled() -> Loaded {
    let mut db = fontdb::Database::new();
    let primary = FILES.map(|data| {
        let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(data)));
        let id = *ids.first().expect("a bundled font");
        let weight = db.face(id).expect("just loaded").weight;
        BundledFace { id, weight }
    });
    Loaded {
        system: FontSystem::new_with_locale_and_db("en-US".into(), db),
        primary,
    }
}

/// The bundled fonts and the system's. Each text in `wanted` is shaped once, so that the files its characters are
/// found in have been read before a frame needs them.
fn with_system_fonts(wanted: &[Wanted]) -> Loaded {
    let Loaded {
        mut system,
        primary,
    } = bundled();
    let db = system.db_mut();
    db.load_system_fonts();
    // Installed copies of the bundled families would take their place.
    let doubles: Vec<fontdb::ID> = db
        .faces()
        .filter(|f| {
            !primary.iter().any(|p| p.id == f.id)
                && f.families.iter().any(|(n, _)| n == SANS || n == MONO)
        })
        .map(|f| f.id)
        .collect();
    for id in doubles {
        db.remove_face(id);
    }
    for Wanted { text, face } in wanted {
        shape_line(&mut system, text, *face);
    }
    Loaded { system, primary }
}

/// What a face turns off: the code face shows `!=` and the like as typed.
fn unwanted(face: Face) -> &'static [&'static [u8; 4]] {
    match face {
        Face::Sans | Face::SansMedium | Face::SansBold => &[],
        Face::Mono | Face::MonoSemi => &[b"calt", b"liga", b"clig", b"dlig"],
    }
}

fn shape_line(system: &mut FontSystem, text: &str, face: Face) -> ShapeLine {
    let (family, weight) = match face {
        Face::Sans => (SANS, 400),
        Face::SansMedium => (SANS, 500),
        Face::SansBold => (SANS, 700),
        Face::Mono => (MONO, 400),
        Face::MonoSemi => (MONO, 600),
    };
    let mut features = FontFeatures::new();
    for tag in unwanted(face) {
        features.disable(FeatureTag::new(tag));
    }
    let attrs = Attrs::new()
        .family(Family::Name(family))
        .weight(Weight(weight))
        .font_features(features);
    ShapeLine::new(system, text, &AttrsList::new(&attrs), Shaping::Advanced, 8)
}

/// The glyphs of a text and its width in units of the font size.
#[derive(Clone)]
pub(crate) struct Line {
    pub glyphs: Arc<[Glyph]>,
    pub width: f32,
}

/// A line that is kept, and the frame it was last used in.
struct Shaped {
    line: Line,
    used: u64,
}

/// A text laid out, before what has no glyph is left out.
struct Layout {
    glyphs: Vec<Glyph>,
    width: f32,
    /// Whether a character was in none of the fonts.
    missing: bool,
}

/// What glyphs call a font.
struct FontNumber {
    number: u16,
    colored: bool,
}

pub(crate) struct Fonts {
    system: FontSystem,
    swash: SwashCache,
    primary: Primary,
    /// The share of the font size that is above the baseline.
    ascent: [f32; 5],
    system_fonts: SystemFonts,
    /// Texts with a character that no bundled font has, met before the system's fonts were asked for.
    wanted: Vec<Wanted>,
    notify: Notify,
    /// Read the system's fonts on the calling thread, for a picture that is wanted complete at once.
    pub blocking: bool,
    /// Goes up when texts may measure differently than before.
    pub revision: u64,
    cache: [FxHashMap<Box<str>, Shaped>; 5],
    /// The fonts glyphs have come from.
    used: Vec<UsedFont>,
    frame: u64,
}

impl Fonts {
    /// `notify` is called, from another thread, when the system's fonts have arrived.
    pub fn new(notify: Notify) -> Self {
        let Loaded { system, primary } = bundled();
        let mut fonts = Self {
            system,
            swash: SwashCache::new(),
            primary,
            ascent: [0.0; 5],
            system_fonts: SystemFonts::NotAsked,
            wanted: Vec::new(),
            notify,
            blocking: false,
            revision: 0,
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
    fn ascent_of(&mut self, BundledFace { id, weight }: BundledFace) -> f32 {
        use skrifa::raw::TableProvider as _;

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
        matches!(self.system_fonts, SystemFonts::Here)
    }

    pub fn begin_frame(&mut self) {
        self.ask();
        self.collect();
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

    /// The glyphs of a text and its width, shaped now if it has not been lately.
    pub fn shaped(&mut self, text: &str, face: Face) -> Line {
        let i = face_index(face);
        if let Some(kept) = self.cache[i].get_mut(text) {
            kept.used = self.frame;
            return kept.line.clone();
        }
        let line = self.shape(text, face);
        let kept = Shaped {
            line: line.clone(),
            used: self.frame,
        };
        self.cache[i].insert(text.into(), kept);
        line
    }

    fn shape(&mut self, text: &str, face: Face) -> Line {
        // A canvas draws line breaks and tabs as spaces.
        let line_break = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        let cleaned;
        let text = if text.contains(line_break) {
            cleaned = text.replace(line_break, " ");
            &cleaned
        } else {
            text
        };
        let mut laid = self.layout(text, face);
        if laid.missing {
            match self.system_fonts {
                SystemFonts::NotAsked if self.blocking => {
                    self.take(with_system_fonts(&[]));
                    laid = self.layout(text, face);
                }
                SystemFonts::NotAsked => self.wanted.push(Wanted {
                    text: text.into(),
                    face,
                }),
                SystemFonts::Coming(_) | SystemFonts::Here => {}
            }
        }
        // Blank is better than a box that stands for the character only until the fonts are here.
        if !self.has_system_fonts() {
            laid.glyphs.retain(|g| g.id != 0);
        }
        Line {
            glyphs: laid.glyphs.into(),
            width: laid.width,
        }
    }

    /// The glyphs and width of a text that the face has every character of, shaped in one piece as a browser shapes
    /// it. `cosmic-text` shapes each stretch between possible line breaks by itself, which loses the kerning between
    /// them, as in `/o`.
    fn whole(&mut self, text: &str, face: Face) -> Option<Layout> {
        let BundledFace { id, weight } = self.primary[face_index(face)];
        let font = self.system.get_font(id, weight)?;
        let charmap = font.as_swash().charmap();
        if !text.chars().all(|c| charmap.map(c) != 0) {
            return None;
        }
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let features: Vec<Feature> = unwanted(face)
            .iter()
            .map(|tag| Feature::new(Tag::new(tag), 0, ..))
            .collect();
        let shaped = font.shaper().shape(buffer, &features);
        let em = font.metrics().units_per_em as f32;
        let FontNumber { number, colored } = self.number(id, weight);
        // Added up in the font's own units, which is exact.
        let mut at = 0i32;
        let glyphs = shaped
            .glyph_infos()
            .iter()
            .zip(shaped.glyph_positions())
            .map(|(info, place)| {
                let glyph = Glyph {
                    font: number,
                    colored,
                    id: info.glyph_id as u16,
                    x: (at + place.x_offset) as f32 / em,
                    y: -place.y_offset as f32 / em,
                };
                at += place.x_advance;
                glyph
            })
            .collect();
        Some(Layout {
            glyphs,
            width: at as f32 / em,
            missing: false,
        })
    }

    fn layout(&mut self, text: &str, face: Face) -> Layout {
        if let Some(layout) = self.whole(text, face) {
            return layout;
        }
        let line = shape_line(&mut self.system, text, face);
        let lines = line.layout(REFERENCE, None, Wrap::None, None, None, Hinting::Disabled);
        let Some(laid) = lines.first() else {
            return Layout {
                glyphs: Vec::new(),
                width: 0.0,
                missing: false,
            };
        };
        let mut missing = false;
        let glyphs = laid
            .glyphs
            .iter()
            .map(|g| {
                if g.glyph_id == 0 && !text[g.start..g.end].chars().all(char::is_whitespace) {
                    missing = true;
                }
                let FontNumber { number, colored } = self.number(g.font_id, g.font_weight);
                Glyph {
                    font: number,
                    colored,
                    id: g.glyph_id,
                    x: g.x / REFERENCE + g.x_offset,
                    y: g.y / REFERENCE - g.y_offset,
                }
            })
            .collect();
        Layout {
            glyphs,
            width: laid.w / REFERENCE,
            missing,
        }
    }

    /// Starts reading the system's fonts, if a text is waiting for them.
    pub fn ask(&mut self) {
        if self.wanted.is_empty() || !matches!(self.system_fonts, SystemFonts::NotAsked) {
            return;
        }
        let wanted = std::mem::take(&mut self.wanted);
        let (send, receive) = mpsc::channel();
        let notify = self.notify.clone();
        let thread = std::thread::Builder::new().name("fonts".into());
        let started = thread.spawn(move || {
            if send.send(with_system_fonts(&wanted)).is_ok() {
                notify();
            }
        });
        match started {
            Ok(_) => self.system_fonts = SystemFonts::Coming(Mutex::new(receive)),
            Err(_) => self.take(with_system_fonts(&[])),
        }
    }

    /// Takes in the system's fonts once they have been read.
    fn collect(&mut self) {
        let SystemFonts::Coming(receive) = &self.system_fonts else {
            return;
        };
        let got = match receive.lock() {
            Ok(r) if self.blocking => r.recv().ok(),
            Ok(r) => r.try_recv().ok(),
            Err(_) => None,
        };
        if let Some(got) = got {
            self.take(got);
        }
    }

    /// Changes over to a font system that has the system's fonts.
    fn take(&mut self, Loaded { system, primary }: Loaded) {
        // Glyphs already drawn are kept by the number of their font, so those numbers have to keep their meaning.
        for used in &mut self.used {
            if let Some(i) = self.primary.iter().position(|p| p.id == used.id) {
                used.id = primary[i].id;
            }
        }
        (self.system, self.primary) = (system, primary);
        self.system_fonts = SystemFonts::Here;
        self.wanted.clear();
        self.revision += 1;
        // Texts shaped before this may have had gaps.
        for map in &mut self.cache {
            map.clear();
        }
    }

    fn number(&mut self, id: fontdb::ID, weight: Weight) -> FontNumber {
        if let Some(i) = self
            .used
            .iter()
            .position(|u| u.id == id && u.weight == weight)
        {
            return FontNumber {
                number: i as u16,
                colored: self.used[i].colored,
            };
        }
        let colored = self.system.get_font(id, weight).is_some_and(|f| {
            skrifa::FontRef::new(f.data()).ok().is_some_and(|f| {
                [b"CBDT", b"COLR", b"sbix"]
                    .iter()
                    .any(|t| f.table_data(skrifa::Tag::new(t)).is_some())
            })
        });
        self.used.push(UsedFont {
            id,
            weight,
            colored,
        });
        FontNumber {
            number: self.used.len() as u16 - 1,
            colored,
        }
    }

    fn key(&self, g: &Glyph, px: f32, bin: u8) -> CacheKey {
        let UsedFont { id, weight, .. } = self.used[usize::from(g.font)];
        CacheKey::new(
            id,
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

/// Measures text exactly as [`crate::Canvas`] draws it, for where there is no canvas at hand: laying things out before
/// a window has a graphics device, or without one at all.
pub struct TextRuler(Fonts);

impl TextRuler {
    /// `notify` is called, from another thread, when the system's fonts have arrived and texts may measure anew.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        TextRuler(Fonts::new(std::sync::Arc::new(notify)))
    }
}

impl infinigram_draw::Ruler for TextRuler {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        self.0.ask();
        self.0.collect();
        f64::from(self.0.shaped(text, face).width) * px
    }

    fn revision(&self) -> u64 {
        self.0.revision
    }
}
