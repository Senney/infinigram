//! The panels without a window, for tests and pictures: events go in as a window would send them, what is on
//! screen is read from what screen readers are told, and frames are drawn on a device of their own.

use std::collections::HashMap;

use egui::accesskit::{Node as AccessNode, NodeId, Toggled};
use egui::{Context, Event, Modifiers, PointerButton, Pos2, Rect, TexturesDelta, pos2, vec2};
use infinigram_core::model::Diagram;
use infinigram_draw::Pt;
use infinigram_editor::{Button, Command, Editor, Effect, Key, Mods, Pointer, PointerKind, Theme};
use infinigram_gpu::{Image, Offscreen, TextRuler};

use super::{Ask, Claude, Facts, Ui};

/// Something on screen, as screen readers know it.
#[derive(Clone, Debug)]
pub struct Node {
    /// What it is.
    pub role: egui::accesskit::Role,
    /// Its name.
    pub name: String,
    /// What it holds, for fields and choices.
    pub value: String,
    /// Where it is, in points.
    pub rect: Rect,
    /// Pressed, ticked or selected, when it can be.
    pub on: Option<bool>,
    /// Open or closed, when it can be.
    pub expanded: Option<bool>,
    /// It cannot be used now.
    pub disabled: bool,
    /// It has the keyboard.
    pub focused: bool,
}

/// An editor with its panels, in a window that is nowhere.
pub struct Screen {
    /// The context the panels are drawn in.
    pub ctx: Context,
    /// The panels.
    pub ui: Ui,
    /// The diagram and the canvas.
    pub ed: Editor,
    /// What the window would tell the panels.
    pub facts: Facts,
    /// What the panels asked for, since this was last emptied.
    pub asks: Vec<Ask>,
    /// What the editor asked of the window, since this was last emptied.
    pub effects: Vec<Effect>,
    /// The time, in milliseconds.
    pub now: f64,
    /// How long the last [`Ui::show`] took, in milliseconds.
    pub show_ms: f64,
    /// The longest since this was last set to nought.
    pub slowest_ms: f64,
    size: (f32, f32),
    scale: f32,
    nodes: HashMap<NodeId, AccessNode>,
    order: Vec<NodeId>,
    focus: Option<NodeId>,
    textures: TexturesDelta,
    shapes: Vec<egui::epaint::ClippedShape>,
    wants_more: bool,
    pointer: Pos2,
    modifiers: Modifiers,
}

fn ms(now: f64) -> f64 {
    now / 1000.0
}

impl Screen {
    /// A window of `width` by `height` points showing `diagram`, with nothing selected.
    pub fn new(width: f32, height: f32, diagram: Diagram) -> Screen {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let ruler = TextRuler::new(|| {});
        let mut ed = Editor::new(
            Diagram::blank(),
            f64::from(width),
            f64::from(height),
            Box::new(ruler),
        );
        ed.set_reduced_motion(true);
        ed.open(diagram, false);
        let ui = Ui::new(&ctx);
        let facts = Facts {
            claude: Claude {
                command:
                    "claude mcp add --scope user infinigram -- \"/opt/Infinigram/infinigram\" --mcp"
                        .into(),
                allowed: false,
            },
            ..Facts::default()
        };
        let mut screen = Screen {
            ctx,
            ui,
            ed,
            facts,
            asks: Vec::new(),
            effects: Vec::new(),
            now: 1000.0,
            show_ms: 0.0,
            slowest_ms: 0.0,
            size: (width, height),
            scale: 1.0,
            nodes: HashMap::new(),
            order: Vec::new(),
            focus: None,
            textures: TexturesDelta::default(),
            shapes: Vec::new(),
            wants_more: false,
            pointer: pos2(-10.0, -10.0),
            modifiers: Modifiers::NONE,
        };
        screen.settle();
        screen.ed.run(Command::Fit);
        screen.settle();
        screen
    }

    /// The sample shop.
    pub fn sample(width: f32, height: f32) -> Screen {
        Screen::new(width, height, infinigram_desk::files::sample())
    }

