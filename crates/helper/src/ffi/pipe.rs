//! The named pipe: creation with an ACL for one user, connection, and reads and writes with a
//! time limit (overlapped, so a read and a write can be in progress at once).

use std::io;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile,
    SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{PCWSTR, PWSTR};

use super::{Descriptor, wide, win32_error};

/// Kernel buffer of each direction.
const BUFFER: u32 = 1 << 20;
/// How often a wait asks whether to go on.
const SLICE: Duration = Duration::from_millis(250);

/// One end of the pipe. Closed on drop.
#[derive(Debug)]
pub struct Pipe(HANDLE);

// SAFETY: a kernel handle is valid from any thread; each operation below has its own event and
// OVERLAPPED.
unsafe impl Send for Pipe {}
// SAFETY: as above; concurrent overlapped operations on one handle are allowed.
unsafe impl Sync for Pipe {}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Security descriptor of the pipe: a protected ACL with one entry, full access for `user_sid`.
#[must_use]
pub fn sddl(user_sid: &str) -> String {
    format!("D:P(A;;GA;;;{user_sid})")
}

/// Creates the server end. Fails when a pipe with this name exists already: nobody can have
/// prepared it beforehand.
///
/// # Errors
/// The Win32 error.
pub fn create(name: &str, user_sid: &str) -> io::Result<Pipe> {
    let descriptor = Descriptor::parse(&sddl(user_sid))?;
    let attributes = descriptor.attributes();
    let wide_name = wide(name);
    // SAFETY: the name is NUL-terminated; `attributes` and its descriptor live past the call.
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide_name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            BUFFER,
            BUFFER,
            0,
            Some(&attributes),
        )
    };
    let error = io::Error::last_os_error();
    if handle.is_invalid() {
        return Err(error);
    }
    Ok(Pipe(handle))
}

/// Opens the client end. The server may learn who the client is but not act as it.
///
/// # Errors
/// The Win32 error (`ERROR_ACCESS_DENIED` for another user).
pub fn open(name: &str) -> io::Result<Pipe> {
    let name = wide(name);
    // SAFETY: the name is NUL-terminated; no other pointer is passed.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            None,
        )
    }
    .map_err(|e| win32_error(&e))?;
    Ok(Pipe(handle))
}

/// A manual-reset event.
struct Event(HANDLE);

