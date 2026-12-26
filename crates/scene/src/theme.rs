//! The light and dark colours, and how a box looks in them.

use infinigram_core::kinds::{Leaf, Tone};
use infinigram_core::model::{BoxId, Color as Pick, Diagram};
use infinigram_draw::Color;

/// Light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Dark words on a light ground.
    #[default]
    Light,
    /// The other way round.
    Dark,
}

/// Light and dark value of each tone, in the order of [`Tone`].
const BASE: [(Tone, u32, u32); 18] = [
    (Tone::Bg, 0xe7e4df, 0x171513),
    (Tone::Ink, 0x171513, 0xf1eeea),
    (Tone::Dim, 0x5f5a54, 0xaaa39b),
    (Tone::Line, 0xa39d94, 0x5b554e),
    (Tone::Hot, 0xc8371e, 0xff7a5e),
    (Tone::Inward, 0x1a5fc4, 0x6db3ff),
    (Tone::White, 0xffffff, 0x26231f),
    (Tone::Stone, 0xf3f1ed, 0x1e1b18),
    (Tone::Row, 0xf0ede8, 0x312d28),
    (Tone::Deep, 0x12444d, 0x0e363e),
    (Tone::DeepInk, 0xffffff, 0xeafcff),
    (Tone::DeepDim, 0xb5d3d8, 0xa5c9cf),
    (Tone::Code, 0x201d1a, 0x0e0c0b),
    (Tone::CodeInk, 0xf3efe9, 0xf3efe9),
    (Tone::Ext, 0xd3cec6, 0x2b2723),
    (Tone::State, 0xffd9cf, 0x5a2417),
    (Tone::Note, 0xffe08a, 0x5c4710),
    (Tone::Queue, 0xf7d9a0, 0x4f3b16),
];

impl Theme {
    /// The colour of a tone.
    #[must_use]
    pub fn tone(self, tone: Tone) -> Color {
        let (_, light, dark) = BASE[tone as usize];
        Color::hex(match self {
            Self::Light => light,
            Self::Dark => dark,
        })
    }

    /// The fill of a box of a picked colour. `None` for a colour this version does not know.
    #[must_use]
    pub fn fill(self, picked: Pick) -> Option<Color> {
        picked.shades().map(|s| {
            Color::hex(match self {
                Self::Light => s.fill_light,
                Self::Dark => s.fill_dark,
            })
        })
    }

    /// The line and words of a picked colour.
    #[must_use]
    pub fn pen(self, picked: Pick) -> Option<Color> {
        picked.shades().map(|s| {
            Color::hex(match self {
                Self::Light => s.line_light,
                Self::Dark => s.line_dark,
            })
        })
    }
}

/// How a box looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Its ground.
    pub fill: Color,
    /// Its words.
    pub ink: Color,
    /// Its quieter words.
    pub dim: Color,
    /// Its outline is dashed.
    pub dash: bool,
    /// It has no ground of its own: what is behind it shows.
    pub clear: bool,
    /// The fill is dark in the light theme too.
    pub dark: bool,
}

impl Theme {
    /// How a box of a diagram looks.
    pub fn look(self, diagram: &Diagram, id: BoxId) -> Look {
        let node = &diagram[id];
        let kind = node.kind.definition();
        let on_dark = node.color == Some(Pick::Dark);
        if kind.frame {
            // The colour of what is behind it.
            let mut behind = diagram.up(id).unwrap_or(id);
            while behind != id && diagram[behind].kind.definition().frame {
                let Some(parent) = diagram.up(behind) else {
                    break;
                };
                behind = parent;
            }
            if behind != id {
                let look = self.look(diagram, behind);
                return Look {
                    dash: true,
                    clear: true,
                    ..look
                };
            }
        }
        let light_ink = |fill| Look {
            fill,
            ink: if on_dark {
                Color::hex(0xf6f2ec)
            } else {
                self.tone(Tone::Ink)
            },
            dim: if on_dark {
                Color::hex(0xc9c2b8)
            } else {
                self.tone(Tone::Ink)
            },
            dash: false,
            clear: false,
            dark: on_dark,
        };
        if let Some(fill) = node.color.and_then(|c| self.fill(c)) {
            if kind.leaf.is_none() {
                return light_ink(fill);
            }
            if kind.leaf == Some(Leaf::Card) {
                return Look {
                    dim: self.tone(Tone::Dim),
                    dark: false,
                    ..light_ink(fill)
                };
            }
        }
        let ground = if id == diagram.root() {
            Tone::Bg
        } else {
            Tone::White
        };
        Look {
            fill: self.tone(kind.fill.unwrap_or(ground)),
            ink: self.tone(kind.ink.unwrap_or(Tone::Ink)),
            dim: self.tone(kind.dim.unwrap_or(Tone::Dim)),
            dash: kind.dash,
            clear: false,
            dark: kind.dark,
        }
    }
}
