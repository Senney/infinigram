//! Setting up Claude Code and Claude Desktop to use the app: what the "Connect Claude" window needs. The server they
//! start is the app's own program, as `infinigram mcp`.

use crate::files::settings;
use std::env::consts;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde_json::{Value, json};

/// What AI apps list the server under. A build to try out has a name of its own, so that it does not take the place of
/// the released app there.
pub const SERVER: &str = if settings::RELEASE {
    "infinigram"
} else {
    "infinigram-rust-preview"
};

/// The name of the extension file for Claude Desktop.
pub const EXTENSION: &str = "infinigram.mcpb";

/// Everything the window shows or hands over.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// The program that AI apps are told to start.
    pub program: PathBuf,
    /// For a terminal, to add it to Claude Code.
    pub command: String,
    /// For the settings file of an AI app.
    pub config: String,
    /// The extension file for Claude Desktop, written and ready to open or show.
    pub extension: PathBuf,
}

/// Puts everything in place: finds or makes a program path that stays good, and writes the extension file in the
/// settings folder. Call it at each start of the app, so that a copy keeps up with updates.
///
/// # Errors
/// When the program or the extension cannot be written.
pub fn prepare(settings: &Path, version: &str) -> io::Result<Setup> {
    let here = env::current_exe()?;
    let uninstaller = here
        .parent()
        .is_some_and(|folder| folder.join("Uninstall.exe").is_file());
    let appimage = env::var_os("APPIMAGE");
    let program = match place(&here, consts::OS, appimage.as_deref(), uninstaller) {
        Place::Stays(path) => path,
        Place::Copy(from) => keep_copy(&from, settings)?,
    };
    let folder = settings.join("mcp");
    fs::create_dir_all(&folder)?;
    let file = folder.join(EXTENSION);
    swap_in(&file, |temporary| {
        fs::write(temporary, extension(&program, version))
    })?;
    Ok(Setup {
        command: command_line(&program),
        config: config_json(&program),
        extension: file,
        program,
    })
}

/// Whether a program can be named where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Its path stays the same when it is updated.
    Stays(PathBuf),
    /// It may move or be replaced under another name, so a copy in the settings folder is named instead.
    Copy(PathBuf),
}

/// Decides for a program at `here`. `os` is as `std::env::consts::OS`; `appimage` is the `APPIMAGE` variable;
/// `uninstaller` says whether `Uninstall.exe` lies beside the program, as after an installation on Windows.
#[must_use]
pub fn place(here: &Path, os: &str, appimage: Option<&OsStr>, uninstaller: bool) -> Place {
    let text = here.to_string_lossy();
    let stays = match os {
        "windows" => uninstaller,
        // A Mac runs a freshly downloaded app from a hidden copy, or from the disk image, until it is moved.
        "macos" => {
            text.contains(".app/Contents/MacOS/")
                && !text.contains("/AppTranslocation/")
                && !text.starts_with("/Volumes/")
        }
        // An AppImage runs from a folder that is new each time; the file itself is named by the version.
        _ => {
            if let Some(file) = appimage.filter(|file| !file.is_empty()) {
                return Place::Copy(file.into());
            }
            text.starts_with("/usr/") || text.starts_with("/opt/")
        }
    };
    if stays {
        Place::Stays(here.to_owned())
    } else {
        Place::Copy(here.to_owned())
    }
}

/// Writes beside the target and then swaps, so a crash half-way never damages the old file.
fn swap_in(to: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let mut temporary = to.as_os_str().to_owned();
    temporary.push(".saving");
    let temporary = PathBuf::from(temporary);
    write(&temporary)?;
    if fs::rename(&temporary, to).is_ok() {
        return Ok(());
    }
    // Windows does not replace a program that is running, but lets it be renamed.
    let mut old = to.as_os_str().to_owned();
    old.push(".old");
    let _ = fs::remove_file(&old);
    fs::rename(to, &old)?;
    fs::rename(&temporary, to)
}

/// Copies the program to `settings/mcp`, unless the copy there is already the same.
///
/// # Errors
/// When it cannot be read or written.
pub fn keep_copy(from: &Path, settings: &Path) -> io::Result<PathBuf> {
    let folder = settings.join("mcp");
    fs::create_dir_all(&folder)?;
    let to = folder.join(if cfg!(windows) {
        "infinigram.exe"
    } else {
        "infinigram"
    });
    let source = fs::metadata(from)?;
    let changed = source.modified()?;
    let same = fs::metadata(&to).is_ok_and(|copy| {
        copy.len() == source.len() && copy.modified().is_ok_and(|time| time == changed)
    });
    if !same {
        swap_in(&to, |temporary| {
            fs::copy(from, temporary)?;
            fs::File::options()
                .write(true)
                .open(temporary)?
                .set_modified(changed)
        })?;
    }
    Ok(to)
}

/// The command that adds the server to Claude Code.
#[must_use]
pub fn command_line(program: &Path) -> String {
    let path = program.to_string_lossy();
    // Within double quotes a shell still reads these; a Windows path cannot hold a double quote.
    let quoted = if !cfg!(windows) && path.contains(['"', '$', '`', '\\', '!']) {
        format!("'{}'", path.replace('\'', r"'\''"))
    } else {
        format!("\"{path}\"")
    };
    format!("claude mcp add --scope user {SERVER} -- {quoted} mcp")
}

