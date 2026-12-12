//! Win32 and native calls used to walk a directory tree (T6). Declared by
//! hand, like `ffi::enum`, so the crate needs no binding crate.
//!
//! Read-only and metadata-only (REQ-002): directories are opened with
//! `NtOpenFile` and `FILE_DIRECTORY_FILE`, so the call fails on anything that
//! is not a directory (a file swapped in after the listing is never opened),
//! with `FILE_LIST_DIRECTORY | SYNCHRONIZE` only and without following a
//! reparse point (`FILE_OPEN_REPARSE_POINT`). Regular files are never opened.

use std::ffi::c_void;

const FILE_LIST_DIRECTORY: u32 = 0x0001;
const SYNCHRONIZE: u32 = 0x0010_0000;
const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
const FILE_DIRECTORY_FILE: u32 = 0x0000_0001;
const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x0000_0020;
const FILE_OPEN_FOR_BACKUP_INTENT: u32 = 0x0000_4000;
const FILE_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_OPEN_BY_FILE_ID: u32 = 0x0000_2000;
const FILE_OPEN_NO_RECALL: u32 = 0x0040_0000;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
/// `FileHardLinkInformation`: every name of the file with the id of its folder.
const FILE_HARD_LINK_INFORMATION: u32 = 46;
/// `STATUS_BUFFER_OVERFLOW`: the buffer holds only part of the answer.
const STATUS_BUFFER_OVERFLOW: i32 = 0x8000_0005_u32.cast_signed();
const OBJ_CASE_INSENSITIVE: u32 = 0x40;

const BACKSLASH: u16 = b'\\' as u16;
const QUESTION: u16 = b'?' as u16;

/// `ERROR_INVALID_PARAMETER`.
pub const ERROR_INVALID_PARAMETER: u32 = 87;
/// `ERROR_NO_MORE_FILES`: the enumeration is complete.
pub const ERROR_NO_MORE_FILES: u32 = 18;
/// `ERROR_ACCESS_DENIED`.
pub const ERROR_ACCESS_DENIED: u32 = 5;
/// `ERROR_FILENAME_EXCED_RANGE`: the path does not fit a native path.
pub const ERROR_FILENAME_EXCED_RANGE: u32 = 206;
/// `ERROR_DIRECTORY`: the entry is not a directory.
pub const ERROR_DIRECTORY: u32 = 267;

/// `FILE_INFO_BY_HANDLE_CLASS` values used by the walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum InfoClass {
    /// `FileIdBothDirectoryInfo` (64-bit ids; FAT/exFAT fallback).
    IdBothDirectory = 10,
    /// `FileIdBothDirectoryRestartInfo`.
    IdBothDirectoryRestart = 11,
    /// `FileIdExtdDirectoryInfo` (128-bit ids and the reparse tag).
    IdExtdDirectory = 19,
}

const FILE_ID_INFO_CLASS: u32 = 18;
const FILE_STANDARD_INFO_CLASS: u32 = 1;
const FILE_ATTRIBUTE_TAG_INFO_CLASS: u32 = 9;

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root_directory: isize,
    object_name: *const UnicodeString,
    attributes: u32,
    security_descriptor: *const c_void,
    security_quality_of_service: *const c_void,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtOpenFile(
        handle: *mut isize,
        access: u32,
        attributes: *const ObjectAttributes,
        io_status: *mut [usize; 2],
        share: u32,
        options: u32,
    ) -> i32;
    fn NtQueryInformationFile(
        handle: isize,
        io_status: *mut [usize; 2],
        buf: *mut c_void,
        len: u32,
        class: u32,
    ) -> i32;
    fn RtlNtStatusToDosError(status: i32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandleEx(h: isize, class: u32, buf: *mut c_void, size: u32) -> i32;
    fn GetLastError() -> u32;
    fn CloseHandle(h: isize) -> i32;
}

/// An open directory handle, closed on drop.
#[derive(Debug)]
pub struct DirHandle(isize);

/// Opens a directory for listing only, without following a reparse point.
/// `path` is a Win32 extended path (`\\?\C:\...` or `\\?\UNC\...`), without
/// a trailing NUL.
///
/// # Errors
/// The Win32 error code (`ERROR_ACCESS_DENIED` for REQ-004,
/// `ERROR_DIRECTORY` when the entry is not a directory,
/// `ERROR_FILENAME_EXCED_RANGE` past 32 767 characters).
pub fn open_dir(path: &[u16]) -> Result<DirHandle, u32> {
    // `\\?\` -> `\??\`: the NT form of the same extended path.
    let mut nt: Vec<u16> = path.to_vec();
    match nt.as_mut_slice() {
        [BACKSLASH, b1, QUESTION, BACKSLASH, ..] if *b1 == BACKSLASH || *b1 == QUESTION => {
            *b1 = QUESTION;
        }
        _ => return Err(ERROR_INVALID_PARAMETER),
    }
    let bytes = nt
        .len()
        .checked_mul(2)
        .and_then(|b| u16::try_from(b).ok())
        .ok_or(ERROR_FILENAME_EXCED_RANGE)?;
    let name = UnicodeString {
        length: bytes,
        maximum_length: bytes,
        buffer: nt.as_ptr(),
    };
    nt_open(&name, 0, DIR_ACCESS, DIR_OPTIONS)
}

