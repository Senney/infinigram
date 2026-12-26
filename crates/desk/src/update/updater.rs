//! The handle that the app holds, and what it keeps.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;
use std::{fs, io, thread};

use super::saved::Saved;
use super::{Net, Phase, REPO, Release, Setup, Status, System};

/// After launch, so that it does not slow the start down.
const FIRST: Duration = Duration::from_secs(10);

const EVERY: Duration = Duration::from_hours(4);

const TRIES: u32 = 3;

#[derive(Debug)]
pub(super) struct State {
    pub(super) saved: Saved,
    /// Whether what was saved has been looked at again. Until then it is neither shown nor installed.
    pub(super) checked: bool,
    pub(super) phase: Phase,
    pub(super) found: Option<Release>,
    pub(super) restarting: bool,
    pub(super) shutting_down: bool,
    pub(super) error: Option<String>,
}

type Listener = Box<dyn Fn(Status) + Send + Sync>;

pub(super) struct Inner {
    pub(super) setup: Setup,
    pub(super) net: Box<dyn Net>,
    pub(super) system: Box<dyn System>,
    pub(super) listener: Listener,
    pub(super) state: Mutex<State>,
    /// Held while looking, so that there is only one look at a time.
    pub(super) busy: Mutex<()>,
    pub(super) looks: AtomicU64,
    /// Dropped with the last handle, which ends the timer.
    pub(super) timer: Mutex<Option<Sender<()>>>,
}

/// For the state and the timer. The listener, the net and the system are never called while one of them is held.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .expect("nothing that can panic runs while this lock is held")
}

/// What is known of the computer's shutting down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shutdown {
    /// It is under way.
    Begun,
    /// It is not after all.
    CalledOff,
}

/// Finds, fetches and installs new versions. Clones share one state.
#[derive(Clone)]
pub struct Updater(pub(super) Arc<Inner>);

impl Updater {
    /// `listener` hears every change of phase, on whatever thread made it.
    pub fn new(
        setup: Setup,
        net: impl Net + 'static,
        system: impl System + 'static,
        listener: impl Fn(Status) + Send + Sync + 'static,
    ) -> Self {
        let saved = Saved::load(&setup.data.join("updates.json"));
        Self(Arc::new(Inner {
            setup,
            net: Box::new(net),
            system: Box::new(system),
            listener: Box::new(listener),
            state: Mutex::new(State {
                saved,
                checked: false,
                phase: Phase::Idle,
                found: None,
                restarting: false,
                shutting_down: false,
                error: None,
            }),
            busy: Mutex::new(()),
            looks: AtomicU64::new(0),
            timer: Mutex::new(None),
        }))
    }

    /// Call once, when the app is up. Looks at what was left from last time, then checks now and then.
    pub fn start(&self) {
        let first = if self.0.setup.feed().is_some() {
            Duration::ZERO
        } else {
            FIRST
        };
        self.start_every(first, EVERY);
    }

    /// As [`Updater::start`], with other waits.
    pub fn start_every(&self, first: Duration, every: Duration) {
        let (send, receive) = mpsc::channel();
        *lock(&self.0.timer) = Some(send);
        let inner = Arc::downgrade(&self.0);
        thread::spawn(move || tick(&inner, &receive, first, every));
    }

