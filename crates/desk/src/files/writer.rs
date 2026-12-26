//! Writes on a thread of its own, in order, so that a big diagram never holds up drawing.

use super::{document, settings};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::{fs, thread};

use infinigram_core::model::Diagram;

use super::document::Mark;

/// Told that something is done, so that the window can ask for it.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// A file of our own and what is to be in it.
pub(crate) struct SmallFile {
    pub to: PathBuf,
    pub data: Vec<u8>,
}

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
        session: SmallFile,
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
    pub(crate) fn new(notify: Notify) -> Self {
        let (report, done) = channel();
        let mut writer = Self {
            jobs: None,
            done,
            thread: None,
            report,
            notify,
        };
        let (jobs, todo) = channel::<Job>();
        let (report, notify) = (writer.report.clone(), Arc::clone(&writer.notify));
        let thread = thread::Builder::new().name("writer".into()).spawn(move || {
            for job in todo {
                if let Some(done) = run(job) {
                    let _ = report.send(done);
                    notify();
                }
            }
        });
        // Without a thread, the work is done where it is asked for.
        if let Ok(thread) = thread {
            writer.jobs = Some(jobs);
            writer.thread = Some(thread);
        }
        writer
    }

    pub(crate) fn put(&self, job: Job) {
        let job = match &self.jobs {
            Some(jobs) => match jobs.send(job) {
                Ok(()) => return,
                Err(unsent) => unsent.0,
            },
            None => job,
        };
        if let Some(done) = run(job) {
            let _ = self.report.send(done);
            (self.notify)();
        }
    }

    pub(crate) fn take(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }

    /// Waits until everything asked for is written.
    pub(crate) fn flush(&self) {
        let (answer, answered) = channel();
        self.put(Job::Flush(answer));
        let _ = answered.recv();
    }
}

impl Drop for Writer {
    /// Quitting waits for what is being written.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(job: Job) -> Option<Done> {
    let write = |to: &PathBuf, data: &[u8]| {
        settings::write_safely(to, data).map_err(|error| error.to_string())
    };
    match job {
        Job::Save { to, diagram, mark } => {
            let text = diagram.to_json();
            let result =
                write(&to, text.as_bytes()).map(|()| document::modified(&to).unwrap_or(0.0));
            Some(Done::Saved { to, mark, result })
        }
        Job::Draft {
            to,
            diagram,
            session,
        } => {
            // Nothing is said when this fails, as in the Electron app. The session only speaks of a copy that is there.
            if write(&to, diagram.to_json().as_bytes()).is_ok() {
                let _ = write(&session.to, &session.data);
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
        Job::Flush(answer) => {
            let _ = answer.send(());
            None
        }
    }
}
