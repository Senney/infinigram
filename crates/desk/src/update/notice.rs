//! What the person is told about updates, as data. The window only has to show it.

use super::{Phase, Status};

/// How far a check for a newer version got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reached {
    /// To looking at the release list.
    Looking,
    /// To downloading what is on it.
    Downloading,
}

/// The small notice in the top bar.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Notice {
    /// The words in it.
    pub text: String,
    /// The button beside them.
    pub button: &'static str,
    /// The tooltip.
    pub title: String,
    /// Keep this when the notice is dismissed, and hide it while it is the same. Asking from the menu forgets it.
    pub key: (Phase, String),
}

/// The label of the switch in the menu.
pub const AUTOMATIC: &str = "Update automatically";
/// Said when the menu entry is used and a check starts.
pub const LOOKING: &str = "Looking for a newer version…";

/// Said when the menu entry is used while a download runs.
#[must_use]
pub fn downloading(version: &str) -> String {
    format!("Version {version} is downloading.")
}

/// Said once, when a check asked for from the menu turns into a download.
#[must_use]
pub fn downloading_keep_working(version: &str) -> String {
    format!("Version {version} is downloading. You can keep working.")
}

impl Status {
    /// The notice to show, if any. Its button restarts when the phase is [`Phase::Ready`], else opens the download page.
    #[must_use]
    pub fn notice(&self) -> Option<Notice> {
        let ready = self.phase == Phase::Ready;
        (ready || self.phase == Phase::Manual).then(|| Notice {
            text: if ready {
                "Update ready".into()
            } else {
                format!("Version {} is out", self.version)
            },
            button: if ready { "Restart now" } else { "Download" },
            title: if ready {
                format!(
                    "Infinigram {} installs when you close the app.",
                    self.version
                )
            } else {
                format!("You have version {}.", self.current)
            },
            key: (self.phase, self.version.clone()),
        })
    }

    /// The label of the update entry in the menu.
    #[must_use]
    pub fn menu_label(&self) -> String {
        if self.phase == Phase::Ready {
            format!("Restart to update to {}", self.version)
        } else {
            "Check for updates".into()
        }
    }

    /// What to say once a check asked for from the menu is over, given how far it got.
    #[must_use]
    pub fn answer(&self, reached: Reached) -> Option<String> {
        match self.phase {
            Phase::Newest => Some(format!("You have the newest version, {}.", self.current)),
            Phase::Failed if reached == Reached::Downloading => {
                Some("The update could not be downloaded. Please try again later.".into())
            }
            Phase::Failed => Some("GitHub could not be reached to look for updates.".into()),
            _ => None,
        }
    }
}
