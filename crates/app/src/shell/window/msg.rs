use crate::shell::event::Event;

/// What other threads send to the event loop.
pub(super) enum Msg {
    App(Box<Event>),
    /// The app was started again.
    Second,
}
