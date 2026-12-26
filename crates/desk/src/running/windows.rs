//! Marks that the installer and uninstaller find, and ending the processes that carry them.

use std::os::windows::io::OwnedHandle;
use std::path::{Path, PathBuf};

use super::{MCP_MUTEX, is_the_program, win32};

pub type Handle = OwnedHandle;

pub fn create(name: &str) -> Option<Handle> {
    win32::create_mutex(name)
}

/// The folder in its long form, so that two ways of writing one path compare as equal.
fn settled(path: &Path) -> PathBuf {
    match (path.parent().map(std::fs::canonicalize), path.file_name()) {
        (Some(Ok(folder)), Some(name)) => folder.join(name),
        _ => path.to_owned(),
    }
}

pub fn stop_mcp(program: &Path) -> usize {
    let program = settled(program);
    let mut ended = 0;
    for id in win32::process_ids() {
        if id == std::process::id() || win32::open_mutex(&format!("{MCP_MUTEX}{id}")).is_none() {
            continue;
        }
        let Some(process) = win32::open_process(id) else {
            continue;
        };
        let ours = win32::image_path(&process)
            .is_some_and(|image| is_the_program(&program, &settled(&image)));
        if ours && win32::end(&process) {
            ended += 1;
        }
    }
    ended
}
