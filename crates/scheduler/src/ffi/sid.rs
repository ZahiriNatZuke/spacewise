//! SID of the user running the process, as text (`S-1-5-21-...`), for the per-user folder
//! `\Spacewise\<SID>\` (T23 B3).

use crate::error::{Result, SchedulerError};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PWSTR;

fn sid_error(e: &windows::core::Error) -> SchedulerError {
    SchedulerError::UserSid(e.message())
}

/// String form of the SID of the user running the process.
///
/// # Errors
/// [`SchedulerError::UserSid`] when the token cannot be read.
pub fn current_user_sid() -> Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of the current process is always valid; `token` is a valid out
    // pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| sid_error(&e))?;
    let result = sid_of_token(token);
    // SAFETY: `token` was opened above and is closed once.
    let _ = unsafe { CloseHandle(token) };
    result
}

fn sid_of_token(token: HANDLE) -> Result<String> {
    let mut needed = 0u32;
    // SAFETY: the first call only asks for the size; a null buffer with length 0 is valid.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return Err(SchedulerError::UserSid(
            "GetTokenInformation returned no size".into(),
        ));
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
    .map_err(|e| sid_error(&e))?;
    // SAFETY: the buffer now holds a TOKEN_USER; it is 8-aligned and `buf` outlives the use.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: `user.User.Sid` points into `buf`, alive for the call; `text` receives a
    // LocalAlloc'd string freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.map_err(|e| sid_error(&e))?;
    // SAFETY: `text` is a NUL-terminated wide string until it is freed.
    let sid = unsafe { text.to_string() }.map_err(|e| SchedulerError::UserSid(e.to_string()));
    // SAFETY: allocated by ConvertSidToStringSidW with LocalAlloc; freed once.
    let _ = unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    sid
}
