//! The private line between the running app and its MCP server: a named pipe on Windows and a socket file elsewhere,
//! never a network port. The address and a password are in `link.json` in the settings folder, which only this person's
//! account can read. Both ends speak exactly as the TypeScript app and its `server.cjs` do, so either can be mixed with
//! these. One request is one line of JSON, `{token, tool, args, client}`, and one answer is one line, `{text, image?,
//! error?}`, after which the app closes the connection.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Said when there is no app to reach, or it does not let AI apps connect.
pub const CLOSED: &str = "Infinigram is not open, or it does not let AI apps connect. Ask the person to open the app, and to check Menu, then Connect Claude.";
/// Said when an answer takes too long.
pub const LATE: &str = "The diagram app did not answer in time.";
/// Said by the app when it cannot look at a diagram at the moment.
pub const NO_DIAGRAM: &str = "No diagram is open in Infinigram.";
/// Said by the app when asked for a tool it does not have, by a newer MCP server.
pub const UNKNOWN_REQUEST: &str =
    "This version of the app does not know that request. Update the app or the MCP server.";

/// The longest request, counted as JavaScript counts text.
const LIMIT: usize = 4_000_000;
/// The longest answer the client takes. A picture is far smaller.
const ANSWER_LIMIT: usize = 64_000_000;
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
const CLIENT_WAIT: Duration = Duration::from_secs(75);

/// Where the app keeps its settings, which is where `link.json` goes. The same folder the Electron app uses.
pub fn settings_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("APPDATA").or_else(|| Some(std::env::home_dir()?.join("AppData").join("Roaming")))
    } else if cfg!(target_os = "macos") {
        Some(
            std::env::home_dir()?
                .join("Library")
                .join("Application Support"),
        )
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))
    };
    Some(base?.join("Infinigram"))
}

/// What goes back to the AI app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// The words.
    pub text: String,
    /// A PNG, in base64.
    pub image: Option<String>,
    /// Whether it did not work.
    pub error: bool,
}

impl Answer {
    /// Words that answer a request.
    pub fn ok(text: impl Into<String>) -> Self {
        Answer {
            text: text.into(),
            ..Answer::default()
        }
    }

    /// Why a request did not work.
    pub fn error(text: impl Into<String>) -> Self {
        Answer {
            text: text.into(),
            image: None,
            error: true,
        }
    }

    fn line(&self) -> String {
        let mut v = json!({ "text": self.text });
        if let Some(image) = &self.image {
            v["image"] = json!(image);
        }
        if self.error {
            v["error"] = json!(true);
        }
        format!("{v}\n")
    }

    fn parse(text: &[u8]) -> Option<Answer> {
        let v = parse_json(&String::from_utf8_lossy(text))?;
        Some(Answer {
            text: v.get("text")?.as_str()?.to_owned(),
            image: v
                .get("image")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            error: v.get("error").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// Reads JSON as JavaScript writes it. Text cut through the middle of an emoji leaves half a character, written as
/// `\udxxx`, which `serde_json` refuses; such a half becomes the replacement character.
pub(crate) fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text)
        .ok()
        .or_else(|| serde_json::from_str(&mend(text)).ok())
}

fn mend(text: &str) -> String {
    let b = text.as_bytes();
    let unit = |at: usize| -> Option<u16> {
        if b.get(at..at + 2)? != b"\\u" {
            return None;
        }
        u16::from_str_radix(std::str::from_utf8(b.get(at + 2..at + 6)?).ok()?, 16).ok()
    };
    let mut out = String::with_capacity(text.len());
    let (mut kept, mut i) = (0, 0);
    while i < b.len() {
        if b[i] != b'\\' {
            i += 1;
            continue;
        }
        match unit(i) {
            Some(0xd800..=0xdbff) if matches!(unit(i + 6), Some(0xdc00..=0xdfff)) => i += 12,
            Some(0xd800..=0xdfff) => {
                out.push_str(&text[kept..i]);
                out.push_str("\\ufffd");
                i += 6;
                kept = i;
            }
            // Any other escape, so that `\\ud800` stays the plain text it is.
            _ => i += 2,
        }
    }
    out.push_str(&text[kept.min(text.len())..]);
    out
}

/// One thing an AI app asks of the running app.
#[derive(Debug)]
pub struct Request {
    /// `{"tool": text, "args": object, "client": text}`. `client` is what the AI app calls itself.
    pub body: Value,
    /// Takes the answer. Dropping it closes the connection without one.
    pub reply: Responder,
}

impl Request {
    /// The name of the tool.
    pub fn tool(&self) -> &str {
        self.body["tool"].as_str().unwrap_or_default()
    }

    /// Its arguments.
    pub fn args(&self) -> &Value {
        &self.body["args"]
    }

    /// What the AI app calls itself, such as `claude-code`.
    pub fn client(&self) -> &str {
        self.body["client"].as_str().unwrap_or_default()
    }
}

/// Answers one request, later and from any thread.
#[derive(Debug)]
pub struct Responder(Sender<Answer>);

impl Responder {
    /// Sends the answer. Nothing happens if the other side has given up.
    pub fn send(self, answer: Answer) {
        let _ = self.0.send(answer);
    }
}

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
    ) -> io::Result<(Link, Receiver<Request>)> {
        Self::start_with(dir, Arc::new(wake), WAITS)
    }

