//! Program folders as Windows reports them, never as an inherited variable says.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt as _;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
};
use windows::core::GUID;

/// `C:\Program Files`.
///
/// # Errors
/// Windows does not report the folder.
pub fn program_files() -> io::Result<OsString> {
    known_folder(&FOLDERID_ProgramFiles)
}

/// `C:\Program Files (x86)`.
///
/// # Errors
/// Windows does not report the folder.
pub fn program_files_x86() -> io::Result<OsString> {
    known_folder(&FOLDERID_ProgramFilesX86)
}

fn known_folder(id: &GUID) -> io::Result<OsString> {
    // SAFETY: `id` is a live GUID; the returned string is freed below.
    let text =
        unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.map_err(io::Error::other)?;
    // SAFETY: a NUL-terminated string returned by the shell, live until it is freed.
    let out = OsString::from_wide(unsafe { text.as_wide() });
    // SAFETY: allocated by the shell with CoTaskMemAlloc and freed once.
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    Ok(out)
}
