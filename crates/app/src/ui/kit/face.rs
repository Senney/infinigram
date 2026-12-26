//! The bundled faces, and the sizes words are written in.

use egui::{FontFamily, FontId};

/// One of the five bundled fonts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Face {
    Sans,
    Medium,
    Bold,
    Mono,
}

impl Face {
    fn name(self) -> &'static str {
        match self {
            Face::Sans => "s4",
            Face::Medium => "s5",
            Face::Bold => "s7",
            Face::Mono => "m4",
        }
    }

    pub fn family(self) -> FontFamily {
        FontFamily::Name(self.name().into())
    }
}

/// A font, its size and the height of its lines, as CSS has them.
#[derive(Clone, Copy)]
pub(crate) struct Type {
    pub face: Face,
    pub size: f32,
    pub line: f32,
}

impl Type {
    pub const fn new(face: Face, size: f32, line: f32) -> Type {
        Type { face, size, line }
    }

    /// The same font at the same line spacing of 1.45.
    pub fn sans(size: f32) -> Type {
        Type::new(Face::Sans, size, size * 1.45)
    }

    pub fn bold(size: f32) -> Type {
        Type::new(Face::Bold, size, size * 1.45)
    }

    pub fn id(self) -> FontId {
        FontId::new(self.size, self.face.family())
    }
}

/// The font of buttons and of most words.
pub(crate) const BODY: Type = Type::new(Face::Sans, 16.0, 23.2);

/// The small dim words over fields.
pub(crate) const SMALL: Type = Type::new(Face::Sans, 14.0, 20.3);
