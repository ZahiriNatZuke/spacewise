//! Named mutex and per-user SID (REQ-078, T17), and the Recycle Bin totals and emptying
//! (REQ-029).

#![cfg(windows)]

use std::io;
use std::marker::PhantomData;

use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HLOCAL, LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcessToken, ReleaseMutex, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO,
    SHQueryRecycleBinW,
};
use windows::core::{PCWSTR, PWSTR};

fn win32_error(e: &windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A handle to a named mutex. Closed on drop.
#[derive(Debug)]
pub struct Mutex {
    handle: HANDLE,
}

// SAFETY-relevant note: a kernel handle value may be copied to other threads; ownership of the
// mutex itself is per thread and is only taken through `Held`, which is not `Send`.
unsafe impl Send for Mutex {}
unsafe impl Sync for Mutex {}

/// Result of a wait of 0 ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// Taken by this thread.
    Yes,
    /// Taken by this thread; the previous owner died without releasing it.
    Abandoned,
    /// Another thread or process holds it.
    Busy,
}

/// Proof that the calling thread owns the mutex. Not `Send`: a mutex is released by the thread
/// that took it.
#[derive(Debug)]
pub struct Held {
    handle: HANDLE,
    _same_thread: PhantomData<*const ()>,
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: `handle` is a mutex handle this thread owns (see `try_take`); the handle itself
        // is still open because `Held` borrows nothing but the owning `Mutex` outlives it by
        // construction of the callers (`Guard` holds a reference to it).
        let _ = unsafe { ReleaseMutex(self.handle) };
    }
}

impl Mutex {
    /// Creates or opens the mutex `name` (`Local\...`), not owned.
    ///
    /// # Errors
    /// Win32 error.
    pub fn open(name: &str) -> io::Result<Self> {
        let name = wide(name);
        // SAFETY: `name` is a NUL-terminated wide string that lives through the call; no
        // security attributes means the default DACL of the user's token.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .map_err(|e| win32_error(&e))?;
        Ok(Self { handle })
    }

    /// Tries to take it without waiting.
    ///
    /// # Errors
    /// The wait failed.
    pub fn try_take(&self) -> io::Result<(Taken, Option<Held>)> {
        // SAFETY: `handle` is a valid open mutex handle.
        let r = unsafe { WaitForSingleObject(self.handle, 0) };
        let held = || Held {
            handle: self.handle,
            _same_thread: PhantomData,
        };
        if r == WAIT_OBJECT_0 {
            Ok((Taken::Yes, Some(held())))
        } else if r == WAIT_ABANDONED {
            Ok((Taken::Abandoned, Some(held())))
        } else if r == WAIT_TIMEOUT {
            Ok((Taken::Busy, None))
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

impl Drop for Mutex {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// String form of the SID of the user running the process (`S-1-5-21-...`).
///
/// # Errors
/// Win32 error.
pub fn current_user_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of the current process is always valid; `token` is a valid out
    // pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| win32_error(&e))?;
    let result = sid_of_token(token);
    // SAFETY: `token` was opened above and is closed once.
    let _ = unsafe { CloseHandle(token) };
    result
}

fn sid_of_token(token: HANDLE) -> io::Result<String> {
    let mut needed = 0u32;
    // SAFETY: the first call only asks for the size; a null buffer with length 0 is valid.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    // u64 elements keep the buffer aligned for TOKEN_USER.
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `needed` bytes and is writable.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .map_err(|e| win32_error(&e))?;
    // SAFETY: the buffer now holds a TOKEN_USER; it is 8-aligned and `buf` outlives the use.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: `Sid` points into `buf`; `text` receives a LocalAlloc'd string freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.map_err(|e| win32_error(&e))?;
    // SAFETY: `text` is a NUL-terminated wide string until it is freed.
    let s = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: allocated by ConvertSidToStringSidW with LocalAlloc; freed once.
    let _ = unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    s
}

/// Totals of the Recycle Bin of all drives: `(bytes, items)`.
///
/// # Errors
/// Win32 error.
pub fn query_recycle_bin() -> io::Result<(u64, u64)> {
    let mut info = SHQUERYRBINFO {
        cbSize: u32::try_from(std::mem::size_of::<SHQUERYRBINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: a null root path means every drive; `info` has its size set and is writable.
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.map_err(|e| win32_error(&e))?;
    Ok((
        u64::try_from(info.i64Size).unwrap_or(0),
        u64::try_from(info.i64NumItems).unwrap_or(0),
    ))
}

/// Empties the Recycle Bin of all drives, without the shell's own prompt (the app asks).
///
/// # Errors
/// `HRESULT` of the failure.
pub fn empty_recycle_bin() -> Result<(), i32> {
    // SAFETY: no owner window, null root path (all drives), flags only silence shell UI.
    unsafe {
        SHEmptyRecycleBinW(
            None,
            PCWSTR::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    }
    .map_err(|e| e.code().0)
}
