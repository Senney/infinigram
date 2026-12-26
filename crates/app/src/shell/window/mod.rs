//! The real window: winit's events become the app's [`Event`](super::Event)s, and frames are drawn with `wgpu`, only when
//! something has changed.

mod crash_guard;
mod error;
mod gfx;
mod handler;
mod input;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(windows, target_os = "macos"))]
mod menu;
mod msg;
mod native;
mod shell;
mod start;
mod system;
mod trace;
mod win;

pub use start::run;
