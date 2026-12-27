//! What the Windows installer and uninstaller have to know about the running program. The window app holds a named
//! mutex from start to end, which the installer waits for. An MCP server, which an AI app may keep running for days,
//! holds one of its own, so that the uninstaller can end it and nothing else. Elsewhere these do nothing.

mod mutex;
mod program;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "elsewhere.rs")]
mod sys;
#[cfg(windows)]
mod win32;

pub use mutex::{APP_MUTEX, Held, MCP_MUTEX, hold_app, hold_mcp};
pub use program::{ASIDE, clear_old, is_the_program, stop_mcp};
