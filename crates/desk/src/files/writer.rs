//! Writes on a thread of its own, in order, so that a big diagram never holds up drawing.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use infinigram_core::model::Diagram;

use super::document::{Mark, modified};
use super::settings::write_safely;

/// Told that something is done, so that the window can ask for it.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// Something to write.
pub(crate) enum Job {
    /// A diagram to its file.
    Save {
        to: PathBuf,
        diagram: Box<Diagram>,
        mark: Mark,
    },
    /// The recovery copy, and then what goes with it.
    Draft {
        to: PathBuf,
        diagram: Box<Diagram>,
        then: (PathBuf, Vec<u8>),
    },
    /// A small file of our own.
    Bytes { to: PathBuf, data: Vec<u8> },
    /// An exported picture or page, which the person is told about.
    Export { to: PathBuf, data: Vec<u8> },
    /// Removes a file.
    Remove(PathBuf),
    /// Answers when all before it is done.
    Flush(Sender<()>),
}

/// What came of a job that someone waits for.
pub(crate) enum Done {
    Saved {
        to: PathBuf,
        mark: Mark,
        result: Result<f64, String>,
    },
    Exported {
        to: PathBuf,
        result: Result<(), String>,
    },
}

pub(crate) struct Writer {
    jobs: Option<Sender<Job>>,
    done: Receiver<Done>,
    thread: Option<JoinHandle<()>>,
    report: Sender<Done>,
    notify: Notify,
}

impl Writer {
    pub fn new(notify: Notify) -> Writer {
        let (report, done) = channel();
        let mut w = Writer {
            jobs: None,
            done,
            thread: None,
            report,
            notify,
        };
        let (jobs, todo) = channel::<Job>();
        let (report, notify) = (w.report.clone(), w.notify.clone());
        let thread = std::thread::Builder::new()
            .name("writer".into())
            .spawn(move || {
                for job in todo {
                    if let Some(done) = run(job) {
                        let _ = report.send(done);
                        notify();
                    }
                }
            });
        // Without a thread, the work is done where it is asked for.
        if let Ok(thread) = thread {
            w.jobs = Some(jobs);
            w.thread = Some(thread);
        }
        w
    }

    pub fn put(&self, job: Job) {
        let job = match &self.jobs {
            Some(jobs) => match jobs.send(job) {
                Ok(()) => return,
                Err(e) => e.0,
            },
            None => job,
        };
        if let Some(done) = run(job) {
            let _ = self.report.send(done);
            (self.notify)();
        }
    }

    pub fn take(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }

    /// Waits until everything asked for is written.
    pub fn flush(&self) {
        let (tx, rx) = channel();
        self.put(Job::Flush(tx));
        let _ = rx.recv();
    }
}

impl Drop for Writer {
    /// Quitting waits for what is being written.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(job: Job) -> Option<Done> {
    let write = |to: &PathBuf, data: &[u8]| write_safely(to, data).map_err(|e| e.to_string());
    match job {
        Job::Save { to, diagram, mark } => {
            let text = diagram.to_json();
            let result = write(&to, text.as_bytes()).map(|()| modified(&to).unwrap_or(0.0));
            Some(Done::Saved { to, mark, result })
        }
        Job::Draft { to, diagram, then } => {
            // Nothing is said when this fails, as in the Electron app. The session only speaks of a copy that is there.
            if write(&to, diagram.to_json().as_bytes()).is_ok() {
                let _ = write(&then.0, &then.1);
            }
            None
        }
        Job::Bytes { to, data } => {
            let _ = write(&to, &data);
            None
        }
        Job::Export { to, data } => {
            let result = write(&to, &data);
            Some(Done::Exported { to, result })
        }
        Job::Remove(path) => {
            let _ = fs::remove_file(path);
            None
        }
        Job::Flush(tx) => {
            let _ = tx.send(());
            None
        }
    }
}
