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
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent};
use winit::event_loop::{ActiveEventLoop, OwnedDisplayHandle};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};
use winit::window::{Fullscreen, Theme as SystemTheme, Window};

use super::error::Error;
use super::gfx::{Drawn, Gpu, Screen};
use super::native::{Card, Native, Want};
use super::trace::Trace;
use super::win::Win;
use super::{input, start, system};
use crate::shell::app::{App, MIN_SIZE, Post, SIZE};
use crate::shell::event::{Event, MenuAction};
use crate::shell::host::Host as _;
use crate::ui::ThemeChoice;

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
    pub(super) win: Option<Win>,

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
    pub(super) fn tell(&mut self, el: &ActiveEventLoop, event: Event) -> bool {
        let now = self.now();
        let used = self.app.handle(event, now);
        self.wants(el);
        used
    }

    pub(super) fn wants(&mut self, el: &ActiveEventLoop) {
        for want in mem::take(&mut self.app.host().wants) {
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

    pub(super) fn create(&mut self, el: &ActiveEventLoop) -> Result<(), Error> {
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
        host.window = Some(window.clone());
        host.gpu = Some(card(&gpu));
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

    pub(super) fn screen(
        &self,
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        size: PhysicalSize<u32>,
    ) -> Result<Screen, Error> {
        let post = self.post.clone();
        Screen::new(gpu, surface, (size.width, size.height), move || {
            post(Event::Redraw)
        })
    }

    /// The card went away: everything that lived on it is made again.
    pub(super) fn rebuild(&mut self) -> Result<(), Error> {
        let Some(win) = self.win.take() else {
            return Ok(());
        };
        let (gpu, surface) = Gpu::open(&self.display, Some(&win.window))?;
        let surface = surface.ok_or(Error::Undrawable)?;
        let screen = self.screen(&gpu, surface, win.window.inner_size())?;
        // The panels' pictures were on the card too.
        let ctx = self.app.ctx().clone();
        ctx.forget_all_images();
        self.app.host().gpu = Some(card(&gpu));
        self.gpu = Some(gpu);
        self.win = Some(Win { screen, ..win });
        Ok(())
    }

    pub(super) fn fail(&mut self, el: &ActiveEventLoop, why: Error) {
        self.failed = Some(why);
        el.exit();
    }

    /// Draws one frame into a picture instead of the window, and writes it to `to`.
    pub(super) fn picture(&mut self, el: &ActiveEventLoop, to: &Path) {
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
            .and_then(|p| p.save(to).map_err(Error::Save));
        if let Err(why) = written {
            eprintln!("The picture could not be written: {why}");
        }
        self.wants(el);
    }

    pub(super) fn draw(&mut self, el: &ActiveEventLoop) {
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
            OutputCommand::OpenUrl(open) => {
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
    pub(super) fn flush_moves(&mut self, el: &ActiveEventLoop) {
        if self.moved.is_empty() {
            return;
        }
        let trail = mem::take(&mut self.moved);
        let p = self.pointer(self.held.unwrap_or(Button::Other));
        self.tell(el, Event::PointerMoved(p, trail));
    }

    pub(super) fn flush_drops(&mut self, el: &ActiveEventLoop) {
        if self.dropped.is_empty() {
            return;
        }
        let paths = mem::take(&mut self.dropped);
        let at = self
            .win
            .as_ref()
            .and_then(|w| system::pointer(&w.window))
            .unwrap_or(self.at);
        self.tell(el, Event::Dropped { paths, at });
    }

    /// The mouse's buttons, and where a right-click menu is due: as the system's browsers do it.
    pub(super) fn button(&mut self, el: &ActiveEventLoop, state: ElementState, button: Button) {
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
    pub(super) fn turn(&mut self, el: &ActiveEventLoop, dx: f64, dy: f64, pinch: bool) -> bool {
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

    pub(super) fn fullscreen(&mut self) {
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
    pub(super) fn key(&mut self, el: &ActiveEventLoop, event: &KeyEvent) -> bool {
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
    pub(super) fn menu_entry(&mut self, el: &ActiveEventLoop, action: MenuAction) {
        if action == MenuAction::Fullscreen {
            self.fullscreen();
            return;
        }
        if self.tell(el, Event::Menu(action)) {
            return;
        }
        let text = (action == MenuAction::Paste)
            .then(|| Clipboard::new().and_then(|mut c| c.get_text()).ok())
            .flatten();
        let Some(win) = &mut self.win else {
            return;
        };
        let events = &mut win.panels.egui_input_mut().events;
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
            MenuAction::Undo => events.push(undo(false)),
            MenuAction::Redo => events.push(undo(true)),
            _ => return,
        }
        self.app.handle(Event::Redraw, 0.0);
    }
}
