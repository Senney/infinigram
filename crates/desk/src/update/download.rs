//! Fetching the new version, checking it, and taking it out of its disk image.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io, process};

use sha2::{Digest, Sha256};

use super::Asset;
use super::update_error::UpdateError;
use super::updater::Updater;

impl Updater {
    pub(super) fn download(&self, file: &Asset, to: &Path) -> Result<(), UpdateError> {
        let mut output = fs::File::create(to)?;
        let mut body = self.0.net.file(&file.url)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut chunk = vec![0; 64 * 1024];
        loop {
            let count = body.read(&mut chunk)?;
            if count == 0 {
                break;
            }
            size += count as u64;
            if size > file.size {
                return Err(UpdateError::TooLarge);
            }
            hash.update(&chunk[..count]);
            output.write_all(&chunk[..count])?;
        }
        if size != file.size || hex(&hash.finalize()) != file.sha256 {
            return Err(UpdateError::Damaged);
        }
        // All of it has to be on disk before it is run.
        output.sync_all()?;
        Ok(())
    }

    /// Takes the app out of the disk image, so that only a quick swap is left for when the app closes.
    pub(super) fn unpack(&self, dmg: &Path, to: &Path) -> Result<(), UpdateError> {
        let system = &self.0.system;
        let mount = fresh_folder(&self.0.setup.temp)?;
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
        self.verify_app(to)?;
        Ok(())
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
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn digest(file: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut contents = fs::File::open(file)?;
    let mut chunk = vec![0; 64 * 1024];
    loop {
        match contents.read(&mut chunk)? {
            0 => return Ok(hex(&hash.finalize())),
            count => hash.update(&chunk[..count]),
        }
    }
}

/// A new folder that only this person can read, to mount a disk image on.
fn fresh_folder(parent: &Path) -> io::Result<PathBuf> {
    let builder = private_builder();
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut last: io::Error = io::ErrorKind::AlreadyExists.into();
    for attempt in 0..100u128 {
        let path = parent.join(format!(
            "infinigram-{:x}-{:x}",
            process::id(),
            time + attempt
        ));
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Makes folders that only this person can read, where the system has such a thing.
#[cfg(unix)]
fn private_builder() -> fs::DirBuilder {
    use std::os::unix::fs::DirBuilderExt as _;

    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder
}

#[cfg(not(unix))]
fn private_builder() -> fs::DirBuilder {
    fs::DirBuilder::new()
}
