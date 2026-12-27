//! What is tried: everything that decides it is data, so that a case can be saved, made smaller and run again.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::call::Call;

/// One thing to try.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Case {
    /// Drawing calls, straight to the graphics card.
    Drawing {
        /// The width of the window, in points.
        w: f64,
        /// Its height.
        h: f64,
        /// Pixels per point.
        scale: f64,
        /// What is drawn, in order.
        calls: Vec<Call>,
    },
    /// A diagram, and what a person does while looking at it.
    Scene {
        /// The width of the window, in points.
        w: f64,
        /// Its height.
        h: f64,
        /// Pixels per point.
        scale: f64,
        /// In the dark theme.
        dark: bool,
        /// The diagram, as in a file.
        diagram: Value,
        /// What is done while looking.
        steps: Vec<Act>,
    },
}

/// Something that changes what is on screen. What names a box or arrow that is not there does nothing.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    /// Zooms by a factor around a point of the window, given as parts of its size.
    Zoom(f64, f64, f64),
    /// Slides by pixels.
    Pan(f64, f64),
    /// Fits a box in the window, then zooms by a factor.
    Frame(String, f64),
    /// Flies to a box and stops part of the way, from 0 to 1.
    Fly(String, f64),
    /// Gives the window a new width and height.
    Resize(f64, f64),
    /// Selects boxes.
    Pick(Vec<String>),
    /// Selects an arrow.
    Arrow(String),
    /// Points out a box or arrow as added, changed, moved or deleted.
    Mark(String, u8),
    /// Changes the theme.
    Dark(bool),
    /// Gives a box a new name.
    Rename(String, String),
    /// Puts a box somewhere else in the one around it.
    Move(String, f64, f64),
    /// Gives a box a new width and height.
    Size(String, f64, f64),
    /// Takes a box away, with its arrows.
    Delete(String),
}