    /// Pixels per point of what [`Screen::render`] draws.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.settle();
    }

    /// The size of the window, in points.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// One frame with these events, as the window does it.
    pub fn frame(&mut self, events: Vec<Event>) {
        self.now += 16.0;
        self.ed.tick(self.now);
        let screen_rect = Rect::from_min_size(Pos2::ZERO, vec2(self.size.0, self.size.1));
        let mut input = egui::RawInput {
            screen_rect: Some(screen_rect),
            time: Some(ms(self.now)),
            events,
            focused: true,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.scale);
        input
            .events
            .insert(0, Event::ModifiersChanged(self.modifiers));
        let mut free = None;
        let ctx = self.ctx.clone();
        let out = ctx.run_pass(input, |ctx| {
            let start = std::time::Instant::now();
            let shown = self.ui.show(ctx, &mut self.ed, &self.facts, self.now);
            self.show_ms = start.elapsed().as_secs_f64() * 1000.0;
            self.slowest_ms = self.slowest_ms.max(self.show_ms);
            self.asks.extend(shown.asks);
            free = shown.free;
        });
        if let Some(free) = free {
            self.ed.resize(free.x + free.w, free.y + free.h, free.x);
        }
        let mut effects_changed = false;
        for effect in self.ed.take_effects() {
            effects_changed |= effect != Effect::Redraw;
            if let Some(effect) = self.ui.take(effect)
                && effect != Effect::Redraw
            {
                self.effects.push(effect);
            }
        }
        if let Some(update) = out.platform_output.accesskit_update {
            self.focus = Some(update.focus);
            let root = update.tree.as_ref().map(|t| t.root);
            self.nodes = update.nodes.into_iter().collect();
            // The update lists nodes in no order; the tree has the order they were made in.
            self.order.clear();
            let mut left: Vec<NodeId> = root.into_iter().collect();
            while let Some(id) = left.pop() {
                self.order.push(id);
                if let Some(n) = self.nodes.get(&id) {
                    left.extend(n.children().iter().rev());
                }
            }
        }
        self.textures.append(out.textures_delta);
        self.shapes = out.shapes;
        let soon = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|v| v.repaint_delay.is_zero());
        self.wants_more = soon || effects_changed;
    }

    /// Frames until nothing more changes.
    pub fn settle(&mut self) {
        for _ in 0..12 {
            self.frame(Vec::new());
            if !self.wants_more {
                return;
            }
        }
    }

    /// Time passes.
    pub fn wait(&mut self, milliseconds: f64) {
        self.now += milliseconds;
        self.settle();
    }

    /// Everything on screen that has a name or holds something.
    pub fn nodes(&self) -> Vec<Node> {
        self.order
            .iter()
            .filter_map(|id| {
                let n = self.nodes.get(id)?;
                let name = n.label().map(str::to_owned);
                let value = n.value().map(str::to_owned);
                if name.is_none() && value.is_none() {
                    return None;
                }
                let rect = n.bounds().map_or(Rect::NOTHING, |b| {
                    Rect::from_min_max(
                        pos2(b.x0 as f32, b.y0 as f32),
                        pos2(b.x1 as f32, b.y1 as f32),
                    )
                });
                Some(Node {
                    role: n.role(),
                    name: name.clone().or_else(|| value.clone()).unwrap_or_default(),
                    value: value.unwrap_or_default(),
                    rect,
                    on: n
                        .toggled()
                        .map(|t| t == Toggled::True)
                        .or_else(|| n.is_selected()),
                    expanded: n.is_expanded(),
                    disabled: n.is_disabled(),
                    focused: self.focus == Some(*id),
                })
            })
            .collect()
    }

    /// The first thing with exactly this name, a control before anything else.
    pub fn find(&self, name: &str) -> Option<Node> {
        use egui::accesskit::Role;
        let mut named: Vec<Node> = self
            .nodes()
            .into_iter()
            .filter(|n| n.name == name)
            .collect();
        // A panel and the button that opens it share a name.
        named.sort_by_key(|n| {
            matches!(
                n.role,
                Role::Complementary | Role::Group | Role::Region | Role::Menu | Role::Dialog
            )
        });
        named.into_iter().next()
    }

    /// The first thing with this name.
    ///
    /// # Panics
    ///
    /// When there is none, naming what there is.
    pub fn get(&self, name: &str) -> Node {
        self.find(name).unwrap_or_else(|| {
            let all: Vec<String> = self.nodes().into_iter().map(|n| n.name).collect();
            panic!("nothing called {name:?} on screen; there is {all:?}")
        })
    }

    /// Whether something with this name is on screen.
    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// What has the keyboard, if the panels have it.
    pub fn focused(&self) -> Option<Node> {
        self.nodes()
            .into_iter()
            .find(|n| n.focused && !n.name.is_empty())
    }

    fn mods(&self) -> Mods {
        Mods {
            shift: self.modifiers.shift,
            alt: self.modifiers.alt,
            ctrl: self.modifiers.ctrl,
            meta: self.modifiers.mac_cmd,
        }
    }

    fn pointer_event(&mut self, at: Pos2, button: Button, down: Option<bool>) {
        let covered = self.ui.covers(&self.ctx, f64::from(at.x), f64::from(at.y));
        let p = Pointer {
            id: 1,
            kind: PointerKind::Mouse,
            at: Pt {
                x: f64::from(at.x),
                y: f64::from(at.y),
            },
            button,
            mods: self.mods(),
            time: self.now,
        };
        match down {
            Some(true) if !covered => self.ed.pointer_down(p),
            Some(false) => self.ed.pointer_up(p),
            None if !covered || self.ed.pressed() => self.ed.pointer_move(p, &[]),
            _ => {}
        }
    }

    /// Moves the pointer there.
    pub fn hover(&mut self, x: f32, y: f32) {
        self.pointer = pos2(x, y);
        self.pointer_event(self.pointer, Button::Left, None);
        self.frame(vec![Event::PointerMoved(self.pointer)]);
        self.settle();
    }

    fn button(&mut self, down: bool) {
        self.pointer_event(self.pointer, Button::Left, Some(down));
        self.frame(vec![Event::PointerButton {
            pos: self.pointer,
            button: PointerButton::Primary,
            pressed: down,
            modifiers: self.modifiers,
        }]);
    }

    /// Presses and lets go of the left button at a place, on the panels or the canvas.
    pub fn click_at(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.button(true);
        self.button(false);
        self.settle();
    }

    /// Clicks the thing with this name, in its middle.
    pub fn click(&mut self, name: &str) {
        let at = self.get(name).rect.center();
        self.click_at(at.x, at.y);
    }

    /// Two clicks in quick succession.
    pub fn double_click_at(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        for down in [true, false, true, false] {
            self.button(down);
        }
        self.settle();
    }

    /// Presses at one place and takes the pointer to another, keeping the button down.
    pub fn hold(&mut self, from: Pos2, to: Pos2) {
        self.hover(from.x, from.y);
        self.button(true);
        for i in 1..=4u8 {
            let at = from + (to - from) * (f32::from(i) / 4.0);
            self.pointer = at;
            self.pointer_event(at, Button::Left, None);
            self.frame(vec![Event::PointerMoved(at)]);
        }
    }

    /// Drags from one place to another and lets go.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.hold(from, to);
        self.button(false);
        self.settle();
    }

    /// The right button: the menu for what is there.
    pub fn right_click_at(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        let (fx, fy) = (f64::from(x), f64::from(y));
        if !self.ui.covers(&self.ctx, fx, fy) {
            self.ui.open_context_menu(&mut self.ed, fx, fy);
        }
        self.settle();
    }

    /// Turns the wheel at a place, `down` points further into the content.
    pub fn scroll_at(&mut self, x: f32, y: f32, down: f32) {
        self.hover(x, y);
        self.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -down),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: self.modifiers,
        }]);
        for _ in 0..30 {
            self.frame(Vec::new());
        }
    }

    /// Where the middle of the box called `name` is in the window.
    ///
    /// # Panics
    ///
    /// When there is no box of that name.
    pub fn place(&mut self, name: &str) -> Pos2 {
        let d = self.ed.diagram();
        let mut left = vec![d.root()];
        let mut found = None;
        while let Some(n) = left.pop() {
            if d[n].name == name {
                found = Some(n);
                break;
            }
            left.extend(d.kids(n));
        }
        let n = found.unwrap_or_else(|| panic!("no box called {name:?}"));
        let r = self.ed.view().rect(self.ed.diagram(), n);
        pos2((r.x + r.w / 2.0) as f32, (r.y + r.h / 2.0) as f32)
    }

    /// Selects the boxes with these names.
    pub fn select(&mut self, names: &[&str]) {
        let d = self.ed.diagram();
        let mut left = vec![d.root()];
        let mut found = Vec::new();
        while let Some(n) = left.pop() {
            if names.contains(&d[n].name.as_str()) {
                found.push(n);
            }
            left.extend(d.kids(n));
        }
        self.ed.select(&found, None);
        self.settle();
    }

    /// A key, sent where the window would send it: the panels or the canvas.
    pub fn key(&mut self, key: Key, mods: Mods) {
        self.modifiers = Modifiers {
            alt: mods.alt,
            ctrl: mods.ctrl,
            shift: mods.shift,
            mac_cmd: mods.meta,
            command: mods.ctrl || mods.meta,
        };
        let to_panels = if key == Key::Escape && self.ui.escape() {
            false
        } else if self.ui.takes_key(&self.ctx, key, mods) {
            true
        } else {
            self.ed.set_field_focus(self.ui.typing(&self.ctx));
            self.ed.set_dialog_open(self.ui.in_dialog());
            !self.ed.key(key, mods)
        };
        let mut events = Vec::new();
        if to_panels && let Some(k) = egui_key(key) {
            events.push(key_event(k, true, self.modifiers));
            events.push(key_event(k, false, self.modifiers));
        }
        self.frame(events);
        self.modifiers = Modifiers::NONE;
        self.settle();
    }

    /// The Tab key, backwards with `shift`. Only the panels use it.
    pub fn tab(&mut self, shift: bool) {
        let modifiers = Modifiers {
            shift,
            ..Modifiers::NONE
        };
        self.modifiers = modifiers;
        self.frame(vec![
            key_event(egui::Key::Tab, true, modifiers),
            key_event(egui::Key::Tab, false, modifiers),
        ]);
        self.modifiers = Modifiers::NONE;
        self.settle();
    }

    /// Text from the keyboard or an input method, into whatever field has the keyboard.
    pub fn type_text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
        self.settle();
    }

    /// Draws what is on screen.
    ///
    /// # Panics
    ///
    /// When the device fails.
    pub fn render(&mut self, painter: &mut Painter) -> Image {
        let theme = if self.facts.dark {
            Theme::Dark
        } else {
            Theme::Light
        };
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let ed = &mut self.ed;
        let canvas = painter
            .canvas
            .render(w, h, f64::from(self.scale), |c| ed.paint(c, theme))
            .expect("the canvas was not drawn");
        let primitives = self.ctx.tessellate(self.shapes.clone(), self.scale);
        let mut delta = std::mem::take(&mut self.textures);
        // Textures are kept by the renderer, so one painter is for one screen.
        let image = painter.over(canvas, &primitives, &delta, self.scale);
        delta.clear();
        image
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // `egui` wants to be told that pictures it never saw drawn are not missed.
        self.textures.clear();
    }
}

