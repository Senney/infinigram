//! Systems without an installer to tell.

#[derive(Debug)]
pub(super) struct Handle;

pub(super) fn create(_: &str) -> Option<Handle> {
    None
}

pub(super) fn stop_mcp(_: &std::path::Path) -> usize {
    0
}
