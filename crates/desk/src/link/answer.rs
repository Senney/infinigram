//! What goes back to the AI app, and the texts that are said when it cannot.

use super::json;
use serde_json::{Value, json};

/// Said when there is no app to reach, or it does not let AI apps connect.
pub const CLOSED: &str = "Infinigram is not open, or it does not let AI apps connect. Ask the person to open the app, and to check Menu, then Connect Claude.";

/// Said when an answer takes too long.
pub const LATE: &str = "The diagram app did not answer in time.";

/// Said by the app when it cannot look at a diagram at the moment.
pub const NO_DIAGRAM: &str = "No diagram is open in Infinigram.";

/// Said by the app when asked for a tool it does not have, by a newer MCP server.
pub const UNKNOWN_REQUEST: &str =
    "This version of the app does not know that request. Update the app or the MCP server.";

/// What goes back to the AI app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// The words.
    pub text: String,
    /// A PNG, in base64.
    pub image: Option<String>,
    /// Whether it did not work.
    pub error: bool,
}

impl Answer {
    /// Words that answer a request.
    pub fn ok(text: impl Into<String>) -> Self {
        Answer {
            text: text.into(),
            ..Answer::default()
        }
    }

    /// Why a request did not work.
    pub fn error(text: impl Into<String>) -> Self {
        Answer {
            text: text.into(),
            image: None,
            error: true,
        }
    }

    pub(super) fn to_line(&self) -> String {
        let mut message = json!({ "text": self.text });
        if let Some(image) = &self.image {
            message["image"] = json!(image);
        }
        if self.error {
            message["error"] = json!(true);
        }
        format!("{message}\n")
    }

    pub(super) fn from_line(line: &[u8]) -> Option<Answer> {
        let message = json::parse_json(&String::from_utf8_lossy(line))?;
        Some(Answer {
            text: message.get("text")?.as_str()?.to_owned(),
            image: message
                .get("image")
                .and_then(Value::as_str)
                .filter(|data| !data.is_empty())
                .map(str::to_owned),
            error: message
                .get("error")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }
}
