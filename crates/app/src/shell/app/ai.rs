//! What AI apps ask through the MCP server, and setting them up. The answers are the editor's; this adds what needs
//! the system: pictures, files, and the line itself.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use base64::engine::general_purpose::STANDARD;
use infinigram_core::place;
use infinigram_desk::connect::Setup;
use infinigram_desk::export::{self, Existing};
use infinigram_desk::link::{self, Link, Request, Responder};
use infinigram_draw::Size;
use infinigram_editor::{Answer, PictureJob, Reply};

use super::App;
use super::export_error::ExportError;
use crate::shell::event::Event;
use crate::shell::host::Host;

/// Said when Claude Desktop does not take the extension.
const NOT_OPENED: &str = "Claude Desktop did not open. Use \"Show the file\" and drag it into the Claude Desktop window.";

/// The private line while AI apps may connect.
pub(super) struct Line {
    /// Closing this closes the line.
    _link: Link,
    requests: Receiver<Request>,
    /// Those whose answer waits for the person, by the editor's number for them.
    waiting: HashMap<u64, Responder>,
}

fn outward(a: Answer) -> link::Answer {
    link::Answer {
        text: a.text,
        image: a.image,
        error: a.error,
    }
}

impl<H: Host> App<H> {
    /// Opens or closes the line, as the person has chosen.
    pub(super) fn set_line(&mut self) {
        self.facts.claude.allowed = self.files.session().ai;
        if !self.files.session().ai {
            self.line = None;
            return;
        }
        if self.line.is_some() || !self.services {
            return;
        }
        let post = Arc::clone(&self.post);
        match Link::start(self.files.settings().dir(), move || {
            post(Event::LinkWaiting);
        }) {
            Ok((link, requests)) => {
                self.line = Some(Line {
                    _link: link,
                    requests,
                    waiting: HashMap::new(),
                });
            }
            Err(e) => eprintln!("AI apps cannot connect: {e}"),
        }
    }

    pub(super) fn allow_ai(&mut self, on: bool) {
        self.files.allow_ai(on);
        self.set_line();
        self.changed = true;
    }

    pub(super) fn connected(&mut self, setup: Setup) {
        self.facts.claude.command.clone_from(&setup.command);
        self.extension_file = Some(setup.extension);
        self.changed = true;
    }

    /// Hands the extension to Claude Desktop, or shows where it is.
    pub(super) fn extension(&mut self, show: bool) {
        let Some(file) = self.extension_file.clone() else {
            return self.toast("The extension is not ready yet. Try again in a moment.");
        };
        if show {
            self.host.show_file(&file);
        } else {
            self.host.open_file(&file);
        }
    }

    pub(super) fn not_opened(&mut self, path: &Path) {
        if self.extension_file.as_deref() == Some(path) {
            // The window for it is in the way of the notice.
            self.ui.close_connect();
            self.toast(NOT_OPENED);
        }
    }

    /// Answers what has arrived on the line.
    pub(super) fn requests(&mut self) {
        let Some(line) = &self.line else { return };
        let asked: Vec<Request> = line.requests.try_iter().collect();
        for Request { body, reply } in asked {
            // A Mac app without its window has nothing to show.
            if !self.window_open {
                reply.send(link::Answer::error(link::NO_DIAGRAM));
                continue;
            }
            self.editor
                .set_dialog_open(self.ui.in_dialog() || self.native.is_some());
            let answer = match self.editor.answer(&body, self.now) {
                Reply::Now(answer) => answer,
                Reply::Picture(job) => self.picture(&job),
                Reply::Export(job) => {
                    let file = self.html().and_then(|html| {
                        let name = {
                            let diagram = self.editor.store().real();
                            place::file_name(&diagram[diagram.root()].name)
                        };
                        let folder = self.downloads.clone().ok_or(ExportError::NoDownloads)?;
                        let existing = if job.replace {
                            Existing::Replace
                        } else {
                            Existing::Keep
                        };
                        let to = export::place_page(&html, &name, &folder, &job.path, existing)?;
                        Ok(to)
                    });
                    let file = file
                        .map(|p| p.display().to_string())
                        .map_err(|error| error.to_string());
                    self.editor
                        .exported(&job, file.as_deref().map_err(String::as_str))
                }
                Reply::Later(ticket) => {
                    if let Some(line) = &mut self.line {
                        line.waiting.insert(ticket, reply);
                    }
                    continue;
                }
            };
            // What it did is on screen before the answer goes out.
            self.sync();
            reply.send(outward(answer));
        }
        self.changed = true;
    }

    fn picture(&mut self, job: &PictureJob) -> Answer {
        use base64::Engine as _;

        let theme = self.theme();
        let Size { w, h } = PictureJob::SIZE;
        match self.png(w, h, 1.0, |editor, canvas| {
            editor.paint_picture(job, canvas, theme);
        }) {
            Ok(png) => job.answer(STANDARD.encode(png)),
            Err(why) => Answer::failed(why.to_string()),
        }
    }

    pub(super) fn answer_waiting(&mut self, ticket: u64, answer: Answer) {
        if let Some(reply) = self.line.as_mut().and_then(|l| l.waiting.remove(&ticket)) {
            reply.send(outward(answer));
        }
    }
}
