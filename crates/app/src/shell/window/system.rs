//! Small things winit does not say: the system's colours on Linux, whether less movement is wanted, where the
//! pointer is while files are dragged, and how far Windows scrolls for a notch.

use infinigram_draw::Pt;
#[cfg(all(unix, not(target_os = "macos")))]
use std::env;
#[cfg(all(unix, not(target_os = "macos")))]
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::ptr;
use std::thread;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::shell::app::Post;
use crate::shell::event::Event;

/// Whether the desktop wants dark colours, where winit does not say so: on Linux, through the portal. It can
/// wait for another program, so not on the event loop.
pub(super) fn dark() -> Option<bool> {
    portal_dark()
}

/// Asks what has to be asked, on a thread, and posts the answers: at the start and when the window gets the
/// keyboard again, since the person may have been in the settings.
pub(super) fn look(post: Post) {
    let _ = thread::Builder::new().name("system".into()).spawn(move || {
        if let Some(calm) = less_motion() {
            post(Event::ReducedMotion(calm));
        }
        if let Some(dark) = dark() {
            post(Event::SystemDark(dark));
        }
    });
}

#[cfg(windows)]
fn parameter<T: Default>(which: u32) -> Option<T> {
    use windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW;
    let mut value = T::default();
    // SAFETY: both settings asked for here are one 32-bit value, which is what `T` is.
    let ok = unsafe { SystemParametersInfoW(which, 0, (&raw mut value).cast(), 0) };
    (ok != 0).then_some(value)
}

#[cfg(windows)]
fn less_motion() -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::SPI_GETCLIENTAREAANIMATION;
    parameter::<i32>(SPI_GETCLIENTAREAANIMATION).map(|animated| animated == 0)
}

#[cfg(target_os = "macos")]
fn less_motion() -> Option<bool> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: a shared object of AppKit's and a property of it that gives a BOOL.
    unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let workspace = workspace.as_ref()?;
        Some(msg_send![workspace, accessibilityDisplayShouldReduceMotion])
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn answer(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn less_motion() -> Option<bool> {
    let said = answer(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "enable-animations"],
    )?;
    Some(said.trim() == "false")
}

/// Linux's desktops say through the portal whether dark colours are wanted.
#[cfg(all(unix, not(target_os = "macos")))]
fn portal_dark() -> Option<bool> {
    // Without a session bus the tool would start one.
    env::var_os("DBUS_SESSION_BUS_ADDRESS")?;
    let said = answer(
        "gdbus",
        &[
            "call",
            "--session",
            "--timeout=2",
            "--dest=org.freedesktop.portal.Desktop",
            "--object-path=/org/freedesktop/portal/desktop",
            "--method=org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    )?;
    // "(<<uint32 1>>,)": 1 is dark.
    Some(said.contains("uint32 1"))
}

#[cfg(any(windows, target_os = "macos"))]
fn portal_dark() -> Option<bool> {
    None
}

/// The lines a notch of the wheel scrolls, as set in Windows.
pub(super) fn wheel_lines() -> f64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::SPI_GETWHEELSCROLLLINES;
        // All ones means a page at a time, which a browser still counts as three.
        if let Some(lines) = parameter::<u32>(SPI_GETWHEELSCROLLLINES).filter(|&n| n <= 100) {
            return f64::from(lines);
        }
    }
    3.0
}

/// Where the pointer is in the window, in points, for a drop: no pointer events arrive during one. `None` where
/// the system will not say.
pub(super) fn pointer(window: &Window) -> Option<Pt> {
    let handle = window.window_handle().ok()?.as_raw();
    let scale = window.scale_factor();
    pointer_of(handle, scale)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn pointer_of(handle: RawWindowHandle, scale: f64) -> Option<Pt> {
    use x11rb::protocol::xproto::ConnectionExt as _;
    let id = match handle {
        RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok()?,
        RawWindowHandle::Xcb(h) => h.window.get(),
        // Wayland gives winit no drag and drop at all.
        _ => return None,
    };
    let (line, _) = x11rb::connect(None).ok()?;
    let at = line.query_pointer(id).ok()?.reply().ok()?;
    Some(Pt {
        x: f64::from(at.win_x) / scale,
        y: f64::from(at.win_y) / scale,
    })
}

#[cfg(windows)]
fn pointer_of(handle: RawWindowHandle, scale: f64) -> Option<Pt> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let RawWindowHandle::Win32(h) = handle else {
        return None;
    };
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: the handle is the live window's, and the point is ours.
    let ok = unsafe {
        GetCursorPos(&raw mut at) != 0 && ScreenToClient(h.hwnd.get() as _, &raw mut at) != 0
    };
    ok.then(|| Pt {
        x: f64::from(at.x) / scale,
        y: f64::from(at.y) / scale,
    })
}

#[cfg(target_os = "macos")]
fn pointer_of(handle: RawWindowHandle, _scale: f64) -> Option<Pt> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSPoint, NSRect};
    let RawWindowHandle::AppKit(h) = handle else {
        return None;
    };
    // SAFETY: the handle is the live window's view, used on the main thread.
    unsafe {
        let view = h.ns_view.cast::<AnyObject>().as_ref();
        let window: *mut AnyObject = msg_send![view, window];
        let window = window.as_ref()?;
        let at: NSPoint = msg_send![window, mouseLocationOutsideOfEventStream];
        let at: NSPoint = msg_send![view, convertPoint: at, fromView: ptr::null::<AnyObject>()];
        let bounds: NSRect = msg_send![view, bounds];
        let flipped: bool = msg_send![view, isFlipped];
        Some(Pt {
            x: at.x,
            y: if flipped {
                at.y
            } else {
                bounds.size.height - at.y
            },
        })
    }
}
