//! Opening, saving, leaving and exporting.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{fmt, fs};

use infinigram_core::model::Asset;
use infinigram_core::store::Changes;
use infinigram_desk::export::{self, PNG_SCALE, PictureError};
use infinigram_desk::files::document::{self, CHANGED_BUTTONS, CHANGED_DETAIL, CLOSING};
use infinigram_desk::files::pictures::{self, AssetError, FileKind};
use infinigram_desk::files::{self, Event as Written, SaveKind, SaveStep, session};
use infinigram_draw::{Pt, Size};
use infinigram_editor::{Editor, ExportKind, Incoming};
use infinigram_gpu::{Canvas, Image, Offscreen};

use super::export_error::ExportError;
use super::{App, Pictures, app};
use crate::shell::event::{Clip, Picture};
use crate::shell::host::{About, FileDialog, Host, MessageBox, Purpose};
use crate::shell::page::{self};
use crate::ui::Unsaved;

/// What the editor says when something would change the diagram while a suggestion is shown.
const BLOCKED: &str =
    "Accept or reject the suggested changes first, or press Hide to keep editing.";

/// What Linux without a portal or zenity is told, where a file window should have opened.
pub(super) const NO_FILE_WINDOW: &str =
    "No file window could be opened. Install zenity, or your desktop's xdg-desktop-portal.";

/// What is to happen once the diagram on screen may be left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Then {
    Close,
    Blank,
    BlankWithSql,
    Sample,
    ChooseOpen,
    Open(PathBuf),
    /// A diagram dropped or pasted: it is read, and belongs to no file.
    Dropped(PathBuf),
}

/// What takes the place of the diagram on screen.
#[derive(Clone, Copy)]
enum Replacement {
    Blank,
    Sample,
}

/// The box of the system's that is open, and what its answer is for.
pub(super) enum Native {
    Open,
    Save(Option<Then>),
    Export(Vec<u8>),
    Sql,
    Icons,
    Changed(PathBuf, Option<Then>),
    Closing,
}

impl<H: Host> App<H> {
    fn loaded(&mut self) {
        self.seen = self.editor.store().real().rev();
        self.ui.close_start();
        self.changed = true;
    }

    /// Does `then` at once, or after asking what to do with unsaved changes.
    pub(super) fn leave(&mut self, then: Then) {
        if !self.files.document().is_dirty() {
            return self.proceed(then);
        }
        // One question at a time.
        if self.leaving.is_some() {
            return;
        }
        self.leaving = Some(then);
        self.ui.ask_unsaved();
        self.changed = true;
    }

    pub(super) fn unsaved(&mut self, answer: Unsaved) {
        let Some(then) = self.leaving.take() else {
            return;
        };
        match answer {
            Unsaved::Save => self.save(SaveKind::Save, Some(then)),
            Unsaved::Discard => {
                if then == Then::Close {
                    self.files.discard();
                }
                self.proceed(then);
            }
            Unsaved::Cancel => self.called_off(Some(&then)),
        }
    }

    fn proceed(&mut self, then: Then) {
        match then {
            Then::Close => self.close_now(),
            Then::Blank => self.replace(Replacement::Blank),
            Then::BlankWithSql => {
                self.replace(Replacement::Blank);
                self.ui.open_sql("", "Database");
            }
            Then::Sample => self.replace(Replacement::Sample),
            Then::ChooseOpen => {
                self.native = Some(Native::Open);
                self.host.choose(FileDialog {
                    purpose: Purpose::Open,
                    filters: diagrams(),
                    start: None,
                });
            }
            Then::Open(path) => self.open(&path),
            Then::Dropped(path) => self.open_dropped(&path),
        }
    }

    /// Another diagram, of no file, takes this one's place.
    fn replace(&mut self, with: Replacement) {
        self.files.forget();
        match with {
            Replacement::Sample => self.editor.open(files::sample(), Changes::Saved),
            Replacement::Blank => self.editor.new_diagram(),
        }
        self.files.keep(self.editor.store().real().clone());
        self.loaded();
    }

    fn open(&mut self, path: &Path) {
        match self.files.open(path) {
            Ok(diagram) => {
                self.editor.open(diagram, Changes::Saved);
                self.loaded();
                self.refresh_recent();
                let name = self.files.document().name();
                self.toast(format!("Opened {name}"));
            }
            Err(why) => self.toast(why.to_string()),
        }
    }

    fn open_dropped(&mut self, path: &Path) {
        let name = session::base_name(path);
        let read = fs::read(path)
            .map_err(|_| "That file could not be opened.".to_owned())
            .and_then(|bytes| document::parse(&name, &bytes).map_err(|error| error.to_string()));
        match read {
            Ok(diagram) => {
                self.editor.open(diagram, Changes::Saved);
                self.files.forget();
                self.files.keep(self.editor.store().real().clone());
                self.loaded();
                self.toast(format!("Opened {name}"));
            }
            Err(why) => self.toast(why),
        }
    }

