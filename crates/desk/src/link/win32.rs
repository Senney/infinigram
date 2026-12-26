//! The calls to Windows that named pipes need, each behind a safe function.

use crate::win32_text;
use std::os::windows::io::{AsRawHandle, FromRawHandle as _, OwnedHandle};
use std::{io, mem, ptr};

use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, SetEvent, WaitForMultipleObjects,
};

/// Takes over a handle that a call has just given, or says why the call gave none.
///
/// # Safety
///
/// `handle` must be null, `INVALID_HANDLE_VALUE`, or an open handle that `CloseHandle` closes and that nothing else
/// owns.
unsafe fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: not one of the two values for no handle, so by the contract above it is open and ours alone.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// An event that stays set until it is reset, not set to begin with.
pub(super) fn event() -> io::Result<OwnedHandle> {
    // SAFETY: null stands for no attributes and no name, and nothing else is a pointer.
    let handle = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    // SAFETY: a new handle from `CreateEventW`, or null.
    unsafe { owned(handle) }
}

pub(super) fn set_event(event: &OwnedHandle) {
    // SAFETY: the handle is open, as it is borrowed from its owner.
    unsafe { SetEvent(event.as_raw_handle()) };
}

/// The token of this process, to ask who runs it.
fn process_token() -> io::Result<OwnedHandle> {
    // SAFETY: takes nothing, and gives a handle that stands for this process and is never closed.
    let process = unsafe { GetCurrentProcess() };
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: `token` is a place for one handle.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so `token` is a new handle that is ours to close.
    unsafe { owned(token) }
}

/// The security identifier of the person who runs this process, written out, such as `S-1-5-21-…`.
fn user_sid() -> io::Result<String> {
    let token = process_token()?;
    // Room for the TOKEN_USER and the SID after it, which is at most 68 bytes, aligned for the struct.
    let mut buffer = [0u64; 32];
    let mut used = 0;
    // SAFETY: the pointer and the size are those of `buffer`, and `used` is a place for one number.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &raw mut used,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call above succeeded, so `buffer`, which is aligned for it, begins with a TOKEN_USER.
    let sid: PSID = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: `sid` points into `buffer`, which is still there, and `text` is a place for one pointer.
    let ok = unsafe { ConvertSidToStringSidW(sid, &raw mut text) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so `text` ends in a zero, and it stays until it is freed below.
    let written = String::from_utf16_lossy(unsafe { win32_text::until_zero(text) });
    // SAFETY: allocated by the call for us to free with `LocalFree`, once. The borrow of it has ended.
    unsafe { LocalFree(text.cast()) };
    Ok(written)
}

/// A security descriptor that lets in this person's account and the system, and nobody else.
struct PrivateDescriptor(PSECURITY_DESCRIPTOR);

impl PrivateDescriptor {
    fn new() -> io::Result<Self> {
        let sddl = win32_text::wide(format!("D:P(A;;GA;;;{})(A;;GA;;;SY)", user_sid()?));
        let mut descriptor = ptr::null_mut();
        // SAFETY: the text ends in a zero, `descriptor` is a place for one pointer, and null says that the size is not
        // wanted.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }
}

impl Drop for PrivateDescriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion in `new` for us to free with `LocalFree`, and freed only here.
        unsafe { LocalFree(self.0) };
    }
}

/// Whether a pipe of this name is to be made, which fails if there is one, or one more of it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Instance {
    First,
    Further,
}

/// One more end of the pipe called `name`, which is wide and ends in a zero, for one client. It is made for
/// overlapped calls. [`Instance::First`] fails if the pipe is there already, so that nobody else can have made it.
pub(super) fn pipe_instance(name: &[u16], instance: Instance) -> io::Result<OwnedHandle> {
    assert!(name.ends_with(&[0]), "the name of a pipe ends in a zero");
    let descriptor = PrivateDescriptor::new()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let open = PIPE_ACCESS_DUPLEX
        | FILE_FLAG_OVERLAPPED
        | if instance == Instance::First {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
    // SAFETY: the name ends in a zero, and the attributes and the descriptor they point to live through the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            &raw const attributes,
        )
    };
    // SAFETY: a new handle from `CreateNamedPipeW`, or `INVALID_HANDLE_VALUE`.
    unsafe { owned(handle) }
}

