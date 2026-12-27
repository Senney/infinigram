//! Answers what AI apps ask through the MCP server. The request forms are those of `mcp/server.ts`, as
//! `electron/link.ts` hands them on. Making pictures and writing files is left to the window. Ported from
//! `src/link.ts`.

use std::sync::Arc;

use std::error::Error;
use std::fmt;

use infinigram_core::ask::{self, LocateError};
use infinigram_core::model::{BoxId, Diagram, Id};
use infinigram_core::propose::{self, ProposeError};
use infinigram_draw::{Size, Surface};
use infinigram_scene::{Painter, Scene, Style, Theme};
use serde_json::{Value, json};

use crate::review::State;
use crate::{Editor, Effect};

const FAILED: &str = "That did not work.";

/// Why a request is turned down. It is shown to the AI app.
#[derive(Debug)]
enum Refusal {
    /// The person is in the middle of something.
    Busy,
    /// Another suggestion is waiting, and this one was not to take its place.
    StillWaiting,
    /// A suggestion without changes.
    NoChanges,
    /// A request that this version does not have.
    Unknown,
    /// The suggestion was taken and then was not there. This would be a fault here.
    Lost,
    /// The box a request names was not found.
    NotFound(LocateError),
    /// The suggested changes cannot be read or made.
    Unfit(ProposeError),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound(error) => return error.fmt(f),
            Self::Unfit(error) => return error.fmt(f),
            Self::Busy => "The person is in the middle of something in the app. Try again later.",
            Self::StillWaiting => {
                "A suggestion is still waiting for the person. Set replace to true to put this one in its place, or wait for their answer."
            }
            Self::NoChanges => "There are no changes in that.",
            Self::Unknown => {
                "This version of the app does not know that request. Update the app or the MCP server."
            }
            Self::Lost => FAILED,
        })
    }
}

impl Error for Refusal {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        // The text of what is held is this one's, so the chain goes on from there.
        match self {
            Self::NotFound(error) => error.source(),
            Self::Unfit(error) => error.source(),
            _ => None,
        }
    }
}

impl From<LocateError> for Refusal {
    fn from(error: LocateError) -> Self {
        Self::NotFound(error)
    }
}

impl From<ProposeError> for Refusal {
    fn from(error: ProposeError) -> Self {
        Self::Unfit(error)
    }
}

/// What goes back to the AI app.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// Words for it.
    pub text: String,
    /// A PNG in base64.
    pub image: Option<String>,
    /// The request failed, and `text` says why.
    pub error: bool,
}

impl Answer {
    fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            image: None,
            error: false,
        }
    }

    /// A request that failed, such as when a picture could not be made.
    pub fn failed(why: impl Into<String>) -> Self {
        let mut text = why.into();
        if text.is_empty() {
            text = FAILED.into();
        }
        Self {
            text,
            image: None,
            error: true,
        }
    }

    /// The form that the MCP server reads.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut value = json!({ "text": self.text });
        if let Some(image) = &self.image {
            value["image"] = image.as_str().into();
        }
        if self.error {
            value["error"] = true.into();
        }
        value
    }
}

/// A picture that was asked for. Paint it with [`Editor::paint_picture`], then answer with [`PictureJob::answer`].
#[derive(Clone, Debug, PartialEq)]
pub struct PictureJob {
    of: Id,
    /// It shows the suggestion that is waiting.
    suggested: bool,
    /// What goes with the picture.
    pub text: String,
}

impl PictureJob {
    /// The width and height of the picture.
    pub const SIZE: Size = Size {
        w: 1200.0,
        h: 800.0,
    };

    /// The answer, with the PNG in base64.
    #[must_use]
    pub fn answer(&self, png: String) -> Answer {
        Answer {
            image: Some(png),
            ..Answer::text(self.text.as_str())
        }
    }
}

/// The whole diagram is to be saved as a page. Write the file (`path`, or a new one in the Downloads folder when
/// that is empty), then call [`Editor::exported`].
#[derive(Clone, Debug, PartialEq)]
pub struct ExportJob {
    /// Who asked.
    pub who: String,
    /// Where they want it, or nothing.
    pub path: String,
    /// Whether a file that is there may be written over.
    pub replace: bool,
}

/// What to do about a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// Send this.
    Now(Answer),
    /// Make a picture first.
    Picture(PictureJob),
    /// Write a file first.
    Export(ExportJob),
    /// The answer comes as [`Effect::Answer`] with this number, from a later call.
    Later(u64),
}

