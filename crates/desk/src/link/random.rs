//! Passwords and names that cannot be guessed.

use std::io;

use crate::hex;

pub(super) fn hex(length: usize) -> io::Result<String> {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(hex::encode(&bytes))
}
