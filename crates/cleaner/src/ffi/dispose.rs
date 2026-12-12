//! Permanent delete on an open handle and the handle-relative primitives of the folder walk
//! (REQ-031, REQ-050; T15).
//!
//! Nothing here resolves a path: every open is relative to a handle the caller already holds
//! (`NtCreateFile` with `RootDirectory`), with `FILE_OPEN_REPARSE_POINT`, so a junction or a
//! symbolic link is opened as itself and never followed, and a folder renamed or replaced while
//! the walk runs cannot redirect it to another place.

#![cfg(windows)]

use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle};

use windows::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows::Wdk::Storage::FileSystem::{
    FILE_OPEN, FILE_OPEN_FOR_BACKUP_INTENT, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
    NtCreateFile,
};
use windows::Win32::Foundation::{
    HANDLE, OBJECT_ATTRIBUTE_FLAGS, RtlNtStatusToDosError, UNICODE_STRING,
};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_ACCESS_RIGHTS, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_DISPOSITION_INFO_EX_FLAGS,
    FILE_FLAGS_AND_ATTRIBUTES, FILE_FULL_DIR_INFO, FILE_INFO_BY_HANDLE_CLASS, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileDispositionInfo, FileDispositionInfoEx, FileFullDirectoryInfo,
    FileFullDirectoryRestartInfo, GetFileInformationByHandleEx, SYNCHRONIZE,
    SetFileInformationByHandle,
};
use windows::Win32::System::IO::IO_STATUS_BLOCK;
use windows::core::PWSTR;

const ERROR_INVALID_FUNCTION: i32 = 1;
const ERROR_NO_MORE_FILES: i32 = 18;
const ERROR_NOT_SUPPORTED: i32 = 50;
const ERROR_INVALID_PARAMETER: i32 = 87;
const ERROR_INVALID_NAME: i32 = 123;
const ATTR_REPARSE_POINT: u32 = 0x400;

/// How the delete was marked on the handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// `FileDispositionInfoEx` with POSIX semantics: the name leaves the folder at once.
    Posix,
    /// The file system has no `FileDispositionInfoEx` (FAT, exFAT): classic delete-on-close
    /// on the same handle.
    Legacy,
}

fn win32_error(e: &windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

/// Deletes the entry behind `file` for good, on that same handle (REQ-031): a file, an empty
/// folder, or a link as an entry (its target is never touched). The read-only attribute does
/// not stop it: the user confirmed the permanent delete twice (REQ-050).
///
/// The handle must have been opened with `DELETE` access.
///
/// # Errors
/// The file system refuses the delete (in use, access denied, folder not empty).
pub fn delete_on_handle(file: &File) -> io::Result<Disposition> {
    let info = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_INFO_EX_FLAGS(
            FILE_DISPOSITION_FLAG_DELETE.0
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0,
        ),
    };
    match set_info(file, FileDispositionInfoEx, &info) {
        Ok(()) => Ok(Disposition::Posix),
        Err(e)
            if matches!(
                e.raw_os_error(),
                Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED | ERROR_INVALID_PARAMETER)
            ) =>
        {
            let legacy = FILE_DISPOSITION_INFO { DeleteFile: 1 };
            set_info(file, FileDispositionInfo, &legacy)?;
            Ok(Disposition::Legacy)
        }
        Err(e) => Err(e),
    }
}

fn set_info<T>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS, info: &T) -> io::Result<()> {
    let size = u32::try_from(std::mem::size_of::<T>())
        .map_err(|_| io::Error::other("information block size"))?;
    // SAFETY: the handle is borrowed from `file`, open for the whole call; `info` is a live,
    // properly aligned value of the structure `class` expects, and its exact size is passed.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            class,
            std::ptr::from_ref(info).cast(),
            size,
        )
    }
    .map_err(|e| win32_error(&e))
}

/// Rights asked for an entry of the walk: delete it and read its attributes; folders also
/// need to be listed.
const fn entry_access(list: bool) -> FILE_ACCESS_RIGHTS {
    let base = DELETE.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0;
    if list {
        FILE_ACCESS_RIGHTS(base | FILE_LIST_DIRECTORY.0)
    } else {
        FILE_ACCESS_RIGHTS(base)
    }
}