#[derive(Debug)]
pub(crate) struct Waiting {
    ticket: u64,
    /// When to answer at the latest.
    pub until: f64,
}

fn who(client: &str) -> String {
    match client {
        "claude-code" => "Claude Code".into(),
        "claude-ai" => "Claude Desktop".into(),
        "" => "An AI app".into(),
        other => other.chars().take(40).collect(),
    }
}

/// A value as JavaScript's `Number` reads it.
fn number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(words) if words.trim().is_empty() => 0.0,
        Value::String(words) => words.trim().parse().unwrap_or(f64::NAN),
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::Null | Value::Array(_) | Value::Object(_) => f64::NAN,
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(words) => !words.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The box a request means, or the outermost one when it names none.
fn at(diagram: &Diagram, value: &Value) -> Result<BoxId, LocateError> {
    let name = text(value);
    if name.trim().is_empty() {
        Ok(diagram.root())
    } else {
        ask::locate(diagram, name)
    }
}

impl Editor {
    /// Answers `{"tool": …, "args": {…}, "client": …}`. `now` is in milliseconds, as for [`Editor::tick`].
    pub fn answer(&mut self, request: &Value, now: f64) -> Reply {
        let tool = text(&request["tool"]);
        let args = &request["args"];
        let client = text(&request["client"]);
        self.answer_tool(tool, args, client, now)
            .unwrap_or_else(|why| Reply::Now(Answer::failed(why.to_string())))
    }

    fn answer_tool(
        &mut self,
        tool: &str,
        args: &Value,
        client: &str,
        now: f64,
    ) -> Result<Reply, Refusal> {
        let diagram = self.store.real();
        let said = |text: String| Ok(Reply::Now(Answer::text(text)));
        match tool {
            "outline" => {
                let depth = number(&args["depth"]);
                let depth = if depth.is_nan() || depth == 0.0 {
                    2.0
                } else {
                    depth
                };
                let depth = depth.clamp(1.0, 6.0).ceil() as usize;
                said(ask::outline(diagram, at(diagram, &args["box"])?, depth))
            }
            "find" => said(ask::find(
                diagram,
                text(&args["text"]),
                args["type"].as_str(),
            )),
            "read" => said(ask::read(diagram, at(diagram, &args["box"])?)),
            "picture" => {
                let plan = self.review.waiting().map(|suggestion| &suggestion.plan);
                let shown = plan.map_or(diagram, |p| &p.diagram);
                let node = at(shown, &args["box"])?;
                let mut about = ask::path_of(shown, node);
                about.push_str(if plan.is_some() {
                    ". This includes the suggestion that is waiting, marked + ~ → and ×."
                } else {
                    "."
                });
                Ok(Reply::Picture(PictureJob {
                    of: Arc::clone(&shown[node].id),
                    suggested: plan.is_some(),
                    text: about,
                }))
            }
            "show" => {
                let node = at(diagram, &args["box"])?;
                if self.drag.is_some() || self.dialog {
                    return Err(Refusal::Busy);
                }
                let shown = self.store.diagram();
                let seen = shown
                    .find(&diagram[node].id)
                    .unwrap_or_else(|| shown.root());
                let reply = format!("The app now shows {}.", ask::tag(diagram, node));
                self.fly_to(seen);
                said(reply)
            }
            "suggest_changes" => {
                if self.review.waiting().is_some() && !truthy(&args["replace"]) {
                    return Err(Refusal::StillWaiting);
                }
                let changes = &args["changes"];
                if changes.as_array().is_none_or(Vec::is_empty) {
                    return Err(Refusal::NoChanges);
                }
                let edits = propose::parse_edits(changes)?;
                self.suggest(edits, text(&args["summary"]), &who(client))?;
                let Some(suggestion) = &self.review.last else {
                    return Err(Refusal::Lost);
                };
                let lines: Vec<String> = suggestion
                    .plan
                    .lines
                    .iter()
                    .map(|l| format!("- {l}"))
                    .collect();
                let notes: String = suggestion
                    .plan
                    .notes
                    .iter()
                    .flat_map(|l| [l.as_str(), "\n"])
                    .collect();
                said(format!(
                    "Suggestion {} is now shown in the app. The diagram has not changed: the person has to accept it.\n{}\n{notes}\nUse picture to check how it looks, and suggestion_status to see what the person decides.",
                    suggestion.id,
                    lines.join("\n")
                ))
            }
            "suggestion_status" => {
                let seconds = number(&args["wait_seconds"]);
                let seconds = if seconds.is_nan() { 0.0 } else { seconds };
                let seconds = seconds.clamp(0.0, 50.0);
                if seconds > 0.0 && self.review.waiting().is_some() {
                    self.tickets += 1;
                    self.waiting.push(crate::answer::Waiting {
                        ticket: self.tickets,
                        until: now + seconds * 1000.0,
                    });
                    Ok(Reply::Later(self.tickets))
                } else {
                    said(self.status())
                }
            }
            "export_html" => Ok(Reply::Export(ExportJob {
                who: who(client),
                path: text(&args["path"]).trim().to_owned(),
                replace: args["replace"] == Value::Bool(true),
            })),
            _ => Err(Refusal::Unknown),
        }
    }

