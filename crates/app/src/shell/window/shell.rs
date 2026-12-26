//! The open window and what surrounds the app in it: the clipboard, the menu and the file dialogs.

use arboard::Clipboard;
use egui::{Key, Modifiers, OutputCommand, ViewportId};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread::JoinHandle;
use std::time::Instant;

use infinigram_core::kinds::Tone;
use infinigram_desk::single::Single;
use infinigram_draw::Pt;
use infinigram_editor::{Button, Pointer, PointerKind, Wheel};
use infinigram_gpu::Pace;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent};
use winit::event_loop::{ActiveEventLoop, OwnedDisplayHandle};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Theme as SystemTheme, Window};

use super::error::Error;
use super::graphics::{Drawn, Gpu, Screen};
use super::native::{Card, Native, Want};
use super::open_window::OpenWindow;
use super::trace::Trace;
use super::{input, start, system};
use crate::shell::app::{App, MIN_SIZE, Post, SIZE};
use crate::shell::event::{Event, MenuAction};
use crate::shell::host::Host as _;
use crate::ui::ThemeChoice;

/// What turned the view. A pinch zooms like the wheel with Ctrl held.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Turned {
    Scroll,
    Pinch,
}

/// A picture of the window that was asked for.
pub(super) struct Shot {
    /// When to write it.
    pub at: f64,
    pub to: PathBuf,
}

pub(super) struct Shell {
    pub(super) app: App<Native>,
    pub(super) single: Option<Single>,
    pub(super) post: Post,
    pub(super) trace: Trace,
    pub(super) clock: Instant,
    pub(super) display: OwnedDisplayHandle,
    /// The graphics being opened beside the start.
    pub(super) opening: Option<JoinHandle<Result<Gpu, Error>>>,
    /// The desktop's colours, asked for beside the start too, so that the first frame has them.
    pub(super) colours: Option<JoinHandle<Option<bool>>>,
    pub(super) gpu: Option<Gpu>,
    pub(super) open: Option<OpenWindow>,

    pub(super) keys: ModifiersState,
    /// The pointer, in points from the window's corner.
    pub(super) at: Pt,
    pub(super) held: Option<Button>,
    /// Places the pointer has passed since the app was last told.
    pub(super) moved: Vec<Pt>,
    pub(super) dropped: Vec<PathBuf>,
    pub(super) occluded: bool,
    /// Try the frame that could not be shown again then.
    pub(super) again: Option<f64>,
    pub(super) theme: ThemeChoice,
    pub(super) wheel_lines: f64,
    /// A wheel that is only two buttons to X11, as over some remote desktops.
    pub(super) clicked: input::Clicked,
    /// Windows says Ctrl with the wheel for a pinch on a trackpad, though no key is down.
    pub(super) pinched: Arc<AtomicBool>,
    pub(super) frames: u64,
    pub(super) failed: Option<Error>,
    /// The window is never shown.
    pub(super) hidden: bool,
    pub(super) shot: Option<Shot>,
}

fn card(gpu: &Gpu) -> Card {
    Card {
        device: gpu.device.clone(),
        queue: gpu.queue.clone(),
        name: gpu.name.clone(),
    }
}

impl Shell {
    pub(super) fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    /// Tells the app. True when the panels need not hear of it.
    pub(super) fn tell(&mut self, event_loop: &ActiveEventLoop, event: Event) -> bool {
        let now = self.now();
        let used = self.app.handle(event, now);
        self.wants(event_loop);
        used
    }

    pub(super) fn wants(&mut self, event_loop: &ActiveEventLoop) {
        for want in mem::take(&mut self.app.host().wants) {
            match want {
                Want::Quit => event_loop.exit(),
                Want::Close => {
                    if let Some(open) = &mut self.open {
                        open.window.set_visible(false);
                        open.visible = false;
                    }
                }
                Want::Show => {
                    if let Some(open) = &mut self.open
                        && !self.hidden
                    {
                        open.window.set_visible(true);
                        open.window.focus_window();
                        open.window.request_redraw();
                        open.visible = true;
                    }
                }
            }
        }
    }

