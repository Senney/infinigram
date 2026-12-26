//! Fetching the new version, checking it, and taking it out of its disk image.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::Asset;
use super::updater::Updater;

impl Updater {
    pub(super) fn download(&self, file: &Asset, to: &Path) -> Result<(), String> {
        const DAMAGED: &str = "The download was damaged.";
        let mut out = fs::File::create(to).map_err(|e| e.to_string())?;
        let mut from = self.0.net.file(&file.url)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut part = vec![0; 64 * 1024];
        loop {
            let n = from.read(&mut part).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > file.size {
                return Err("The download is larger than it should be.".into());
            }
            hash.update(&part[..n]);
            out.write_all(&part[..n]).map_err(|e| e.to_string())?;
        }
        if size != file.size || hex(&hash.finalize()) != file.sha256 {
            return Err(DAMAGED.into());
        }
        // All of it has to be on disk before it is run.
        out.sync_all().map_err(|e| e.to_string())
    }

    /// Takes the app out of the disk image, so that only a quick swap is left for when the app closes.
    pub(super) fn unpack(&self, dmg: &Path, to: &Path) -> Result<(), String> {
        let system = &self.0.system;
        let mount = fresh_folder(&self.0.setup.temp).map_err(|e| e.to_string())?;
        let copied = system
            .run(
                "/usr/bin/hdiutil",
                &[
                    "attach".as_ref(),
                    dmg.as_os_str(),
                    "-nobrowse".as_ref(),
                    "-readonly".as_ref(),
                    "-mountpoint".as_ref(),
                    mount.as_os_str(),
                ],
            )
            .and_then(|()| {
                let app = mount.join("Infinigram.app");
                let copied = system.run("/usr/bin/ditto", &[app.as_os_str(), to.as_os_str()]);
                let _ = system.run(
                    "/usr/bin/hdiutil",
                    &["detach".as_ref(), mount.as_os_str(), "-force".as_ref()],
                );
                copied
            });
        // Only if it is empty: never what a disk image that stayed mounted holds.
        let _ = fs::remove_dir(&mount);
        copied?;
        self.verify_app(to)
    }

    pub(super) fn verify_app(&self, app: &Path) -> Result<(), String> {
        self.0.system.run(
            "/usr/bin/codesign",
            &[
                "--verify".as_ref(),
                "--deep".as_ref(),
                "--strict".as_ref(),
                app.as_os_str(),
            ],
        )
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn digest(file: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    let mut from = fs::File::open(file)?;
    let mut part = vec![0; 64 * 1024];
    loop {
        match from.read(&mut part)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&part[..n]),
        }
    }
}

/// A new folder that only this person can read, to mount a disk image on.
fn fresh_folder(in_: &Path) -> std::io::Result<PathBuf> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut last = std::io::ErrorKind::AlreadyExists.into();
    for n in 0..100u128 {
        let path = in_.join(format!(
            "infinigram-{:x}-{:x}",
            std::process::id(),
            time + n
        ));
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) => last = e,
        }
    }
    Err(last)
}
