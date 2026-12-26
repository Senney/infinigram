//! Everything the app does apart from having a window: what is open, what is asked and answered, and when to draw.

mod ai;
mod documents;
mod input;
mod updates;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use std::path::PathBuf;

use infinigram_core::model::Diagram;
use infinigram_desk::connect;
use infinigram_desk::export::downloads;
use infinigram_desk::files::session::RECENT_SHOWN;
use infinigram_desk::files::{Files, Prefs, Restored, Settings, sample};
use infinigram_desk::update::Updater;
use infinigram_draw::{Pt, Surface};
use infinigram_editor::{Command, Cursor, Editor, Effect, ExportKind, Theme};
use infinigram_gpu::{Offscreen, TextRuler};

use super::event::{Event, MenuAction};
use super::host::Host;
use super::page::{self, PageParts};
use super::system_fonts::{self, SystemFont};
use crate::ui::{self, Ask, Facts, ThemeChoice, Ui};
use documents::{Native, Then};

/// Puts an event in the app's queue from any thread.
pub type Post = Arc<dyn Fn(Event) + Send + Sync>;

/// The window's size before the system says otherwise, as today's.
pub const SIZE: (f64, f64) = (1400.0, 900.0);
/// The smallest the window can be made.
pub const MIN_SIZE: (f64, f64) = (420.0, 400.0);

/// How long after the last change of zoom letters are drawn at their exact size.
const REST: f64 = 120.0;
/// How long the device for pictures is kept after its last use.
const KEEP_OFFSCREEN: f64 = 30_000.0;

/// What an [`App`] is started with.
pub struct Config {
    /// The folder for the session, preferences and the private line.
    pub settings: Settings,
    /// A file named at the start.
    pub open: Option<PathBuf>,
    /// Behave as on a Mac: the app stays when its window is closed, and keys are named its way.
    pub mac: bool,
    /// Updating, if this copy looks for updates. Its listener posts [`Event::Update`].
    pub updater: Option<Updater>,
    /// Where exports for AI apps go when they name no place.
    pub downloads: Option<PathBuf>,
    /// Whether to set up for AI apps at the start: a copy of the program and the extension for Claude Desktop.
    pub connect: bool,
    /// The parts of the exported page.
    pub page: Option<PageParts<'static>>,
    /// The version that is running.
    pub version: String,
}

impl Config {
    /// What the released app uses, with the settings in this folder.
    pub fn new(settings: Settings) -> Config {
        Config {
            settings,
            open: None,
            mac: cfg!(target_os = "macos"),
            updater: None,
            downloads: downloads(),
            connect: true,
            page: page::PARTS,
            version: super::VERSION.to_owned(),
        }
    }
}

/// The app without its window.
pub struct App<H: Host> {
    host: H,
    post: Post,
    editor: Editor,
    ctx: egui::Context,
    ui: Ui,
    files: Files,
    prefs: Prefs,
    facts: Facts,
    mac: bool,
    version: String,
    downloads: Option<PathBuf>,
    connect: bool,
    page: Option<PageParts<'static>>,
    /// The time of the last event, in milliseconds, and the moment that was 0.
    now: f64,
    began: Instant,

    /// The window, in points.
    size: (f64, f64),
    /// Where the canvas starts in the window.
    origin: Pt,
    inset: f64,
    /// The pointer, on the canvas.
    pointer: Pt,
    window_open: bool,
    system_dark: bool,
    title: String,
    /// The panels changed, so that a frame is wanted.
    changed: bool,
    /// When egui asks to be drawn again.
    repaint_at: Option<f64>,
    /// The zoom of the last frame, and until when the view counts as moving.
    zoom: (Option<infinigram_core::model::BoxId>, f64),
    moving_until: Option<f64>,

    /// The diagram's revision that the recovery copy knows of.
    seen: u64,
    /// The box of the system's that is open.
    native: Option<Native>,
    /// What waits for an answer about unsaved changes.
    leaving: Option<Then>,
    /// What waits for the file being written.
    after_save: Option<Then>,
    quitting: bool,
    finished: bool,