/// The same for an AI app that is set up in a JSON file.
#[must_use]
pub fn config_json(program: &Path) -> String {
    let config = json!({ "mcpServers": { (SERVER): { "command": program.to_string_lossy(), "args": ["mcp"] } } });
    format!("{config:#}")
}

/// The manifest of the extension: today's, naming the program on this computer instead of a script run by Node.js.
#[must_use]
pub fn manifest(program: &Path, version: &str) -> Value {
    let mut manifest: Value =
        serde_json::from_str(include_str!("../../../assets/extension-manifest.json"))
            .unwrap_or_else(|_| json!({}));
    manifest["version"] = json!(version);
    manifest["name"] = json!(SERVER);
    manifest["display_name"] = json!(settings::FOLDER);
    manifest["server"] = json!({
        "type": "binary",
        "entry_point": ENTRY,
        "mcp_config": { "command": program.to_string_lossy(), "args": ["mcp"] },
    });
    // The path is good on this computer only.
    let platform = if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    manifest["compatibility"] = json!({ "platforms": [platform] });
    manifest
}

const ENTRY: &str = "server.txt";

/// The extension file for Claude Desktop, a zip.
#[must_use]
pub fn extension(program: &Path, version: &str) -> Vec<u8> {
    let manifest = format!("{:#}", manifest(program, version));
    let note = format!(
        "This extension holds no program of its own. It starts the Infinigram app on this computer:\n{} mcp\n",
        program.display()
    );
    zip(&[
        ("manifest.json", manifest.as_bytes()),
        ("icon.png", include_bytes!("../../../assets/icon.png")),
        (ENTRY, note.as_bytes()),
    ])
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |rest, _| {
            (rest >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(rest & 1))
        })
    })
}

/// A zip that holds the files as they are, without packing them.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    // 1 January 1980, the first day a zip can name, so that the same input gives the same file.
    const DATE: u16 = 0x21;
    let (mut out, mut index) = (Vec::new(), Vec::new());
    let put16 = |bytes: &mut Vec<u8>, number: u16| bytes.extend(number.to_le_bytes());
    let put32 = |bytes: &mut Vec<u8>, number: u32| bytes.extend(number.to_le_bytes());
    for (name, data) in files {
        let offset = out.len() as u32;
        // What both headers say about the file: version needed, flags, method, time, date, sums and lengths.
        let mut common = Vec::new();
        for number in [20, 0, 0, 0, DATE] {
            put16(&mut common, number);
        }
        for number in [crc32(data), data.len() as u32, data.len() as u32] {
            put32(&mut common, number);
        }
        put16(&mut common, name.len() as u16);
        put16(&mut common, 0); // no extra field

        put32(&mut out, 0x0403_4b50);
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(*data);

        put32(&mut index, 0x0201_4b50);
        put16(&mut index, 0x0314); // made on Unix, so that the mode below counts
        index.extend(&common);
        for number in [0, 0, 0] {
            put16(&mut index, number); // no comment, first disk, not text
        }
        put32(&mut index, 0o100_644 << 16);
        put32(&mut index, offset);
        index.extend(name.as_bytes());
    }
    let (start, size) = (out.len() as u32, index.len() as u32);
    out.extend(index);
    put32(&mut out, 0x0605_4b50);
    let count = files.len() as u16;
    for number in [0, 0, count, count] {
        put16(&mut out, number);
    }
    put32(&mut out, size);
    put32(&mut out, start);
    put16(&mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};

    #[test]
    fn sum() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn only_installed_programs_stay_put() {
        let at = |p: &str, os, ai: Option<&str>, un| {
            matches!(
                place(Path::new(p), os, ai.map(OsStr::new), un),
                Place::Stays(_)
            )
        };
        assert!(at("C:/P/Infinigram/Infinigram.exe", "windows", None, true));
        assert!(!at("C:/Downloads/Infinigram.exe", "windows", None, false));
        let mac = "/Applications/Infinigram.app/Contents/MacOS/Infinigram";
        assert!(at(mac, "macos", None, false));
        assert!(!at(
            "/private/var/x/AppTranslocation/1/d/Infinigram.app/Contents/MacOS/Infinigram",
            "macos",
            None,
            false
        ));
        assert!(!at(
            "/Volumes/Z/Infinigram.app/Contents/MacOS/Infinigram",
            "macos",
            None,
            false
        ));
        assert!(at("/usr/bin/infinigram", "linux", None, false));
        assert!(!at("/home/a/infinigram", "linux", None, false));
        assert_eq!(
            place(
                Path::new("/tmp/.mount_x/usr/bin/infinigram"),
                "linux",
                Some(OsStr::new("/home/a/Z.AppImage")),
                false
            ),
            Place::Copy("/home/a/Z.AppImage".into())
        );
    }

    #[test]
    fn a_copy_follows_the_program() {
        let dir = env::temp_dir().join(format!("zl-copy-{}", process::id()));
        fs::create_dir_all(&dir).expect("folder");
        let from = dir.join("program");
        fs::write(&from, "one").expect("write");
        let to = keep_copy(&from, &dir).expect("copy");
        assert_eq!(fs::read(&to).expect("read"), b"one");
        fs::write(&from, "three").expect("write");
        assert_eq!(keep_copy(&from, &dir).expect("copy"), to);
        assert_eq!(fs::read(&to).expect("read"), b"three");
        let _ = fs::remove_dir_all(dir);
    }
}
