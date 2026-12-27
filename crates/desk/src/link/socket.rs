//! Socket files.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

use super::client::CLIENT_WAIT;

pub(super) fn address(dir: &Path) -> io::Result<String> {
    dir.join("link.sock")
        .into_os_string()
        .into_string()
        .map_err(|_| io::Error::other("The settings folder's name is not text."))
}

pub(super) fn forget(address: &str) {
    let _ = fs::remove_file(address);
}

pub(super) struct Listener(UnixListener);

impl Listener {
    pub(super) fn bind(address: &str) -> io::Result<Self> {
        use std::os::unix::fs::PermissionsExt as _;

        let _ = fs::remove_file(address);
        let listener = UnixListener::bind(address)?;
        fs::set_permissions(address, fs::Permissions::from_mode(0o600))?;
        Ok(Self(listener))
    }

    #[expect(
        clippy::unused_self,
        clippy::unnecessary_wraps,
        reason = "as the pipe half needs"
    )]
    pub(super) fn stopper(&self) -> io::Result<Stopper> {
        Ok(Stopper)
    }

    pub(super) fn accept(&mut self) -> io::Result<Conn> {
        let (stream, _) = self.0.accept()?;
        Ok(Conn {
            stream,
            until: None,
        })
    }
}

#[derive(Debug)]
pub(super) struct Stopper;

impl Stopper {
    /// A connection of our own gets the listener out of its wait.
    #[expect(clippy::unused_self, reason = "as the pipe half needs")]
    pub(super) fn stop(&self, address: &str) {
        let _ = UnixStream::connect(address);
    }
}

/// A connection on which reads and writes give up at a set moment.
pub(super) struct Conn {
    stream: UnixStream,
    until: Option<Instant>,
}

impl Conn {
    pub(super) fn set_deadline(&mut self, until: Instant) {
        self.until = Some(until);
    }

    fn left(&self) -> io::Result<Option<Duration>> {
        self.until
            .map(|until| {
                until
                    .checked_duration_since(Instant::now())
                    .filter(|left| !left.is_zero())
                    .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))
            })
            .transpose()
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // A Mac refuses this once the other side has gone, and then the read cannot block anyway.
        let _ = self.stream.set_read_timeout(self.left()?);
        self.stream.read(buf)
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = self.stream.set_write_timeout(self.left()?);
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) struct Client(Conn);

impl Client {
    pub(super) fn connect(address: &str) -> io::Result<Self> {
        Ok(Self(Conn {
            stream: UnixStream::connect(address)?,
            until: None,
        }))
    }

    pub(super) fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.set_deadline(Instant::now() + CLIENT_WAIT);
        self.0.write_all(bytes)
    }

    /// Everything until the other side closes.
    pub(super) fn receive(mut self, wait: Duration, limit: usize) -> io::Result<Vec<u8>> {
        self.0.set_deadline(Instant::now() + wait);
        let mut got = Vec::new();
        (&mut self.0).take(limit as u64).read_to_end(&mut got)?;
        Ok(got)
    }
}
