//! From the command line to the event loop: one copy, the last diagram brought back, then the window.

use std::ffi::OsString;
use std::io::Write as _;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use infinigram_desk::files::Settings;
use infinigram_desk::running;
use infinigram_desk::single::{self, Start};
use infinigram_desk::update::{Http, Os, Setup, Updater};
use infinigram_draw::Pt;
use winit::event_loop::EventLoop;
#[cfg(any(windows, target_os = "macos"))]
use winit::window::Window;
use winit::window::WindowAttributes;

use super::native::Native;
use super::{Gpu, Msg, SHOT_AFTER, Shell, Trace};
use crate::shell::app::{App, Config, Post};
use crate::shell::event::Event;
use crate::shell::{PACKAGED, VERSION};
use crate::ui::ThemeChoice;

/// The file the program writes what stopped it to, in the settings folder.
const LOG: &str = "crash.log";
/// Past this the log is started again.
const LOG_SIZE: u64 = 64 * 1024;

/// Keeps the window from ever being shown, for tests of an installed app.
const HIDDEN: &str = "--hidden";
/// Writes a picture of the hidden window to this file, once it has settled.
const SHOT: &str = "--shot=";

/// Runs the app until it is quit. `args` are the program's, its own name first.
pub fn run(args: &[OsString]) -> ExitCode {
    let started = Instant::now();
    // The installer waits for this to be let go of, which the system does when the process ends.
    let _running = running::hold_app();
    let hidden = args.iter().any(|a| a == HIDDEN);
    let shot = args
        .iter()
        .find_map(|a| a.to_str()?.strip_prefix(SHOT))
        .filter(|_| hidden)
        .map(std::path::PathBuf::from);
    clear_old_versions();
    let trace = Trace(std::env::var_os("INFINIGRAM_TRACE").map(|_| started));
    let Some(settings) = Settings::locate(args) else {
        eprintln!("Infinigram: the system does not say where to keep settings.");
        return ExitCode::FAILURE;
    };
    let _ = settings.create();
    log_faults(&settings);

    let pinched = Arc::new(AtomicBool::new(false));
    let mut builder = EventLoop::<Msg>::with_user_event();
    #[cfg(windows)]
    note_pinches(&mut builder, pinched.clone());
    // A Mac's menu is ours, not winit's.
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::EventLoopBuilderExtMacOS as _;
        builder.with_default_menu(false);
    }
    let event_loop = match builder.build() {
        Ok(event_loop) => event_loop,
        Err(e) => return no_window(&e.to_string(), hidden),
    };
    let proxy = event_loop.create_proxy();
    let post: Post = {
        let proxy = proxy.clone();
        Arc::new(move |event| {
            // It fails only once the loop has ended, when there is nobody to tell.
            let _ = proxy.send_event(Msg::App(Box::new(event)));
        })
    };
    #[cfg(target_os = "macos")]
    super::mac::install(post.clone());
    trace.mark("event loop");

    let cwd = std::env::current_dir().unwrap_or_default();
    let file = single::file_from_args(args, &cwd);
    let notify = {
        let proxy = proxy.clone();
        move || {
            let _ = proxy.send_event(Msg::Second);
        }
    };
    let single = match single::start(&settings, file.as_slice(), notify) {
        Ok(Start::First(single)) => Some(single),
        Ok(Start::HandedOver) => return ExitCode::SUCCESS,
        Ok(Start::Unreachable) => {
            eprintln!("Infinigram is running already, and does not answer.");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("Infinigram could not tell whether it is running already: {e}");
            None
        }
    };
    trace.mark("only copy");

    // Loading the driver takes longest of all, so it goes beside everything else.
    let display = event_loop.owned_display_handle();
    let opening = {
        let display = display.clone();
        std::thread::Builder::new()
            .name("graphics".into())
            .spawn(move || Gpu::open(&display, None).map(|(gpu, _)| gpu))
            .ok()
    };

    let colours = std::thread::Builder::new()
        .name("colours".into())
        .spawn(super::system::dark)
        .ok();

    let mut config = Config::new(settings.clone());
    config.open = file;
    config.updater = Some(updater(&settings, &post, hidden));
    let app = App::new(config, Native::new(post.clone()), post.clone());
    trace.mark("diagram brought back");

    #[cfg(any(windows, target_os = "macos"))]
    menu_events(&post);

    let wayland = is_wayland(&event_loop);
    let mut shell = Shell {
        app,
        single,
        post,
        trace,
        clock: started,
        display,
        opening,
        colours,
        gpu: None,
        win: None,
        keys: Default::default(),
        at: Pt { x: 0.0, y: 0.0 },
        held: None,
        moved: Vec::new(),
        dropped: Vec::new(),
        occluded: false,
        again: None,
        theme: ThemeChoice::System,
        wheel_lines: 3.0,
        wayland,
        pinched,
        frames: 0,
        failed: None,
        hidden,
        shot: shot.map(|to| (SHOT_AFTER, to)),
    };
    let ran = panic::catch_unwind(AssertUnwindSafe(|| event_loop.run_app(&mut shell)));
    match ran {
        Ok(Ok(())) if shell.failed.is_none() => {
            shell.app.finish();
            ExitCode::SUCCESS
        }
        Ok(result) => {
            shell.app.finish();
            let why = shell
                .failed
                .take()
                .or_else(|| result.err().map(|e| e.to_string()));
            no_window(&why.unwrap_or_default(), hidden)
        }
        Err(_) => {
            // What faulted may fault again here, and the log has it already.
            let _ = panic::catch_unwind(AssertUnwindSafe(|| shell.app.keep_after_crash()));
            ExitCode::FAILURE
        }
    }
}

