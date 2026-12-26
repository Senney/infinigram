//! Looks for a newer release on GitHub, of the same kind (stable or dev) as this one, downloads it in the background and
//! installs it when the app closes. Nothing about the person or their diagrams is sent.
//!
//! The app makes one [`Updater`], calls [`Updater::start`] once its window is up, shows what [`Status`] says, and calls
//! [`Updater::install`] when it is about to end.

mod download;
mod install;
mod look;
mod net;
mod notice;
mod release;
mod saved;
mod setup;
mod status;
mod system;
mod update_error;
mod updater;
mod writable;

pub use install::SWAP;
pub use net::{Http, Net, NetError, allowed, mac_proxy};
pub use notice::{AUTOMATIC, LOOKING, Notice, Reached, downloading, downloading_keep_working};
pub use release::{
    Asset, FEED, PER_PAGE, Platform, REPO, Release, UnreadableRelease, newer, newest, read_release,
};
pub use setup::{Build, Setup};
pub use status::{Phase, Status};
pub use system::{Launch, Os, System, SystemError};
pub use updater::{Shutdown, Updater};
