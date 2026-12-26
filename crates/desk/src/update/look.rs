//! Looking for a newer version, and what is done with one.

use super::{download, release, updater};
use std::ffi::OsStr;
use std::fs;

use serde_json::Value;

use super::saved::Ready;
use super::update_error::UpdateError;
use super::updater::Updater;
use super::{FEED, PER_PAGE, Phase, Platform, Release};

const PAGES: usize = 10;

impl Updater {
    /// An update from last time: installed by now, or still waiting, for example because the computer was shut down.
    pub(super) fn resume(&self) {
        let (ready, checked) = {
            let state = updater::lock(&self.0.state);
            (state.saved.ready.clone(), state.checked)
        };
        if checked {
            return;
        }
        let intact = ready.as_ref().is_some_and(|update| {
            release::newer(&update.version, &self.0.setup.version)
                && self.0.setup.replaceable()
                && if self.0.setup.platform == Platform::Mac {
                    self.verify_app(&update.path).is_ok()
                } else {
                    download::digest(&update.path).is_ok_and(|found| found == update.sha256)
                }
        });
        {
            let mut state = updater::lock(&self.0.state);
            state.checked = true;
            if ready.is_some() && !intact {
                state.saved.ready = None;
                let _ = self.keep(&state.saved);
            }
        }
        if ready.is_some() {
            self.tell();
        }
        self.tidy();
    }

    /// Empties the folder, except for the update that is ready.
    pub(super) fn tidy(&self) {
        let keep = updater::lock(&self.0.state)
            .saved
            .ready
            .as_ref()
            .and_then(|update| update.path.file_name().map(OsStr::to_os_string));
        let entries = fs::read_dir(self.folder()).into_iter().flatten().flatten();
        for entry in entries {
            if Some(entry.file_name()) == keep {
                continue;
            }
            // A link is removed itself, never what it points to.
            let _ = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                fs::remove_dir_all(entry.path())
            } else {
                fs::remove_file(entry.path())
            };
        }
    }

    pub(super) fn look(&self) -> Result<(), UpdateError> {
        let setup = &self.0.setup;
        let (waiting, phase) = {
            let state = updater::lock(&self.0.state);
            (
                state
                    .saved
                    .ready
                    .as_ref()
                    .map(|update| update.version.clone()),
                state.phase,
            )
        };
        if waiting.is_none() {
            self.set(Phase::Checking);
        }
        let found = self.latest()?;
        updater::lock(&self.0.state).found.clone_from(&found);
        let than = waiting.as_ref().unwrap_or(&setup.version);
        let Some(found) = found.filter(|release| release::newer(&release.version, than)) else {
            self.set(if waiting.is_some() {
                phase
            } else {
                Phase::Newest
            });
            return Ok(());
        };
        let Some(file) = found.file.filter(|_| setup.replaceable()) else {
            self.set(Phase::Manual);
            return Ok(());
        };
        self.set(Phase::Downloading);
        let folder = self.folder();
        fs::create_dir_all(&folder)?;
        self.tidy();
        let part = folder.join("part");
        self.download(&file, &part)?;
        let to = if setup.platform == Platform::Mac {
            let to = folder.join(format!("Infinigram-{}.app", found.version));
            self.unpack(&part, &to)?;
            to
        } else {
            let to = folder.join(&file.name);
            fs::rename(&part, &to)?;
            to
        };
        {
            let mut state = updater::lock(&self.0.state);
            state.saved.ready = Some(Ready {
                version: found.version,
                path: to,
                sha256: file.sha256,
                tries: 0,
            });
            let _ = self.keep(&state.saved);
        }
        self.tidy();
        self.set(Phase::Ready);
        Ok(())
    }

    /// GitHub lists the latest releases first. Many dev versions can come after the last stable one, so it may be pages
    /// down.
    pub(super) fn latest(&self) -> Result<Option<Release>, UpdateError> {
        let setup = &self.0.setup;
        let from = setup.test_origin();
        let feed = setup.feed().unwrap_or(FEED);
        let separator = if feed.contains('?') { '&' } else { '?' };
        for page in 1..=PAGES {
            let text = self.0.net.list(&format!("{feed}{separator}page={page}"))?;
            let list: Value =
                serde_json::from_str(&text).map_err(|_| release::UNREADABLE.to_owned())?;
            let best = release::newest(&list, setup.platform, &setup.version, from.as_deref())?;
            if best.is_some()
                || list
                    .as_array()
                    .is_none_or(|entries| entries.len() < PER_PAGE)
            {
                return Ok(best);
            }
        }
        Ok(None)
    }
}
