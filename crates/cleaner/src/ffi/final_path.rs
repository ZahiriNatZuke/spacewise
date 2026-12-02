//! `GetFinalPathNameByHandleW` over an open handle (REQ-073, T40).

#![cfg(windows)]

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_NAME_NORMALIZED, GETFINALPATHNAMEBYHANDLE_FLAGS, GetFinalPathNameByHandleW,
    VOLUME_NAME_DOS,
};

/// Final (DOS, normalized, `\\?\`-prefixed) path of the open `file`: every link, junction or
/// mount point on the way is already resolved.
///
/// # Errors
/// The API fails.
pub fn final_path(file: &File) -> io::Result<PathBuf> {
    let handle = HANDLE(file.as_raw_handle());
    let mut buf = vec![0u16; 512];
    loop {
        // SAFETY: `handle` stays open for the call (borrowed from `file`); `buf` is a valid,
        // writable buffer whose length is passed through the slice.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                handle,
                &mut buf,
                GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0),
            )
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(PathBuf::from(OsString::from_wide(&buf)));
        }
        if n > 32 * 1024 {
            return Err(io::Error::other("final path too long"));
        }
        buf.resize(n + 1, 0);
    }
}
