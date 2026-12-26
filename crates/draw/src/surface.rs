use crate::{Color, Fill, Pt, Rect, Ruler, Shape, Stroke, Text};

pub trait Surface: Ruler {
    /// Fills first, then draws the outline.
    fn shape(&mut self, shape: Shape, fill: Option<Fill>, stroke: Option<Stroke>);
    fn text(&mut self, text: Text);
    /// A built-in icon: SVG path data on a 24 by 24 grid, drawn as round-ended lines 1.75 wide on that grid.
    fn icon(&mut self, path: &'static str, at: Pt, size: f64, color: Color, alpha: f64);
    /// Width and height of an imported picture, once it is ready. `src` is its data address, and `id` its name in the diagram.
    fn picture_size(&mut self, id: &str, src: &str) -> Option<(f64, f64)>;
    fn picture(&mut self, id: &str, src: &str, at: Rect, alpha: f64);
    /// Until the matching `unclip`, nothing shows outside this rectangle, or outside those around it.
    fn clip(&mut self, to: Rect);
    fn unclip(&mut self);
}
