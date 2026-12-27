//! One thing asked of the running app, and the way to answer it.

use std::sync::mpsc::Sender;

use serde_json::Value;

use super::Answer;

/// One thing an AI app asks of the running app.
#[derive(Debug)]
pub struct Request {
    /// `{"tool": text, "args": object, "client": text}`. `client` is what the AI app calls itself.
    pub body: Value,
    /// Takes the answer. Dropping it closes the connection without one.
    pub reply: Responder,
}

impl Request {
    /// The name of the tool.
    #[must_use]
    pub fn tool(&self) -> &str {
        self.body["tool"].as_str().unwrap_or_default()
    }

    /// Its arguments.
    #[must_use]
    pub fn args(&self) -> &Value {
        &self.body["args"]
    }

    /// What the AI app calls itself, such as `claude-code`.
    #[must_use]
    pub fn client(&self) -> &str {
        self.body["client"].as_str().unwrap_or_default()
    }
}

/// Answers one request, later and from any thread.
#[derive(Debug)]
pub struct Responder(pub(super) Sender<Answer>);

impl Responder {
    /// Sends the answer. Nothing happens if the other side has given up.
    pub fn send(self, answer: Answer) {
        let _ = self.0.send(answer);
    }
}
