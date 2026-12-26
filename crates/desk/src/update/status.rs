//! Where updating stands.

/// Where updating stands.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Nothing has been looked for.
    #[default]
    Idle,
    /// Asking GitHub.
    Checking,
    /// There is nothing newer.
    Newest,
    /// Fetching the new version.
    Downloading,
    /// Downloaded, and installed when the app closes.
    Ready,
    /// This copy cannot update itself, so get it from the web.
    Manual,
    /// Looking or downloading did not work.
    Failed,
}

/// What the window shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Status {
    /// Where updating stands.
    pub phase: Phase,
    /// The newest version known.
    pub version: String,
    /// The version that is running.
    pub current: String,
    /// Look for updates without being asked.
    pub auto: bool,
}
