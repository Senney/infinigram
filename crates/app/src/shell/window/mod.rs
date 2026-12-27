//! The real window: winit's events become the app's [`Event`](super::Event)s, and frames are drawn with `wgpu`, only when
//! something has changed.

mod crash_guard;
mod error;
mod graphics;
mod handler;
mod input;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(windows, target_os = "macos"))]
mod menu;
mod message;
mod native;
mod open_window;
mod shell;
mod start;
mod system;
mod trace;

pub use start::run;
