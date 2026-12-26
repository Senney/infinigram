//! The MCP server on standard input and output, as `infinigram mcp` runs it. For tests.

fn main() -> std::io::Result<()> {
    infinigram_desk::mcp::run_stdio(infinigram_desk::mcp::Config::here(env!(
        "CARGO_PKG_VERSION"
    )))
}
