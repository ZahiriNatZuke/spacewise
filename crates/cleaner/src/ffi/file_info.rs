//! File metadata read for the revalidation right before cleaning (REQ-031, REQ-033, T14).
//!
//! Only metadata: attributes by path (no handle on the file), and identity and attributes from
//! a handle the caller already opened with `FILE_FLAG_OPEN_REPARSE_POINT`.

#![cfg(windows)]

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_TAG_INFO, FILE_ID_INFO, FileAttributeTagInfo, FileIdInfo, GetFileAttributesW,
    GetFileInformationByHandleEx, INVALID_FILE_ATTRIBUTES,
};
use windows::core::PCWSTR;

/// Attributes of `path` (`GetFileAttributesW`): the file itself is not opened, so a cloud
/// placeholder is never recalled.
///
/// # Errors
/// The API fails (for example the entry does not exist).
pub fn path_attributes(path: &OsStr) -> io::Result<u32> {
    let wide: Vec<u16> = path.encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 buffer that outlives the call.
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return Err(io::Error::last_os_error());
    }
    Ok(attrs)
}

/// `(VolumeSerialNumber, FileId)` of the open `file` (`FileIdInfo`, 128-bit id).
///
/// # Errors
/// The API fails.
pub fn file_id(file: &File) -> io::Result<(u64, u128)> {
    let mut info = FILE_ID_INFO::default();
    let size = u32::try_from(std::mem::size_of::<FILE_ID_INFO>())
        .map_err(|_| io::Error::other("FILE_ID_INFO size"))?;
    // SAFETY: the handle is borrowed from `file`, open for the whole call; `info` is a live,
    // properly aligned `FILE_ID_INFO` whose exact size is passed.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileIdInfo,
            (&raw mut info).cast(),
            size,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    Ok((
        info.VolumeSerialNumber,
        u128::from_le_bytes(info.FileId.Identifier),
    ))
}

/// `(attributes, reparse tag)` of the open `file` (`FileAttributeTagInfo`).
///
/// # Errors
/// The API fails.
pub fn attribute_tag(file: &File) -> io::Result<(u32, u32)> {
    let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
    let size = u32::try_from(std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>())
        .map_err(|_| io::Error::other("FILE_ATTRIBUTE_TAG_INFO size"))?;
    // SAFETY: the handle is borrowed from `file`, open for the whole call; `info` is a live,
    // properly aligned `FILE_ATTRIBUTE_TAG_INFO` whose exact size is passed.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileAttributeTagInfo,
            (&raw mut info).cast(),
            size,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    Ok((info.FileAttributes, info.ReparseTag))
}

/// `(EndOfFile, NumberOfLinks)` of the open `file` (`FileStandardInfo`): the logical size and
/// the number of hard links of the file (duplicates, REQ-095).
///
/// # Errors
/// The API fails.
pub fn size_and_links(file: &File) -> io::Result<(u64, u32)> {
    use windows::Win32::Storage::FileSystem::{FILE_STANDARD_INFO, FileStandardInfo};
    let mut info = FILE_STANDARD_INFO::default();
    let size = u32::try_from(std::mem::size_of::<FILE_STANDARD_INFO>())
        .map_err(|_| io::Error::other("FILE_STANDARD_INFO size"))?;
    // SAFETY: the handle is borrowed from `file`, open for the whole call; `info` is a live,
    // properly aligned `FILE_STANDARD_INFO` whose exact size is passed.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileStandardInfo,
            (&raw mut info).cast(),
            size,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    Ok((
        u64::try_from(info.EndOfFile).unwrap_or(0),
        info.NumberOfLinks,
    ))
}
