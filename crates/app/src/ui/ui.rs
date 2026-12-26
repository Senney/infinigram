//! The panels' state, and one frame of them.

use egui::{Context, Event, Key, Order, Theme, pos2, vec2};
use infinigram_draw::{Pt, Rect};
use kit::{Added, BODY};
use std::mem;

use egui::accesskit::Role;
use infinigram_editor::{Command, Editor, Effect, Key as EditorKey, Mods, Panel};

use super::dialogs::{self, Dialog};
use super::kit::{self, Control, Kit, Palette};
use super::{
    Facts, Shown, bar, canvas_text, icons, menus, outline, props, review, shapes, symbols,
};

/// The panel on the left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Side {
    Shapes,
    Outline,
}

/// The menu, the find box and the right-click menu: one at a time.
#[derive(Debug)]
pub(super) enum Popup {
    Menu,
    Find(menus::Find),
    Context(menus::Menu),
}

/// A short notice on screen.
#[derive(Debug)]
pub(super) struct Toast {
    text: String,
    /// No time yet for one that came between frames.
    until: Option<f64>,
}

/// The panels and what is open in them.
pub struct Ui {
    pub(super) ctx: Context,
    pub(super) kit: Kit,
    /// The colours the style of `ctx` was last set for.
    pub(super) dark: Option<bool>,
    pub(super) fonts: Vec<Added>,
    pub(super) missing: symbols::Missing,
    pub(super) started: bool,
    pub(super) side: Option<Side>,
    /// The library was left, so no icon is being picked any more.
    pub(super) left_shapes: bool,
    pub(super) popup: Option<Popup>,
    pub(super) dialogs: dialogs::Dialogs,
    pub(super) shapes: shapes::State,
    pub(super) outline: outline::State,
    pub(super) props: props::State,
    pub(super) review: review::State,
    pub(super) field: canvas_text::State,
    pub(super) toast: Option<Toast>,
    /// The key of the notice about updates that was closed.
    pub(super) dismissed: String,
    /// Give the keyboard back to the canvas.
    pub(super) surrender: bool,
}

/// The name screen readers give the canvas.
const CANVAS: &str = "Zoomable system diagram. Scroll to zoom, drag to pan, double-click a box to fly into it. \
                      Use Find or the Outline to jump to any item by name.";

impl Ui {
    /// Sets the fonts and sizes of `ctx`. The bar and the canvas are there from the first frame.
    #[must_use]
    pub fn new(ctx: &Context) -> Self {
        let missing = symbols::Missing::default();
        ctx.set_fonts(kit::fonts(&[]));
        symbols::install(ctx, &missing);
        kit::style(ctx, Palette::new(/* dark */ false));
        Self {
            ctx: ctx.clone(),
            kit: Kit::new(icons::Icons::new(ctx)),
            dark: None,
            fonts: Vec::new(),
            missing,
            started: false,
            side: None,
            left_shapes: false,
            popup: None,
            dialogs: dialogs::Dialogs::default(),
            shapes: shapes::State::default(),
            outline: outline::State::default(),
            props: props::State::default(),
            review: review::State::default(),
            field: canvas_text::State::default(),
            toast: None,
            dismissed: String::new(),
            surrender: false,
        }
    }

