//! The only module of the crate allowed to use `unsafe`: a thin Win32 wrapper.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}

#[repr(C)]
#[derive(Default)]
struct ByHandleFileInformation {
    attributes: u32,
    creation: FileTime,
    last_access: FileTime,
    last_write: FileTime,
    volume_serial: u32,
    size_high: u32,
    size_low: u32,
    number_of_links: u32,
    index_high: u32,
    index_low: u32,
}

#[repr(C)]
struct Win32FindDataW {
    attributes: u32,
    creation: FileTime,
    last_access: FileTime,
    last_write: FileTime,
    size_high: u32,
    size_low: u32,
    reserved0: u32,
    reserved1: u32,
    file_name: [u16; 260],
    alternate_file_name: [u16; 14],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetFileAttributesW(lp_file_name: *const u16, dw_file_attributes: u32) -> i32;
    fn GetFileInformationByHandle(h: *mut c_void, info: *mut ByHandleFileInformation) -> i32;
    fn FindFirstFileW(lp_file_name: *const u16, data: *mut Win32FindDataW) -> isize;
    fn FindClose(h: isize) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetProcessHandleCount(process: *mut c_void, count: *mut u32) -> i32;
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// Replaces the attributes of `path` (used to simulate cloud placeholders).
pub(crate) fn set_file_attributes(path: &Path, attrs: u32) -> io::Result<()> {
    let w = wide(path);
    // SAFETY: `w` is a valid NUL-terminated UTF-16 buffer that outlives the call, and
    // `SetFileAttributesW` only reads it.
    let ok = unsafe { SetFileAttributesW(w.as_ptr(), attrs) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Volume serial, 64-bit file index and hardlink count of an open file.
pub(crate) fn file_identity(file: &File) -> io::Result<(u32, u64, u32)> {
    let mut info = ByHandleFileInformation::default();
    // SAFETY: the handle is valid for the lifetime of `file`, and `info` is a properly sized,
    // writable `BY_HANDLE_FILE_INFORMATION` that outlives the call.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let index = (u64::from(info.index_high) << 32) | u64::from(info.index_low);
    Ok((info.volume_serial, index, info.number_of_links))
}

/// Reparse tag of `path` without following it (`dwReserved0` of `FindFirstFileW`), or 0 when
/// the entry is not a reparse point.
pub(crate) fn reparse_tag(path: &Path) -> io::Result<u32> {
    let w = wide(path);
    let mut data = Win32FindDataW {
        attributes: 0,
        creation: FileTime::default(),
        last_access: FileTime::default(),
        last_write: FileTime::default(),
        size_high: 0,
        size_low: 0,
        reserved0: 0,
        reserved1: 0,
        file_name: [0; 260],
        alternate_file_name: [0; 14],
    };
    // SAFETY: `w` is a valid NUL-terminated UTF-16 buffer and `data` a properly sized, writable
    // `WIN32_FIND_DATAW`; both outlive the call.
    let handle = unsafe { FindFirstFileW(w.as_ptr(), &raw mut data) };
    if handle == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` was returned by a successful `FindFirstFileW` and is closed exactly once.
    unsafe { FindClose(handle) };
    Ok(if data.attributes & 0x400 != 0 {
        data.reserved0
    } else {
        0
    })
}

/// Number of open handles of this process (`GetProcessHandleCount`).
pub fn process_handle_count() -> io::Result<u32> {
    let mut count = 0u32;
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that needs no closing and is always
    // valid, and `count` is a live, writable u32 for the whole call.
    let ok = unsafe { GetProcessHandleCount(GetCurrentProcess(), &raw mut count) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(count)
    }
}
