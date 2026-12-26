//! What the app does beyond its window: files, the line to AI apps, and updates.
#![warn(missing_docs)]

pub mod connect;
pub mod export;
pub mod files;
pub mod link;
pub mod mcp;
pub mod running;
pub mod single;
pub mod update;
#[cfg(windows)]
mod win32_text;
