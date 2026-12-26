//! The MCP server on standard input and output, as `infinigram mcp` runs it. For tests.

use std::io;

use infinigram_desk::mcp;
use infinigram_desk::mcp::Config;

fn main() -> io::Result<()> {
    mcp::run_stdio(Config::here(env!("CARGO_PKG_VERSION")))
}