    // ---------- saving ----------

    pub(super) fn save(&mut self, kind: SaveKind, then: Option<Then>) {
        if self.native.is_some() {
            return self.called_off(then.as_ref());
        }
        let name = export::suggested_name(self.editor.store().real(), "izd");
        match self.files.save_step(kind, &name) {
            // One is being written already.
            None => self.called_off(then.as_ref()),
            Some(SaveStep::Write(path)) => self.write(&path, then),
            Some(SaveStep::AskWhere(start)) => self.ask_where(start, then),
            Some(SaveStep::ChangedElsewhere { path, message }) => {
                self.native = Some(Native::Changed(path, then));
                self.host.question(MessageBox {
                    about: About::ChangedElsewhere,
                    message,
                    detail: CHANGED_DETAIL.to_owned(),
                    buttons: CHANGED_BUTTONS,
                    default: 1,
                    cancel: 2,
                });
            }
        }
    }

    fn ask_where(&mut self, start: PathBuf, then: Option<Then>) {
        self.native = Some(Native::Save(then));
        self.host.choose(FileDialog {
            purpose: Purpose::Save,
            filters: diagrams(),
            start: Some(start),
        });
    }

    fn write(&mut self, to: &Path, then: Option<Then>) {
        self.after_save = then;
        let snapshot = self.editor.store().real().clone();
        self.files.save_to(to, snapshot);
    }

    /// Something that waited for a save will not happen.
    fn called_off(&mut self, then: Option<&Then>) {
        self.updates.stay();
        if then == Some(&Then::Close) {
            self.quitting = false;
        }
    }

    pub(super) fn files_done(&mut self) {
        for event in self.files.poll() {
            match event {
                Written::Saved { name } => {
                    // Unless something changed while it was being written.
                    if !self.files.document().is_dirty() {
                        self.editor.mark_saved();
                    }
                    self.refresh_recent();
                    self.toast(format!("Saved {name}"));
                    if let Some(then) = self.after_save.take() {
                        self.proceed(then);
                    }
                }
                Written::NotSaved(why) => {
                    self.toast(why);
                    let then = self.after_save.take();
                    self.called_off(then.as_ref());
                }
                Written::Exported { name } => self.toast(format!("Saved {name}")),
                Written::NotExported(why) => self.toast(why),
            }
        }
    }

    // ---------- pictures and pages ----------

    /// Draws `width` by `height` points and gives the PNG.
    pub(super) fn png(
        &mut self,
        width: f64,
        height: f64,
        scale: f64,
        paint: impl FnOnce(&mut Editor, &mut Canvas),
    ) -> Result<Vec<u8>, PictureError> {
        // The editor is borrowed by the drawing while the device is borrowed from the app.
        let device = offscreen(&mut self.offscreen, &mut self.host, self.now)?;
        let editor = &mut self.editor;
        let image: Image = device.render(width, height, scale, |canvas| paint(editor, canvas))?;
        export::encode_png(&image)
    }

    fn svg(&mut self) -> Result<Vec<u8>, PictureError> {
        let theme = self.theme();
        let Size { w, h } = self.editor.export_size();
        let device = offscreen(&mut self.offscreen, &mut self.host, self.now)?;
        let editor = &mut self.editor;
        let diagram = editor.diagram().clone();
        let text = export::svg_with(&diagram, w, h, &mut device.canvas, |out| {
            editor.paint_export(out, theme);
        });
        Ok(text.into_bytes())
    }

    /// The person's own diagram as one page.
    pub(super) fn html(&self) -> Result<String, ExportError> {
        let parts = self.page.as_ref().ok_or(ExportError::NoPage)?;
        Ok(page::assemble(
            parts,
            self.editor.store().real(),
            None,
            None,
        ))
    }

    pub(super) fn export(&mut self, kind: ExportKind) {
        if self.native.is_some() {
            return;
        }
        self.editor.commit_text();
        let (ending, data) = match kind {
            ExportKind::Svg => ("svg", self.svg().map_err(ExportError::from)),
            ExportKind::Png => {
                let theme = self.theme();
                let Size { w, h } = self.editor.export_size();
                let data = self.png(w, h, PNG_SCALE, |editor, g| editor.paint_export(g, theme));
                ("png", data.map_err(ExportError::from))
            }
            ExportKind::Html => ("html", self.html().map(String::into_bytes)),
        };
        match data {
            Ok(data) => {
                let name = export::suggested_name(self.editor.diagram(), ending);
                self.native = Some(Native::Export(data));
                self.host.choose(FileDialog {
                    purpose: Purpose::Export,
                    filters: vec![(export::kind_name(ending), vec![ending])],
                    start: Some(name.into()),
                });
            }
            Err(why) => self.toast(format!("Not exported: {why}")),
        }
    }

