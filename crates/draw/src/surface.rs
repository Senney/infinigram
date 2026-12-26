use crate::{Color, Fill, Pt, Rect, Ruler, Shape, Stroke, Text};

/// What a diagram is drawn on. Coordinates are in window units, and what comes later covers what came before.
pub trait Surface: Ruler {
    /// Fills first, then draws the outline.
    fn shape(&mut self, shape: Shape<'_>, fill: Option<Fill>, stroke: Option<Stroke>);
    /// Draws one line of text.
    fn text(&mut self, text: Text<'_>);
    /// A built-in icon: SVG path data on a 24 by 24 grid, drawn as round-ended lines 1.75 wide on that grid.
    fn icon(&mut self, path: &'static str, at: Pt, size: f64, color: Color, alpha: f64);
    /// Width and height of an imported picture, once it is ready. `src` is its data address, and `id` its name in the diagram.
    fn picture_size(&mut self, id: &str, src: &str) -> Option<(f64, f64)>;
    /// Draws an imported picture, stretched to `at`.
    fn picture(&mut self, id: &str, src: &str, at: Rect, alpha: f64);
    /// Until the matching `unclip`, nothing shows outside this rectangle, or outside those around it.
    fn clip(&mut self, to: Rect);
    /// Ends the clip that was set last.
    fn unclip(&mut self);
}
