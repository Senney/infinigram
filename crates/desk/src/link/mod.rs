//! The private line between the running app and its MCP server: a named pipe on Windows and a socket file elsewhere,
//! never a network port. The address and a password are in `link.json` in the settings folder, which only this person's
//! account can read. Both ends speak exactly as the TypeScript app and its `server.cjs` do, so either can be mixed with
//! these. One request is one line of JSON, `{token, tool, args, client}`, and one answer is one line, `{text, image?,
//! error?}`, after which the app closes the connection.

mod answer;
mod client;
mod incoming;
mod json;
mod random;
mod request;
mod server;
mod settings_dir;
#[cfg_attr(unix, path = "socket.rs")]
#[cfg_attr(windows, path = "pipe.rs")]
mod sys;
#[cfg(windows)]
mod win32;

pub use answer::{Answer, CLOSED, LATE, NO_DIAGRAM, UNKNOWN_REQUEST};
pub use client::ask;
pub(crate) use client::open;
pub(crate) use json::parse_json;
pub use request::{Request, Responder};
pub use server::Link;
pub use settings_dir::settings_dir;