    line: Option<ai::Line>,
    /// The extension for Claude Desktop, once written.
    extension_file: Option<PathBuf>,
    services: bool,
    offscreen: Option<(Offscreen, f64)>,
    /// Characters a font of the system's has been looked for.
    sought: BTreeSet<char>,

    updates: updates::Updates,
}

impl<H: Host> App<H> {
    /// Brings back what was open last time. Nothing slow happens here: see [`App::start_services`].
    pub fn new(config: Config, host: H, post: Post) -> App<H> {
        let prefs = Prefs::load(&config.settings);
        let (files, restored) = start_files(config.settings, &post);
        let ruler = {
            let post = post.clone();
            TextRuler::new(move || post(Event::Redraw))
        };
        let mut editor = Editor::new(Diagram::blank(), SIZE.0, SIZE.1, Box::new(ruler));
        editor.set_mac(config.mac);
        editor.set_wheel_pans(prefs.wheel_pans());
        let ctx = egui::Context::default();
        // Ctrl with plus and minus is the canvas's: the panels do not grow, as today's page does not.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let ui = Ui::new(&ctx);
        let theme = match prefs.theme.as_str() {
            "light" => ThemeChoice::Light,
            "dark" => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        };
        let facts = Facts {
            theme,
            dark: theme == ThemeChoice::Dark,
            mac: config.mac,
            ..Facts::default()
        };
        let mut app = App {
            host,
            post,
            editor,
            ctx,
            ui,
            files,
            prefs,
            facts,
            mac: config.mac,
            version: config.version,
            downloads: config.downloads,
            connect: config.connect,
            page: config.page,
            now: 0.0,
            began: Instant::now(),
            size: SIZE,
            origin: Pt { x: 0.0, y: 0.0 },
            inset: 0.0,
            pointer: Pt { x: 400.0, y: 300.0 },
            window_open: true,
            system_dark: false,
            title: String::new(),
            changed: true,
            repaint_at: None,
            zoom: (None, 0.0),
            moving_until: None,
            seen: 0,
            native: None,
            leaving: None,
            after_save: None,
            quitting: false,
            finished: false,
            line: None,
            extension_file: None,
            services: false,
            offscreen: None,
            sought: BTreeSet::new(),
            updates: updates::Updates::new(config.updater),
        };
        app.dress();
        app.restore(restored);
        app.sync();
        if let Some(path) = config.open {
            app.leave(Then::Open(path));
            app.sync();
        }
        app
    }

    fn restore(&mut self, restored: Restored) {
        match restored {
            Restored::Draft(d) => {
                let dirty = self.files.document().is_dirty();
                self.editor.open(*d, dirty);
                self.ui.close_start();
            }
            Restored::File(d) => {
                self.editor.open(*d, false);
                self.ui.close_start();
            }
            Restored::FirstLaunch | Restored::Nothing => {
                self.editor.open(sample(), false);
                self.files.forget();
                self.open_start();
            }
            Restored::Unreadable(why) => {
                self.editor.open(sample(), false);
                self.open_start();
                self.ui.toast(why, self.now);
            }
        }
        self.seen = self.editor.store().real().rev();
        self.refresh_recent();
    }

    /// Does the slower things, once the first frame is on screen: the line to AI apps, their setup, updates.
    pub fn start_services(&mut self) {
        if self.services {
            return;
        }
        self.services = true;
        self.set_line();
        if self.connect {
            let dir = self.files.settings().dir().to_owned();
            let (version, post) = (self.version.clone(), self.post.clone());
            let _ = std::thread::Builder::new()
                .name("connect".into())
                .spawn(move || match connect::prepare(&dir, &version) {
                    Ok(setup) => post(Event::Connected(setup)),
                    Err(e) => eprintln!("The setup for AI apps could not be put in place: {e}"),
                });
        }
        self.updates.start();
        if let Some(status) = self.updates.status() {
            self.update_changed(&status);
        }
    }

    // ---------- what there is ----------

    /// The system it runs on.
    pub fn host(&mut self) -> &mut H {
        &mut self.host
    }

