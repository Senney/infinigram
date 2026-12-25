//! Everything on screen that is not the canvas: the bar, menus, side panels, dialogs and notices, made with `egui`.
//!
//! It reads and changes the [`Editor`] directly. What it cannot do itself, such as opening a file, it asks for with
//! an [`Ask`]. It never touches a disk, the network or the window.

mod bar;
mod canvas_text;
mod dialogs;
mod icons;
mod kit;
mod menus;
mod outline;
mod props;
mod review;
mod shapes;
mod symbols;
#[doc(hidden)]
pub mod testing;

use std::path::PathBuf;
use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Context, Event, Id, Key, Modifiers, Order, pos2, vec2};
use infinigram_draw::Rect;
use infinigram_editor::{Command, Editor, Effect, ExportKind, Key as EditorKey, Mods, Panel};

use dialogs::Dialog;
use kit::{Kit, Pal};

/// What the panels show that the editor does not know.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Recent files, newest first.
    pub recent: Vec<Recent>,
    /// The chosen colours.
    pub theme: ThemeChoice,
    /// The colours in use.
    pub dark: bool,
    /// Whether this is a Mac, for the names of keys.
    pub mac: bool,
    /// For "Connect Claude".
    pub claude: Claude,
    /// For the notice in the bar and the entry in the menu.
    pub update: Update,
}

/// A file opened before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub path: PathBuf,
}

/// Which colours to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    /// The same as the computer.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// How AI apps are connected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Claude {
    /// What to type to add the app to Claude Code.
    pub command: String,
    /// Whether AI apps may read the open diagram.
    pub allowed: bool,
}

/// What there is to say about updates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    /// The notice in the bar: what it says, what its button says, and a key by which a dismissed one stays away.
    pub notice: Option<(String, String, String)>,
    /// What the menu entry says. `None` hides it.
    pub menu: Option<String>,
    /// Whether to look for updates by itself.
    pub automatic: bool,
}

/// Something for the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A new, empty diagram.
    Blank,
    /// A new, empty diagram, and then the window for a database schema.
    BlankWithSql,
    /// The sample.
    Sample,
    /// Choose a diagram file, or open this one.
    Open(Option<PathBuf>),
    /// Save, or save under another name.
    Save {
        /// Ask for a new name.
        as_new: bool,
    },
    /// Export the diagram or the view.
    Export(ExportKind),
    /// Choose a `.sql` file. The answer comes back through [`Ui::open_sql`].
    ChooseSql,
    /// Choose icon files to add.
    ChooseIcons,
    /// An answer to [`Ui::ask_unsaved`].
    Unsaved(Unsaved),
    /// Use these colours.
    Theme(ThemeChoice),
    /// Whether the wheel pans was changed in the editor, so that it is remembered.
    WheelChanged,
    /// Copy this text.
    Copy(String),
    /// Let AI apps read the open diagram, or not.
    AllowAi(bool),
    /// Hand the extension to Claude Desktop, or show where it is.
    Extension {
        /// Show the file only.
        show: bool,
    },
    /// The menu entry about updates was chosen.
    CheckForUpdate,
    /// The button of the notice about updates was pressed.
    UpdateAction,
    /// The notice about updates was dismissed.
    DismissUpdate,
    /// Look for updates by itself, or not.
    AutoUpdate(bool),
}

/// What to do with unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsaved {
    /// Save first.
    Save,
    /// Go on without saving.
    Discard,
    /// Stay.
    Cancel,
}

/// What came of one frame of the panels.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    /// Things for the shell to do, in order.
    pub asks: Vec<Ask>,
    /// Where the canvas is not covered, for [`Editor::resize`]: the bars and side panels are outside it.
    pub free: Option<Rect>,
}

/// The panel on the left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Shapes,
    Outline,
}

/// The menu, the find box and the right-click menu: one at a time.
enum Pop {
    Menu,
    Find(menus::Find),
    Context(menus::Menu),
}

/// The panels and what is open in them.
pub struct Ui {
    ctx: Context,
    kit: Kit,
    /// The colours the style of `ctx` was last set for.
    dark: Option<bool>,
    fonts: Vec<kit::Added>,
    missing: symbols::Missing,
    started: bool,
    side: Option<Side>,
    /// The library was left, so no icon is being picked any more.
    left_shapes: bool,
    pop: Option<Pop>,
    dialogs: dialogs::Dialogs,
    shapes: shapes::State,
    outline: outline::State,
    props: props::State,
    review: review::State,
    field: canvas_text::State,
    /// Words to show, and until when. No time yet for those that came between frames.
    toast: Option<(String, Option<f64>)>,
    /// The key of the notice about updates that was closed.
    dismissed: String,
    /// Give the keyboard back to the canvas.
    surrender: bool,
}