impl Event {
    fn new() -> io::Result<Self> {
        // SAFETY: no pointers; an unnamed event.
        unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map(Self)
            .map_err(|e| win32_error(&e))
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: owned by this value and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Pipe {
    /// Server end: waits for the client. `alive` is asked several times a second; when it says
    /// no, the wait ends.
    ///
    /// # Errors
    /// `TimedOut`, `Interrupted` (`alive` said no) or the Win32 error.
    pub fn accept(&self, limit: Duration, alive: &dyn Fn() -> bool) -> io::Result<()> {
        let result = self.overlapped(limit, alive, |o| {
            // SAFETY: the handle is the server end and `o` lives until the operation ends (see
            // `overlapped`).
            unsafe { ConnectNamedPipe(self.0, Some(o)) }
        });
        match result {
            Err(e) if is(&e, ERROR_PIPE_CONNECTED.0) => Ok(()),
            other => other.map(drop),
        }
    }

    /// Fills `buf`. `limit` counts from the last bytes received; `go_on` is asked several times
    /// a second.
    ///
    /// # Errors
    /// `TimedOut`, `Interrupted` (`go_on` said no), `UnexpectedEof` or the Win32 error.
    pub fn read_exact(
        &self,
        mut buf: &mut [u8],
        limit: Duration,
        go_on: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        while !buf.is_empty() {
            // Also here: with data always ready, no wait would ever ask.
            if !go_on() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = self.overlapped(limit, go_on, |o| {
                // SAFETY: `buf` stays borrowed and alive until the operation ends (see
                // `overlapped`); no synchronous byte count is asked for.
                unsafe { ReadFile(self.0, Some(&mut *buf), None, Some(o)) }
            })?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            buf = buf.get_mut(n..).unwrap_or(&mut []);
        }
        Ok(())
    }

    /// Writes all of `buf`; the other end has `limit` to take each part.
    ///
    /// # Errors
    /// `TimedOut` or the Win32 error.
    pub fn write_all(&self, mut buf: &[u8], limit: Duration) -> io::Result<()> {
        while !buf.is_empty() {
            let part = buf.get(..buf.len().min(BUFFER as usize)).unwrap_or(buf);
            let n = self.overlapped(limit, &|| true, |o| {
                // SAFETY: `part` is alive until the operation ends (see `overlapped`).
                unsafe { WriteFile(self.0, Some(part), None, Some(o)) }
            })?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            buf = buf.get(n..).unwrap_or(&[]);
        }
        Ok(())
    }

    /// Starts an operation with `start` and waits for its end. Whatever happens, the operation
    /// is over when this returns, so the buffers it uses may be freed.
    fn overlapped(
        &self,
        limit: Duration,
        go_on: &dyn Fn() -> bool,
        start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let event = Event::new()?;
        let mut state = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        let pointer: *mut OVERLAPPED = &mut state;
        if let Err(e) = start(pointer) {
            let e = win32_error(&e);
            if !is(&e, ERROR_IO_PENDING.0) {
                return Err(e);
            }
        }
        let begun = Instant::now();
        let mut stopped = None;
        loop {
            // SAFETY: the event is open.
            let wait = unsafe { WaitForSingleObject(event.0, millis(SLICE.min(limit))) };
            if wait == WAIT_OBJECT_0 {
                break;
            }
            if wait != WAIT_TIMEOUT {
                stopped = Some(io::Error::last_os_error());
            } else if !go_on() {
                stopped = Some(io::ErrorKind::Interrupted.into());
            } else if begun.elapsed() >= limit {
                stopped = Some(io::ErrorKind::TimedOut.into());
            }
            if stopped.is_some() {
                // SAFETY: `pointer` is the live OVERLAPPED of this operation; the blocking
                // GetOverlappedResult below waits for the cancellation to finish.
                let _ = unsafe { CancelIoEx(self.0, Some(pointer)) };
                break;
            }
        }
        let mut n = 0u32;
        // SAFETY: `pointer` and `n` are live; with `bWait` the call returns only when the
        // operation is over.
        let done = unsafe { GetOverlappedResult(self.0, pointer, &mut n, true) };
        match (done, stopped) {
            // It finished just before being cancelled: the bytes count.
            (Ok(()), _) => Ok(n as usize),
            (Err(_), Some(e)) => Err(e),
            (Err(e), None) => Err(win32_error(&e)),
        }
    }

    /// Process on the client end (asked from the server end).
    ///
    /// # Errors
    /// The Win32 error.
    pub fn client_pid(&self) -> io::Result<u32> {
        let mut pid = 0;
        // SAFETY: the handle is open and `pid` is a live out pointer.
        unsafe { GetNamedPipeClientProcessId(self.0, &mut pid) }.map_err(|e| win32_error(&e))?;
        Ok(pid)
    }

    /// Process that created the pipe (asked from the client end).
    ///
    /// # Errors
    /// The Win32 error.
    pub fn server_pid(&self) -> io::Result<u32> {
        let mut pid = 0;
        // SAFETY: the handle is open and `pid` is a live out pointer.
        unsafe { GetNamedPipeServerProcessId(self.0, &mut pid) }.map_err(|e| win32_error(&e))?;
        Ok(pid)
    }
}

/// Access list of the object behind a pipe, in SDDL: what Windows applies, not what was asked for.
///
/// # Errors
/// The Win32 error.
pub fn dacl(pipe: &Pipe) -> io::Result<String> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the handle is open; only the descriptor is asked for and it is freed below.
    let e = unsafe {
        GetSecurityInfo(
            pipe.0,
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            Some(&mut descriptor),
        )
    };
    if e.is_err() {
        return Err(io::Error::from_raw_os_error(e.0.cast_signed()));
    }
    let mut text = PWSTR::null();
    // SAFETY: the descriptor is the one just returned and `text` is a live out pointer.
    let done = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            None,
        )
    };
    let out = done.map_err(|e| win32_error(&e)).and_then(|()| {
        // SAFETY: a NUL-terminated string returned by the conversion.
        unsafe { text.to_string() }.map_err(io::Error::other)
    });
    // SAFETY: both were allocated by the calls above with LocalAlloc; freeing null is valid.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    out
}

fn is(e: &io::Error, code: u32) -> bool {
    e.raw_os_error().map(i32::cast_unsigned) == Some(code)
}

fn millis(d: Duration) -> u32 {
    u32::try_from(d.as_millis()).unwrap_or(u32::MAX - 1)
}
