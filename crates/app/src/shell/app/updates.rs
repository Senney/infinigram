//! The notice about a new version, the entry in the menu, and installing when the app ends. Ported from
//! `src/update.ts`; the finding and fetching are `infinigram-desk`'s.

use infinigram_desk::update::{self, LOOKING, Phase, Status, Updater};
use std::sync::Arc;
use std::thread;
use ui::{Notice, Update};

use super::App;
use crate::shell::event::Event;
use crate::shell::host::Host;
use crate::ui;
use infinigram_desk::update::Reached;

/// What the shell remembers about updating.
pub(super) struct Updates {
    updater: Option<Updater>,
    /// The notice that was waved away, by its key.
    dismissed: String,
    /// A check was asked for from the menu, and whether the person was told it is downloading.
    asking: Option<Reached>,
}

impl Updates {
    pub(crate) fn new(updater: Option<Updater>) -> Self {
        Self {
            updater,
            dismissed: String::new(),
            asking: None,
        }
    }

    pub(crate) fn start(&self) {
        if let Some(u) = &self.updater {
            u.start();
        }
    }

    pub(crate) fn status(&self) -> Option<Status> {
        self.updater.as_ref().map(Updater::status)
    }

    pub(crate) fn set_auto(&self, on: bool) {
        if let Some(u) = &self.updater {
            u.set_auto(on);
        }
    }

    pub(crate) fn restarting(&self) -> bool {
        self.updater.as_ref().is_some_and(Updater::is_restarting)
    }

    pub(crate) fn stay(&self) {
        if let Some(u) = &self.updater {
            u.stay();
        }
    }

    pub(crate) fn install(&self) {
        if let Some(u) = &self.updater {
            u.install();
        }
    }
}

fn key(phase: Phase, version: &str) -> String {
    format!("{phase:?}{version}")
}

impl<H: Host> App<H> {
    /// Puts where updating stands into what the panels show.
    fn show_update(&mut self, status: &Status) {
        let notice = status.notice().map(|n| Notice {
            text: n.text,
            button: n.button.to_owned(),
            key: key(n.key.0, &n.key.1),
        });
        self.facts.update = Update {
            notice: notice.filter(|n| n.key != self.updates.dismissed),
            menu: Some(status.menu_label()),
            automatic: status.auto,
        };
        self.changed = true;
    }

    pub(super) fn update_changed(&mut self, status: &Status) {
        self.show_update(status);
        if self.updates.asking == Some(Reached::Looking) && status.phase == Phase::Downloading {
            self.updates.asking = Some(Reached::Downloading);
            self.toast(update::downloading_keep_working(&status.version));
        }
    }

    /// From the menu: always says what came of it.
    pub(super) fn check_for_update(&mut self) {
        let Some(updater) = self.updates.updater.clone() else {
            return;
        };
        let status = updater.status();
        if status.phase == Phase::Ready {
            return self.restart_to_update();
        }
        self.updates.dismissed.clear();
        self.show_update(&status);
        if status.phase == Phase::Downloading {
            return self.toast(update::downloading(&status.version));
        }
        self.toast(LOOKING);
        self.updates.asking = Some(Reached::Looking);
        let done = updater.check_in_background();
        let post = Arc::clone(&self.post);
        let _ = thread::Builder::new().spawn(move || {
            if let Ok(status) = done.recv() {
                post(Event::UpdateLooked(status));
            }
        });
    }

    pub(super) fn update_looked(&mut self, status: &Status) {
        let reached = self.updates.asking.take().unwrap_or(Reached::Looking);
        self.show_update(status);
        if let Some(text) = status.answer(reached) {
            self.toast(text);
        }
    }

    fn restart_to_update(&mut self) {
        if self.updates.updater.as_ref().is_some_and(Updater::restart) {
            self.quit_requested();
        }
    }

    /// The button of the notice.
    pub(super) fn update_action(&mut self) {
        let Some(updater) = &self.updates.updater else {
            return;
        };
        if updater.status().phase == Phase::Ready {
            self.restart_to_update();
        } else {
            let page = updater.page();
            self.host.open_url(&page);
        }
    }

    pub(super) fn dismiss_update(&mut self) {
        if let Some(status) = self.updates.status() {
            self.updates.dismissed = key(status.phase, &status.version);
            self.show_update(&status);
        }
    }
}
