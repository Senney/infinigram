//! The app without a window, on a pretend system: nothing opens, and what would be asked of the system is noted.

// Each of the test programs uses its own part of this, so no `expect` would hold in all of them.
#![allow(dead_code, reason = "shared by several test programs")]

use egui::{Modifiers, PointerButton, Pos2, RawInput, Rect, ViewportId};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs};

use egui::accesskit::NodeId;
use infinigram_app::shell::{App, Config, Event, FileDialog, Host, MessageBox, Post, Purpose};
use infinigram_desk::files::Settings;
use infinigram_draw::svg::SvgSurface;
use infinigram_draw::{Face, Pt, Ruler};
use infinigram_editor::{Button, Command, Key, Mods, Pointer, PointerKind};
use infinigram_gpu::Offscreen;

pub(crate) const SIZE: (f64, f64) = (1400.0, 900.0);

/// Every letter half as wide as it is high: the canvas of these tests is not looked at.
struct Flat;

impl Ruler for Flat {
    fn width(&mut self, text: &str, _: Face, px: f64) -> f64 {
        text.chars().count() as f64 * px / 2.0
    }
}

/// What was asked of the system.
#[derive(Default)]
pub(crate) struct Pretend {
    pub asked: Vec<FileDialog>,
    pub questions: Vec<MessageBox>,
    pub clipboard: Option<String>,
    pub reads: usize,
    pub title: String,
    pub urls: Vec<String>,
    pub opened: Vec<PathBuf>,
    pub shown: Vec<PathBuf>,
    pub focused: usize,
    pub closed: usize,
    pub reshown: usize,
    pub quit: usize,
}

impl Host for Pretend {
    fn choose(&mut self, dialog: FileDialog) {
        self.asked.push(dialog);
    }
    fn question(&mut self, question: MessageBox) {
        self.questions.push(question);
    }
    fn set_clipboard(&mut self, text: &str) {
        self.clipboard = Some(text.to_owned());
    }
    fn read_clipboard(&mut self) {
        self.reads += 1;
    }
    fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }
    fn open_url(&mut self, url: &str) {
        self.urls.push(url.to_owned());
    }
    fn open_file(&mut self, path: &Path) {
        self.opened.push(path.to_owned());
    }
    fn show_file(&mut self, path: &Path) {
        self.shown.push(path.to_owned());
    }
    fn focus_window(&mut self) {
        self.focused += 1;
    }
    fn close_window(&mut self) {
        self.closed += 1;
    }
    fn show_window(&mut self) {
        self.reshown += 1;
    }
    fn quit(&mut self) {
        self.quit += 1;
    }
    fn offscreen(&mut self) -> Result<Offscreen, infinigram_gpu::Error> {
        Offscreen::shared()
    }
}

/// A folder of a test's own, removed afterwards.
pub(crate) struct Folder(pub PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("igs-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("a test folder can be made");
        Self(path)
    }

    pub(crate) fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Something on screen, as screen readers know it.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub name: String,
    pub rect: Rect,
}

pub(crate) struct Run {
    pub app: App<Pretend>,
    pub post: Post,
    events: Receiver<Event>,
    pub now: f64,
    seen: Vec<(NodeId, Seen)>,
    /// The panels wanted to be drawn again at once.
    more: bool,
}

pub(crate) fn config(dir: &Folder) -> Config {
    let mut config = Config::new(Settings::at(dir.join("data")));
    // It would copy the test program.
    config.connect = false;
    config.mac = false;
    config.downloads = Some(dir.0.clone());
    config
}

impl Run {
    pub(crate) fn start(dir: &Folder) -> Self {
        Self::with(config(dir))
    }

    pub(crate) fn with(config: Config) -> Self {
        Self::wired(|_| config)
    }

