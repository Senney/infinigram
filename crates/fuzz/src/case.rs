//! What is tried: everything that decides it is data, so that a case can be saved, made smaller and run again.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::call::Call;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Case {
    /// Drawing calls, straight to the graphics card.
    Drawing {
        w: f64,
        h: f64,
        scale: f64,
        calls: Vec<Call>,
    },
    /// A diagram, and what a person does while looking at it.
    Scene {
        w: f64,
        h: f64,
        scale: f64,
        dark: bool,
        diagram: Value,
        steps: Vec<Act>,
    },
}

/// Something that changes what is on screen. What names a box or arrow that is not there does nothing.
#[derive(Clone, Debug, Serialize, Deserialize)]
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
    Resize(f64, f64),
    /// Selects boxes.
    Pick(Vec<String>),
    /// Selects an arrow.
    Arrow(String),
    /// Points out a box or arrow as added, changed, moved or deleted.
    Mark(String, u8),
    Dark(bool),
    Rename(String, String),
    /// Puts a box somewhere else in the one around it.
    Move(String, f64, f64),
    Size(String, f64, f64),
    Delete(String),
}