    /// Draws one frame of the panels over the canvas, and passes on what was done in them. `now` is in milliseconds.
    ///
    /// Call it inside a pass of `ctx`, such as from `Context::run_ui`.
    pub fn show(&mut self, ctx: &Context, editor: &mut Editor, facts: &Facts, now: f64) -> Shown {
        let screen = ctx.content_rect();
        if self.dark != Some(facts.dark) {
            self.dark = Some(facts.dark);
            self.kit.palette = Palette::new(facts.dark);
            kit::style(ctx, self.kit.palette);
            ctx.set_theme(if facts.dark {
                Theme::Dark
            } else {
                Theme::Light
            });
        }
        self.kit.begin(now);
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    Event::PointerButton { pressed: true, .. } | Event::Touch { .. } => {
                        self.kit.keyboard = false;
                    }
                    Event::Key {
                        pressed: true,
                        key:
                            Key::Tab
                            | Key::Enter
                            | Key::Escape
                            | Key::Space
                            | Key::ArrowUp
                            | Key::ArrowDown
                            | Key::ArrowLeft
                            | Key::ArrowRight,
                        ..
                    } => {
                        self.kit.keyboard = true;
                    }
                    _ => {}
                }
            }
        });
        editor.set_mac(facts.mac);
        if !self.started {
            self.started = true;
            if screen.width() > 1100.0 {
                self.side = Some(Side::Shapes);
            }
        }
        if mem::take(&mut self.left_shapes) {
            editor.close_library();
        }
        if mem::take(&mut self.surrender) {
            surrender(ctx);
        }
        if let Some(Toast {
            until: until @ None,
            ..
        }) = &mut self.toast
        {
            *until = Some(now + TOAST);
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| toast.until.is_some_and(|t| now >= t))
        {
            self.toast = None;
        }
        self.kit.modal = !self.dialogs.is_empty();

        // In the order that Tab goes through them, which is that of the page today. What overlaps is put on a
        // higher layer, so the order says nothing about what is in front.
        let base = kit::layer(ctx, Order::Middle, "base");
        let over = kit::layer(ctx, Order::Foreground, "over");
        kit::describe(&base, screen, "canvas", Role::Canvas, CANVAS);
        self.kit.covered.clear();
        bar::header(self, &base, editor, facts);
        menus::menu(self, &over, editor, facts);
        menus::find(self, &over, editor);
        match self.side {
            Some(Side::Shapes) => shapes::show(self, &base, editor),
            Some(Side::Outline) => outline::show(self, &base, editor),
            None => {}
        }
        props::show(self, &base, editor);
        review::show(self, &over, editor);
        bar::footer(self, &base, editor);
        menus::context(self, &over, editor);
        canvas_text::show(self, &over, editor);
        self.draw_toast(&over, editor);
        dialogs::show(self, ctx, editor, facts);
        shapes::ghost(self, ctx, editor);
        self.kit.end(ctx);

        editor.set_dialog_open(!self.dialogs.is_empty());
        editor.set_field_focus(self.typing_in_panel(ctx));
        let x = if self.side.is_some() && screen.width() > 900.0 {
            276.0
        } else {
            0.0
        };
        Shown {
            asks: mem::take(&mut self.kit.asks),
            free: Some(Rect {
                x,
                y: 0.0,
                w: f64::from(screen.width()) - x,
                h: f64::from(screen.height()),
            }),
        }
    }

    fn draw_toast(&mut self, ui: &egui::Ui, editor: &Editor) {
        let Some(Toast { text, .. }) = &self.toast else {
            return;
        };
        let screen = ui.ctx().content_rect();
        let palette = self.kit.palette;
        // As wide as its words, up to the half of the window that is right of the middle.
        let most = (screen.width() * 0.5).min(screen.width() * 0.9) - 32.0;
        let galley = kit::galley(ui, text, BODY, palette.bg, most.max(40.0));
        let size = galley.size() + vec2(32.0, 20.0);
        let x = screen.center().x - size.x / 2.0;
        let y = if editor.review_bar().is_some() {
            70.0
        } else {
            screen.bottom() - 84.0 - size.y
        };
        let r = egui::Rect::from_min_size(pos2(x, y), size);
        kit::boxed(ui.painter(), r, 6, palette.ink, palette.ink, 0.0);
        ui.painter()
            .galley(r.min + vec2(16.0, 10.0), galley, palette.bg);
        kit::describe(ui, r, "toast", Role::Alert, text);
        self.kit.covered.push(r);
    }

    /// Takes an effect of the editor that is about the panels. Gives back one that is not.
    pub fn take(&mut self, effect: Effect) -> Option<Effect> {
        match effect {
            Effect::StartRename(_) => self.field.start(),
            Effect::EndRename => self.field.end(),
            Effect::FocusArrowLabel => self.props.focus_label(),
            Effect::FocusCanvas => self.surrender = true,
            Effect::OpenPanel(Panel::Find) => self.toggle_find(),
            Effect::OpenPanel(Panel::Library) => self.show_side(Some(Side::Shapes)),
            Effect::OpenPanel(Panel::Outline) => self.show_side(Some(Side::Outline)),
            Effect::ClosePanel(panel) => match panel {
                Panel::Find if matches!(self.popup, Some(Popup::Find(_))) => self.popup = None,
                Panel::Library if self.side == Some(Side::Shapes) => self.show_side(None),
                Panel::Outline if self.side == Some(Side::Outline) => self.show_side(None),
                _ => {}
            },
            Effect::ClosePopups => {
                self.popup = None;
                self.kit.list = None;
            }
            Effect::Notice(text) => self.toast = Some(Toast { text, until: None }),
            Effect::RevealSelected => self.outline.follow(),
            other => return Some(other),
        }
        self.ctx.request_repaint();
        None
    }

    pub(super) fn show_side(&mut self, side: Option<Side>) {
        if self.side == side {
            return;
        }
        if self.side == Some(Side::Shapes) {
            self.left_shapes = true;
        }
        self.side = side;
        if side == Some(Side::Outline) {
            self.outline.opened();
        }
        self.ctx.request_repaint();
    }

    pub(super) fn toggle_find(&mut self) {
        self.popup = match self.popup {
            Some(Popup::Find(_)) => None,
            _ => Some(Popup::Find(menus::Find::default())),
        };
    }

    /// Whether a point of the window belongs to a panel, menu or dialog and not to the canvas.
    #[must_use]
    pub fn covers(&self, _ctx: &Context, x: f64, y: f64) -> bool {
        let p = pos2(x as f32, y as f32);
        !self.dialogs.is_empty()
            || self.shapes.dragging()
            || self.kit.covered.iter().any(|r| r.contains(p))
    }

    /// Whether a text field has the keyboard, so that keys are not for the canvas.
    #[must_use]
    pub fn typing(&self, ctx: &Context) -> bool {
        self.typing_in_panel(ctx) || self.field.focused(ctx)
    }

    fn typing_in_panel(&self, ctx: &Context) -> bool {
        ctx.memory(egui::Memory::focused)
            .is_some_and(|id| self.kit.fields.contains(&id))
    }

    /// Whether the panels use this key themselves, so that it should not also go to [`Editor::key`]. It covers
    /// text fields, dialogs, Enter and Space on a focused button, and the arrow keys in lists. Escape goes to
    /// [`Ui::escape`] first.
    #[must_use]
    pub fn takes_key(&self, ctx: &Context, key: EditorKey, mods: Mods) -> bool {
        // These work from any field of a panel.
        let anywhere =
            (mods.ctrl || mods.meta) && matches!(key, EditorKey::Char(c) if "ksonKSON".contains(c));
        if !self.dialogs.is_empty() {
            return true;
        }
        if self.field.focused(ctx) {
            return true;
        }
        if self.typing_in_panel(ctx) {
            return !anywhere && key != EditorKey::Escape;
        }
        let focused = ctx.memory(egui::Memory::focused);
        let Some(&Control { arrows, .. }) = self
            .kit
            .controls
            .iter()
            .find(|control| Some(control.id) == focused)
        else {
            return false;
        };
        match key {
            EditorKey::Enter | EditorKey::Char(' ') => true,
            EditorKey::Up | EditorKey::Down | EditorKey::Left | EditorKey::Right => arrows,
            _ => false,
        }
    }

    /// Whether a dialog is open. The system's menu and the canvas then do nothing but save.
    #[must_use]
    pub fn in_dialog(&self) -> bool {
        !self.dialogs.is_empty()
    }

    /// Escape closes the topmost menu, panel or dialog. False when there was none, and the editor may have the key.
    pub fn escape(&mut self) -> bool {
        if self.kit.list.take().is_some() {
        } else if !self.dialogs.is_empty() {
            self.dialogs.cancel(&mut self.kit);
        } else if self.popup.is_some() {
            self.popup = None;
            self.surrender = true;
        } else {
            return false;
        }
        self.ctx.request_repaint();
        true
    }

    /// Opens the right-click menu for a place on the canvas.
    pub fn open_context_menu(&mut self, editor: &mut Editor, x: f64, y: f64) {
        let items = editor.context_menu(Pt { x, y });
        self.kit.list = None;
        self.popup = Some(Popup::Context(menus::Menu {
            at: pos2(x as f32, y as f32),
            items,
        }));
        self.ctx.request_repaint();
    }

    /// Shows a short notice for a while.
    pub fn toast(&mut self, text: impl Into<String>, now: f64) {
        self.toast = Some(Toast {
            text: text.into(),
            until: Some(now + TOAST),
        });
        self.ctx.request_repaint();
    }

    /// Opens the start window.
    pub fn open_start(&mut self) {
        self.open(Dialog::Start);
    }

    /// Closes the start window, after a diagram was opened.
    pub fn close_start(&mut self) {
        self.dialogs.close(Dialog::Start, &mut self.kit);
        self.ctx.request_repaint();
    }

    /// Opens the window for a database schema, or fills it if it is open.
    pub fn open_sql(&mut self, text: &str, name: &str) {
        self.dialogs.fill_sql(text, name);
        self.open(Dialog::Sql);
    }

    /// Asks what to do with unsaved changes. The answer comes as [`Ask::Unsaved`](super::Ask::Unsaved).
    pub fn ask_unsaved(&mut self) {
        self.open(Dialog::Unsaved);
    }

    /// Opens "Connect Claude".
    pub fn open_connect(&mut self) {
        self.open(Dialog::Connect);
    }

    /// Closes "Connect Claude", as when the extension could not be handed over and a notice says what to do.
    pub fn close_connect(&mut self) {
        self.dialogs.close(Dialog::Connect, &mut self.kit);
        self.ctx.request_repaint();
    }

    /// Opens the list of keyboard shortcuts.
    pub fn open_shortcuts(&mut self) {
        self.open(Dialog::Keys);
    }

    pub(super) fn open(&mut self, dialog: Dialog) {
        let focused = self.ctx.memory(egui::Memory::focused);
        self.dialogs.open(dialog, focused, &mut self.kit);
        self.kit.list = None;
        self.ctx.request_repaint();
    }

    /// When the panels next have to be drawn without any input, such as to take a notice away.
    pub fn next_wake(&self) -> Option<f64> {
        let toast = self
            .toast
            .as_ref()
            .map(|toast| toast.until.unwrap_or(self.kit.now));
        toast
            .into_iter()
            .chain(self.kit.next_wake())
            .reduce(f64::min)
    }

    /// Runs an editor command from the system's menu bar as if it was chosen in the panels.
    pub fn run(&mut self, editor: &mut Editor, command: Command) {
        editor.run(command);
    }

    /// Adds a font for characters that the bundled ones lack, such as a system font for another alphabet.
    /// `index` is which face of the file to use: 0 unless it is a collection.
    pub fn add_font(&mut self, name: &str, bytes: Vec<u8>, index: u32) {
        let name = format!("added:{name}");
        self.fonts.retain(|f| f.name != name);
        self.fonts.push(Added { name, bytes, index });
        self.ctx.set_fonts(kit::fonts(&self.fonts));
        self.kit.font_changes += 1;
        symbols::install(&self.ctx, &self.missing);
        self.missing.clear();
        self.ctx.request_repaint();
    }

    /// The characters that were to be shown and that no font in use has. After [`Ui::add_font`] it starts again.
    #[must_use]
    pub fn missing(&self) -> Vec<char> {
        self.missing.chars()
    }
}

/// How long a notice stays, in milliseconds.
const TOAST: f64 = 4500.0;

/// Gives the keyboard back to the canvas.
fn surrender(ctx: &Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}
