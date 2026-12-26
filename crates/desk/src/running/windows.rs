//! Marks that the installer and uninstaller find, and ending the processes that carry them.

use super::program;
use std::os::windows::io::OwnedHandle;
use std::path::{Path, PathBuf};
use std::{fs, process};

use super::{MCP_MUTEX, win32};

pub(super) type Handle = OwnedHandle;

pub(super) fn create(name: &str) -> Option<Handle> {
    win32::create_mutex(name)
}

/// The folder in its long form, so that two ways of writing one path compare as equal.
fn settled(path: &Path) -> PathBuf {
    match (path.parent().map(fs::canonicalize), path.file_name()) {
        (Some(Ok(folder)), Some(name)) => folder.join(name),
        _ => path.to_owned(),
    }
}

pub(super) fn stop_mcp(program: &Path) -> usize {
    let program = settled(program);
    let mut ended = 0;
    for id in win32::process_ids() {
        if id == process::id() || win32::open_mutex(&format!("{MCP_MUTEX}{id}")).is_none() {
            continue;
        }
        let Some(process) = win32::open_process(id) else {
            continue;
        };
        let ours = win32::image_path(&process)
            .is_some_and(|image| program::is_the_program(&program, &settled(&image)));
        if ours && win32::end(&process) {
            ended += 1;
        }
    }
    ended
}
