//! The diagram itself. Every change goes through `Diagram::apply`, which returns the changes that undo it.

mod arena;
mod data;
mod diagram;
mod fields;
mod file;
mod json_form;
mod op;

pub use data::{Asset, Assets, BoxData, Color, EdgeData, End, Heads, Id, Kind, Pt, Shape, Tree};
pub use diagram::{Ancestors, BoxId, Diagram, Edge, EdgeId, Node, Walk};
pub use fields::{BoxField, BoxPatch, EdgeField, EdgePatch};
pub use file::Clip;
pub use op::{LoadError, Op, OpError};

/// The inside of any box is always this many units wide, so depth costs no precision.
pub const UNIT: f64 = 1000.0;

/// A new text id: `n`, the time, and a few random letters.
pub fn uid() -> String {
    use std::hash::{BuildHasher, RandomState};
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    // Each RandomState has its own keys, so this differs from call to call.
    let mut random = RandomState::new().hash_one(now.as_nanos());
    let mut digits = Vec::new();
    let mut time = now.as_millis() as u64;
    loop {
        digits.push(base36(time % 36));
        time /= 36;
        if time == 0 {
            break;
        }
    }
    let mut id = String::from("n");
    id.extend(digits.into_iter().rev());
    for _ in 0..5 {
        id.push(base36(random % 36));
        random /= 36;
    }
    id
}

fn base36(v: u64) -> char {
    char::from_digit(v as u32, 36).unwrap_or('0')
}
