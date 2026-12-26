//! The app's end of the line.

use super::{incoming, random};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use serde_json::json;

use super::{Answer, LATE, NO_DIAGRAM, Request, Responder, sys};

/// More connections at once than this are closed.
const CROWD: usize = 64;

#[derive(Clone, Copy)]
struct Waits {
    /// For the app to answer.
    answer: Duration,
    /// For a connection to send its request, or take its answer.
    idle: Duration,
}

const WAITS: Waits = Waits {
    answer: Duration::from_secs(70),
    idle: Duration::from_secs(80),
};

/// The app's end of the line, open for as long as this is kept.
#[derive(Debug)]
pub struct Link {
    note: PathBuf,
    written: String,
    address: String,
    stop: Arc<AtomicBool>,
    stopper: sys::Stopper,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

impl Link {
    /// Listens, and writes `link.json` in `dir`. Requests come out of the receiver; `wake` is called after each one is
    /// put there, from another thread, so that a sleeping event loop can look. Dropping the `Link` closes the line.
    ///
    /// # Errors
    /// When the settings folder cannot be written, or listening fails.
    pub fn start(
        dir: &Path,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<(Self, Receiver<Request>)> {
        Self::start_with(dir, Arc::new(wake), WAITS)
    }

    fn start_with(dir: &Path, wake: Wake, waits: Waits) -> io::Result<(Self, Receiver<Request>)> {
        fs::create_dir_all(dir)?;
        let token = random::hex(32)?;
        let address = sys::address(dir)?;
        let mut listener = sys::Listener::bind(&address)?;
        let stopper = listener.stopper()?;
        let note = dir.join("link.json");
        let written = json!({ "address": address, "token": token }).to_string();
        write_private(&note, &written)?;

        let stop = Arc::new(AtomicBool::new(false));
        let (requests, received) = mpsc::channel();
        let stopped = Arc::clone(&stop);
        let accept = move || {
            let open = Arc::new(AtomicUsize::new(0));
            while !stopped.load(Ordering::SeqCst) {
                let Ok(connection) = listener.accept() else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                if open.load(Ordering::SeqCst) >= CROWD {
                    continue;
                }
                open.fetch_add(1, Ordering::SeqCst);
                let (token, requests, wake) = (token.clone(), requests.clone(), Arc::clone(&wake));
                let (open_in, stopped) = (Arc::clone(&open), Arc::clone(&stopped));
                let spawned = thread::Builder::new().spawn(move || {
                    converse(connection, &token, &requests, &*wake, &stopped, waits);
                    open_in.fetch_sub(1, Ordering::SeqCst);
                });
                if spawned.is_err() {
                    open.fetch_sub(1, Ordering::SeqCst);
                }
            }
        };
        thread::Builder::new()
            .name("link".to_owned())
            .spawn(accept)?;
        let link = Self {
            note,
            written,
            address,
            stop,
            stopper,
        };
        Ok((link, received))
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Another copy of the app may have taken over the folder, and its line is left alone.
        let ours = fs::read_to_string(&self.note).is_ok_and(|text| text == self.written);
        self.stopper.stop(&self.address);
        if ours {
            let _ = fs::remove_file(&self.note);
            sys::forget(&self.address);
        }
    }
}

fn write_private(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write as _;

    let _ = fs::remove_file(path);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)?.write_all(text.as_bytes())
}

fn converse(
    mut connection: sys::Conn,
    token: &str,
    requests: &Sender<Request>,
    wake: &(dyn Fn() + Send + Sync),
    stopped: &AtomicBool,
    waits: Waits,
) {
    use std::io::Write as _;

    let Some(body) = incoming::first_line(&mut connection, waits.idle)
        .and_then(|line| incoming::admit(&line, token))
    else {
        return;
    };
    if stopped.load(Ordering::SeqCst) {
        return;
    }
    let (send, answer) = mpsc::channel();
    let request = Request {
        body,
        reply: Responder(send),
    };
    let answer = if requests.send(request).is_err() {
        Answer::error(NO_DIAGRAM)
    } else {
        wake();
        match answer.recv_timeout(waits.answer) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => Answer::error(LATE),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    };
    connection.set_deadline(Instant::now() + waits.idle);
    let _ = connection.write_all(answer.to_line().as_bytes());
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::{env, fs, process};

    use super::super::{client, json};
    use super::*;

    #[test]
    fn waiting_ends() {
        let dir = env::temp_dir().join(format!("zl-waits-{}", process::id()));
        let waits = Waits {
            answer: Duration::from_millis(100),
            idle: Duration::from_millis(100),
        };
        let (link, requests) = Link::start_with(&dir, Arc::new(|| {}), waits).expect("starts");
        // Nothing answers: the app's side gives up and says so.
        assert_eq!(
            client::ask(&dir, "read", &json!({}), "t"),
            Answer::error(LATE),
            "an unanswered request"
        );
        drop(requests.recv());
        // A client that sends nothing is let go.
        let note = fs::read_to_string(dir.join("link.json")).expect("note");
        let address = json::parse_json(&note).expect("json")["address"].clone();
        let quiet = sys::Client::connect(address.as_str().expect("text")).expect("connects");
        let got = quiet.receive(Duration::from_secs(5), 100).expect("closed");
        assert!(got.is_empty(), "{got:?}");
        // And a client that waits too little says so itself.
        let Ok(mut pending) = client::open(&dir, "read", &json!({}), "t") else {
            panic!("not sent");
        };
        pending.wait = Duration::from_millis(20);
        assert_eq!(pending.wait(), Answer::error(LATE));
        drop(link);
        let _ = fs::remove_dir_all(dir);
    }
}