    pub(super) fn create(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let mut size = LogicalSize::new(SIZE.0, SIZE.1);
        // No larger than the screen it opens on.
        if let Some(monitor) = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next())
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
            event_loop
                .create_window(start::platform(attributes))
                .map_err(Error::Window)?,
        );
        self.trace.mark("window made, hidden");

        let gpu = match self.opening.take().map(JoinHandle::join) {
            Some(Ok(gpu)) => gpu,
            _ => Err(Error::NotOpened),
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
        let surface = surface.ok_or(Error::Undrawable)?;
        let physical = window.inner_size();
        let screen = self.screen(&gpu, surface, physical)?;
        self.trace.mark("pipelines made");
        let scale = window.scale_factor();
        let panels = egui_winit::State::new(
            self.app.ctx().clone(),
            ViewportId::ROOT,
            &window,
            Some(scale as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d.min(2048) as usize),
        );
        let host = self.app.host();
        host.window = Some(Arc::clone(&window));
        host.gpu = Some(card(&gpu));
        self.gpu = Some(gpu);
        #[cfg(any(windows, target_os = "macos"))]
        let menu = start::menu(&window);
        self.open = Some(OpenWindow {
            window: Arc::clone(&window),
            screen,
            panels,
            visible: false,
            #[cfg(any(windows, target_os = "macos"))]
            menu,
        });
        let size: LogicalSize<f64> = window.inner_size().to_logical(scale);
        self.tell(
            event_loop,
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
            self.tell(event_loop, Event::SystemDark(dark));
        }
        // The first frame is drawn before the window is shown, so that it never shows empty.
        self.draw(event_loop);
        self.trace.mark("first frame drawn");
        if let Some(open) = &mut self.open
            && !self.hidden
        {
            open.window.set_visible(true);
            open.visible = true;
            open.window.request_redraw();
        }
        self.app.handle(Event::Redraw, 0.0);
        self.trace.mark("window shown");
        self.app.start_services();
        system::look(Arc::clone(&self.post));
        self.wheel_lines = system::wheel_lines();
        self.wants(event_loop);
        Ok(())
    }

    pub(super) fn screen(
        &self,
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        size: PhysicalSize<u32>,
    ) -> Result<Screen, Error> {
        let post = Arc::clone(&self.post);
        Screen::new(gpu, surface, (size.width, size.height), move || {
            post(Event::Redraw);
        })
    }

    /// The card went away: everything that lived on it is made again.
    pub(super) fn rebuild(&mut self) -> Result<(), Error> {
        let Some(open) = self.open.take() else {
            return Ok(());
        };
        let (gpu, surface) = Gpu::open(&self.display, Some(&open.window))?;
        let surface = surface.ok_or(Error::Undrawable)?;
        let screen = self.screen(&gpu, surface, open.window.inner_size())?;
        // The panels' pictures were on the card too.
        let ctx = self.app.ctx().clone();
        ctx.forget_all_images();
        self.app.host().gpu = Some(card(&gpu));
        self.gpu = Some(gpu);
        self.open = Some(OpenWindow { screen, ..open });
        Ok(())
    }

    pub(super) fn fail(&mut self, event_loop: &ActiveEventLoop, why: Error) {
        self.failed = Some(why);
        event_loop.exit();
    }

    /// Draws one frame into a picture instead of the window, and writes it to `to`.
    pub(super) fn picture(&mut self, event_loop: &ActiveEventLoop, to: &Path) {
        let now = self.now();
        let (Some(gpu), Some(open)) = (&self.gpu, &mut self.open) else {
            return;
        };
        // The panels may need a second pass to settle their sizes.
        let mut panels = Vec::new();
        let mut scale = 1.0;
        for _ in 0..2 {
            let input = open.panels.take_egui_input(&open.window);
            let mut out = self.app.frame(input, now);
            open.screen.textures(gpu, &out.textures_delta);
            open.screen.free(&out.textures_delta);
            out.textures_delta.clear();
            scale = out.pixels_per_point;
            panels = self.app.ctx().tessellate(out.shapes, scale);
        }
        let (w, h) = self.app.size();
        open.screen
            .canvas
            .begin(w, h, f64::from(scale), Pace::AtRest);
        self.app.paint(&mut open.screen.canvas);
        open.screen.canvas.finish();
        let ground = self.app.theme().tone(Tone::Bg);
        let ground = [ground.r, ground.g, ground.b].map(|c| f64::from(c) / 255.0);
        let written = open
            .screen
            .picture(gpu, &panels, scale, ground)
            .and_then(|p| p.save(to).map_err(Error::Save));
        if let Err(why) = written {
            eprintln!("The picture could not be written: {why}");
        }
        self.wants(event_loop);
    }

    pub(super) fn draw(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.as_ref().is_some_and(Gpu::is_lost)
            && let Err(why) = self.rebuild()
        {
            self.fail(event_loop, why);
            return;
        }
        let now = self.now();
        let (Some(gpu), Some(shown)) = (&self.gpu, &mut self.open) else {
            return;
        };
        let physical = shown.window.inner_size();
        if physical.width == 0 || physical.height == 0 {
            return;
        }
        shown.screen.resize(gpu, physical.width, physical.height);
        let input = shown.panels.take_egui_input(&shown.window);
        let mut out = self.app.frame(input, now);
        if let Some(cursor) = self.app.cursor() {
            out.platform_output.cursor_icon = input::cursor(cursor);
        }
        // Links go to the browser by the app's own way, which only opens the web.
        let mut links = Vec::new();
        out.platform_output.commands.retain(|c| match c {
            OutputCommand::OpenUrl(open) => {
                links.push(open.url.clone());
                false
            }
            _ => true,
        });
        shown
            .panels
            .handle_platform_output(&shown.window, out.platform_output);
        shown.screen.textures(gpu, &out.textures_delta);
        let panels = self.app.ctx().tessellate(out.shapes, out.pixels_per_point);
        let (w, h) = self.app.size();
        let moving = self.app.moving();
        shown.screen.canvas.begin(
            w,
            h,
            f64::from(out.pixels_per_point),
            if moving { Pace::Moving } else { Pace::AtRest },
        );
        self.app.paint(&mut shown.screen.canvas);
        shown.screen.canvas.finish();
        if self.frames == 0 {
            self.trace.mark("first frame recorded");
        }
        let ground = self.app.theme().tone(Tone::Bg);
        let ground = [ground.r, ground.g, ground.b].map(|c| f64::from(c) / 255.0);
        match shown
            .screen
            .draw(gpu, &shown.window, &panels, out.pixels_per_point, ground)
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
        shown.screen.free(&out.textures_delta);
        // egui insists on being told that they were dealt with.
        out.textures_delta.clear();
        for url in links {
            self.app.host().open_url(&url);
        }
        self.wants(event_loop);
    }

    pub(super) fn pointer(&self, button: Button) -> Pointer {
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
    pub(super) fn flush_moves(&mut self, event_loop: &ActiveEventLoop) {
        if self.moved.is_empty() {
            return;
        }
        let trail = mem::take(&mut self.moved);
        let pointer = self.pointer(self.held.unwrap_or(Button::Other));
        self.tell(event_loop, Event::PointerMoved(pointer, trail));
    }

    pub(super) fn flush_drops(&mut self, event_loop: &ActiveEventLoop) {
        if self.dropped.is_empty() {
            return;
        }
        let paths = mem::take(&mut self.dropped);
        let at = self
            .open
            .as_ref()
            .and_then(|w| system::pointer(&w.window))
            .unwrap_or(self.at);
        self.tell(event_loop, Event::Dropped { paths, at });
    }

    /// The mouse's buttons, and where a right-click menu is due: as the system's browsers do it.
    pub(super) fn button(
        &mut self,
        event_loop: &ActiveEventLoop,
        state: ElementState,
        button: Button,
    ) {
        self.flush_moves(event_loop);
        let pointer = self.pointer(button);
        if state.is_pressed() {
            self.held = Some(button);
            self.tell(event_loop, Event::PointerDown(pointer));
            let right = button == Button::Right && !cfg!(windows);
            let ctrl =
                cfg!(target_os = "macos") && button == Button::Left && self.keys.control_key();
            if right || ctrl {
                self.tell(event_loop, Event::ContextMenu(self.at));
            }
        } else {
            if self.held == Some(button) {
                self.held = None;
            }
            self.tell(event_loop, Event::PointerUp(pointer));
            if button == Button::Right && cfg!(windows) {
                self.tell(event_loop, Event::ContextMenu(self.at));
            }
        }
    }

    /// True when the panels are not to see the turn.
    pub(super) fn turn(
        &mut self,
        event_loop: &ActiveEventLoop,
        dx: f64,
        dy: f64,
        turned: Turned,
    ) -> bool {
        self.flush_moves(event_loop);
        let mods = input::mods(self.keys);
        let turn = Wheel {
            delta_mode: 0,
            delta_x: dx,
            delta_y: dy,
            ctrl: mods.ctrl || turned == Turned::Pinch,
            meta: mods.meta,
            shift: mods.shift,
        };
        self.tell(event_loop, Event::Wheel(turn, self.at))
    }

    pub(super) fn fullscreen(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        let full = open.window.fullscreen().is_none();
        open.window
            .set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
        // Windows shows the bar in the window, which full screen is to be without.
        #[cfg(windows)]
        start::show_menu(&open.window, open.menu.as_ref(), !full);
    }

    /// True when the panels are not to see the key.
    pub(super) fn key(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) -> bool {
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
                self.tell(event_loop, Event::QuitRequested);
                return true;
            }
        }
        let Some(key) = input::key(&event.logical_key) else {
            return false;
        };
        self.flush_moves(event_loop);
        if pressed {
            self.tell(event_loop, Event::KeyDown(key, mods))
        } else {
            self.tell(event_loop, Event::KeyUp(key));
            false
        }
    }

    /// An entry of the system's menu. One that belongs to a text field is handed on to it as its key.
    pub(super) fn menu_entry(&mut self, event_loop: &ActiveEventLoop, action: MenuAction) {
        if action == MenuAction::Fullscreen {
            self.fullscreen();
            return;
        }
        if self.tell(event_loop, Event::Menu(action)) {
            return;
        }
        let text = (action == MenuAction::Paste)
            .then(|| Clipboard::new().and_then(|mut c| c.get_text()).ok())
            .flatten();
        let Some(open) = &mut self.open else {
            return;
        };
        let events = &mut open.panels.egui_input_mut().events;
        let undo = |shift| {
            let modifiers = Modifiers {
                shift,
                mac_cmd: cfg!(target_os = "macos"),
                command: true,
                ctrl: !cfg!(target_os = "macos"),
                alt: false,
            };
            egui::Event::Key {
                key: Key::Z,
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
            MenuAction::Undo => events.push(undo(/* shift */ false)),
            MenuAction::Redo => events.push(undo(/* shift */ true)),
            _ => return,
        }
        self.app.handle(Event::Redraw, 0.0);
    }
}
