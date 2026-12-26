//! Named pipes. The standard library cannot make them, nor give up waiting on one, hence the calls to Windows, which
//! are in [`super::win32`].

use super::random;
use super::win32::Instance;
use crate::win32_text;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::io::OwnedHandle;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, ERROR_PIPE_BUSY};
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows_sys::Win32::System::Threading::INFINITE;

use super::win32;

pub(super) fn address(_dir: &Path) -> io::Result<String> {
    Ok(format!(r"\\.\pipe\infinigram-{}", random::hex(12)?))
}

/// A pipe goes away with its last handle.
pub(super) fn forget(_address: &str) {}

pub(super) struct Listener {
    name: Vec<u16>,
    next: Option<OwnedHandle>,
    stop: Arc<OwnedHandle>,
}

impl Listener {
    pub(super) fn bind(address: &str) -> io::Result<Self> {
        let name = win32_text::wide(address);
        let first = win32::pipe_instance(&name, Instance::First)?;
        Ok(Self {
            name,
            next: Some(first),
            stop: Arc::new(win32::event()?),
        })
    }

    #[expect(clippy::unnecessary_wraps, reason = "as the socket half needs")]
    pub(super) fn stopper(&self) -> io::Result<Stopper> {
        Ok(Stopper(Arc::clone(&self.stop)))
    }

    pub(super) fn accept(&mut self) -> io::Result<Conn> {
        let pipe = match self.next.take() {
            Some(pipe) => pipe,
            None => win32::pipe_instance(&self.name, Instance::Further)?,
        };
        let done = win32::event()?;
        win32::connect(&pipe, &done, &self.stop)?;
        // The next one is made at once, so the name never goes missing.
        self.next = win32::pipe_instance(&self.name, Instance::Further).ok();
        Ok(Conn {
            pipe,
            done,
            until: None,
        })
    }
}

#[derive(Debug)]
pub(super) struct Stopper(Arc<OwnedHandle>);

impl Stopper {
    pub(super) fn stop(&self, _address: &str) {
        win32::set_event(&self.0);
    }
}

/// A connection on which reads and writes give up at a set moment. Closing it leaves what was written to be read.
pub(super) struct Conn {
    pipe: OwnedHandle,
    done: OwnedHandle,
    until: Option<Instant>,
}

impl Conn {
    pub(super) fn set_deadline(&mut self, until: Instant) {
        self.until = Some(until);
    }

    fn millis(&self) -> u32 {
        self.until.map_or(INFINITE, |until| {
            until.saturating_duration_since(Instant::now()).as_millis() as u32
        })
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match win32::read(&self.pipe, &self.done, self.millis(), buf) {
            Err(error) if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
            count => count.map(|count| count as usize),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        win32::write(&self.pipe, &self.done, self.millis(), buf).map(|count| count as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) struct Client(File);

impl Client {
    pub(super) fn connect(address: &str) -> io::Result<Self> {
        use std::os::windows::fs::OpenOptionsExt as _;

        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let opened = OpenOptions::new()
                .read(true)
                .write(true)
                // Whoever holds the pipe may learn who we are, but not act as us.
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(address);
            match opened {
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && Instant::now() < until =>
                {
                    thread::sleep(Duration::from_millis(10));
                }
                other => return other.map(Client),
            }
        }
    }

    pub(super) fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }

    /// Everything until the other side closes. A read cannot be given a time limit here, so it has its own thread.
    pub(super) fn receive(self, wait: Duration, limit: usize) -> io::Result<Vec<u8>> {
        let (send, received) = mpsc::channel();
        thread::Builder::new().spawn(move || {
            let mut all = Vec::new();
            let read = self.0.take(limit as u64).read_to_end(&mut all);
            let _ = send.send(read.map(|_| all));
        })?;
        received
            .recv_timeout(wait)
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
    }
}