/// Opens `name` (one component, as the listing returned it) relative to the open folder
/// `dir`, without following it if it is a link. With `list` the handle can also list a folder.
///
/// # Errors
/// The name is not a single component, or the open fails (gone, in use, access denied).
pub fn open_child(dir: &File, name: &[u16], list: bool) -> io::Result<File> {
    check_component(name)?;
    open_relative(dir, name, entry_access(list))
}

/// Opens the folder `name` (one component) relative to the open folder `dir`, only to list it
/// and read its attributes: no `DELETE`, so nothing can be removed through this handle. A link
/// is opened as itself and never followed.
///
/// # Errors
/// The name is not a single component, or the open fails.
pub fn open_child_for_listing(dir: &File, name: &[u16]) -> io::Result<File> {
    check_component(name)?;
    open_relative(
        dir,
        name,
        FILE_ACCESS_RIGHTS(FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0),
    )
}

/// One path component: not empty, not `.` or `..`, no separator and no NUL.
fn check_component(name: &[u16]) -> io::Result<()> {
    let dot = u16::from(b'.');
    if name.is_empty()
        || name == [dot]
        || name == [dot, dot]
        || name
            .iter()
            .any(|&c| c == u16::from(b'\\') || c == u16::from(b'/') || c == 0)
    {
        return Err(io::Error::from_raw_os_error(ERROR_INVALID_NAME));
    }
    Ok(())
}

/// Opens again the object behind `file` (same object, whatever its path is now) with the
/// rights to list it and delete it. Used for the folder the revalidation opened, whose handle
/// has no listing right.
///
/// # Errors
/// The open fails.
pub fn reopen_for_walk(file: &File) -> io::Result<File> {
    open_relative(file, &[], entry_access(true))
}

/// Opens again the object behind `file` with `FILE_READ_ATTRIBUTES` only: it follows the
/// object through renames (the move to the Recycle Bin) and holds no right that could get in
/// the way of the shell.
///
/// # Errors
/// The open fails.
pub fn reopen_attributes_only(file: &File) -> io::Result<File> {
    open_relative(
        file,
        &[],
        FILE_ACCESS_RIGHTS(FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0),
    )
}

fn open_relative(root: &File, name: &[u16], access: FILE_ACCESS_RIGHTS) -> io::Result<File> {
    let byte_len = u16::try_from(name.len() * 2)
        .map_err(|_| io::Error::from_raw_os_error(ERROR_INVALID_NAME))?;
    let mut buffer = name.to_vec();
    let object_name = UNICODE_STRING {
        Length: byte_len,
        MaximumLength: byte_len,
        Buffer: if buffer.is_empty() {
            PWSTR::null()
        } else {
            PWSTR(buffer.as_mut_ptr())
        },
    };
    let length = u32::try_from(std::mem::size_of::<OBJECT_ATTRIBUTES>())
        .map_err(|_| io::Error::other("OBJECT_ATTRIBUTES size"))?;
    let attributes = OBJECT_ATTRIBUTES {
        Length: length,
        RootDirectory: HANDLE(root.as_raw_handle()),
        ObjectName: &raw const object_name,
        Attributes: OBJECT_ATTRIBUTE_FLAGS(0),
        SecurityDescriptor: std::ptr::null(),
        SecurityQualityOfService: std::ptr::null(),
    };
    let mut handle = HANDLE::default();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: every pointer refers to a live local (`handle`, `attributes`, `status_block`,
    // and through `attributes` the `object_name` whose buffer `buffer` outlives the call);
    // `RootDirectory` is borrowed from `root`, open for the whole call. No EA buffer is passed.
    let status = unsafe {
        NtCreateFile(
            &raw mut handle,
            access,
            &raw const attributes,
            &raw mut status_block,
            None,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_OPEN,
            FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_FOR_BACKUP_INTENT,
            None,
            0,
        )
    };
    if status.is_err() {
        // SAFETY: pure conversion of a status code; no pointer is involved.
        let code = unsafe { RtlNtStatusToDosError(status) };
        return Err(io::Error::from_raw_os_error(
            i32::try_from(code).unwrap_or(i32::MAX),
        ));
    }
    // SAFETY: `NtCreateFile` succeeded, so `handle` is a valid file handle that nothing else
    // owns; the `File` takes sole ownership and closes it once.
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

/// One entry of a folder listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    /// Name as stored on disk (UTF-16, no terminator).
    pub name: Vec<u16>,
    pub attributes: u32,
    /// Reparse tag when `attributes` has `FILE_ATTRIBUTE_REPARSE_POINT`, else 0.
    pub reparse_tag: u32,
    /// `EndOfFile`: logical size.
    pub end_of_file: u64,
    /// `AllocationSize`: bytes on disk.
    pub allocation_size: u64,
}

impl DirEntry {
    /// `.` or `..`.
    #[must_use]
    pub fn is_dot(&self) -> bool {
        let dot = u16::from(b'.');
        self.name == [dot] || self.name == [dot, dot]
    }
}

/// Lists the open folder `dir` (needs `FILE_LIST_DIRECTORY`), `.` and `..` included.
///
/// # Errors
/// The listing fails.
pub fn list_dir(dir: &File) -> io::Result<Vec<DirEntry>> {
    // `u64` storage keeps the 8-byte alignment `FILE_FULL_DIR_INFO` needs.
    let mut storage = vec![0u64; 8 * 1024];
    let byte_len = storage.len() * 8;
    let size = u32::try_from(byte_len).map_err(|_| io::Error::other("listing buffer size"))?;
    let mut entries = Vec::new();
    let mut class = FileFullDirectoryRestartInfo;
    loop {
        // SAFETY: the handle is borrowed from `dir`, open for the whole call; `storage` is a
        // live, writable, 8-byte aligned buffer of exactly `size` bytes.
        let result = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(dir.as_raw_handle()),
                class,
                storage.as_mut_ptr().cast(),
                size,
            )
        };
        if let Err(e) = result {
            let err = win32_error(&e);
            if err.raw_os_error() == Some(ERROR_NO_MORE_FILES) {
                return Ok(entries);
            }
            return Err(err);
        }
        class = FileFullDirectoryInfo;
        parse_listing(&storage, byte_len, &mut entries)?;
    }
}