    /// Where things stand.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status_of(&lock(&self.0.state))
    }

    pub(super) fn status_of(&self, state: &State) -> Status {
        let current = &self.0.setup.version;
        let ready = state.saved.ready.as_ref().filter(|_| state.checked);
        let phase = match ready {
            Some(update) if update.tries >= TRIES => Phase::Manual,
            Some(_) => Phase::Ready,
            None => state.phase,
        };
        Status {
            phase,
            version: ready
                .map(|update| &update.version)
                .or_else(|| state.found.as_ref().map(|release| &release.version))
                .unwrap_or(current)
                .clone(),
            current: current.clone(),
            auto: state.saved.auto,
        }
    }

    /// Where to download the version that the notice is about.
    #[must_use]
    pub fn page(&self) -> String {
        format!("{REPO}/releases/tag/v{}", self.status().version)
    }

    /// Why the last look failed, for a log.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        lock(&self.0.state).error.clone()
    }

    pub(super) fn automatic(&self) -> bool {
        let setup = &self.0.setup;
        lock(&self.0.state).saved.auto
            && (setup.feed().is_some() || (setup.packaged && !setup.hidden))
    }

    pub(super) fn tell(&self) {
        (self.0.listener)(self.status());
    }

    pub(super) fn set(&self, phase: Phase) {
        lock(&self.0.state).phase = phase;
        self.tell();
    }

    /// The switch in the menu.
    pub fn set_auto(&self, on: bool) {
        {
            let mut state = lock(&self.0.state);
            state.saved.auto = on;
            let _ = self.keep(&state.saved);
        }
        self.tell();
        if self.automatic() {
            self.check_in_background();
        }
    }

    pub(super) fn folder(&self) -> PathBuf {
        self.0.setup.data.join("updates")
    }

    pub(super) fn keep(&self, saved: &Saved) -> io::Result<()> {
        let data = &self.0.setup.data;
        fs::create_dir_all(data)?;
        let new = data.join("updates.json.saving");
        fs::write(&new, serde_json::to_vec(saved)?)?;
        fs::rename(new, data.join("updates.json"))
    }

    /// Looks for a newer version and fetches it, waiting until that is done. Never fails: what went wrong shows in the
    /// phase. A call made while another runs waits for that one instead.
    #[expect(
        clippy::must_use_candidate,
        reason = "called for the looking; the result may be dropped"
    )]
    pub fn check(&self) -> Status {
        let seen = self.0.looks.load(Ordering::SeqCst);
        // Looking calls the listener, the net and the system, which may panic. The lock guards no data, and the result
        // holds it either way, so a look that panicked does not stop the next one.
        let _busy = self.0.busy.lock();
        if self.0.looks.load(Ordering::SeqCst) == seen {
            self.resume();
            lock(&self.0.state).error = None;
            if let Err(why) = self.look() {
                lock(&self.0.state).error = Some(why.to_string());
                self.set(Phase::Failed);
            }
            self.0.looks.fetch_add(1, Ordering::SeqCst);
        }
        self.status()
    }

    /// [`Updater::check`] on its own thread. The receiver gets the status once it is over.
    #[expect(
        clippy::must_use_candidate,
        reason = "called for the looking; the result may be dropped"
    )]
    pub fn check_in_background(&self) -> Receiver<Status> {
        let (send, receive) = mpsc::channel();
        let updater = self.clone();
        thread::spawn(move || {
            // Nobody has to wait for it.
            let _ = send.send(updater.check());
        });
        receive
    }

    /// For "Restart now". If it returns true, close the app; the new version opens afterwards. The person may still
    /// choose to stay, because of unsaved changes: then call [`Updater::stay`].
    #[must_use]
    pub fn restart(&self) -> bool {
        let ready = self.status().phase == Phase::Ready;
        if ready {
            lock(&self.0.state).restarting = true;
        }
        ready
    }

    /// Whether the app is closing in order to restart. A Mac app has to quit then, not only close its window.
    #[must_use]
    pub fn is_restarting(&self) -> bool {
        lock(&self.0.state).restarting
    }

    /// The app is not closing after all.
    pub fn stay(&self) {
        lock(&self.0.state).restarting = false;
    }

    /// The computer is shutting down, or is not after all. A shutdown leaves no time to install, and being cut off
    /// half-way could damage the app.
    pub fn shutdown(&self, shutdown: Shutdown) {
        lock(&self.0.state).shutting_down = shutdown == Shutdown::Begun;
    }
}

fn tick(weak: &Weak<Inner>, stop: &Receiver<()>, first: Duration, every: Duration) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let updater = Updater(inner);
    {
        // As in `check`: held, poisoned or not.
        let _busy = updater.0.busy.lock();
        updater.resume();
    }
    drop(updater);
    let mut wait = first;
    while stop.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let updater = Updater(inner);
        if updater.automatic() {
            updater.check();
        }
        wait = every;
    }
}
