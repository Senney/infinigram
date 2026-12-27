use crate::Face;

/// Measures text the way it is drawn. The answer for one text grows in step with `px`, so it can be kept for any size.
pub trait Ruler {
    /// How wide one line of text is in a face at a size.
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64;

    /// Changes when texts measure differently than before, as when more fonts have arrived, so that what was kept
    /// from earlier widths can be thrown away.
    fn revision(&self) -> u64 {
        0
    }
}

impl<R: Ruler + ?Sized> Ruler for &mut R {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        (**self).width(text, face, px)
    }

    fn revision(&self) -> u64 {
        (**self).revision()
    }
}
