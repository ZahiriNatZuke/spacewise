//! "Can the current user write here?" with `GetFileSecurityW` + `AccessCheck` on an impersonation
//! copy of the process token (REQ-074, REQ-077, T40). Inherited ACEs are part of the DACL that
//! `GetFileSecurityW` returns, so inheritance is covered.

#![cfg(windows)]

use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{
    AccessCheck, DACL_SECURITY_INFORMATION, DuplicateToken, GENERIC_MAPPING,
    GROUP_SECURITY_INFORMATION, GetFileSecurityW, OWNER_SECURITY_INFORMATION, PRIVILEGE_SET,
    PSECURITY_DESCRIPTOR, SecurityImpersonation, TOKEN_DUPLICATE, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PCWSTR;

const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const FILE_WRITE_DATA: u32 = 0x0002; // FILE_ADD_FILE on a directory
const FILE_APPEND_DATA: u32 = 0x0004; // FILE_ADD_SUBDIRECTORY on a directory
const FILE_DELETE_CHILD: u32 = 0x0040;
const DELETE: u32 = 0x0001_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;

/// Rights that let the user change what lives in a folder (or its permissions).
pub const WRITE_RIGHTS: u32 =
    FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER;

/// Access mask the current user's token is granted on `path`.
///
/// # Errors
/// Any API failure (the caller treats it as "cannot tell").
pub fn granted_access(path: &Path) -> io::Result<u32> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let info =
        (OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION).0;
    let mut needed = 0u32;
    // SAFETY: sizing call with no buffer; `wide` is NUL-terminated and alive.
    let _ = unsafe { GetFileSecurityW(PCWSTR(wide.as_ptr()), info, None, 0, &mut needed) };
    if needed == 0 || needed > 1 << 20 {
        return Err(io::Error::last_os_error());
    }
    // u64 storage keeps the descriptor aligned.
    let mut sd = vec![0u64; (needed as usize).div_ceil(8)];
    let sd_ptr = PSECURITY_DESCRIPTOR(sd.as_mut_ptr().cast::<c_void>());
    // SAFETY: `sd` has at least `needed` bytes; `wide` is alive.
    unsafe {
        GetFileSecurityW(
            PCWSTR(wide.as_ptr()),
            info,
            Some(sd_ptr),
            needed,
            &mut needed,
        )
    }
    .ok()
    .map_err(io::Error::other)?;

    let mut primary = HANDLE::default();
    // SAFETY: pseudo-handle of the current process; `primary` is a valid out pointer.
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY | TOKEN_DUPLICATE,
            &mut primary,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: `primary` was just opened and is owned from here on.
    let primary = unsafe { OwnedHandle::from_raw_handle(primary.0) };
    let mut imp = HANDLE::default();
    // SAFETY: `primary` is a live token opened with TOKEN_DUPLICATE.
    unsafe {
        DuplicateToken(
            HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&primary)),
            SecurityImpersonation,
            &mut imp,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: `imp` was just created and is owned from here on.
    let imp = unsafe { OwnedHandle::from_raw_handle(imp.0) };

    let mapping = GENERIC_MAPPING {
        GenericRead: FILE_GENERIC_READ.0,
        GenericWrite: FILE_GENERIC_WRITE.0,
        GenericExecute: FILE_GENERIC_EXECUTE.0,
        GenericAll: FILE_ALL_ACCESS.0,
    };
    let mut privs = [0u64; 8];
    let mut privs_len = u32::try_from(size_of_val(&privs)).unwrap_or(0);
    let mut granted = 0u32;
    let mut ok = windows::core::BOOL(0);
    // SAFETY: all pointers are valid for the call; `sd` and `imp` outlive it.
    unsafe {
        AccessCheck(
            sd_ptr,
            HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&imp)),
            MAXIMUM_ALLOWED,
            &mapping,
            Some(privs.as_mut_ptr().cast::<PRIVILEGE_SET>()),
            &mut privs_len,
            &mut granted,
            &mut ok,
        )
    }
    .map_err(io::Error::other)?;
    drop(sd);
    Ok(if ok.as_bool() { granted } else { 0 })
}