fn key_event(key: egui::Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

fn egui_key(key: Key) -> Option<egui::Key> {
    Some(match key {
        Key::Escape => egui::Key::Escape,
        Key::Enter => egui::Key::Enter,
        Key::Delete => egui::Key::Delete,
        Key::Backspace => egui::Key::Backspace,
        Key::F2 => egui::Key::F2,
        Key::Left => egui::Key::ArrowLeft,
        Key::Right => egui::Key::ArrowRight,
        Key::Up => egui::Key::ArrowUp,
        Key::Down => egui::Key::ArrowDown,
        Key::Char(' ') => egui::Key::Space,
        Key::Char(c) => egui::Key::from_name(&c.to_uppercase().to_string())?,
    })
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Draws a [`Screen`] into memory. Use one for each screen.
pub struct Painter {
    canvas: Offscreen,
    device: wgpu::Device,
    queue: wgpu::Queue,
    egui: egui_wgpu::Renderer,
}

impl Painter {
    /// Opens any adapter there is, a software one if need be. `None` when there is none.
    pub fn new() -> Option<Painter> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .or_else(|_| {
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    force_fallback_adapter: true,
                    ..Default::default()
                }))
            })
            .ok()?;
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("panels offscreen"),
            required_limits: limits,
            ..Default::default()
        }))
        .ok()?;
        let egui = egui_wgpu::Renderer::new(&device, FORMAT, Default::default());
        let name = adapter.get_info().name;
        Some(Painter {
            canvas: Offscreen::on(device.clone(), queue.clone(), name),
            device,
            queue,
            egui,
        })
    }

    /// The panels over a picture of the canvas.
    fn over(
        &mut self,
        ground: Image,
        primitives: &[egui::ClippedPrimitive],
        textures: &TexturesDelta,
        scale: f32,
    ) -> Image {
        let (w, h) = (ground.width, ground.height);
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            target.as_image_copy(),
            &ground.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            size,
        );
        for (id, images) in &textures.set {
            for image in images {
                self.egui
                    .update_texture(&self.device, &self.queue, *id, image);
            }
        }
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screen"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: scale,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let extra =
            self.egui
                .update_buffers(&self.device, &self.queue, &mut encoder, primitives, &screen);
        {
            let view = target.create_view(&Default::default());
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("screen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.egui
                .render(&mut pass.forget_lifetime(), primitives, &screen);
        }
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            size,
        );
        self.queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        for id in &textures.free {
            self.egui.free_texture(id);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the device was lost");
        rx.recv()
            .expect("no answer from the device")
            .expect("the picture could not be read");
        let data = buffer
            .get_mapped_range(..)
            .expect("the picture could not be read");
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for line in data.chunks_exact(row as usize) {
            rgba.extend_from_slice(&line[..(w * 4) as usize]);
        }
        Image {
            width: w,
            height: h,
            rgba,
        }
    }
}

/// Writes a picture as PNG.
///
/// # Errors
///
/// When the file cannot be written.
pub fn save_png(image: &Image, path: &std::path::Path) -> Result<(), String> {
    image::save_buffer(
        path,
        &image.rgba,
        image.width,
        image.height,
        image::ColorType::Rgba8,
    )
    .map_err(|e| e.to_string())
}