    /// The editor.
    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// The editor, to work with as the panels do. Follow it with [`App::sync`].
    pub fn editor_mut(&mut self) -> &mut Editor {
        &mut self.editor
    }

    /// The panels.
    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// What the panels draw with.
    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    /// The file behind the open diagram and what is remembered.
    pub fn files(&self) -> &Files {
        &self.files
    }

    /// What the panels are told.
    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    /// The window's size in points.
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    /// Where the canvas starts in the window.
    pub fn origin(&self) -> Pt {
        self.origin
    }

    /// The colours to draw with.
    pub fn theme(&self) -> Theme {
        if self.facts.dark {
            Theme::Dark
        } else {
            Theme::Light
        }
    }

    /// Whether the window is there. On a Mac the app stays without it.
    pub fn window_open(&self) -> bool {
        self.window_open
    }

    /// The pointer's shape over the canvas, or `None` over a panel, which chooses its own.
    pub fn cursor(&self) -> Option<Cursor> {
        let (x, y) = (self.pointer.x, self.pointer.y);
        let over_panel = !self.editor.pressed()
            && self
                .ui
                .covers(&self.ctx, x + self.origin.x, y + self.origin.y);
        (!over_panel && !self.ui.in_dialog()).then(|| self.editor.cursor())
    }

    // ---------- events ----------

    /// Takes something that happened at `now`, in milliseconds. True when it was used, so that the panels' own
    /// handling of it can be left out.
    pub fn handle(&mut self, event: Event, now: f64) -> bool {
        self.now = self.now.max(now);
        let used = self.dispatch(event);
        self.sync();
        used
    }

    fn dispatch(&mut self, event: Event) -> bool {
        match event {
            Event::Resized { width, height } => self.resize(width, height),
            Event::PointerDown(p) => return self.pointer_down(p),
            Event::PointerMoved(p, trail) => return self.pointer_moved(p, &trail),
            Event::PointerUp(p) => return self.pointer_up(p),
            Event::PointerLost(id) => self.editor.pointer_cancel(id),
            Event::ContextMenu(at) => return self.context_menu(at),
            Event::Wheel(turn, at) => return self.wheel(turn, at),
            Event::KeyDown(key, mods) => return self.key_down(key, mods),
            Event::KeyUp(key) => self.editor.key_up(key),
            Event::Blur => self.editor.blur(),
            Event::Menu(action) => return self.menu(action),
            Event::Chosen(purpose, paths) => self.chosen(purpose, paths),
            Event::Answered(about, button) => self.answered(about, button),
            Event::Clipboard(clip) => self.pasted(clip),
            Event::NotOpened(path) => self.not_opened(&path),
            Event::NoFileWindow => self.toast(documents::NO_FILE_WINDOW),
            Event::Dropped { paths, at } => {
                let at = Pt {
                    x: at.x - self.origin.x,
                    y: at.y - self.origin.y,
                };
                self.take_files(&paths, at);
            }
            Event::Second(files) => self.second(files),
            Event::CloseRequested => self.close_requested(),
            Event::QuitRequested => self.quit_requested(),
            Event::Reopen => self.reopen(),
            Event::LinkWaiting => self.requests(),
            Event::FilesDone => self.files_done(),
            Event::Redraw => self.changed = true,
            Event::Update(status) => self.update_changed(&status),
            Event::UpdateLooked(status) => self.update_looked(&status),
            Event::Connected(setup) => self.connected(setup),
            Event::SystemDark(dark) => {
                self.system_dark = dark;
                self.set_theme(self.facts.theme);
            }
            Event::ReducedMotion(calm) => self.editor.set_reduced_motion(calm),
            Event::Fonts(fonts) => self.add_fonts(fonts),
        }
        true
    }

    fn resize(&mut self, width: f64, height: f64) {
        if width < 1.0 || height < 1.0 {
            return;
        }
        self.size = (width, height);
        self.changed = true;
        self.fit_canvas();
    }

    fn fit_canvas(&mut self) {
        let h = (self.size.1 - self.origin.y).max(1.0);
        self.editor.resize(self.size.0, h, self.inset);
    }