/// Waits for a client to open this end of a pipe, until `stop` is set.
pub(super) fn connect(
    pipe: &OwnedHandle,
    done: &OwnedHandle,
    stop: &OwnedHandle,
) -> io::Result<()> {
    let start = |handle, state| {
        // SAFETY: `handle` is open, and `overlapped` keeps `state` until the call has ended.
        unsafe { ConnectNamedPipe(handle, state) }
    };
    // SAFETY: `start` begins one call, on the handle and state it is given, with no buffer.
    unsafe { overlapped(pipe, done, Some(stop), INFINITE, start) }?;
    Ok(())
}

/// Reads what is there into `buf`, waiting at most `millis`. Returns how many bytes.
pub(super) fn read(
    pipe: &OwnedHandle,
    done: &OwnedHandle,
    millis: u32,
    buf: &mut [u8],
) -> io::Result<u32> {
    let len = buf.len().min(1 << 20) as u32;
    let start = |handle, state| {
        // SAFETY: `buf` is at least `len` long, and it and `state` are kept until the call has ended.
        unsafe { ReadFile(handle, buf.as_mut_ptr(), len, ptr::null_mut(), state) }
    };
    // SAFETY: `start` begins one call, on the handle and state it is given. Its buffer is borrowed by this function,
    // which `overlapped` does not return to before the call has ended.
    unsafe { overlapped(pipe, done, None, millis, start) }
}

/// Writes the start of `buf`, waiting at most `millis`. Returns how many bytes.
pub(super) fn write(
    pipe: &OwnedHandle,
    done: &OwnedHandle,
    millis: u32,
    buf: &[u8],
) -> io::Result<u32> {
    let len = buf.len().min(64 * 1024) as u32;
    let start = |handle, state| {
        // SAFETY: `buf` is at least `len` long, and it and `state` are kept until the call has ended.
        unsafe { WriteFile(handle, buf.as_ptr(), len, ptr::null_mut(), state) }
    };
    // SAFETY: as in `read`.
    unsafe { overlapped(pipe, done, None, millis, start) }
}

/// Runs one overlapped call, waiting until it ends, `stop` is set or the time is up. In the last two cases the call is
/// cancelled, and the error is of the kind `TimedOut`. `done` is an event from [`event`] that no other call uses
/// meanwhile.
///
/// # Safety
///
/// `start` must begin at most one overlapped call, on the handle and with the `OVERLAPPED` that it is given, and return
/// what that call returned, with no other call to Windows after it. Every buffer of the call must stay valid until this
/// function returns.
unsafe fn overlapped(
    handle: &OwnedHandle,
    done: &OwnedHandle,
    stop: Option<&OwnedHandle>,
    millis: u32,
    start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
) -> io::Result<u32> {
    let handle = handle.as_raw_handle();
    // SAFETY: OVERLAPPED is plain numbers and a handle, for which all zero is a value.
    let mut state: OVERLAPPED = unsafe { mem::zeroed() };
    state.hEvent = done.as_raw_handle();
    if start(handle, &raw mut state) == 0 {
        let error = io::Error::last_os_error();
        match error.raw_os_error().map(|c| c as u32) {
            Some(ERROR_IO_PENDING) => {}
            // A client was there before the call, so there is nothing to wait for.
            Some(ERROR_PIPE_CONNECTED) => return Ok(0),
            _ => return Err(error),
        }
    }
    let events = [
        done.as_raw_handle(),
        stop.map_or(ptr::null_mut(), AsRawHandle::as_raw_handle),
    ];
    let count = if stop.is_some() { 2 } else { 1 };
    // SAFETY: the first `count` handles of the array are open, as they are borrowed from their owners.
    let waited = unsafe { WaitForMultipleObjects(count, events.as_ptr(), 0, millis) };
    let mut moved = 0;
    if waited != WAIT_OBJECT_0 {
        // SAFETY: the handle is open and `state` is that of the call on it.
        unsafe { CancelIoEx(handle, &raw const state) };
        // Cancelling only asks. Until the call has ended, Windows may still write to `state` and the buffer.
        // SAFETY: as above, and `moved` is a place for one number. The 1 waits for the end.
        unsafe { GetOverlappedResult(handle, &raw const state, &raw mut moved, 1) };
        return Err(io::ErrorKind::TimedOut.into());
    }
    // SAFETY: as above. The event is set, so the call has ended and there is nothing to wait for.
    if unsafe { GetOverlappedResult(handle, &raw const state, &raw mut moved, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(moved)
}
