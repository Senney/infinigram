//! Reads messages, and settles which of the two forms of the protocol is spoken.

use super::protocol;
use std::io::{self, BufRead, Read, Write};
use std::sync::Arc;

use serde_json::Value;

use super::Config;
use super::out::Out;
use super::protocol::{EnvelopeFault, MODERN, VERSION_KEY};
use crate::link;

/// The longest message taken.
const LINE_LIMIT: u64 = 10 * 1024 * 1024;

/// Serves standard input and output until the input closes.
///
/// # Errors
/// When the input cannot be read.
pub fn run_stdio(config: Config) -> io::Result<()> {
    serve(config, io::stdin().lock(), io::stdout())
}

/// Serves until `input` closes. Calls that are still waiting then are not answered.
///
/// # Errors
/// When the input cannot be read.
pub fn serve(
    config: Config,
    mut input: impl BufRead,
    output: impl Write + Send + 'static,
) -> io::Result<()> {
    let mut server = Server {
        config,
        era: Era::Opening,
        client: None,
        out: Arc::new(Out::new(output)),
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        let length = (&mut input).take(LINE_LIMIT).read_until(b'\n', &mut line)?;
        // The end, or a line too long to be a message.
        if length == 0 || (length as u64 == LINE_LIMIT && !line.ends_with(b"\n")) {
            break;
        }
        if let Some(message) = link::parse_json(&String::from_utf8_lossy(&line)) {
            server.take(&message);
        }
    }
    // Nothing is written after this, so the program can end without cutting a line in two.
    server.out.close();
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Era {
    Opening,
    /// A newer app has asked what is here, and may still turn out to be an older one.
    Probing,
    Legacy,
    Modern,
}

pub(super) struct Server {
    pub(super) config: Config,
    pub(super) era: Era,
    /// What an older AI app called itself when it started.
    pub(super) client: Option<String>,
    pub(super) out: Arc<Out>,
}

impl Server {
    fn take(&mut self, message: &Value) {
        // Anything that is not a request or a notification is passed over, as answers from the other side are.
        if message["jsonrpc"] != "2.0" {
            return;
        }
        let Some(method) = message["method"].as_str() else {
            return;
        };
        let params = message.get("params");
        if params.is_some_and(|params| !params.is_object()) {
            return;
        }
        let id = match message.get("id") {
            None => None,
            Some(id @ Value::String(_)) => Some(id),
            Some(Value::Number(number)) if number.is_i64() || number.is_u64() => {
                Some(&message["id"])
            }
            Some(_) => return,
        };
        let meta = params.map_or(&Value::Null, |params| &params["_meta"]);
        let claims = meta.get(VERSION_KEY).is_some();

        if matches!(self.era, Era::Opening | Era::Probing) {
            let enveloped = claims && protocol::envelope_fault(meta).is_none();
            if !claims || (method == "initialize" && !enveloped) {
                self.era = Era::Legacy;
            } else {
                if let Some(EnvelopeFault { key, problem }) = protocol::envelope_fault(meta) {
                    if let Some(id) = id {
                        let why = format!(
                            "Invalid _meta envelope for protocol revision {MODERN}: {key}: {problem}"
                        );
                        self.out.error(id, -32602, &why, None);
                    }
                    return;
                }
                if meta[VERSION_KEY] != MODERN {
                    if let Some(id) = id {
                        protocol::unsupported(&self.out, id, &meta[VERSION_KEY]);
                    }
                    return;
                }
                if method == "server/discover" {
                    self.era = Era::Probing;
                } else if id.is_some() || self.era == Era::Opening {
                    self.era = Era::Modern;
                }
            }
        }

        let Some(id) = id else {
            if method == "notifications/cancelled"
                && let Some(id) = params.map(|params| params["requestId"].to_string())
            {
                self.out.waiting().remove(&id);
            }
            return;
        };
        if self.era == Era::Legacy {
            self.legacy(id, method, params);
        } else {
            self.modern(id, method, params, meta);
        }
    }
}
