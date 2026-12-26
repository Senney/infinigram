//! Systems without an installer to tell.

pub struct Handle;

pub fn create(_: &str) -> Option<Handle> {
    None
}

pub fn stop_mcp(_: &std::path::Path) -> usize {
    0
}
