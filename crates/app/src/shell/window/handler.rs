//! What the app does with each thing winit tells it.

use super::shell::Turned;
use std::sync::Arc;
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

use super::msg::Message;
use super::shell::{Shell, Shot};
use super::{input, system};
use crate::shell::event::Event;
use crate::ui::ThemeChoice;

impl ApplicationHandler<Message> for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.open.is_none()
            && self.failed.is_none()
            && let Err(why) = self.create(event_loop)
        {
            self.fail(event_loop, why);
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

    fn user_event(&mut self, event_loop: &ActiveEventLoop, message: Message) {
        match message {
            Message::App(event) => match *event {
                Event::Menu(action) => self.menu_entry(event_loop, action),
                event => {
                    self.tell(event_loop, event);
                }
            },
            Message::Second => {
                while let Some(second) = self.single.as_ref().and_then(Single::next) {
                    self.tell(event_loop, Event::Second(second.files));
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = &self.open else {
            return;
        };
        let scale = open.window.scale_factor();
        match &event {
            WindowEvent::RedrawRequested => {
                self.draw(event_loop);
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let at = position.to_logical::<f64>(scale);
                self.at = Pt { x: at.x, y: at.y };
                self.moved.push(self.at);
            }
            &WindowEvent::MouseInput { state, button, .. } => {
                self.button(event_loop, state, input::button(button));
            }
            &WindowEvent::MouseWheel { delta, .. } => {
                if self.clicked.again() {
                    return;
                }
                let notch = input::notch(self.wheel_lines);
                let (dx, dy) = input::wheel(delta, scale, notch);
                let turned = if self.pinched.load(Ordering::Relaxed) {
                    Turned::Pinch
                } else {
                    Turned::Scroll
                };
                if self.turn(event_loop, dx, dy, turned) {
                    return;
                }
            }
            #[cfg(target_os = "macos")]
            &WindowEvent::PinchGesture { delta, .. } => {
                if self.turn(event_loop, 0.0, input::pinch(delta), Turned::Pinch) {
                    return;
                }
            }
            WindowEvent::Touch(touch) => {
                self.flush_moves(event_loop);
                let at = touch.location.to_logical::<f64>(scale);
                self.at = Pt { x: at.x, y: at.y };
                let pointer = Pointer {
                    // The mouse is 1.
                    id: touch.id.wrapping_add(2),
                    kind: PointerKind::Touch,
                    ..self.pointer(Button::Left)
                };
                let told = match touch.phase {
                    TouchPhase::Started => Event::PointerDown(pointer),
                    TouchPhase::Moved => Event::PointerMoved(pointer, vec![pointer.at]),
                    TouchPhase::Ended => Event::PointerUp(pointer),
                    TouchPhase::Cancelled => Event::PointerLost(pointer.id),
                };
                self.tell(event_loop, told);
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
                if self.key(event_loop, key) {
                    return;
                }
            }
            WindowEvent::Resized(physical) => {
                let size: LogicalSize<f64> = physical.to_logical(scale);
                if let (Some(gpu), Some(open)) = (&self.gpu, &mut self.open) {
                    open.screen.resize(gpu, physical.width, physical.height);
                }
                self.tell(
                    event_loop,
                    Event::Resized {
                        width: size.width,
                        height: size.height,
                    },
                );
            }
            WindowEvent::Focused(false) => {
                self.held = None;
                self.tell(event_loop, Event::Blur);
            }
            WindowEvent::Focused(true) => system::look(Arc::clone(&self.post)),
            &WindowEvent::ThemeChanged(theme) => {
                self.tell(event_loop, Event::SystemDark(theme == SystemTheme::Dark));
            }
            &WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    self.tell(event_loop, Event::Redraw);
                }
            }
            WindowEvent::CloseRequested => {
                self.tell(event_loop, Event::CloseRequested);
                return;
            }
            WindowEvent::DroppedFile(path) => self.dropped.push(path.clone()),
            _ => {}
        }
        let Some(open) = &mut self.open else {
            return;
        };
        if open.panels.on_window_event(&open.window, &event).repaint {
            let now = self.now();
            self.app.handle(Event::Redraw, now);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.flush_moves(event_loop);
        self.flush_drops(event_loop);
        let now = self.now();
        self.app.tick(now);
        self.wants(event_loop);

        let theme = self.app.facts().theme;
        if theme != self.theme {
            self.theme = theme;
            if let Some(open) = &self.open {
                // The title bar follows too.
                open.window.set_theme(match theme {
                    ThemeChoice::System => None,
                    ThemeChoice::Light => Some(SystemTheme::Light),
                    ThemeChoice::Dark => Some(SystemTheme::Dark),
                });
                if let Some(system) = open.window.theme().filter(|_| theme == ThemeChoice::System) {
                    self.tell(event_loop, Event::SystemDark(system == SystemTheme::Dark));
                }
            }
        }

        if self.shot.as_ref().is_some_and(|s| s.at <= now)
            && let Some(Shot { to, .. }) = self.shot.take()
        {
            self.picture(event_loop, &to);
        }
        if self.again.is_some_and(|t| t <= now) {
            self.again = None;
            self.app.handle(Event::Redraw, now);
        }
        let shown = self.open.as_ref().is_some_and(|w| w.visible) && !self.occluded;
        if let Some(open) = &self.open
            && shown
            && self.again.is_none()
            && self.app.needs_frame()
        {
            open.window.request_redraw();
        }
        let wake = [
            self.app.next_wake(),
            self.again,
            self.shot.as_ref().map(|s| s.at),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min);
        event_loop.set_control_flow(match wake {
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