/// Opens a folder by its 64-bit file id, with the rights and the options of [`open_dir`].
/// `volume` is an open handle on the volume or on any folder of it.
pub(super) fn open_dir_by_id(volume: isize, id: u64) -> Result<DirHandle, u32> {
    open_by_id(volume, id, DIR_ACCESS, DIR_OPTIONS)
}

/// One name of a file and the id of the folder it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub parent: u64,
    pub name: Vec<u16>,
}

/// What Windows says of a file or folder now, written to the disk or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileNow {
    pub logical: u64,
    pub allocated: u64,
    /// 0 when it is not a reparse point.
    pub reparse_tag: u32,
    pub links: Vec<Link>,
}

/// Opens by id to ask for attributes only. It follows no reparse point and recalls nothing from
/// the cloud.
fn open_to_ask(volume: isize, id: u64) -> Result<DirHandle, u32> {
    let options = FILE_SYNCHRONOUS_IO_NONALERT
        | FILE_OPEN_FOR_BACKUP_INTENT
        | FILE_OPEN_REPARSE_POINT
        | FILE_OPEN_NO_RECALL;
    open_by_id(volume, id, FILE_READ_ATTRIBUTES | SYNCHRONIZE, options)
}

/// Ids of the folders that hold a name of the file or folder `id`: one per hardlink.
pub(super) fn parents_of_id(volume: isize, id: u64) -> Result<Vec<u64>, u32> {
    let links = links(&open_to_ask(volume, id)?)?;
    Ok(links.into_iter().map(|l| l.parent).collect())
}

/// Sizes, reparse tag and names of the file or folder `id`.
pub(super) fn file_by_id(volume: isize, id: u64) -> Result<FileNow, u32> {
    let handle = open_to_ask(volume, id)?;
    // FILE_STANDARD_INFO: allocated size, length, then fields not used here.
    let [allocated, logical, _] = handle.info::<3>(FILE_STANDARD_INFO_CLASS)?;
    // FILE_ATTRIBUTE_TAG_INFO: attributes and tag.
    let [tag] = handle.info::<1>(FILE_ATTRIBUTE_TAG_INFO_CLASS)?;
    Ok(FileNow {
        logical,
        allocated,
        reparse_tag: (tag >> 32) as u32,
        links: links(&handle)?,
    })
}

fn links(handle: &DirHandle) -> Result<Vec<Link>, u32> {
    let mut buf = vec![0u64; 128];
    // A second round is enough unless links appear meanwhile; the bound keeps it finite.
    for _ in 0..8 {
        let mut io = [0usize; 2];
        let len = u32::try_from(std::mem::size_of_val(buf.as_slice())).unwrap_or(0);
        // SAFETY: the handle is open and synchronous; `io` and `buf` are live and writable,
        // `buf` is 8-byte aligned and holds `len` bytes.
        let status = unsafe {
            NtQueryInformationFile(
                handle.0,
                &mut io,
                buf.as_mut_ptr().cast(),
                len,
                FILE_HARD_LINK_INFORMATION,
            )
        };
        if status == STATUS_BUFFER_OVERFLOW {
            // FILE_LINKS_INFORMATION starts with the bytes needed.
            let needed = (buf[0] & u64::from(u32::MAX)) as usize;
            buf = vec![0u64; (needed / 8 + 64).max(buf.len() * 2)];
            continue;
        }
        if status < 0 {
            // SAFETY: pure translation of a status code; no pointers involved.
            return Err(unsafe { RtlNtStatusToDosError(status) });
        }
        return Ok(parse_links(&buf));
    }
    Err(ERROR_INVALID_PARAMETER)
}

/// Parses `FILE_LINKS_INFORMATION`: bytes needed, entry count, then the entries. Each has the
/// offset of the next one, at 8 the id of its folder, at 16 the length of the name and at 20 the
/// name.
fn parse_links(buf: &[u64]) -> Vec<Link> {
    let bytes = as_bytes(buf);
    let count = (buf.first().copied().unwrap_or(0) >> 32) as usize;
    let mut out = Vec::new();
    let mut at = 1usize;
    for _ in 0..count {
        let (Some(&head), Some(&parent), Some(&text)) =
            (buf.get(at), buf.get(at + 1), buf.get(at + 2))
        else {
            break;
        };
        let start = at * 8 + 20;
        let len = (text & u64::from(u32::MAX)) as usize;
        let name = len
            .checked_mul(2)
            .and_then(|len| bytes.get(start..start.checked_add(len)?))
            .unwrap_or(&[]);
        out.push(Link {
            parent,
            name: name
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect(),
        });
        let next = (head & u64::from(u32::MAX)) as usize;
        if next == 0 || !next.is_multiple_of(8) {
            break;
        }
        at += next / 8;
    }
    out
}

