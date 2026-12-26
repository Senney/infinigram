//! Text measurement where there is no canvas.

use std::sync::Arc;

use infinigram_draw::{Face, Ruler};

use crate::fonts::Fonts;

/// Measures text exactly as [`crate::Canvas`] draws it, for where there is no canvas at hand: laying things out before
/// a window has a graphics device, or without one at all.
pub struct TextRuler(Fonts);

impl TextRuler {
    /// `notify` is called, from another thread, when the system's fonts have arrived and texts may measure anew.
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        TextRuler(Fonts::new(Arc::new(notify)))
    }
}

impl Ruler for TextRuler {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        self.0.ask();
        self.0.collect();
        f64::from(self.0.shaped(text, face).width) * px
    }

    fn revision(&self) -> u64 {
        self.0.revision
    }
}
