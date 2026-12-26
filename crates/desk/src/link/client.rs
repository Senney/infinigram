//! The MCP server's end of the line.

use super::json;
use std::path::Path;
use std::time::Duration;
use std::{fs, io};

use serde_json::{Value, json};

use super::{Answer, CLOSED, LATE, sys};

/// The longest answer the client takes. A picture is far smaller.
const ANSWER_LIMIT: usize = 64_000_000;

pub(super) const CLIENT_WAIT: Duration = Duration::from_secs(75);

/// A request that has been sent, waiting for its answer.
pub(crate) struct Pending {
    connection: sys::Client,
    pub(super) wait: Duration,
}

/// Connects to the app named in `dir/link.json` and sends one request.
pub(crate) fn open(dir: &Path, tool: &str, args: &Value, client: &str) -> Result<Pending, Answer> {
    let closed = || Answer::error(CLOSED);
    let note = fs::read_to_string(dir.join("link.json")).map_err(|_| closed())?;
    let note = json::parse_json(&note).ok_or_else(closed)?;
    let (Some(address), Some(token)) = (note["address"].as_str(), note["token"].as_str()) else {
        return Err(closed());
    };
    let line = format!(
        "{}\n",
        json!({ "token": token, "tool": tool, "args": args, "client": client })
    );
    let mut connection = sys::Client::connect(address).map_err(|_| closed())?;
    connection.send(line.as_bytes()).map_err(|_| closed())?;
    Ok(Pending {
        connection,
        wait: CLIENT_WAIT,
    })
}

impl Pending {
    pub(crate) fn wait(self) -> Answer {
        match self.connection.receive(self.wait, ANSWER_LIMIT) {
            Ok(received) => Answer::from_line(&received).unwrap_or_else(|| Answer::error(CLOSED)),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Answer::error(LATE)
            }
            Err(_) => Answer::error(CLOSED),
        }
    }
}

/// Asks the running app, whose line is described in `dir`, and waits for its answer. Every failure is an answer too.
#[must_use]
pub fn ask(dir: &Path, tool: &str, args: &Value, client: &str) -> Answer {
    match open(dir, tool, args, client) {
        Ok(pending) => pending.wait(),
        Err(answer) => answer,
    }
}
