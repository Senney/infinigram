//! The real window: winit's events become the app's [`Event`]s, and frames are drawn with `wgpu`, only when
//! something has changed.

mod crash_guard;
mod gfx;
mod input;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(windows, target_os = "macos"))]
mod menu;
mod native;
mod start;
mod system;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use infinigram_core::kinds::Tone;
use infinigram_desk::single::Single;
use infinigram_draw::Pt;
use infinigram_editor::{Button, Pointer, PointerKind, Wheel};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, OwnedDisplayHandle};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Theme as SystemTheme, Window, WindowId};

pub use start::run;

use self::gfx::{Drawn, Gpu, Screen};
use self::native::{Native, Want};
use super::app::{App, MIN_SIZE, Post, SIZE};
use super::event::{Event, MenuAction};
use super::host::Host as _;
use crate::ui::ThemeChoice;

/// How long after the start the picture that was asked for is taken, in milliseconds.
const SHOT_AFTER: f64 = 2000.0;

/// What other threads send to the event loop.
enum Msg {
    App(Box<Event>),
    /// The app was started again.
    Second,
}

/// Times and counts, printed when `INFINIGRAM_TRACE` is set, for measuring how fast the app starts and that it
/// is still while nothing moves.
#[derive(Clone, Copy)]
struct Trace(Option<Instant>);

