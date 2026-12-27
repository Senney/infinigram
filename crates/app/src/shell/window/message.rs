//! What reaches the event loop from other threads.

use crate::shell::event::Event;

/// What other threads send to the event loop.
pub(super) enum Message {
    App(Box<Event>),
    /// The app was started again.
    Second,
}