    // ---------- answers from the system ----------

    pub(super) fn choose_sql(&mut self) {
        self.native = Some(Native::Sql);
        self.host.choose(FileDialog {
            purpose: Purpose::Sql,
            filters: vec![("Database schema".to_owned(), vec!["sql", "ddl"])],
            start: None,
        });
    }

    pub(super) fn choose_icons(&mut self) {
        self.native = Some(Native::Icons);
        self.host.choose(FileDialog {
            purpose: Purpose::Icons,
            filters: vec![(
                "Pictures and icon libraries".to_owned(),
                vec![
                    "svg",
                    "png",
                    "jpg",
                    "jpeg",
                    "gif",
                    "webp",
                    "bmp",
                    "excalidrawlib",
                ],
            )],
            start: None,
        });
    }

    pub(super) fn chosen(&mut self, purpose: Purpose, paths: &[PathBuf]) {
        let first = paths.first().cloned();
        match (purpose, self.native.take()) {
            (Purpose::Open, Some(Native::Open)) => {
                if let Some(path) = first {
                    self.open(&path);
                }
            }
            (Purpose::Save, Some(Native::Save(then))) => match first {
                Some(path) => self.write(&path, then),
                None => self.called_off(then.as_ref()),
            },
            (Purpose::Export, Some(Native::Export(data))) => {
                if let Some(path) = first {
                    self.files.export_to(&path, data);
                }
            }
            (Purpose::Sql, Some(Native::Sql)) => {
                if let Some(path) = first {
                    self.read_sql(&path);
                }
            }
            (Purpose::Icons, Some(Native::Icons)) => self.add_icons(paths, None),
            // Not the box that is open.
            (_, open) => self.native = open,
        }
    }

    pub(super) fn answered(&mut self, about: About, button: Option<usize>) {
        match (about, self.native.take()) {
            (About::ChangedElsewhere, Some(Native::Changed(path, then))) => match button {
                Some(0) => self.write(&path, then),
                Some(1) => self.ask_where(path, then),
                // With no box to ask in, the save window does the asking: nothing is replaced unseen.
                None => {
                    let name = session::base_name(&path);
                    self.toast(format!("{name} was changed by another program."));
                    self.ask_where(path, then);
                }
                Some(_) => self.called_off(then.as_ref()),
            },
            (About::Closing, Some(Native::Closing)) => match button {
                Some(0) => self.save(SaveKind::Save, Some(Then::Close)),
                Some(1) => {
                    self.files.discard();
                    self.close_now();
                }
                // The panels can ask the same.
                None => self.leave(Then::Close),
                Some(_) => self.called_off(Some(&Then::Close)),
            },
            (_, open) => self.native = open,
        }
    }

    // ---------- files that arrive ----------