    fn set_theme(&mut self, choice: ThemeChoice) {
        self.facts.theme = choice;
        self.facts.dark = match choice {
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
            ThemeChoice::System => self.system_dark,
        };
        self.dress();
        self.changed = true;
    }

    /// Gives `egui` the colours between frames. Changed in the middle of one, it would draw its letters anew
    /// afterwards, under panels that had kept where they were.
    fn dress(&self) {
        self.ctx.set_theme(if self.facts.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
    }

    fn keep_prefs(&mut self) {
        // Nothing depends on them, so a failure to write is let be.
        let _ = self.prefs.save(self.files.settings());
    }

    fn refresh_recent(&mut self) {
        self.facts.recent = self
            .files
            .recent()
            .into_iter()
            .take(RECENT_SHOWN)
            .map(|r| ui::Recent {
                name: r.name,
                path: r.path,
            })
            .collect();
        self.changed = true;
    }

    fn open_start(&mut self) {
        self.refresh_recent();
        self.ui.open_start();
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.ui.toast(text, self.now);
        self.changed = true;
    }

    /// Looks for fonts for characters that the panels could not show, on a thread.
    fn find_fonts(&mut self) {
        let new: Vec<char> = self
            .ui
            .missing()
            .into_iter()
            .filter(|c| self.sought.insert(*c))
            .collect();
        if new.is_empty() {
            return;
        }
        let post = self.post.clone();
        let _ = std::thread::Builder::new()
            .name("fonts".into())
            .spawn(move || post(Event::Fonts(system_fonts::find(&new))));
    }

    fn add_fonts(&mut self, fonts: Vec<SystemFont>) {
        for font in fonts {
            self.ui.add_font(&font.name, font.data, font.index);
        }
        self.changed = true;
    }

    // ---------- what the panels ask ----------

    /// Does what the panels asked for.
    pub fn ask(&mut self, ask: Ask, now: f64) {
        self.now = self.now.max(now);
        self.asked(ask);
        self.sync();
    }

    fn asked(&mut self, ask: Ask) {
        if self.native.is_some() {
            return;
        }
        match ask {
            Ask::Blank => self.leave(Then::Blank),
            Ask::BlankWithSql => self.leave(Then::BlankWithSql),
            Ask::Sample => self.leave(Then::Sample),
            Ask::Open(None) => self.leave(Then::ChooseOpen),
            Ask::Open(Some(path)) => self.leave(Then::Open(path)),
            Ask::Save { as_new } => self.save(as_new, None),
            Ask::Export(kind) => self.export(kind),
            Ask::ChooseSql => self.choose_sql(),
            Ask::ChooseIcons => self.choose_icons(),
            Ask::Unsaved(answer) => self.unsaved(answer),
            Ask::Theme(choice) => {
                self.prefs.theme = match choice {
                    ThemeChoice::System => "",
                    ThemeChoice::Light => "light",
                    ThemeChoice::Dark => "dark",
                }
                .to_owned();
                self.keep_prefs();
                self.set_theme(choice);
            }
            Ask::WheelChanged => {
                let wheel = if self.editor.wheel_pans() {
                    "pan"
                } else {
                    "zoom"
                };
                wheel.clone_into(&mut self.prefs.wheel);
                self.keep_prefs();
            }
            Ask::Copy(text) => self.host.set_clipboard(&text),
            Ask::AllowAi(on) => self.allow_ai(on),
            Ask::Extension { show } => self.extension(show),
            Ask::CheckForUpdate => self.check_for_update(),
            Ask::UpdateAction => self.update_action(),
            Ask::DismissUpdate => self.dismiss_update(),
            Ask::AutoUpdate(on) => self.updates.set_auto(on),
        }
    }

    // ---------- the menu bar ----------

    fn menu(&mut self, action: MenuAction) -> bool {
        match action {
            MenuAction::Close => {
                self.close_requested();
                return true;
            }
            MenuAction::Quit => {
                self.quit_requested();
                return true;
            }
            _ => {}
        }
        // A dialog is in the way of everything but saving, as today.
        if self.native.is_some() || (self.ui.in_dialog() && action != MenuAction::Save) {
            return true;
        }
        let typing = self.ui.typing(&self.ctx);
        let command = match action {
            // In a text field these are the field's own, so the window passes them on. On a Mac the menu takes
            // the keys for undoing too.
            MenuAction::Cut | MenuAction::Copy | MenuAction::Paste if typing => return false,
            MenuAction::Undo | MenuAction::Redo if typing && self.mac => return false,
            MenuAction::New => Command::New,
            MenuAction::Open => Command::Open,
            MenuAction::Save => Command::Save,
            MenuAction::SaveAs => Command::SaveAs,
            MenuAction::Undo => Command::Undo,
            MenuAction::Redo => Command::Redo,
            MenuAction::Cut => Command::Cut,
            MenuAction::Copy => Command::Copy,
            MenuAction::Paste => Command::Paste,
            MenuAction::Tidy => Command::Tidy,
            MenuAction::Find => Command::Find,
            MenuAction::Fit => Command::Fit,
            MenuAction::ExportHtml => Command::Export(ExportKind::Html),
            MenuAction::ExportSvg => Command::Export(ExportKind::Svg),
            MenuAction::ExportPng => Command::Export(ExportKind::Png),
            MenuAction::ImportSql => {
                self.ui.open_sql("", "Database");
                self.changed = true;
                return true;
            }
            MenuAction::Connect => {
                self.ui.open_connect();
                self.changed = true;
                return true;
            }
            MenuAction::Shortcuts => {
                self.ui.open_shortcuts();
                self.changed = true;
                return true;
            }
            MenuAction::CheckForUpdates => {
                self.check_for_update();
                return true;
            }
            MenuAction::Close | MenuAction::Quit | MenuAction::Fullscreen => return false,
        };
        self.ui.run(&mut self.editor, command);
        self.changed = true;
        true
    }

    // ---------- keeping up ----------

    /// Takes what the editor asks for, notes changes and keeps the window's name. Call it after working with
    /// [`App::editor_mut`].
    pub fn sync(&mut self) {
        // Doing one thing can ask for another.
        for _ in 0..4 {
            let effects = self.editor.take_effects();
            if effects.is_empty() {
                break;
            }
            for effect in effects {
                if effect == Effect::Redraw {
                    self.changed = true;
                }
                match self.ui.take(effect) {
                    Some(effect) => self.effect(effect),
                    None => self.changed = true,
                }
            }
        }
        self.note_changes();
        let title = self.files.document().title();
        if title != self.title {
            self.host.set_title(&title);
            self.title = title;
        }
        self.editor
            .set_dialog_open(self.ui.in_dialog() || self.native.is_some());
    }

    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::CopyText(text) => self.host.set_clipboard(&text),
            Effect::RequestPaste => self.host.read_clipboard(),
            Effect::Notice(text) => self.toast(text),
            Effect::Save { as_new } => self.save(as_new, None),
            Effect::Open => self.leave(Then::ChooseOpen),
            Effect::New => {
                self.open_start();
                self.changed = true;
            }
            Effect::Export(kind) => self.export(kind),
            Effect::Answer { ticket, answer } => self.answer_waiting(ticket, answer),
            _ => {}
        }
    }

    /// The person's diagram changed: it has unsaved work, and the recovery copy is due.
    fn note_changes(&mut self) {
        // A gesture under way only shows its changes.
        if self.editor.pressed() {
            return;
        }
        let rev = self.editor.store().real().rev();
        if rev == self.seen {
            return;
        }
        self.seen = rev;
        if self.editor.store().dirty() {
            let boxes = self.editor.store().real().len();
            self.files.edited(boxes, self.instant(self.now));
        }
    }

    fn instant(&self, ms: f64) -> Instant {
        self.began + Duration::from_secs_f64(ms.max(0.0) / 1000.0)
    }

    fn millis(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.began).as_secs_f64() * 1000.0
    }

    /// Moves time on to `now`: flights, answers that are due, the recovery copy.
    pub fn tick(&mut self, now: f64) {
        self.now = self.now.max(now);
        self.editor.tick(self.now);
        self.sync();
        if !self.editor.pressed()
            && self
                .files
                .draft_due()
                .is_some_and(|due| due <= self.instant(self.now))
        {
            let snapshot = self.editor.store().real().clone();
            self.files.keep(snapshot);
        }
        if self
            .offscreen
            .as_ref()
            .is_some_and(|o| self.now >= o.1 + KEEP_OFFSCREEN)
        {
            self.offscreen = None;
        }
        if self.moving_until.is_some_and(|t| self.now >= t) {
            self.moving_until = None;
            self.changed = true;
        }
    }

    /// Whether a frame has to be drawn now. Nothing moving means no frames.
    pub fn needs_frame(&self) -> bool {
        self.window_open
            && (self.changed
                || self.editor.needs_frame()
                || self.repaint_at.is_some_and(|t| t <= self.now)
                || self.ui.next_wake().is_some_and(|t| t <= self.now))
    }

    /// When [`App::tick`] next has something to do although nothing happens.
    pub fn next_wake(&self) -> Option<f64> {
        [
            self.editor.next_wake(),
            self.ui.next_wake().filter(|_| self.window_open),
            self.repaint_at.filter(|_| self.window_open),
            // It waits while something is being dragged.
            self.files
                .draft_due()
                .filter(|_| !self.editor.pressed())
                .map(|t| self.millis(t)),
            self.moving_until,
            self.offscreen.as_ref().map(|o| o.1 + KEEP_OFFSCREEN),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min)
    }

    // ---------- drawing ----------

    /// One frame of the panels. What they ask for is done, and what they cover is taken into account.
    pub fn frame(&mut self, input: egui::RawInput, now: f64) -> egui::FullOutput {
        self.tick(now);
        self.changed = false;
        self.repaint_at = None;
        let mut asks = Vec::new();
        let mut free = None;
        let ctx = self.ctx.clone();
        let out = ctx.run_pass(input, |ctx| {
            let shown = self.ui.show(ctx, &mut self.editor, &self.facts, self.now);
            asks.extend(shown.asks);
            free = shown.free.or(free);
        });
        if let Some(free) = free {
            let origin = Pt { x: 0.0, y: free.y };
            if free.x != self.inset || origin != self.origin {
                (self.inset, self.origin) = (free.x, origin);
                self.fit_canvas();
            }
        }
        for ask in asks {
            self.asked(ask);
        }
        self.sync();
        self.find_fonts();
        self.repaint_at = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .and_then(|v| {
                let wait = v.repaint_delay.as_secs_f64() * 1000.0;
                (wait < 1e9).then_some(self.now + wait)
            });
        out
    }

    /// Whether the zoom changed just now, so that letters may be drawn from sizes already made.
    pub fn moving(&mut self) -> bool {
        let cam = self.editor.view().cam;
        let zoom = (Some(cam.f), cam.k);
        if zoom != self.zoom {
            if self.zoom.0.is_some() {
                self.moving_until = Some(self.now + REST);
            }
            self.zoom = zoom;
        }
        self.moving_until.is_some()
    }

    /// Draws the diagram and what the editor shows over it.
    pub fn paint<S: Surface + ?Sized>(&mut self, g: &mut S) {
        let theme = self.theme();
        self.editor.paint(g, theme);
    }

    // ---------- ending ----------

    /// The last things before the program ends: everything written, a waiting update put in place, the line closed.
    pub fn finish(&mut self) {
        if std::mem::replace(&mut self.finished, true) {
            return;
        }
        self.files.flush();
        self.updates.install();
        self.line = None;
    }

    /// After a fault: keeps the unsaved work, as far as that can still be done.
    pub fn keep_after_crash(&mut self) {
        let store = self.editor.store();
        if store.dirty() || self.files.document().path().is_none() {
            if store.dirty() {
                self.files.edited(store.real().len(), Instant::now());
            }
            let snapshot = self.editor.store().real().clone();
            self.files.keep(snapshot);
        }
        self.files.flush();
    }
}

fn start_files(settings: Settings, post: &Post) -> (Files, Restored) {
    let post = post.clone();
    Files::start(settings, move || post(Event::FilesDone))
}
