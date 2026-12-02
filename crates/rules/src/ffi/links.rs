//! Hardlink count of one file (REQ-021).
//!
//! The directory enumeration does not return the number of links, so a candidate file is
//! opened with `FILE_READ_ATTRIBUTES` only (no data access) and `FILE_FLAG_OPEN_REPARSE_POINT`
//! (a reparse point is never followed) and queried with `GetFileInformationByHandle`.

/// Identity and link count of a file: the key of REQ-008.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinkInfo {
    pub volume_serial: u32,
    pub file_index: u64,
    pub links: u32,
}

/// Reads the [`LinkInfo`] of `path`, or `None` when it cannot be opened or queried.
#[cfg(windows)]
#[must_use]
pub fn query(path: &str) -> Option<LinkInfo> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetFileInformationByHandle, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;

    let verbatim = if path.starts_with(r"\\?\") {
        path.to_owned()
    } else if let Some(unc) = path.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{unc}")
    } else {
        format!(r"\\?\{path}")
    };
    let wide: Vec<u16> = verbatim.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; the security attributes and
    // template handle are optional and passed as `None`.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    }
    .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is the valid handle just opened and `info` is a valid out structure.
    let queried = unsafe { GetFileInformationByHandle(handle, &mut info) };
    // SAFETY: `handle` is valid and closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    queried.ok()?;
    Some(LinkInfo {
        volume_serial: info.dwVolumeSerialNumber,
        file_index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        links: info.nNumberOfLinks,
    })
}

/// Reads the [`LinkInfo`] of `path`. Not available outside Windows.
#[cfg(not(windows))]
#[must_use]
pub fn query(_path: &str) -> Option<LinkInfo> {
    None
}