    fn read_sql(&mut self, path: &Path) {
        match fs::read(path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                let name = path.file_stem().map(|n| n.to_string_lossy().into_owned());
                self.ui
                    .open_sql(&text, name.as_deref().unwrap_or("Database"));
                self.changed = true;
            }
            Err(_) => self.toast(format!("{} could not be found.", session::base_name(path))),
        }
    }

    /// Files dropped or pasted onto the canvas.
    pub(super) fn take_files(&mut self, paths: &[PathBuf], at: Pt) {
        let of = |kind| paths.iter().find(|p| pictures::kind_of(p) == kind).cloned();
        if let Some(diagram) = of(FileKind::Diagram) {
            if self.native.is_none() {
                self.leave(Then::Dropped(diagram));
            }
        } else if self.editor.store().suggesting() {
            self.toast(BLOCKED);
        } else if let Some(sql) = of(FileKind::Sql) {
            self.read_sql(&sql);
        } else {
            self.add_icons(paths, Some(at));
        }
    }

    fn add_icons(&mut self, paths: &[PathBuf], at: Option<Pt>) {
        let mut incoming = Vec::new();
        for path in paths {
            let name = session::base_name(path);
            let lower = name.to_lowercase();
            // The editor reads these itself. Pixel pictures are made ready here.
            #[expect(
                clippy::case_sensitive_file_extension_comparisons,
                reason = "the name is already in lower case"
            )]
            let as_text = lower.ends_with(".svg") || lower.ends_with(".excalidrawlib");
            if !as_text && pictures::kind_of(path) != FileKind::Picture {
                incoming.push(Incoming::Text {
                    file: name,
                    text: String::new(),
                });
                continue;
            }
            let Ok(bytes) = fs::read(path) else {
                self.toast(format!("{name} could not be found."));
                continue;
            };
            if as_text {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                incoming.push(Incoming::Text { file: name, text });
            } else {
                match pictures::picture_asset(path, &bytes) {
                    Ok(asset) => incoming.push(Incoming::Picture(asset)),
                    Err(why) => self.toast(why.to_string()),
                }
            }
        }
        if !incoming.is_empty() {
            self.editor.add_pictures(incoming, at);
        }
    }

    pub(super) fn pasted(&mut self, clip: Clip) {
        // A field or dialog pastes for itself.
        if self.ui.typing(&self.ctx) || self.ui.in_dialog() || self.native.is_some() {
            return;
        }
        if !clip.files.is_empty() {
            self.take_files(&clip.files, self.pointer);
        } else if let Some(picture) = clip.image {
            if self.editor.store().suggesting() {
                return self.toast(BLOCKED);
            }
            match pasted_picture(picture) {
                Ok(asset) => self
                    .editor
                    .add_pictures(vec![Incoming::Picture(asset)], Some(self.pointer)),
                Err(why) => self.toast(why.to_string()),
            }
        } else if let Some(text) = clip.text {
            self.editor.paste_text(&text);
        }
    }

    pub(super) fn second(&mut self, files: Vec<PathBuf>) {
        if !self.window_open {
            self.reopen();
        }
        self.host.focus_window();
        for path in files {
            if self.native.is_none() {
                self.leave(Then::Open(path));
            }
        }
    }

    // ---------- closing ----------

    pub(super) fn close_requested(&mut self) {
        if !self.window_open {
            return;
        }
        // What is being typed on the canvas is part of the work.
        self.editor.commit_text();
        self.sync();
        if !self.files.document().is_dirty() {
            return self.close_now();
        }
        if self.native.is_some() {
            return;
        }
        // The question takes the place of one that waits in the panels.
        self.leaving = None;
        self.native = Some(Native::Closing);
        self.host.question(MessageBox {
            about: About::Closing,
            message: CLOSING.message.to_owned(),
            detail: CLOSING.detail.to_owned(),
            buttons: CLOSING.buttons,
            default: 0,
            cancel: 2,
        });
    }

    pub(super) fn quit_requested(&mut self) {
        self.quitting = true;
        if self.window_open {
            self.close_requested();
        } else {
            self.quit();
        }
    }

    fn close_now(&mut self) {
        self.window_open = false;
        self.files.flush();
        // A Mac app stays without its window, unless it is on its way out.
        if self.quitting || !self.mac || self.updates.restarting() {
            self.quit();
        } else {
            self.host.close_window();
        }
    }

    fn quit(&mut self) {
        self.finish();
        self.host.quit();
    }

    /// The Mac's window comes back, with what a new start would bring back.
    pub(super) fn reopen(&mut self) {
        if self.window_open || self.finished {
            return self.host.focus_window();
        }
        self.window_open = true;
        self.files.flush();
        let (files, restored) = app::start_files(self.files.settings().clone(), &self.post);
        self.files = files;
        self.leaving = None;
        self.after_save = None;
        self.native = None;
        self.restore(restored);
        self.host.show_window();
        // The new one has not been told its name yet.
        self.title.clear();
    }
}

fn diagrams() -> Vec<(String, Vec<&'static str>)> {
    vec![(export::kind_name("izd"), vec!["izd", "json"])]
}

/// A picture from the clipboard as an icon, named as a browser names a pasted one.
fn pasted_picture(p: Picture) -> Result<Asset, PasteError> {
    let bytes = export::encode_png(&Image {
        width: p.width,
        height: p.height,
        rgba: p.rgba,
    })
    .map_err(PasteError::Encode)?;
    pictures::picture_asset(Path::new("image.png"), &bytes).map_err(PasteError::Asset)
}

/// Why a picture from the clipboard is not taken.
#[derive(Debug)]
enum PasteError {
    Encode(PictureError),
    Asset(AssetError),
}

impl fmt::Display for PasteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encode(error) => error.fmt(f),
            Self::Asset(error) => error.fmt(f),
        }
    }
}

impl Error for PasteError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        // The text of what is held is this one's, so the chain goes on from there.
        match self {
            Self::Encode(error) => error.source(),
            Self::Asset(error) => error.source(),
        }
    }
}

/// The device that draws pictures, opened when first needed. It takes the fields it needs, so that the editor can be
/// borrowed beside it.
fn offscreen<'app, H: Host>(
    slot: &'app mut Option<Pictures>,
    host: &mut H,
    now: f64,
) -> Result<&'app mut Offscreen, PictureError> {
    let pictures = match slot {
        Some(pictures) => pictures,
        none @ None => none.insert(Pictures {
            device: host.offscreen()?,
            used: now,
        }),
    };
    pictures.used = now;
    Ok(&mut pictures.device)
}