fn open_by_id(volume: isize, id: u64, access: u32, options: u32) -> Result<DirHandle, u32> {
    let id = id.to_ne_bytes().map(u16::from);
    // The name of an open by id is the 8 bytes of the id itself.
    let units: [u16; 4] = std::array::from_fn(|i| id[i * 2] | (id[i * 2 + 1] << 8));
    let name = UnicodeString {
        length: 8,
        maximum_length: 8,
        buffer: units.as_ptr(),
    };
    nt_open(&name, volume, access, options | FILE_OPEN_BY_FILE_ID)
}

const DIR_ACCESS: u32 = FILE_LIST_DIRECTORY | SYNCHRONIZE;
const DIR_OPTIONS: u32 = FILE_DIRECTORY_FILE
    | FILE_SYNCHRONOUS_IO_NONALERT
    | FILE_OPEN_FOR_BACKUP_INTENT
    | FILE_OPEN_REPARSE_POINT;

/// `name.buffer` must point at `name.length` live bytes.
fn nt_open(name: &UnicodeString, root: isize, access: u32, options: u32) -> Result<DirHandle, u32> {
    let attrs = ObjectAttributes {
        length: std::mem::size_of::<ObjectAttributes>() as u32,
        root_directory: root,
        object_name: name,
        attributes: OBJ_CASE_INSENSITIVE,
        security_descriptor: std::ptr::null(),
        security_quality_of_service: std::ptr::null(),
    };
    let mut handle: isize = 0;
    let mut io = [0usize; 2];
    // SAFETY: `attrs` is a live local; `name` and the buffer it points at are kept alive by
    // the two callers above for the whole call and hold `name.length` bytes; `root` is null or
    // an open handle of the caller; `handle` and `io` are live writable locals; null security
    // fields are valid.
    let status = unsafe {
        NtOpenFile(
            &mut handle,
            access,
            &attrs,
            &mut io,
            FILE_SHARE_ALL,
            options,
        )
    };
    if status < 0 {
        // SAFETY: pure translation of a status code; no pointers involved.
        return Err(unsafe { RtlNtStatusToDosError(status) });
    }
    Ok(DirHandle(handle))
}

impl DirHandle {
    /// Fills `buf` with the next batch of directory records of `class`.
    /// `Ok(true)` when records were written, `Ok(false)` at the end.
    ///
    /// # Errors
    /// The Win32 error code of the call.
    pub fn read_batch(&self, class: InfoClass, buf: &mut [u64]) -> Result<bool, u32> {
        let len = u32::try_from(std::mem::size_of_val(buf)).unwrap_or(!7);
        // SAFETY: `self.0` is a valid open handle; `buf` is a live, writable,
        // 8-byte aligned buffer of at least `len` bytes.
        let ok = unsafe {
            GetFileInformationByHandleEx(self.0, class as u32, buf.as_mut_ptr().cast(), len)
        };
        if ok != 0 {
            return Ok(true);
        }
        // SAFETY: no arguments; reads the calling thread's last error.
        match unsafe { GetLastError() } {
            ERROR_NO_MORE_FILES => Ok(false),
            code => Err(code),
        }
    }

    /// The fixed-size answer of an information class, as 8-byte fields.
    fn info<const N: usize>(&self, class: u32) -> Result<[u64; N], u32> {
        let mut info = [0u64; N];
        // SAFETY: `self.0` is a valid open handle; `info` is a live, writable, 8-byte aligned
        // buffer of the length passed.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                self.0,
                class,
                info.as_mut_ptr().cast(),
                std::mem::size_of_val(&info) as u32,
            )
        };
        if ok == 0 {
            // SAFETY: no arguments; reads the calling thread's last error.
            return Err(unsafe { GetLastError() });
        }
        Ok(info)
    }

    /// Volume serial number from `FileIdInfo`, if the file system reports it.
    #[must_use]
    pub fn volume_serial(&self) -> Option<u64> {
        self.id_info().map(|(serial, _)| serial)
    }

    /// Volume serial number and low 64 bits of the file id (all of it on NTFS).
    #[must_use]
    pub fn id_info(&self) -> Option<(u64, u64)> {
        // FILE_ID_INFO: u64 VolumeSerialNumber, then a 16-byte FILE_ID_128.
        let [serial, id, _] = self.info(FILE_ID_INFO_CLASS).ok()?;
        Some((serial, id))
    }
}

impl Drop for DirHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a valid handle owned by this value and closed
        // exactly once, here.
        unsafe { CloseHandle(self.0) };
    }
}

/// Byte view of an aligned record buffer, for safe parsing elsewhere.
#[must_use]
pub fn as_bytes(buf: &[u64]) -> &[u8] {
    // SAFETY: `u8` has no alignment or validity requirements; the slice covers
    // exactly the memory of `buf` and borrows it for the same lifetime.
    unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), std::mem::size_of_val(buf)) }
}