/// The name screen readers give the canvas.
const CANVAS: &str = "Zoomable system diagram. Scroll to zoom, drag to pan, double-click a box to fly into it. \
                      Use Find or the Outline to jump to any item by name.";

impl Ui {
    /// Sets the fonts and sizes of `ctx`. The bar and the canvas are there from the first frame.
    pub fn new(ctx: &Context) -> Ui {
        let missing = symbols::Missing::default();
        ctx.set_fonts(kit::fonts(&[]));
        symbols::install(ctx, &missing);
        kit::style(ctx, Pal::new(false));
        Ui {
            ctx: ctx.clone(),
            kit: Kit::new(icons::Icons::new(ctx)),
            dark: None,
            fonts: Vec::new(),
            missing,
            started: false,
            side: None,
            left_shapes: false,
            pop: None,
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
    pub fn show(&mut self, ctx: &Context, ed: &mut Editor, facts: &Facts, now: f64) -> Shown {
        let screen = ctx.content_rect();
        if self.dark != Some(facts.dark) {
            self.dark = Some(facts.dark);
            self.kit.pal = Pal::new(facts.dark);
            kit::style(ctx, self.kit.pal);
            ctx.set_theme(if facts.dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
        }
        self.kit.begin(now);
        ctx.input(|i| {
            for e in &i.events {
                match e {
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
        ed.set_mac(facts.mac);
        if !self.started {
            self.started = true;
            if screen.width() > 1100.0 {
                self.side = Some(Side::Shapes);
            }
        }
        if std::mem::take(&mut self.left_shapes) {
            ed.close_library();
        }
        if std::mem::take(&mut self.surrender) {
            surrender(ctx);
        }
        if let Some((_, until @ None)) = &mut self.toast {
            *until = Some(now + TOAST);
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, until)| until.is_some_and(|t| now >= t))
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
        bar::header(self, &base, ed, facts);
        menus::menu(self, &over, ed, facts);
        menus::find(self, &over, ed);
        match self.side {
            Some(Side::Shapes) => shapes::show(self, &base, ed),
            Some(Side::Outline) => outline::show(self, &base, ed),
            None => {}
        }
        props::show(self, &base, ed);
        review::show(self, &over, ed);
        bar::footer(self, &base, ed);
        menus::context(self, &over, ed);
        canvas_text::show(self, &over, ed);
        self.draw_toast(&over, ed);
        dialogs::show(self, ctx, ed, facts);
        shapes::ghost(self, ctx, ed);
        self.kit.end(ctx);

        ed.set_dialog_open(!self.dialogs.is_empty());
        ed.set_field_focus(self.typing_in_panel(ctx));
        let x = if self.side.is_some() && screen.width() > 900.0 {
            276.0
        } else {
            0.0
        };
        Shown {
            asks: std::mem::take(&mut self.kit.asks),
            free: Some(Rect {
                x,
                y: 0.0,
                w: f64::from(screen.width()) - x,
                h: f64::from(screen.height()),
            }),
        }
    }

    fn draw_toast(&mut self, ui: &egui::Ui, ed: &Editor) {
        let Some((text, _)) = &self.toast else {
            return;
        };
        let screen = ui.ctx().content_rect();
        let pal = self.kit.pal;
        // As wide as its words, up to the half of the window that is right of the middle.
        let most = (screen.width() * 0.5).min(screen.width() * 0.9) - 32.0;
        let galley = kit::galley(ui, text, kit::BODY, pal.bg, most.max(40.0));
        let size = galley.size() + vec2(32.0, 20.0);
        let x = screen.center().x - size.x / 2.0;
        let y = if ed.review_bar().is_some() {
            70.0
        } else {
            screen.bottom() - 84.0 - size.y
        };
        let r = egui::Rect::from_min_size(pos2(x, y), size);
        kit::boxed(ui.painter(), r, 6, pal.ink, pal.ink, 0.0);
        ui.painter()
            .galley(r.min + vec2(16.0, 10.0), galley, pal.bg);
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
                Panel::Find if matches!(self.pop, Some(Pop::Find(_))) => self.pop = None,
                Panel::Library if self.side == Some(Side::Shapes) => self.show_side(None),
                Panel::Outline if self.side == Some(Side::Outline) => self.show_side(None),
                _ => {}
            },
            Effect::ClosePopups => {
                self.pop = None;
                self.kit.list = None;
            }
            Effect::Notice(text) => self.toast = Some((text, None)),
            Effect::RevealSelected => self.outline.follow(),
            other => return Some(other),
        }
        self.ctx.request_repaint();
        None
    }

    fn show_side(&mut self, side: Option<Side>) {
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

    fn toggle_find(&mut self) {
        self.pop = match self.pop {
            Some(Pop::Find(_)) => None,
            _ => Some(Pop::Find(menus::Find::default())),
        };
    }

    /// Whether a point of the window belongs to a panel, menu or dialog and not to the canvas.
    pub fn covers(&self, _ctx: &Context, x: f64, y: f64) -> bool {
        let p = pos2(x as f32, y as f32);
        !self.dialogs.is_empty()
            || self.shapes.dragging()
            || self.kit.covered.iter().any(|r| r.contains(p))
    }

    /// Whether a text field has the keyboard, so that keys are not for the canvas.
    pub fn typing(&self, ctx: &Context) -> bool {
        self.typing_in_panel(ctx) || self.field.focused(ctx)
    }

    fn typing_in_panel(&self, ctx: &Context) -> bool {
        ctx.memory(|m| m.focused())
            .is_some_and(|id| self.kit.fields.contains(&id))
    }

    /// Whether the panels use this key themselves, so that it should not also go to [`Editor::key`]. It covers
    /// text fields, dialogs, Enter and Space on a focused button, and the arrow keys in lists. Escape goes to
    /// [`Ui::escape`] first.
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
        let focused = ctx.memory(|m| m.focused());
        let Some(&(_, arrows)) = self
            .kit
            .controls
            .iter()
            .find(|(id, _)| Some(*id) == focused)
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
    pub fn in_dialog(&self) -> bool {
        !self.dialogs.is_empty()
    }

    /// Escape closes the topmost menu, panel or dialog. False when there was none, and the editor may have the key.
    pub fn escape(&mut self) -> bool {
        if self.kit.list.take().is_some() {
        } else if !self.dialogs.is_empty() {
            self.dialogs.cancel(&mut self.kit);
        } else if self.pop.is_some() {
            self.pop = None;
            self.surrender = true;
        } else {
            return false;
        }
        self.ctx.request_repaint();
        true
    }

    /// Opens the right-click menu for a place on the canvas.
    pub fn open_context_menu(&mut self, ed: &mut Editor, x: f64, y: f64) {
        let items = ed.context_menu(infinigram_draw::Pt { x, y });
        self.kit.list = None;
        self.pop = Some(Pop::Context(menus::Menu {
            at: pos2(x as f32, y as f32),
            items,
        }));
        self.ctx.request_repaint();
    }

    /// Shows a short notice for a while.
    pub fn toast(&mut self, text: impl Into<String>, now: f64) {
        self.toast = Some((text.into(), Some(now + TOAST)));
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

    /// Asks what to do with unsaved changes. The answer comes as [`Ask::Unsaved`].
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

    fn open(&mut self, dialog: Dialog) {
        let focused = self.ctx.memory(|m| m.focused());
        self.dialogs.open(dialog, focused, &mut self.kit);
        self.kit.list = None;
        self.ctx.request_repaint();
    }

    /// When the panels next have to be drawn without any input, such as to take a notice away.
    pub fn next_wake(&self) -> Option<f64> {
        let toast = self.toast.as_ref().map(|(_, t)| t.unwrap_or(self.kit.now));
        toast
            .into_iter()
            .chain(self.kit.next_wake())
            .reduce(f64::min)
    }

    /// Runs an editor command from the system's menu bar as if it was chosen in the panels.
    pub fn run(&mut self, ed: &mut Editor, command: Command) {
        ed.run(command);
    }

    /// Adds a font for characters that the bundled ones lack, such as a system font for another alphabet.
    /// `index` is which face of the file to use: 0 unless it is a collection.
    pub fn add_font(&mut self, name: &str, bytes: Vec<u8>, index: u32) {
        let name = format!("added:{name}");
        self.fonts.retain(|f| f.name != name);
        self.fonts.push(kit::Added {
            name,
            bytes: Arc::new(bytes),
            index,
        });
        self.ctx.set_fonts(kit::fonts(&self.fonts));
        self.kit.font_changes += 1;
        symbols::install(&self.ctx, &self.missing);
        if let Ok(mut set) = self.missing.lock() {
            set.clear();
        }
        self.ctx.request_repaint();
    }

    /// The characters that were to be shown and that no font in use has. After [`Ui::add_font`] it starts again.
    pub fn missing(&self) -> Vec<char> {
        self.missing
            .lock()
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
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

/// Whether this key went down, taking it away from everything after.
fn key(ctx: &Context, key: Key) -> bool {
    ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
}

/// The id of a control by a name of its own.
fn id(name: &str) -> Id {
    Id::unique(("ig", name))
}
