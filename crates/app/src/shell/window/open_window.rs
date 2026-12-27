//! A window with what draws in it.

use std::sync::Arc;

use winit::window::Window;

use super::graphics::Screen;

/// The window and what draws in it.
pub(super) struct OpenWindow {
    pub(super) window: Arc<Window>,
    pub(super) screen: Screen,
    pub(super) panels: egui_winit::State,
    pub(super) visible: bool,
    /// The system's menu bar, which lives as long as the window.
    #[cfg(any(windows, target_os = "macos"))]
    #[cfg_attr(target_os = "macos", expect(dead_code, reason = "only kept"))]
    pub(super) menu: Option<muda::Menu>,
}
