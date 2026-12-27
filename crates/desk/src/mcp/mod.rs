//! The MCP server that AI apps start, as `infinigram mcp`. It holds nothing itself: each request goes to the running
//! app over the private line ([`crate::link`]) and the answer comes back. Standard output belongs to the protocol.
//!
//! It speaks JSON-RPC, one message to a line, in both of the protocol's forms: the one that starts with `initialize`
//! (up to 2025-11-25) and 2026-07-28, where every request says by itself who is asking. It behaves as the TypeScript
//! server does, checked against it message by message.

mod call;
mod config;
mod methods;
mod out;
mod protocol;
mod schema;
mod server;
mod tools;

pub use config::{Config, settings_for};
pub use protocol::INSTRUCTIONS;
pub use server::{run_stdio, serve};
