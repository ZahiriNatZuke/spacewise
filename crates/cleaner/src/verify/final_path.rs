//! Opening files the way the verifier needs them (REQ-073, REQ-074).
//!
//! - [`open_final`] opens the executable found on `PATH` (following links, so a junction such as
//!   `C:\nvm4w\nodejs` reaches its target) with only `FILE_SHARE_READ` and resolves the final
//!   path of that very handle with `GetFinalPathNameByHandleW`. The executor launches that final
//!   path and keeps the handle open until the child exits, so the file cannot be rewritten,
//!   renamed or deleted between the check and the launch.
//! - [`open_no_follow`] opens a package file or folder without following reparse points.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

/// `FILE_SHARE_READ`: readers may share; writers and deleters may not.
pub const SHARE_READ_ONLY: u32 = 0x0000_0001;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// `FILE_ATTRIBUTE_REPARSE_POINT`.
pub const ATTR_REPARSE_POINT: u32 = 0x0000_0400;

/// An executable held open without write/delete sharing, with its resolved final path.
#[derive(Debug)]
pub struct HeldFile {
    /// The open handle (keep it alive until the child exits).
    pub file: File,
    /// Final path of the handle, without the `\\?\` prefix.
    pub final_path: PathBuf,
}

/// Removes a `\\?\` / `\\?\UNC\` prefix.
#[must_use]
pub fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

/// Opens `path` (following links) with only `FILE_SHARE_READ` and resolves its final path.
///
/// # Errors
/// The file cannot be opened that way (for example someone holds it open for writing) or its
/// final path cannot be read.
pub fn open_final(path: &Path) -> io::Result<HeldFile> {
    let file = open_shared_read(path, 0)?;
    let final_path = final_of(&file)?;
    Ok(HeldFile { file, final_path })
}

/// Opens `path` without following a reparse point at its last component; `dir` adds backup
/// semantics so folders can be opened. Only `FILE_SHARE_READ` is granted to others.
///
/// # Errors
/// Open failure.
pub fn open_no_follow(path: &Path, dir: bool) -> io::Result<File> {
    let mut flags = FILE_FLAG_OPEN_REPARSE_POINT;
    if dir {
        flags |= FILE_FLAG_BACKUP_SEMANTICS;
    }
    open_shared_read(path, flags)
}

#[cfg(windows)]
fn open_shared_read(path: &Path, flags: u32) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_ONLY)
        .custom_flags(flags)
        .open(path)
}

#[cfg(not(windows))]
fn open_shared_read(path: &Path, _flags: u32) -> io::Result<File> {
    OpenOptions::new().read(true).open(path)
}

/// Final path of an open handle, without the `\\?\` prefix.
///
/// # Errors
/// The path cannot be read.
pub fn path_of(file: &File) -> io::Result<PathBuf> {
    final_of(file)
}

#[cfg(windows)]
fn final_of(file: &File) -> io::Result<PathBuf> {
    crate::ffi::final_path::final_path(file).map(|p| strip_verbatim(&p))
}

#[cfg(not(windows))]
fn final_of(_file: &File) -> io::Result<PathBuf> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Windows-only"))
}

/// Windows file attributes of an open handle or directory entry metadata.
#[cfg(windows)]
#[must_use]
pub fn attributes(meta: &std::fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

/// Windows file attributes (always 0 elsewhere).
#[cfg(not(windows))]
#[must_use]
pub fn attributes(_meta: &std::fs::Metadata) -> u32 {
    0
}