/// After an update, what was renamed aside is deleted, unless it still runs. Only beside an installed program.
fn clear_old_versions() {
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
        && exe.with_file_name("Uninstall.exe").is_file()
    {
        running::clear_old(&exe);
    }
}

fn updater(settings: &Settings, post: &Post, hidden: bool) -> Updater {
    let post = post.clone();
    let mut setup = Setup::here(VERSION, settings.dir().to_owned(), PACKAGED);
    setup.hidden = hidden;
    Updater::new(setup, Http::new(None), Os, move |status| {
        post(Event::Update(status))
    })
}

/// Says in a box of the system's that there can be no window. A hidden run has nobody to close one.
fn no_window(why: &str, hidden: bool) -> ExitCode {
    let text = format!(
        "Infinigram cannot show its window, because the graphics of this computer could not be used.\n\n{why}"
    );
    eprintln!("{text}");
    if hidden {
        return ExitCode::FAILURE;
    }
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Infinigram")
        .set_description(text)
        .show();
    ExitCode::FAILURE
}

/// Writes what stops any thread to a small file beside the settings, for a report.
fn log_faults(settings: &Settings) {
    let log = settings.dir().join(LOG);
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |fault| {
        usual(fault);
        note(&log, &fault.to_string());
    }));
}

fn note(log: &Path, what: &str) {
    let fresh = std::fs::metadata(log).is_ok_and(|m| m.len() > LOG_SIZE);
    let mut options = std::fs::OpenOptions::new();
    options.create(true);
    if fresh {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    let seconds = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
    if let Ok(mut file) = options.open(log) {
        let _ = writeln!(file, "{seconds} Infinigram {VERSION}: {what}");
    }
}

/// Names the window for the desktop, and gives it its icon where the program file does not.
pub(super) fn platform(attributes: WindowAttributes) -> WindowAttributes {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // The desktop file is found by this name. Wayland's and X11's ways of saying it are one setting.
        use winit::platform::x11::WindowAttributesExtX11 as _;
        attributes.with_name("infinigram", "infinigram")
    }
    #[cfg(windows)]
    {
        use winit::platform::windows::{IconExtWindows as _, WindowAttributesExtWindows as _};
        // The first icon among the program's resources.
        let icon = winit::window::Icon::from_resource(1, None).ok();
        attributes
            .with_window_icon(icon.clone())
            .with_taskbar_icon(icon)
    }
    #[cfg(target_os = "macos")]
    {
        attributes
    }
}

#[cfg(windows)]
fn note_pinches(builder: &mut winit::event_loop::EventLoopBuilder<Msg>, pinched: Arc<AtomicBool>) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_MOUSEWHEEL};
    use winit::platform::windows::EventLoopBuilderExtWindows as _;
    const MK_CONTROL: usize = 0x0008;
    builder.with_msg_hook(move |message| {
        // SAFETY: winit hands the hook a pointer to the message it is about to deal with.
        let message = unsafe { &*message.cast::<MSG>() };
        if message.message == WM_MOUSEWHEEL {
            pinched.store(message.wParam & MK_CONTROL != 0, Ordering::Relaxed);
        }
        false
    });
}

#[cfg(all(unix, not(target_os = "macos")))]
fn is_wayland(event_loop: &EventLoop<Msg>) -> bool {
    use winit::platform::wayland::EventLoopExtWayland as _;
    event_loop.is_wayland()
}

#[cfg(any(windows, target_os = "macos"))]
fn is_wayland(_: &EventLoop<Msg>) -> bool {
    false
}

#[cfg(any(windows, target_os = "macos"))]
fn menu_events(post: &Post) {
    let post = post.clone();
    muda::MenuEvent::set_event_handler(Some(Arc::new(move |event: muda::MenuEvent| {
        if let Some(action) = super::menu::action(&event.id) {
            post(Event::Menu(action));
        }
    })));
}

#[cfg(windows)]
pub(super) fn menu(window: &Window) -> Option<muda::Menu> {
    let menu = super::menu::build().ok()?;
    let hwnd = hwnd(window)?;
    // SAFETY: the handle is the live window's, and the menu is kept as long as it.
    unsafe { menu.init_for_hwnd(hwnd) }.ok()?;
    Some(menu)
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<isize> {
    use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

#[cfg(windows)]
pub(super) fn show_menu(window: &Window, menu: Option<&muda::Menu>, show: bool) {
    let (Some(menu), Some(hwnd)) = (menu, hwnd(window)) else {
        return;
    };
    // SAFETY: the handle is the live window's, the one the menu was put on.
    let _ = unsafe {
        if show {
            menu.show_for_hwnd(hwnd)
        } else {
            menu.hide_for_hwnd(hwnd)
        }
    };
}

#[cfg(target_os = "macos")]
pub(super) fn menu(_: &Window) -> Option<muda::Menu> {
    let menu = super::menu::build().ok()?;
    menu.init_for_nsapp();
    Some(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faults_are_written_to_a_log_that_stays_small() {
        let dir = std::env::temp_dir().join(format!("infinigram-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join(LOG);
        note(&log, "one");
        note(&log, "two");
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("one") && text.contains("two"));
        note(&log, &"x".repeat(LOG_SIZE as usize));
        note(&log, "three");
        assert!(std::fs::metadata(&log).unwrap().len() < 200);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
