//! What the window system says, in the editor's words.

use infinigram_editor::{Cursor, Key, Mods};
use winit::event::{MouseButton, MouseScrollDelta};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};

/// The key of the editor's that a key press is, if it is one it could care about.
pub(super) fn key(logical: &Logical) -> Option<Key> {
    Some(match logical {
        Logical::Character(text) => Key::Char(text.chars().next()?),
        Logical::Named(named) => match named {
            NamedKey::Space => Key::Char(' '),
            NamedKey::Escape => Key::Escape,
            NamedKey::Enter => Key::Enter,
            NamedKey::Delete => Key::Delete,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::F2 => Key::F2,
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::ArrowRight => Key::Right,
            NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down,
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn mods(state: ModifiersState) -> Mods {
    Mods {
        shift: state.shift_key(),
        alt: state.alt_key(),
        ctrl: state.control_key(),
        meta: state.super_key(),
    }
}

pub(super) fn button(button: MouseButton) -> infinigram_editor::Button {
    match button {
        MouseButton::Left => infinigram_editor::Button::Left,
        MouseButton::Middle => infinigram_editor::Button::Middle,
        MouseButton::Right => infinigram_editor::Button::Right,
        _ => infinigram_editor::Button::Other,
    }
}

/// How far a browser says one notch of a wheel is, in points. These are Chromium's figures, so that the wheel zooms
/// as fast as it does today. `lines` is what Windows is set to scroll by.
pub(super) fn notch(wayland: bool, lines: f64) -> f64 {
    if cfg!(windows) {
        100.0 * lines / 3.0
    } else if cfg!(target_os = "macos") {
        40.0
    } else if wayland {
        120.0
    } else {
        53.0
    }
}

/// A turn of the wheel as a page's `deltaX` and `deltaY` in points: positive is to the right and down.
pub(super) fn wheel(delta: MouseScrollDelta, scale: f64, notch: f64) -> (f64, f64) {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => (-f64::from(x) * notch, -f64::from(y) * notch),
        MouseScrollDelta::PixelDelta(p) => (-p.x / scale, -p.y / scale),
    }
}

/// What a pinch on a trackpad is as a turn of the wheel with Ctrl, as a browser does it.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn pinch(magnification: f64) -> f64 {
    -100.0 * (1.0 + magnification).max(0.01).ln()
}

pub(super) fn cursor(c: Cursor) -> egui::CursorIcon {
    match c {
        Cursor::Default => egui::CursorIcon::Default,
        Cursor::Text => egui::CursorIcon::Text,
        Cursor::Crosshair => egui::CursorIcon::Crosshair,
        Cursor::Grab => egui::CursorIcon::Grab,
        Cursor::Grabbing => egui::CursorIcon::Grabbing,
        Cursor::Move => egui::CursorIcon::Move,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn a_notch_up_is_a_negative_delta() {
        let (x, y) = wheel(MouseScrollDelta::LineDelta(0.0, 1.0), 2.0, 100.0);
        assert_eq!((x, y), (0.0, -100.0));
        let touchpad = MouseScrollDelta::PixelDelta(PhysicalPosition::new(4.0, -10.0));
        assert_eq!(wheel(touchpad, 2.0, 100.0), (-2.0, 5.0));
    }

    #[test]
    fn a_pinch_out_zooms_in_by_as_much() {
        // The view's zoom for Ctrl and a small delta is exp(-delta / 100).
        assert!(((-pinch(0.1) / 100.0).exp() - 1.1).abs() < 1e-9);
    }

    #[test]
    fn keys_are_told_by_what_they_type() {
        assert_eq!(key(&Logical::Character("T".into())), Some(Key::Char('T')));
        assert_eq!(key(&Logical::Named(NamedKey::Space)), Some(Key::Char(' ')));
        assert_eq!(key(&Logical::Named(NamedKey::Tab)), None);
    }
}