    fn start_with(dir: &Path, wake: Wake, waits: Waits) -> io::Result<(Link, Receiver<Request>)> {
        std::fs::create_dir_all(dir)?;
        let token = random_hex(32)?;
        let address = sys::address(dir)?;
        let listener = sys::Listener::bind(&address)?;
        let stopper = listener.stopper()?;
        let note = dir.join("link.json");
        let written = json!({ "address": address, "token": token }).to_string();
        write_private(&note, &written)?;

        let stop = Arc::new(AtomicBool::new(false));
        let (requests, received) = mpsc::channel();
        let stopped = stop.clone();
        let accept = move || {
            let open = Arc::new(AtomicUsize::new(0));
            while !stopped.load(Ordering::SeqCst) {
                let Ok(conn) = listener.accept() else {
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
                let (token, requests, wake) = (token.clone(), requests.clone(), wake.clone());
                let (open_in, stopped) = (open.clone(), stopped.clone());
                let spawned = thread::Builder::new().spawn(move || {
                    converse(conn, &token, &requests, &*wake, &stopped, waits);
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
        let link = Link {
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
        let ours = std::fs::read_to_string(&self.note).is_ok_and(|s| s == self.written);
        self.stopper.stop(&self.address);
        if ours {
            let _ = std::fs::remove_file(&self.note);
            sys::forget(&self.address);
        }
    }
}

fn random_hex(bytes: usize) -> io::Result<String> {
    let mut raw = vec![0; bytes];
    getrandom::fill(&mut raw).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

/// Takes the same time however much of the password is right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && std::hint::black_box(a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

/// The request in a line, if it is one and the password is right.
fn admit(line: &[u8], token: &str) -> Option<Value> {
    let m = parse_json(&String::from_utf8_lossy(line))?;
    if !same(m.get("token")?.as_str()?.as_bytes(), token.as_bytes()) {
        return None;
    }
    let text = |key: &str| match m.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    let args = match m.get("args") {
        None | Some(Value::Null) => json!({}),
        Some(a) => a.clone(),
    };
    Some(json!({ "tool": text("tool"), "args": args, "client": text("client") }))
}

/// The first line that arrives, unless it is too long or too slow.
fn first_line(conn: &mut sys::Conn, wait: Duration) -> Option<Vec<u8>> {
    let until = Instant::now() + wait;
    let (mut got, mut units) = (Vec::new(), 0);
    let mut part = vec![0; 64 * 1024];
    loop {
        conn.set_deadline(until);
        let n = match conn.read(&mut part) {
            Ok(0) => return None,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        // UTF-16 units: one for each character, two for those of four bytes.
        units += part[..n]
            .iter()
            .map(|&b| usize::from(b & 0xc0 != 0x80) + usize::from(b >= 0xf0))
            .sum::<usize>();
        if units > LIMIT {
            return None;
        }
        let end = part[..n].iter().position(|&b| b == b'\n');
        got.extend_from_slice(&part[..end.unwrap_or(n)]);
        if end.is_some() {
            return Some(got);
        }
    }
}

fn converse(
    mut conn: sys::Conn,
    token: &str,
    requests: &Sender<Request>,
    wake: &(dyn Fn() + Send + Sync),
    stopped: &AtomicBool,
    waits: Waits,
) {
    let Some(body) = first_line(&mut conn, waits.idle).and_then(|l| admit(&l, token)) else {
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
            Ok(a) => a,
            Err(RecvTimeoutError::Timeout) => Answer::error(LATE),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    };
    conn.set_deadline(Instant::now() + waits.idle);
    let _ = conn.write_all(answer.line().as_bytes());
}

/// A request that has been sent, waiting for its answer.
pub(crate) struct Pending {
    conn: sys::Client,
    wait: Duration,
}

/// Connects to the app named in `dir/link.json` and sends one request.
pub(crate) fn open(dir: &Path, tool: &str, args: &Value, client: &str) -> Result<Pending, Answer> {
    let closed = || Answer::error(CLOSED);
    let note = std::fs::read_to_string(dir.join("link.json")).map_err(|_| closed())?;
    let note = parse_json(&note).ok_or_else(closed)?;
    let (Some(address), Some(token)) = (note["address"].as_str(), note["token"].as_str()) else {
        return Err(closed());
    };
    let line = format!(
        "{}\n",
        json!({ "token": token, "tool": tool, "args": args, "client": client })
    );
    let mut conn = sys::Client::connect(address).map_err(|_| closed())?;
    conn.send(line.as_bytes()).map_err(|_| closed())?;
    Ok(Pending {
        conn,
        wait: CLIENT_WAIT,
    })
}

impl Pending {
    pub(crate) fn wait(self) -> Answer {
        match self.conn.receive(self.wait, ANSWER_LIMIT) {
            Ok(got) => Answer::parse(&got).unwrap_or_else(|| Answer::error(CLOSED)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Answer::error(LATE)
            }
            Err(_) => Answer::error(CLOSED),
        }
    }
}

/// Asks the running app, whose line is described in `dir`, and waits for its answer. Every failure is an answer too.
pub fn ask(dir: &Path, tool: &str, args: &Value, client: &str) -> Answer {
    match open(dir, tool, args, client) {
        Ok(pending) => pending.wait(),
        Err(answer) => answer,
    }
}

#[cfg(unix)]
mod sys {
    use std::io::{self, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::{Duration, Instant};

    pub fn address(dir: &Path) -> io::Result<String> {
        dir.join("link.sock")
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("The settings folder's name is not text."))
    }

    pub fn forget(address: &str) {
        let _ = std::fs::remove_file(address);
    }

    pub struct Listener(UnixListener);

    impl Listener {
        pub fn bind(address: &str) -> io::Result<Self> {
            let _ = std::fs::remove_file(address);
            let listener = UnixListener::bind(address)?;
            std::fs::set_permissions(address, std::fs::Permissions::from_mode(0o600))?;
            Ok(Listener(listener))
        }

        pub fn stopper(&self) -> io::Result<Stopper> {
            Ok(Stopper)
        }

        pub fn accept(&self) -> io::Result<Conn> {
            let (stream, _) = self.0.accept()?;
            Ok(Conn {
                stream,
                until: None,
            })
        }
    }

    #[derive(Debug)]
    pub struct Stopper;

    impl Stopper {
        /// A connection of our own gets the listener out of its wait.
        pub fn stop(&self, address: &str) {
            let _ = UnixStream::connect(address);
        }
    }

    /// A connection on which reads and writes give up at a set moment.
    pub struct Conn {
        stream: UnixStream,
        until: Option<Instant>,
    }

    impl Conn {
        pub fn set_deadline(&mut self, until: Instant) {
            self.until = Some(until);
        }

        fn left(&self) -> io::Result<Option<Duration>> {
            self.until
                .map(|until| {
                    until
                        .checked_duration_since(Instant::now())
                        .filter(|d| !d.is_zero())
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

    pub struct Client(Conn);

    impl Client {
        pub fn connect(address: &str) -> io::Result<Self> {
            Ok(Client(Conn {
                stream: UnixStream::connect(address)?,
                until: None,
            }))
        }

        pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.0.set_deadline(Instant::now() + super::CLIENT_WAIT);
            self.0.write_all(bytes)
        }

        /// Everything until the other side closes.
        pub fn receive(mut self, wait: Duration, limit: usize) -> io::Result<Vec<u8>> {
            self.0.set_deadline(Instant::now() + wait);
            let mut got = Vec::new();
            (&mut self.0).take(limit as u64).read_to_end(&mut got)?;
            Ok(got)
        }
    }
}

#[cfg(windows)]
mod sys {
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

    use windows_sys::Win32::Foundation::{
        ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE,
        INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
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
        CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, SetEvent,
        WaitForMultipleObjects,
    };

    pub fn address(_dir: &Path) -> io::Result<String> {
        Ok(format!(r"\\.\pipe\infinigram-{}", super::random_hex(12)?))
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_of_emoji_are_mended() {
        let v = parse_json(r#"{"text":"a\ud83d… \ud83d\ude00 \\ud800"}"#).expect("json");
        assert_eq!(v["text"], "a\u{fffd}… \u{1f600} \\ud800");
    }

    #[test]
    fn waiting_ends() {
        let dir = std::env::temp_dir().join(format!("zl-waits-{}", std::process::id()));
        let waits = Waits {
            answer: Duration::from_millis(100),
            idle: Duration::from_millis(100),
        };
        let (link, requests) = Link::start_with(&dir, Arc::new(|| {}), waits).expect("starts");
        // Nothing answers: the app's side gives up and says so.
        assert_eq!(
            ask(&dir, "read", &json!({}), "t"),
            Answer::error(LATE),
            "an unanswered request"
        );
        drop(requests.recv());
        // A client that sends nothing is let go.
        let note = std::fs::read_to_string(dir.join("link.json")).expect("note");
        let address = parse_json(&note).expect("json")["address"].clone();
        let quiet = sys::Client::connect(address.as_str().expect("text")).expect("connects");
        let got = quiet.receive(Duration::from_secs(5), 100).expect("closed");
        assert!(got.is_empty());
        // And a client that waits too little says so itself.
        let Ok(mut pending) = open(&dir, "read", &json!({}), "t") else {
            panic!("not sent");
        };
        pending.wait = Duration::from_millis(20);
        assert_eq!(pending.wait(), Answer::error(LATE));
        drop(link);
        let _ = std::fs::remove_dir_all(dir);
    }
}
