//! Named pipes. The standard library cannot make them, nor give up waiting on one, hence the calls to Windows.
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use super::random::random_hex;

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile,
    SECURITY_IDENTIFICATION, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, SetEvent, WaitForMultipleObjects,
};

pub fn address(_dir: &Path) -> io::Result<String> {
    Ok(format!(r"\\.\pipe\infinigram-{}", random_hex(12)?))
}

/// A pipe goes away with its last handle.
pub fn forget(_address: &str) {}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain([0]).collect()
}

fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle that was just made for us, and that nothing else will close.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) })
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: no name and no attributes; the result is checked.
    owned(unsafe { CreateEventW(null(), 1, 0, null()) })
}

fn raw(h: &OwnedHandle) -> HANDLE {
    h.as_raw_handle() as HANDLE
}

/// Lets in this person's account and the system, and nobody else.
struct Private(PSECURITY_DESCRIPTOR);

impl Private {
    fn new() -> io::Result<Self> {
        let mut token: HANDLE = null_mut();
        // SAFETY: writes one handle, which `owned` takes over.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = owned(token)?;
        // Room for the user's SID, aligned for the struct that begins it.
        let mut buf = [0u64; 32];
        let mut used = 0;
        // SAFETY: the size given is that of the buffer.
        let ok = unsafe {
            GetTokenInformation(
                raw(&token),
                TokenUser,
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
                &mut used,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut text: *mut u16 = null_mut();
        // SAFETY: the call above filled a TOKEN_USER, whose SID lies in `buf`.
        let ok = unsafe {
            ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a text ending in 0, freed once after it is copied.
        let sid = unsafe {
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            sid
        };
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"));
        let mut descriptor = null_mut();
        // SAFETY: the text ends in 0; the result is freed in `drop`.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Private(descriptor))
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion above.
        unsafe { LocalFree(self.0) };
    }
}

fn instance(name: &[u16], first: bool) -> io::Result<OwnedHandle> {
    let private = Private::new()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: private.0,
        bInheritHandle: 0,
    };
    let open = PIPE_ACCESS_DUPLEX
        | FILE_FLAG_OVERLAPPED
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    // SAFETY: the name ends in 0 and the attributes live through the call.
    owned(unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            &attributes,
        )
    })
}

/// Runs one overlapped call, waiting until it ends, `stop` is set or the time is up.
fn overlapped(
    handle: HANDLE,
    done: &OwnedHandle,
    stop: Option<HANDLE>,
    millis: u32,
    start: impl FnOnce(*mut OVERLAPPED) -> i32,
) -> io::Result<u32> {
    // SAFETY: all zero is a valid OVERLAPPED.
    let mut o: OVERLAPPED = unsafe { std::mem::zeroed() };
    o.hEvent = raw(done);
    if start(&mut o) == 0 {
        let e = io::Error::last_os_error();
        match e.raw_os_error().map(|c| c as u32) {
            Some(ERROR_IO_PENDING) => {}
            Some(ERROR_PIPE_CONNECTED) => return Ok(0),
            _ => return Err(e),
        }
    }
    let events = [raw(done), stop.unwrap_or(null_mut())];
    let count = if stop.is_some() { 2 } else { 1 };
    // SAFETY: `count` handles from the array, all open.
    let waited = unsafe { WaitForMultipleObjects(count, events.as_ptr(), 0, millis) };
    let mut moved = 0;
    if waited != WAIT_OBJECT_0 {
        // SAFETY: the call is cancelled and then waited for, so `o` and the buffer outlive it.
        unsafe {
            CancelIoEx(handle, &o);
            GetOverlappedResult(handle, &o, &mut moved, 1);
        }
        return Err(io::ErrorKind::TimedOut.into());
    }
    // SAFETY: the call has ended.
    if unsafe { GetOverlappedResult(handle, &o, &mut moved, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(moved)
}

pub struct Listener {
    name: Vec<u16>,
    next: Mutex<Option<OwnedHandle>>,
    stop: Arc<OwnedHandle>,
}

impl Listener {
    pub fn bind(address: &str) -> io::Result<Self> {
        let name = wide(address);
        let first = instance(&name, true)?;
        Ok(Listener {
            name,
            next: Mutex::new(Some(first)),
            stop: Arc::new(event()?),
        })
    }

    pub fn stopper(&self) -> io::Result<Stopper> {
        Ok(Stopper(self.stop.clone()))
    }

    pub fn accept(&self) -> io::Result<Conn> {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        let pipe = match next.take() {
            Some(p) => p,
            None => instance(&self.name, false)?,
        };
        let done = event()?;
        let handle = raw(&pipe);
        overlapped(handle, &done, Some(raw(&self.stop)), INFINITE, |o| {
            // SAFETY: an open pipe and an OVERLAPPED that outlives the call.
            unsafe { ConnectNamedPipe(handle, o) }
        })?;
        // The next one is made at once, so the name never goes missing.
        *next = instance(&self.name, false).ok();
        Ok(Conn {
            pipe,
            done,
            until: None,
        })
    }
}

#[derive(Debug)]
pub struct Stopper(Arc<OwnedHandle>);

impl Stopper {
    pub fn stop(&self, _address: &str) {
        // SAFETY: an open event.
        unsafe { SetEvent(raw(&self.0)) };
    }
}

/// A connection on which reads and writes give up at a set moment. Closing it leaves what was written to be read.
pub struct Conn {
    pipe: OwnedHandle,
    done: OwnedHandle,
    until: Option<Instant>,
}

impl Conn {
    pub fn set_deadline(&mut self, until: Instant) {
        self.until = Some(until);
    }

    fn millis(&self) -> u32 {
        self.until.map_or(INFINITE, |u| {
            u.saturating_duration_since(Instant::now()).as_millis() as u32
        })
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (handle, len) = (raw(&self.pipe), buf.len().min(1 << 20) as u32);
        let n = overlapped(handle, &self.done, None, self.millis(), |o| {
            // SAFETY: the buffer is at least `len` long and outlives the call.
            unsafe { ReadFile(handle, buf.as_mut_ptr(), len, null_mut(), o) }
        });
        match n {
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) => Ok(0),
            n => n.map(|n| n as usize),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let (handle, len) = (raw(&self.pipe), buf.len().min(64 * 1024) as u32);
        overlapped(handle, &self.done, None, self.millis(), |o| {
            // SAFETY: the buffer is at least `len` long and outlives the call.
            unsafe { WriteFile(handle, buf.as_ptr(), len, null_mut(), o) }
        })
        .map(|n| n as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct Client(File);

impl Client {
    pub fn connect(address: &str) -> io::Result<Self> {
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

    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }

    /// Everything until the other side closes. A read cannot be given a time limit here, so it has its own thread.
    pub fn receive(self, wait: Duration, limit: usize) -> io::Result<Vec<u8>> {
        let (send, got) = mpsc::channel();
        thread::Builder::new().spawn(move || {
            let mut all = Vec::new();
            let read = self.0.take(limit as u64).read_to_end(&mut all);
            let _ = send.send(read.map(|_| all));
        })?;
        got.recv_timeout(wait)
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
    }
}
