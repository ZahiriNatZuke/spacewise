//! Cloud Files API and the attribute switch of «Liberar espacio» (REQ-087, REQ-088).
//!
//! Nothing here opens a file: the sync root is read by path (`CfGetSyncRootInfoByPath`), the
//! placeholder state comes from the attributes and the reparse tag a folder listing already
//! returned (`CfGetPlaceholderStateFromAttributeTag`), folders are opened only to list them,
//! and the only write is `SetFileAttributesW`, which changes `PINNED`/`UNPINNED` and leaves the
//! data alone: the sync engine is the one that dehydrates.

#![cfg(windows)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use windows::Win32::Storage::CloudFilters::{
    CF_SYNC_ROOT_INFO_PROVIDER, CF_SYNC_ROOT_PROVIDER_INFO, CfGetPlaceholderStateFromAttributeTag,
    CfGetSyncRootInfoByPath,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, SYNCHRONIZE, SetFileAttributesW,
};
use windows::core::PCWSTR;

use super::dispose::{self, DirEntry};

fn wide(path: &Path) -> Vec<u16> {
    let text = path.to_string_lossy();
    let full = if text.starts_with(r"\\?\") {
        text.into_owned()
    } else {
        format!(r"\\?\{text}")
    };
    OsStr::new(&full)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn text_of(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(buf.get(..end).unwrap_or_default())
}

/// What the provider of a sync root says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    pub name: String,
    pub version: String,
}

/// The provider of the sync root that holds `path`, or `None` when `path` is not inside a
/// registered sync root (or the Cloud Files API is not there).
#[must_use]
pub fn sync_root_provider(path: &Path) -> Option<ProviderInfo> {
    let path = wide(path);
    let mut info = CF_SYNC_ROOT_PROVIDER_INFO::default();
    let size = u32::try_from(std::mem::size_of::<CF_SYNC_ROOT_PROVIDER_INFO>()).ok()?;
    let mut returned = 0u32;
    // SAFETY: `path` is NUL-terminated and alive; `info` is a writable buffer of `size` bytes of
    // the structure the provider class fills.
    unsafe {
        CfGetSyncRootInfoByPath(
            PCWSTR(path.as_ptr()),
            CF_SYNC_ROOT_INFO_PROVIDER,
            (&raw mut info).cast(),
            size,
            Some(&mut returned),
        )
    }
    .ok()?;
    Some(ProviderInfo {
        name: text_of(&info.ProviderName),
        version: text_of(&info.ProviderVersion),
    })
}

/// `CF_PLACEHOLDER_STATE` bits from the attributes and the reparse tag of a listing.
#[must_use]
pub fn placeholder_state(attributes: u32, reparse_tag: u32) -> u32 {
    // SAFETY: pure function of two integers; no pointer is involved.
    unsafe { CfGetPlaceholderStateFromAttributeTag(attributes, reparse_tag) }.0
}

/// Sets the attributes of `path` (`SetFileAttributesW`). The caller passes the new attributes;
/// the file is not opened by this process and its data is not touched.
///
/// # Errors
/// The Win32 error.
pub fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    let path = wide(path);
    // SAFETY: `path` is NUL-terminated and alive for the call.
    unsafe { SetFileAttributesW(PCWSTR(path.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(attributes)) }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

/// Opens a folder only to list it (no `DELETE`, no data access), without following it when it
/// is itself a link.
fn open_for_listing(path: &Path) -> io::Result<File> {
    let os = std::ffi::OsString::from(format!(
        r"\\?\{}",
        path.to_string_lossy().trim_start_matches(r"\\?\")
    ));
    OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(os)
}

/// Entries of the folder `path` (without `.` and `..`): name, attributes, reparse tag and
/// sizes, as the file system lists them. Files are not opened.
///
/// # Errors
/// The folder cannot be opened or listed.
pub fn list_folder(path: &Path) -> io::Result<Vec<DirEntry>> {
    let dir = open_for_listing(path)?;
    let mut entries = dispose::list_dir(&dir)?;
    entries.retain(|e| !e.is_dot());
    Ok(entries)
}
