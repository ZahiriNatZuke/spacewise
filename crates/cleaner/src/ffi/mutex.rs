//! Named mutex and per-user SID (REQ-078, T17), and the Recycle Bin totals and emptying
//! (REQ-029).

#![cfg(windows)]

use std::io;
use std::marker::PhantomData;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, LocalFree, WAIT_ABANDONED,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcessToken, ReleaseMutex, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO,
    SHQueryRecycleBinW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::recycle_bin::BinRoot;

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

/// The named object already existed and belongs to someone else (possible squatting, H5).
#[derive(Debug)]
pub struct ForeignOwner {
    /// String SID of the owner found.
    pub owner: String,
}

impl std::fmt::Display for ForeignOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the named object already exists and is owned by {}, not by the current user",
            self.owner
        )
    }
}

impl std::error::Error for ForeignOwner {}

/// Whether `e` (from [`Mutex::open`]) is a [`ForeignOwner`] failure.
#[must_use]
pub fn is_foreign_owner(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|i| i.is::<ForeignOwner>())
}

/// An object is trusted when its owner is the user or the Administrators group (an elevated
/// process of the same user owns what it creates through that group).
#[must_use]
pub fn owner_is_trusted(owner: &str, user: &str) -> bool {
    owner.eq_ignore_ascii_case(user) || owner.eq_ignore_ascii_case("S-1-5-32-544")
}

fn object_owner_sid(handle: HANDLE) -> io::Result<String> {
    let mut owner = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `handle` is an open kernel object; `owner` and `sd` are valid out pointers. The SID
    // points into `sd`, which is freed below after it is converted to text.
    let status = unsafe {
        GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut sd),
        )
    };
    if status.0 != 0 {
        return Err(io::Error::from_raw_os_error(
            i32::try_from(status.0).unwrap_or(i32::MAX),
        ));
    }
    let text = sid_to_string(owner);
    // SAFETY: `sd` was allocated by GetSecurityInfo with LocalAlloc and is freed once.
    let _ = unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    text
}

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
    /// When the object already existed, its owner must be the current user (or the Administrators
    /// group, which owns objects of elevated processes of the same user); otherwise another
    /// account of the session created it first and the call fails with [`ForeignOwner`] (H5).
    ///
    /// # Errors
    /// Win32 error, or [`ForeignOwner`] (kind `PermissionDenied`, see [`is_foreign_owner`]).
    pub fn open(name: &str) -> io::Result<Self> {
        let name = wide(name);
        // SAFETY: `name` is a NUL-terminated wide string that lives through the call; no
        // security attributes means the default DACL of the user's token.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .map_err(|e| win32_error(&e))?;
        // SAFETY: reads the thread's last error right after the call above.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let this = Self { handle };
        if existed {
            // On failure `this` is dropped and closes the handle.
            let owner = object_owner_sid(handle)?;
            let user = current_user_sid()?;
            if !owner_is_trusted(&owner, &user) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    ForeignOwner { owner },
                ));
            }
        }
        Ok(this)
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
    sid_to_string(user.User.Sid)
}

pub(crate) fn sid_to_string(sid: PSID) -> io::Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID that outlives the call; `text` receives a LocalAlloc'd string
    // freed below.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }.map_err(|e| win32_error(&e))?;
    // SAFETY: `text` is a NUL-terminated wide string until it is freed.
    let s = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: allocated by ConvertSidToStringSidW with LocalAlloc; freed once.
    let _ = unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    s
}

/// Bytes and items in the Recycle Bin of one drive.
///
/// # Errors
/// The shell failed.
pub fn query_recycle_bin(root: &BinRoot) -> io::Result<(u64, u64)> {
    let path = wide(&root.path());
    let mut info = SHQUERYRBINFO {
        cbSize: u32::try_from(std::mem::size_of::<SHQUERYRBINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `path` is NUL-terminated; `info` has its size set and is writable.
    unsafe { SHQueryRecycleBinW(PCWSTR(path.as_ptr()), &mut info) }.map_err(|e| win32_error(&e))?;
    Ok((
        u64::try_from(info.i64Size).unwrap_or(0),
        u64::try_from(info.i64NumItems).unwrap_or(0),
    ))
}

/// Empties the Recycle Bin of one drive, without the shell's own prompt (the app asks). A
/// [`BinRoot`] is never empty, which for the shell would mean every drive.
///
/// # Errors
/// `HRESULT` of the failure.
pub fn empty_recycle_bin(root: &BinRoot) -> Result<(), i32> {
    let path = wide(&root.path());
    // SAFETY: no owner window; `path` is NUL-terminated; the flags only silence shell UI.
    unsafe {
        SHEmptyRecycleBinW(
            None,
            PCWSTR(path.as_ptr()),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    }
    .map_err(|e| e.code().0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    fn unique(tag: &str) -> String {
        format!("Local\\Spacewise-test-{tag}-{}", std::process::id())
    }

    /// H5: an object that already exists and is owned by the same user opens fine.
    #[test]
    fn an_existing_object_of_the_same_owner_opens() {
        let name = unique("same");
        let first = Mutex::open(&name).expect("create");
        let second = Mutex::open(&name).expect("open existing, same owner");
        drop((first, second));
    }

    /// H5: the comparison trusts the user and the Administrators group, nobody else.
    #[test]
    fn owner_comparison_accepts_user_and_admins_only() {
        let me = current_user_sid().unwrap();
        assert!(owner_is_trusted(&me, &me));
        assert!(owner_is_trusted("S-1-5-32-544", &me));
        assert!(!owner_is_trusted(
            "S-1-5-21-1-2-3-1001",
            "S-1-5-21-1-2-3-1000"
        ));
        assert!(!owner_is_trusted("S-1-1-0", &me));
    }

    /// H5: the foreign-owner error is distinguishable from other failures.
    #[test]
    fn foreign_owner_error_is_recognizable() {
        let e = io::Error::new(
            io::ErrorKind::PermissionDenied,
            ForeignOwner {
                owner: "S-1-5-18".into(),
            },
        );
        assert!(is_foreign_owner(&e));
        assert!(!is_foreign_owner(&io::Error::from_raw_os_error(5)));
    }
}
