//! The sorts of picture and page that can be made of a diagram.

/// A picture or page of the diagram for the window to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    /// A vector picture of what is on screen.
    Svg,
    /// A bitmap of what is on screen.
    Png,
    /// The whole diagram as a page that opens in a browser.
    Html,
}
