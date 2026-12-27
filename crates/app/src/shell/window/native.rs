//! The real system behind [`Host`]: its file and message windows, clipboard, browser and file manager.

use arboard::Clipboard;
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::{env, thread};

use infinigram_gpu::Offscreen;
use winit::window::Window;

use crate::shell::app::Post;
use crate::shell::event::{Clip, Event, Picture};
use crate::shell::host::{FileDialog, Host, MessageBox};

/// The graphics card's device, to draw pictures with away from the window.
pub(super) struct Card {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
}

/// What only the event loop can do, noted for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Want {
    Show,
    Close,
    Quit,
}

pub(super) struct Native {
    post: Post,
    pub window: Option<Arc<Window>>,
    pub gpu: Option<Card>,
    /// Kept for as long as the app runs: on Linux what was copied is served from here.
    clipboard: Option<Clipboard>,
    pub title: String,
    pub wants: Vec<Want>,
}

impl Native {
    pub(crate) fn new(post: Post) -> Self {
        Self {
            post,
            window: None,
            gpu: None,
            clipboard: None,
            title: String::new(),
            wants: Vec::new(),
        }
    }

    fn clipboard(&mut self) -> Option<&mut Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }

    /// Runs `open` on a thread, since it may wait for another program, and says when nothing would.
    fn opening(&self, path: PathBuf, open: impl FnOnce(&Path) -> bool + Send + 'static) {
        let post = Arc::clone(&self.post);
        let _ = thread::Builder::new().name("open".into()).spawn(move || {
            if !open(&path) {
                post(Event::NotOpened(path));
            }
        });
    }
}

/// Whether the system can show a question. Without this Linux answers "Cancel" by itself.
fn can_ask() -> bool {
    cfg!(any(windows, target_os = "macos")) || zenity()
}

fn zenity() -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join("zenity").is_file()))
}

/// Whether there is nothing that shows a window for files, so that none chosen does not mean that the person
/// closed it. Linux needs a portal or zenity, and says nothing when it has neither.
fn no_file_window() -> bool {
    if cfg!(any(windows, target_os = "macos")) || zenity() {
        return false;
    }
    // Without a session bus there is no portal to ask.
    env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() || portal_answers() == Some(false)
}

/// Whether the portal for files is there, or `None` if that cannot be found out.
fn portal_answers() -> Option<bool> {
    Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout=2",
            "--dest=org.freedesktop.portal.Desktop",
            "--object-path=/org/freedesktop/portal/desktop",
            "--method=org.freedesktop.DBus.Properties.Get",
            "org.freedesktop.portal.FileChooser",
            "version",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()
        .map(|s| s.success())
}

impl Host for Native {
    fn choose(&mut self, dialog: FileDialog) {
        let mut picker = AsyncFileDialog::new();
        if let Some(window) = &self.window {
            picker = picker.set_parent(window.as_ref());
        }
        for (name, endings) in &dialog.filters {
            picker = picker.add_filter(name, endings);
        }
        if let Some(start) = &dialog.start {
            if let Some(folder) = start.parent().filter(|p| !p.as_os_str().is_empty()) {
                picker = picker.set_directory(folder);
            }
            if let Some(name) = start.file_name().filter(|_| dialog.saves()) {
                picker = picker.set_file_name(name.to_string_lossy());
            }
        }
        // The window is asked for on this thread, which a Mac insists on; the answer is waited for on another.
        let (purpose, post) = (dialog.purpose, Arc::clone(&self.post));
        let chosen: Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>> = if dialog.saves() {
            let answer = picker.save_file();
            Box::pin(async move {
                answer
                    .await
                    .map(|f| f.path().to_owned())
                    .into_iter()
                    .collect()
            })
        } else if dialog.many() {
            let answer = picker.pick_files();
            Box::pin(async move {
                let files = answer.await.unwrap_or_default();
                files.iter().map(|f| f.path().to_owned()).collect()
            })
        } else {
            let answer = picker.pick_file();
            Box::pin(async move {
                answer
                    .await
                    .map(|f| f.path().to_owned())
                    .into_iter()
                    .collect()
            })
        };
        let spawned = thread::Builder::new().name("dialog".into()).spawn(move || {
            let paths = pollster::block_on(chosen);
            let none = paths.is_empty();
            post(Event::Chosen(purpose, paths));
            if none && no_file_window() {
                post(Event::NoFileWindow);
            }
        });
        if spawned.is_err() {
            (self.post)(Event::Chosen(purpose, Vec::new()));
        }
    }