fn parse_listing(storage: &[u64], byte_len: usize, out: &mut Vec<DirEntry>) -> io::Result<()> {
    let base: *const u8 = storage.as_ptr().cast();
    let header = std::mem::offset_of!(FILE_FULL_DIR_INFO, FileName);
    let mut offset = 0usize;
    loop {
        if offset.checked_add(header).is_none_or(|end| end > byte_len) {
            return Err(io::Error::other("malformed directory listing"));
        }
        // SAFETY: `offset + header <= byte_len`, so the fixed part of the record lies inside
        // `storage`; `read_unaligned` needs no alignment and copies plain integers.
        let record =
            unsafe { std::ptr::read_unaligned(base.add(offset).cast::<FILE_FULL_DIR_INFO>()) };
        let name_bytes = usize::try_from(record.FileNameLength)
            .map_err(|_| io::Error::other("malformed directory listing"))?;
        let name_start = offset + header;
        if name_start
            .checked_add(name_bytes)
            .is_none_or(|end| end > byte_len)
        {
            return Err(io::Error::other("malformed directory listing"));
        }
        let name: Vec<u16> = (0..name_bytes / 2)
            .map(|i| {
                // SAFETY: `name_start + 2 * i + 1 < name_start + name_bytes <= byte_len`, so
                // both bytes lie inside `storage`.
                let pair = unsafe {
                    [
                        *base.add(name_start + 2 * i),
                        *base.add(name_start + 2 * i + 1),
                    ]
                };
                u16::from_le_bytes(pair)
            })
            .collect();
        let reparse_tag = if record.FileAttributes & ATTR_REPARSE_POINT != 0 {
            // For a reparse point `EaSize` holds the reparse tag.
            record.EaSize
        } else {
            0
        };
        out.push(DirEntry {
            name,
            attributes: record.FileAttributes,
            reparse_tag,
            end_of_file: u64::try_from(record.EndOfFile).unwrap_or(0),
            allocation_size: u64::try_from(record.AllocationSize).unwrap_or(0),
        });
        if record.NextEntryOffset == 0 {
            return Ok(());
        }
        let next = usize::try_from(record.NextEntryOffset)
            .map_err(|_| io::Error::other("malformed directory listing"))?;
        offset = offset
            .checked_add(next)
            .ok_or_else(|| io::Error::other("malformed directory listing"))?;
    }
}