    /// What became of the last suggestion.
    fn status(&self) -> String {
        let Some(suggestion) = &self.review.last else {
            return "Nothing has been suggested since the app was opened.".into();
        };
        let what = match suggestion.state {
            State::Waiting => "is waiting for the person to accept or reject it in the app. The diagram has not changed.".into(),
            State::Accepted => "was accepted. The diagram now has those changes.".into(),
            State::Rejected => "was rejected. The diagram did not change. Ask the person what they would like instead.".into(),
            State::Dropped => format!("is gone, and the diagram did not change. {}", suggestion.fate),
        };
        format!("Suggestion {} {what}", suggestion.id)
    }

    fn send_status(&mut self, ticket: u64) {
        let answer = Answer::text(self.status());
        self.effect(Effect::Answer { ticket, answer });
    }

    /// The person decided: whoever waits for that hears it.
    pub(crate) fn answer_decided(&mut self) {
        for waiting in std::mem::take(&mut self.waiting) {
            self.send_status(waiting.ticket);
        }
    }

    pub(crate) fn answer_due(&mut self, now: f64) {
        while let Some(i) = self.waiting.iter().position(|waiting| now >= waiting.until) {
            let waiting = self.waiting.remove(i);
            self.send_status(waiting.ticket);
        }
    }

    /// The page asked for was written as `file`, or could not be.
    pub fn exported(&mut self, job: &ExportJob, file: Result<&str, &str>) -> Answer {
        match file {
            Ok(file) => {
                self.notice(format!("{} saved this diagram as {file}", job.who));
                let pending = if self.waiting_suggestion() {
                    " The suggestion that is waiting is not in it."
                } else {
                    ""
                };
                Answer::text(format!(
                    "Saved the whole diagram as {file}. It opens in any browser, offline, and cannot be edited.{pending}"
                ))
            }
            Err(why) => Answer::failed(why),
        }
    }

    /// Draws a picture that was asked for, [`PictureJob::SIZE`] in size: a box filling it, with what a waiting
    /// suggestion would change marked.
    pub fn paint_picture<S: Surface + ?Sized>(
        &mut self,
        job: &PictureJob,
        surface: &mut S,
        theme: Theme,
    ) {
        let plan = self
            .review
            .waiting()
            .map(|s| &s.plan)
            .filter(|_| job.suggested);
        let diagram = plan.map_or_else(|| self.store.real(), |p| &p.diagram);
        let node = diagram.find(&job.of).unwrap_or_else(|| diagram.root());
        let Size { w, h } = PictureJob::SIZE;
        let mut scene = Scene::new(
            diagram,
            infinigram_scene::picture_camera(diagram, node, w, h),
            w,
            h,
        );
        scene.marks = plan.map(|p| &p.marks);
        Painter::default().paint(surface, &scene, &Style::new(theme));
    }

    /// The width and height of an SVG or PNG of what is on screen.
    pub fn export_size(&self) -> Size {
        Size {
            w: self.view.w.round(),
            h: self.view.h.round(),
        }
    }

    /// Draws what is on screen for a picture file: without the selection or anything else of the editor's.
    pub fn paint_export<S: Surface + ?Sized>(&mut self, surface: &mut S, theme: Theme) {
        let diagram = self.store.diagram();
        let Size { w, h } = self.export_size();
        let mut scene = Scene::new(diagram, self.view.camera, w, h);
        scene.marks = self.review.marks(&self.store);
        Painter::default().paint(surface, &scene, &Style::new(theme));
    }
}