    fn question(&mut self, question: MessageBox) {
        let about = question.about;
        if !can_ask() {
            (self.post)(Event::Answered(about, None));
            return;
        }
        let [a, b, c] = question.buttons.map(str::to_owned);
        let text = if question.detail.is_empty() {
            question.message
        } else {
            format!("{}\n\n{}", question.message, question.detail)
        };
        let mut dialog = AsyncMessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Infinigram")
            .set_description(text)
            .set_buttons(MessageButtons::YesNoCancelCustom(a, b, c));
        if let Some(window) = &self.window {
            dialog = dialog.set_parent(window.as_ref());
        }
        let answer = dialog.show();
        let (buttons, cancel, post) = (question.buttons, question.cancel, Arc::clone(&self.post));
        let spawned = thread::Builder::new()
            .name("question".into())
            .spawn(move || {
                let button = match pollster::block_on(answer) {
                    MessageDialogResult::Yes => 0,
                    MessageDialogResult::No => 1,
                    MessageDialogResult::Custom(said) => {
                        buttons.iter().position(|b| *b == said).unwrap_or(cancel)
                    }
                    _ => cancel,
                };
                post(Event::Answered(about, Some(button)));
            });
        if spawned.is_err() {
            (self.post)(Event::Answered(about, None));
        }
    }

    fn set_clipboard(&mut self, text: &str) {
        if let Some(clipboard) = self.clipboard() {
            let _ = clipboard.set_text(text);
        }
    }

    fn read_clipboard(&mut self) {
        let mut clip = Clip::default();
        if let Some(clipboard) = self.clipboard() {
            clip.files = clipboard.get().file_list().unwrap_or_default();
            if clip.files.is_empty() {
                clip.image = clipboard.get_image().ok().and_then(|i| {
                    Some(Picture {
                        width: u32::try_from(i.width).ok()?,
                        height: u32::try_from(i.height).ok()?,
                        rgba: i.bytes.into_owned(),
                    })
                });
                clip.text = clipboard.get_text().ok();
            }
        }
        (self.post)(Event::Clipboard(clip));
    }

    fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
        if let Some(window) = &self.window {
            window.set_title(title);
        }
    }

    fn open_url(&mut self, url: &str) {
        // Only the web: nothing on the disk is run by way of a link.
        if url.starts_with("https://") {
            let _ = open::that_detached(url);
        }
    }

    fn open_file(&mut self, path: &Path) {
        self.opening(path.to_owned(), |p| open::that(p).is_ok());
    }

    fn show_file(&mut self, path: &Path) {
        if cfg!(windows) {
            let mut select = OsString::from("/select,");
            select.push(path);
            let _ = Command::new("explorer").arg(select).spawn();
        } else if cfg!(target_os = "macos") {
            let _ = Command::new("open").arg("-R").arg(path).spawn();
        } else if let Some(folder) = path.parent() {
            let _ = open::that_detached(folder);
        }
    }

    fn focus_window(&mut self) {
        if let Some(window) = &self.window {
            window.set_minimized(false);
            window.focus_window();
        }
    }

    fn close_window(&mut self) {
        self.wants.push(Want::Close);
    }

    fn show_window(&mut self) {
        self.wants.push(Want::Show);
    }

    fn quit(&mut self) {
        self.wants.push(Want::Quit);
    }

    fn offscreen(&mut self) -> Result<Offscreen, infinigram_gpu::Error> {
        match &self.gpu {
            Some(card) => Ok(Offscreen::on(
                card.device.clone(),
                card.queue.clone(),
                card.name.clone(),
            )),
            None => Offscreen::new(),
        }
    }
}