impl Trace {
    fn mark(self, what: &str) {
        if let Some(started) = self.0 {
            eprintln!(
                "trace: {:8.1} ms {what}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}

/// The window and what draws in it.
struct Win {
    window: Arc<Window>,
    screen: Screen,
    panels: egui_winit::State,
    visible: bool,
    /// The system's menu bar, which lives as long as the window.
    #[cfg(any(windows, target_os = "macos"))]
    #[cfg_attr(target_os = "macos", expect(dead_code, reason = "only kept"))]
    menu: Option<muda::Menu>,
}

struct Shell {
    app: App<Native>,
    single: Option<Single>,
    post: Post,
    trace: Trace,
    clock: Instant,
    display: OwnedDisplayHandle,
    /// The graphics being opened beside the start.
    opening: Option<JoinHandle<Result<Gpu, String>>>,
    /// The desktop's colours, asked for beside the start too, so that the first frame has them.
    colours: Option<JoinHandle<Option<bool>>>,
    gpu: Option<Gpu>,
    win: Option<Win>,

    keys: ModifiersState,
    /// The pointer, in points from the window's corner.
    at: Pt,
    held: Option<Button>,
    /// Places the pointer has passed since the app was last told.
    moved: Vec<Pt>,
    dropped: Vec<PathBuf>,
    occluded: bool,
    /// Try the frame that could not be shown again then.
    again: Option<f64>,
    theme: ThemeChoice,
    wheel_lines: f64,
    /// A wheel that is only two buttons to X11, as over some remote desktops.
    clicked: input::Clicked,
    /// Windows says Ctrl with the wheel for a pinch on a trackpad, though no key is down.
    pinched: Arc<AtomicBool>,
    frames: u64,
    failed: Option<String>,
    /// The window is never shown.
    hidden: bool,
    /// When to write a picture of the window, and where.
    shot: Option<(f64, PathBuf)>,
}

impl Shell {
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    /// Tells the app. True when the panels need not hear of it.
    fn tell(&mut self, el: &ActiveEventLoop, event: Event) -> bool {
        let now = self.now();
        let used = self.app.handle(event, now);
        self.wants(el);
        used
    }

    fn wants(&mut self, el: &ActiveEventLoop) {
        for want in std::mem::take(&mut self.app.host().wants) {
            match want {
                Want::Quit => el.exit(),
                Want::Close => {
                    if let Some(win) = &mut self.win {
                        win.window.set_visible(false);
                        win.visible = false;
                    }
                }
                Want::Show => {
                    if let Some(win) = &mut self.win
                        && !self.hidden
                    {
                        win.window.set_visible(true);
                        win.window.focus_window();
                        win.window.request_redraw();
                        win.visible = true;
                    }
                }
            }
        }
    }

    fn create(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let mut size = LogicalSize::new(SIZE.0, SIZE.1);
        // No larger than the screen it opens on.
        if let Some(monitor) = el
            .primary_monitor()
            .or_else(|| el.available_monitors().next())
        {
            let screen: LogicalSize<f64> = monitor.size().to_logical(monitor.scale_factor());
            if screen.width >= MIN_SIZE.0 && screen.height >= MIN_SIZE.1 {
                size =
                    LogicalSize::new(size.width.min(screen.width), size.height.min(screen.height));
            }
        }
        let title = self.app.host().title.clone();
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1))
            .with_visible(false);
        let window = Arc::new(
            el.create_window(start::platform(attributes))
                .map_err(|e| e.to_string())?,
        );
        self.trace.mark("window made, hidden");

        let gpu = match self.opening.take().map(JoinHandle::join) {
            Some(Ok(gpu)) => gpu,
            _ => Err("the graphics could not be opened".to_owned()),
        };
        self.trace.mark("graphics ready");
        // The adapter was chosen before there was a window to show in: ask again if it cannot.
        let (gpu, surface) = match gpu {
            Ok(gpu) => match gpu.surface(&window) {
                Some(surface) => (gpu, Some(surface)),
                None => Gpu::open(&self.display, Some(&window))?,
            },
            Err(_) => Gpu::open(&self.display, Some(&window))?,
        };
        let surface = surface.ok_or("the window cannot be drawn in")?;
        let physical = window.inner_size();
        let screen = self.screen(&gpu, surface, physical)?;
        self.trace.mark("pipelines made");
        let scale = window.scale_factor();
        let panels = egui_winit::State::new(
            self.app.ctx().clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(scale as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d.min(2048) as usize),
        );
        let host = self.app.host();
        host.window = Some(window.clone());
        host.gpu = Some((gpu.device.clone(), gpu.queue.clone(), gpu.name.clone()));
        self.gpu = Some(gpu);
        #[cfg(any(windows, target_os = "macos"))]
        let menu = start::menu(&window);
        self.win = Some(Win {
            window: window.clone(),
            screen,
            panels,
            visible: false,
            #[cfg(any(windows, target_os = "macos"))]
            menu,
        });
        let size: LogicalSize<f64> = window.inner_size().to_logical(scale);
        self.tell(
            el,
            Event::Resized {
                width: size.width,
                height: size.height,
            },
        );
        let dark = window
            .theme()
            .map(|t| t == SystemTheme::Dark)
            .or_else(|| self.colours.take().and_then(|asked| asked.join().ok()?));
        if let Some(dark) = dark {
            self.tell(el, Event::SystemDark(dark));
        }
        // The first frame is drawn before the window is shown, so that it never shows empty.
        self.draw(el);
        self.trace.mark("first frame drawn");
        if let Some(win) = &mut self.win
            && !self.hidden
        {
            win.window.set_visible(true);
            win.visible = true;
            win.window.request_redraw();
        }
        self.app.handle(Event::Redraw, 0.0);
        self.trace.mark("window shown");
        self.app.start_services();
        system::look(self.post.clone());
        self.wheel_lines = system::wheel_lines();
        self.wants(el);
        Ok(())
    }

    fn screen(
        &self,
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        size: PhysicalSize<u32>,
    ) -> Result<Screen, String> {
        let post = self.post.clone();
        Screen::new(gpu, surface, (size.width, size.height), move || {
            post(Event::Redraw)
        })
    }

    /// The card went away: everything that lived on it is made again.
    fn rebuild(&mut self) -> Result<(), String> {
        let Some(win) = self.win.take() else {
            return Ok(());
        };
        let (gpu, surface) = Gpu::open(&self.display, Some(&win.window))?;
        let surface = surface.ok_or("the window cannot be drawn in")?;
        let screen = self.screen(&gpu, surface, win.window.inner_size())?;
        // The panels' pictures were on the card too.
        let ctx = self.app.ctx().clone();
        ctx.forget_all_images();
        self.app.host().gpu = Some((gpu.device.clone(), gpu.queue.clone(), gpu.name.clone()));
        self.gpu = Some(gpu);
        self.win = Some(Win { screen, ..win });
        Ok(())
    }

    fn fail(&mut self, el: &ActiveEventLoop, why: String) {
        self.failed = Some(why);
        el.exit();
    }

    /// Draws one frame into a picture instead of the window, and writes it to `to`.
    fn picture(&mut self, el: &ActiveEventLoop, to: &std::path::Path) {
        let now = self.now();
        let (Some(gpu), Some(win)) = (&self.gpu, &mut self.win) else {
            return;
        };
        // The panels may need a second pass to settle their sizes.
        let mut panels = Vec::new();
        let mut scale = 1.0;
        for _ in 0..2 {
            let input = win.panels.take_egui_input(&win.window);
            let mut out = self.app.frame(input, now);
            win.screen.textures(gpu, &out.textures_delta);
            win.screen.free(&out.textures_delta);
            out.textures_delta.clear();
            scale = out.pixels_per_point;
            panels = self.app.ctx().tessellate(out.shapes, scale);
        }
        let (w, h) = self.app.size();
        win.screen.canvas.begin(w, h, f64::from(scale), false);
        self.app.paint(&mut win.screen.canvas);
        win.screen.canvas.finish();
        let ground = self.app.theme().tone(Tone::Bg);
        let ground = [ground.0, ground.1, ground.2].map(|c| f64::from(c) / 255.0);
        let written = win
            .screen
            .picture(gpu, &panels, scale, ground)
            .and_then(|p| p.save(to).map_err(|e| e.to_string()));
        if let Err(why) = written {
            eprintln!("The picture could not be written: {why}");
        }
        self.wants(el);
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        if self.gpu.as_ref().is_some_and(Gpu::is_lost)
            && let Err(why) = self.rebuild()
        {
            self.fail(el, why);
            return;
        }
        let now = self.now();
        let (Some(gpu), Some(win)) = (&self.gpu, &mut self.win) else {
            return;
        };
        let physical = win.window.inner_size();
        if physical.width == 0 || physical.height == 0 {
            return;
        }
        win.screen.resize(gpu, physical.width, physical.height);
        let input = win.panels.take_egui_input(&win.window);
        let mut out = self.app.frame(input, now);
        if let Some(cursor) = self.app.cursor() {
            out.platform_output.cursor_icon = input::cursor(cursor);
        }
        // Links go to the browser by the app's own way, which only opens the web.
        let mut links = Vec::new();
        out.platform_output.commands.retain(|c| match c {
            egui::OutputCommand::OpenUrl(open) => {
                links.push(open.url.clone());
                false
            }
            _ => true,
        });
        win.panels
            .handle_platform_output(&win.window, out.platform_output);
        win.screen.textures(gpu, &out.textures_delta);
        let panels = self.app.ctx().tessellate(out.shapes, out.pixels_per_point);
        let (w, h) = self.app.size();
        let moving = self.app.moving();
        win.screen
            .canvas
            .begin(w, h, f64::from(out.pixels_per_point), moving);
        self.app.paint(&mut win.screen.canvas);
        win.screen.canvas.finish();
        if self.frames == 0 {
            self.trace.mark("first frame recorded");
        }
        let ground = self.app.theme().tone(Tone::Bg);
        let ground = [ground.0, ground.1, ground.2].map(|c| f64::from(c) / 255.0);
        match win
            .screen
            .draw(gpu, &win.window, &panels, out.pixels_per_point, ground)
        {
            Drawn::Shown => {
                self.frames += 1;
                self.again = None;
                if self.trace.0.is_some() {
                    self.trace.mark(&format!("frame {}", self.frames));
                }
            }
            Drawn::Skipped => self.again = Some(now + 100.0),
            Drawn::Again => {
                self.app.handle(Event::Redraw, now);
            }
        }
        win.screen.free(&out.textures_delta);
        // egui insists on being told that they were dealt with.
        out.textures_delta.clear();
        for url in links {
            self.app.host().open_url(&url);
        }
        self.wants(el);
    }

    fn pointer(&self, button: Button) -> Pointer {
        Pointer {
            id: 1,
            kind: PointerKind::Mouse,
            at: self.at,
            button,
            mods: input::mods(self.keys),
            time: self.now(),
        }
    }

    /// Tells the app of the moves since last time, as one.
    fn flush_moves(&mut self, el: &ActiveEventLoop) {
        if self.moved.is_empty() {
            return;
        }
        let trail = std::mem::take(&mut self.moved);
        let p = self.pointer(self.held.unwrap_or(Button::Other));
        self.tell(el, Event::PointerMoved(p, trail));
    }

    fn flush_drops(&mut self, el: &ActiveEventLoop) {
        if self.dropped.is_empty() {
            return;
        }
        let paths = std::mem::take(&mut self.dropped);
        let at = self
            .win
            .as_ref()
            .and_then(|w| system::pointer(&w.window))
            .unwrap_or(self.at);
        self.tell(el, Event::Dropped { paths, at });
    }

    /// The mouse's buttons, and where a right-click menu is due: as the system's browsers do it.
    fn button(&mut self, el: &ActiveEventLoop, state: ElementState, button: Button) {
        self.flush_moves(el);
        let p = self.pointer(button);
        if state.is_pressed() {
            self.held = Some(button);
            self.tell(el, Event::PointerDown(p));
            let right = button == Button::Right && !cfg!(windows);
            let ctrl =
                cfg!(target_os = "macos") && button == Button::Left && self.keys.control_key();
            if right || ctrl {
                self.tell(el, Event::ContextMenu(self.at));
            }
        } else {
            if self.held == Some(button) {
                self.held = None;
            }
            self.tell(el, Event::PointerUp(p));
            if button == Button::Right && cfg!(windows) {
                self.tell(el, Event::ContextMenu(self.at));
            }
        }
    }

    /// True when the panels are not to see the turn.
    fn turn(&mut self, el: &ActiveEventLoop, dx: f64, dy: f64, pinch: bool) -> bool {
        self.flush_moves(el);
        let mods = input::mods(self.keys);
        let turn = Wheel {
            delta_mode: 0,
            delta_x: dx,
            delta_y: dy,
            ctrl: mods.ctrl || pinch,
            meta: mods.meta,
            shift: mods.shift,
        };
        self.tell(el, Event::Wheel(turn, self.at))
    }

    fn fullscreen(&mut self) {
        let Some(win) = &self.win else {
            return;
        };
        let full = win.window.fullscreen().is_none();
        win.window
            .set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
        // Windows shows the bar in the window, which full screen is to be without.
        #[cfg(windows)]
        start::show_menu(&win.window, win.menu.as_ref(), !full);
    }

    /// True when the panels are not to see the key.
    fn key(&mut self, el: &ActiveEventLoop, event: &KeyEvent) -> bool {
        let pressed = event.state.is_pressed();
        let mods = input::mods(self.keys);
        if pressed && !event.repeat {
            let logical = event.logical_key.as_ref();
            // A Mac's menu has these.
            if !cfg!(target_os = "macos") && logical == Logical::Named(NamedKey::F11) {
                self.fullscreen();
                return true;
            }
            if cfg!(all(unix, not(target_os = "macos")))
                && mods.ctrl
                && matches!(logical, Logical::Character("q" | "Q"))
            {
                self.tell(el, Event::QuitRequested);
                return true;
            }
        }
        let Some(key) = input::key(&event.logical_key) else {
            return false;
        };
        self.flush_moves(el);
        if pressed {
            self.tell(el, Event::KeyDown(key, mods))
        } else {
            self.tell(el, Event::KeyUp(key));
            false
        }
    }

    /// An entry of the system's menu. One that belongs to a text field is handed on to it as its key.
    fn menu_entry(&mut self, el: &ActiveEventLoop, action: MenuAction) {
        if action == MenuAction::Fullscreen {
            self.fullscreen();
            return;
        }
        if self.tell(el, Event::Menu(action)) {
            return;
        }
        let text = (action == MenuAction::Paste)
            .then(|| {
                arboard::Clipboard::new()
                    .and_then(|mut c| c.get_text())
                    .ok()
            })
            .flatten();
        let Some(win) = &mut self.win else {
            return;
        };
        let events = &mut win.panels.egui_input_mut().events;
        let undo = |shift| {
            let modifiers = egui::Modifiers {
                shift,
                mac_cmd: cfg!(target_os = "macos"),
                command: true,
                ctrl: !cfg!(target_os = "macos"),
                alt: false,
            };
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }
        };
        match action {
            MenuAction::Cut => events.push(egui::Event::Cut),
            MenuAction::Copy => events.push(egui::Event::Copy),
            MenuAction::Paste => events.extend(text.map(egui::Event::Paste)),
            MenuAction::Undo => events.push(undo(false)),
            MenuAction::Redo => events.push(undo(true)),
            _ => return,
        }
        self.app.handle(Event::Redraw, 0.0);
    }
}

impl ApplicationHandler<Msg> for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_none()
            && self.failed.is_none()
            && let Err(why) = self.create(el)
        {
            self.fail(el, why);
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        // Only X11's word: elsewhere these numbers are other buttons.
        if cfg!(all(unix, not(target_os = "macos")))
            && let DeviceEvent::Button { button, state } = event
        {
            self.clicked.button(button, state.is_pressed());
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, msg: Msg) {
        match msg {
            Msg::App(event) => match *event {
                Event::Menu(action) => self.menu_entry(el, action),
                event => {
                    self.tell(el, event);
                }
            },
            Msg::Second => {
                while let Some(second) = self.single.as_ref().and_then(Single::next) {
                    self.tell(el, Event::Second(second.files));
                }
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(win) = &self.win else {
            return;
        };
        let scale = win.window.scale_factor();
        match &event {
            WindowEvent::RedrawRequested => {
                self.draw(el);
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let at = position.to_logical::<f64>(scale);
                self.at = Pt { x: at.x, y: at.y };
                self.moved.push(self.at);
            }
            &WindowEvent::MouseInput { state, button, .. } => {
                self.button(el, state, input::button(button));
            }
            &WindowEvent::MouseWheel { delta, .. } => {
                if self.clicked.again() {
                    return;
                }
                let notch = input::notch(self.wheel_lines);
                let (dx, dy) = input::wheel(delta, scale, notch);
                let pinch = self.pinched.load(Ordering::Relaxed);
                if self.turn(el, dx, dy, pinch) {
                    return;
                }
            }
            #[cfg(target_os = "macos")]
            &WindowEvent::PinchGesture { delta, .. } => {
                if self.turn(el, 0.0, input::pinch(delta), true) {
                    return;
                }
            }
            WindowEvent::Touch(touch) => {
                self.flush_moves(el);
                let at = touch.location.to_logical::<f64>(scale);
                self.at = Pt { x: at.x, y: at.y };
                let p = Pointer {
                    // The mouse is 1.
                    id: touch.id.wrapping_add(2),
                    kind: PointerKind::Touch,
                    ..self.pointer(Button::Left)
                };
                let told = match touch.phase {
                    TouchPhase::Started => Event::PointerDown(p),
                    TouchPhase::Moved => Event::PointerMoved(p, vec![p.at]),
                    TouchPhase::Ended => Event::PointerUp(p),
                    TouchPhase::Cancelled => Event::PointerLost(p.id),
                };
                self.tell(el, told);
            }
            WindowEvent::ModifiersChanged(mods) => self.keys = mods.state(),
            WindowEvent::KeyboardInput {
                event: key,
                is_synthetic,
                ..
            } => {
                // X11 makes presses up when the window gets the keyboard.
                if *is_synthetic && key.state.is_pressed() {
                    return;
                }
                if self.key(el, key) {
                    return;
                }
            }
            WindowEvent::Resized(physical) => {
                let size: LogicalSize<f64> = physical.to_logical(scale);
                if let (Some(gpu), Some(win)) = (&self.gpu, &mut self.win) {
                    win.screen.resize(gpu, physical.width, physical.height);
                }
                self.tell(
                    el,
                    Event::Resized {
                        width: size.width,
                        height: size.height,
                    },
                );
            }
            WindowEvent::Focused(false) => {
                self.held = None;
                self.tell(el, Event::Blur);
            }
            WindowEvent::Focused(true) => system::look(self.post.clone()),
            &WindowEvent::ThemeChanged(theme) => {
                self.tell(el, Event::SystemDark(theme == SystemTheme::Dark));
            }
            &WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    self.tell(el, Event::Redraw);
                }
            }
            WindowEvent::CloseRequested => {
                self.tell(el, Event::CloseRequested);
                return;
            }
            WindowEvent::DroppedFile(path) => self.dropped.push(path.clone()),
            _ => {}
        }
        let Some(win) = &mut self.win else {
            return;
        };
        if win.panels.on_window_event(&win.window, &event).repaint {
            let now = self.now();
            self.app.handle(Event::Redraw, now);
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.flush_moves(el);
        self.flush_drops(el);
        let now = self.now();
        self.app.tick(now);
        self.wants(el);

        let theme = self.app.facts().theme;
        if theme != self.theme {
            self.theme = theme;
            if let Some(win) = &self.win {
                // The title bar follows too.
                win.window.set_theme(match theme {
                    ThemeChoice::System => None,
                    ThemeChoice::Light => Some(SystemTheme::Light),
                    ThemeChoice::Dark => Some(SystemTheme::Dark),
                });
                if let Some(system) = win.window.theme().filter(|_| theme == ThemeChoice::System) {
                    self.tell(el, Event::SystemDark(system == SystemTheme::Dark));
                }
            }
        }

        if self.shot.as_ref().is_some_and(|s| s.0 <= now)
            && let Some((_, to)) = self.shot.take()
        {
            self.picture(el, &to);
        }
        if self.again.is_some_and(|t| t <= now) {
            self.again = None;
            self.app.handle(Event::Redraw, now);
        }
        let shown = self.win.as_ref().is_some_and(|w| w.visible) && !self.occluded;
        if let Some(win) = &self.win
            && shown
            && self.again.is_none()
            && self.app.needs_frame()
        {
            win.window.request_redraw();
        }
        let wake = [
            self.app.next_wake(),
            self.again,
            self.shot.as_ref().map(|s| s.0),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min);
        el.set_control_flow(match wake {
            Some(at) => {
                // Never at once: what is overdue and cannot be done yet must not spin the loop.
                let soonest = if shown { 4.0 } else { 250.0 };
                let at = at.max(now + soonest);
                ControlFlow::WaitUntil(self.clock + Duration::from_secs_f64(at / 1000.0))
            }
            None => ControlFlow::Wait,
        });
    }
}
