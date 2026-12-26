use std::sync::atomic::Ordering;
use std::time::Duration;

use infinigram_desk::single::Single;
use infinigram_draw::Pt;
use infinigram_editor::{Button, Pointer, PointerKind};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Theme as SystemTheme, WindowId};

use super::msg::Msg;
use super::shell::{Shell, Shot};
use super::{input, system};
use crate::shell::event::Event;
use crate::ui::ThemeChoice;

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
                if self.turn(el, 0.0, input::pinch(delta), /* pinch */ true) {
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

        if self.shot.as_ref().is_some_and(|s| s.at <= now)
            && let Some(Shot { to, .. }) = self.shot.take()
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
            self.shot.as_ref().map(|s| s.at),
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
