//! The named mutexes.

use super::sys;
use crate::files::settings::RELEASE;
use std::process;

/// The mutex of the window app, per person's session and per flavour. `installer/flavour.mjs` names the same.
pub const APP_MUTEX: &str = if RELEASE {
    "Local\\InfinigramRunning"
} else {
    "Local\\InfinigramRustPreviewRunning"
};

/// The start of the mutex of an MCP server; its process id follows.
pub const MCP_MUTEX: &str = if RELEASE {
    "Local\\InfinigramMcp-"
} else {
    "Local\\InfinigramRustPreviewMcp-"
};

/// A named mutex that is held until this is dropped or the process ends.
#[derive(Debug)]
pub struct Held {
    /// Only kept: closing it lets the mutex go.
    _handle: sys::Handle,
}

/// Says that the window app is running.
#[must_use]
pub fn hold_app() -> Option<Held> {
    sys::create(APP_MUTEX).map(|handle| Held { _handle: handle })
}

/// Says that this process is an MCP server.
#[must_use]
pub fn hold_mcp() -> Option<Held> {
    sys::create(&format!("{MCP_MUTEX}{}", process::id())).map(|handle| Held { _handle: handle })
}