    /// For what has to post to the app from the start, such as the updater.
    pub(crate) fn wired(config: impl FnOnce(&Post) -> Config) -> Self {
        let (send, events) = mpsc::channel();
        let send = Mutex::new(send);
        let post: Post = Arc::new(move |event| {
            let _ = send
                .lock()
                .expect("no test panics while it posts")
                .send(event);
        });
        let app = App::new(config(&post), Pretend::default(), Arc::clone(&post));
        app.ctx().enable_accesskit();
        let mut run = Self {
            app,
            post,
            events,
            now: 1000.0,
            seen: Vec::new(),
            more: false,
        };
        run.app.handle(
            Event::Resized {
                width: SIZE.0,
                height: SIZE.1,
            },
            run.now,
        );
        run.app.editor_mut().set_reduced_motion(true);
        run.settle();
        run.app.editor_mut().run(Command::Fit);
        run.settle();
        run
    }

    pub(crate) fn host(&mut self) -> &mut Pretend {
        self.app.host()
    }

    pub(crate) fn tell(&mut self, event: Event) -> bool {
        self.now += 1.0;
        let used = self.app.handle(event, self.now);
        self.settle();
        used
    }

    /// One frame with what a window would tell the panels.
    pub(crate) fn frame(&mut self, events: Vec<egui::Event>) {
        self.now += 16.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(SIZE.0 as f32, SIZE.1 as f32),
            )),
            time: Some(self.now / 1000.0),
            events,
            focused: true,
            ..Default::default()
        };
        let mut out = self.app.frame(input, self.now);
        out.textures_delta.clear();
        // The window paints the canvas after the panels.
        self.app.paint(&mut SvgSurface::new(SIZE.0, SIZE.1, Flat));
        if let Some(update) = out.platform_output.accesskit_update.take() {
            self.seen = update
                .nodes
                .iter()
                .filter_map(|(id, n)| {
                    let name = n.label().or_else(|| n.value())?.to_owned();
                    let b = n.bounds()?;
                    let rect = Rect::from_min_max(
                        egui::pos2(b.x0 as f32, b.y0 as f32),
                        egui::pos2(b.x1 as f32, b.y1 as f32),
                    );
                    Some((*id, Seen { name, rect }))
                })
                .collect();
        }
        self.more = out
            .viewport_output
            .get(&ViewportId::ROOT)
            .is_some_and(|v| v.repaint_delay.is_zero());
    }

    pub(crate) fn settle(&mut self) {
        for _ in 0..10 {
            self.frame(Vec::new());
            if !self.more {
                break;
            }
        }
    }

    /// Takes what other threads have sent.
    pub(crate) fn pump(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            self.now += 1.0;
            self.app.handle(event, self.now);
        }
    }

    /// Lets time and other threads go on until this holds.
    #[track_caller]
    pub(crate) fn until(&mut self, what: &str, mut holds: impl FnMut(&mut Self) -> bool) {
        let started = Instant::now();
        loop {
            self.pump();
            if holds(self) {
                self.settle();
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "never: {what}");
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(5)) {
                self.app.handle(event, self.now);
            }
            self.now += 20.0;
            self.app.tick(self.now);
            self.settle();
        }
    }

    /// Time passes.
    pub(crate) fn wait(&mut self, milliseconds: f64) {
        self.now += milliseconds;
        self.app.tick(self.now);
        self.pump();
        self.settle();
    }

    pub(crate) fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|(_, s)| s.name.contains(text))
    }

    pub(crate) fn names(&self) -> Vec<&str> {
        self.seen.iter().map(|(_, s)| s.name.as_str()).collect()
    }

    #[track_caller]
    pub(crate) fn get(&self, name: &str) -> Seen {
        let found = self.seen.iter().find(|(_, s)| s.name == name);
        found
            .unwrap_or_else(|| panic!("nothing called {name:?}; there is {:?}", self.names()))
            .1
            .clone()
    }

    /// Presses and lets go of the left button at a place in the window.
    pub(crate) fn click_at(&mut self, x: f64, y: f64) {
        self.drag((x, y), (x, y));
    }

    #[track_caller]
    pub(crate) fn click(&mut self, name: &str) {
        let at = self.get(name).rect.center();
        self.click_at(f64::from(at.x), f64::from(at.y));
    }

    pub(crate) fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        let pointer = |at: (f64, f64), time: f64| Pointer {
            id: 1,
            kind: PointerKind::Mouse,
            at: Pt { x: at.0, y: at.1 },
            button: Button::Left,
            mods: Mods::default(),
            time,
        };
        let at = |p: (f64, f64)| egui::pos2(p.0 as f32, p.1 as f32);
        let button = |p: (f64, f64), pressed| egui::Event::PointerButton {
            pos: at(p),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // Presses a second apart are not a double click.
        self.now += 1000.0;
        let p = pointer(from, self.now);
        self.app
            .handle(Event::PointerMoved(p, vec![p.at]), self.now);
        self.frame(vec![egui::Event::PointerMoved(at(from))]);
        self.app.handle(Event::PointerDown(p), self.now);
        self.frame(vec![button(from, true)]);
        let p = pointer(to, self.now);
        self.app
            .handle(Event::PointerMoved(p, vec![p.at]), self.now);
        self.frame(vec![egui::Event::PointerMoved(at(to))]);
        self.app.handle(Event::PointerUp(p), self.now);
        self.frame(vec![button(to, false)]);
        self.settle();
    }

    /// A key, which the panels get if the app does not use it.
    pub(crate) fn key(&mut self, key: Key, mods: Mods) {
        let used = self.app.handle(Event::KeyDown(key, mods), self.now);
        let named = match key {
            Key::Escape => Some(egui::Key::Escape),
            Key::Enter => Some(egui::Key::Enter),
            _ => None,
        };
        if let Some(named) = named.filter(|_| !used) {
            self.frame(vec![egui::Event::Key {
                key: named,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.app.handle(Event::KeyUp(key), self.now);
        self.settle();
    }

    pub(crate) fn ctrl(&mut self, c: char) {
        let mods = Mods {
            ctrl: true,
            ..Mods::default()
        };
        self.key(Key::Char(c), mods);
    }

    // ---------- the diagram ----------

    /// The name of the person's diagram.
    pub(crate) fn name(&self) -> String {
        let d = self.app.editor().store().real();
        d[d.root()].name.clone()
    }

    /// Changes the diagram by renaming it.
    pub(crate) fn rename(&mut self, to: &str) {
        self.app
            .editor_mut()
            .run(Command::SetDiagramName(to.to_owned()));
        self.app.sync();
        self.settle();
    }

    // ---------- the system's windows ----------

    /// Answers the file window that was asked for last, and gives what it was.
    #[track_caller]
    pub(crate) fn choose(&mut self, path: Option<&Path>) -> FileDialog {
        let asked = self
            .host()
            .asked
            .pop()
            .expect("no file window was asked for");
        let paths = path.map(Path::to_owned).into_iter().collect();
        self.tell(Event::Chosen(asked.purpose, paths));
        asked
    }

    /// Saves to a file that has none yet, and waits for it.
    pub(crate) fn save_to(&mut self, path: &Path) {
        self.ctrl('s');
        assert_eq!(self.choose(Some(path)).purpose, Purpose::Save);
        self.until("saved", |run| !run.app.files().is_saving());
        self.until("told", |run| !run.app.files().document().is_dirty());
    }
}

/// The name of the diagram in a file.
pub(crate) fn name_in(path: &Path) -> String {
    let text = fs::read_to_string(path).expect("the diagram was written");
    let v: serde_json::Value = serde_json::from_str(&text).expect("the diagram is JSON");
    v["root"]["name"]
        .as_str()
        .expect("the root has a name")
        .to_owned()
}

/// Writes a diagram with this name, as another program would.
pub(crate) fn write_diagram(path: &Path, name: &str) {
    let text = infinigram_desk::files::sample().to_json();
    let mut v: serde_json::Value = serde_json::from_str(&text).expect("the sample is JSON");
    v["root"]["name"] = name.into();
    fs::write(path, v.to_string()).expect("the diagram can be written");
}
