//! `GetCompressedFileSizeW`: the reference for the on-disk size of one file.
//!
//! The scan itself never calls it (the enumeration already carries
//! `AllocationSize`); it is the oracle for the T7 tests and the opt-in plan B
//! for compressed or sparse files. It opens the file, so it must never be used
//! on cloud placeholders (REQ-010).

use std::io;
use std::path::Path;

/// `INVALID_FILE_SIZE`: low word returned on failure (or for a real 4 GiB - 1).
const INVALID_FILE_SIZE: u32 = 0xFFFF_FFFF;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCompressedFileSizeW(name: *const u16, high: *mut u32) -> u32;
    fn SetLastError(code: u32);
}

/// Allocated size of `path` on disk, as the Explorer shows it («Tamaño en disco»).
///
/// # Errors
/// Returns the OS error when the file cannot be queried.
pub fn compressed_file_size(path: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut high: u32 = 0;
    // SAFETY: `wide` is a live NUL-terminated UTF-16 buffer and `high` a live
    // writable u32 for the whole call; the last-error is cleared first so a
    // low word equal to `INVALID_FILE_SIZE` can be told apart from a failure.
    let (low, err) = unsafe {
        SetLastError(0);
        let low = GetCompressedFileSizeW(wide.as_ptr(), std::ptr::addr_of_mut!(high));
        (low, io::Error::last_os_error())
    };
    if low == INVALID_FILE_SIZE && err.raw_os_error() != Some(0) {
        return Err(err);
    }
    Ok((u64::from(high) << 32) | u64::from(low))
}
