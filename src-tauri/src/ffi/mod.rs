#![allow(unsafe_code)]
//! FFI boundary of the app: the only place in this crate where `unsafe` is allowed (REQ-061).
//! Every `unsafe` block needs a `SAFETY` comment.
//!
//! Holds the DLL search hardening (REQ-059) and the native error box shown when the app cannot
//! start (no WebView2, no data folder).

pub mod dialogs;
pub mod shell;
pub mod system_menu;
pub mod taskbar_icon;

use std::ffi::c_void;
use std::io;

/// `LOAD_LIBRARY_SEARCH_APPLICATION_DIR`.
const SEARCH_APPLICATION_DIR: u32 = 0x0000_0200;
/// `LOAD_LIBRARY_SEARCH_SYSTEM32`.
const SEARCH_SYSTEM32: u32 = 0x0000_0800;
/// `MB_OK | MB_ICONERROR`.
const MB_OK_ERROR: u32 = 0x0000_0010;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
    fn SetDllDirectoryW(path: *const u16) -> i32;
    #[cfg(test)]
    fn GetDllDirectoryW(buffer_len: u32, buffer: *mut u16) -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        window: *mut c_void,
        text: *const u16,
        caption: *const u16,
        message_type: u32,
    ) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, win_ini: u32) -> i32;
}

/// `HIGHCONTRASTW` of `SystemParametersInfoW(SPI_GETHIGHCONTRAST)`.
#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    default_scheme: *mut u16,
}

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptGenRandom(algorithm: *mut c_void, buffer: *mut u8, len: u32, flags: u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_len: *mut u32,
    ) -> i32;
}

/// `HKEY_CURRENT_USER`.
pub const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
/// `HKEY_LOCAL_MACHINE`.
pub const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
/// `RRF_RT_REG_DWORD`.
const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
/// `SPI_GETHIGHCONTRAST`.
const SPI_GETHIGHCONTRAST: u32 = 0x0042;
/// `HCF_HIGHCONTRASTON`.
const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;
/// `BCRYPT_USE_SYSTEM_PREFERRED_RNG`.
const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
/// `RRF_RT_REG_SZ`.
const RRF_RT_REG_SZ: u32 = 0x0000_0002;
/// Longest registry string read, in UTF-16 units.
const REG_STRING_MAX_UNITS: usize = 256;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Restricts DLL loading to `System32` and the application folder and removes the current
/// directory from the search (REQ-059). Must be the first thing `main` does.
///
/// # Errors
/// The OS error of the call that failed. The app must not start without the hardening.
pub fn harden_dll_search(include_app_dir: bool) -> io::Result<()> {
    let flags = if include_app_dir {
        SEARCH_SYSTEM32 | SEARCH_APPLICATION_DIR
    } else {
        SEARCH_SYSTEM32
    };
    // SAFETY: plain Win32 call with an integer argument; it reads no memory of ours.
    let ok = unsafe { SetDefaultDllDirectories(flags) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let empty = [0u16];
    // SAFETY: `empty` is a NUL-terminated UTF-16 string that outlives the call; an empty string
    // removes the current directory from the DLL search path.
    let ok = unsafe { SetDllDirectoryW(empty.as_ptr()) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
/// Length in UTF-16 units of the directory added with `SetDllDirectoryW` (0 when none).
#[must_use]
pub fn extra_dll_directory_len() -> u32 {
    let mut buffer = [0u16; 1024];
    // SAFETY: `buffer` is valid for writes of `buffer.len()` UTF-16 units and the length passed
    // is exactly that.
    unsafe { GetDllDirectoryW(buffer.len() as u32, buffer.as_mut_ptr()) }
}

#[cfg(test)]
/// Sets the extra DLL directory (tests use it to check that hardening clears it).
///
/// # Errors
/// The OS error.
pub fn set_extra_dll_directory(path: &str) -> io::Result<()> {
    let text = wide(path);
    // SAFETY: `text` is a NUL-terminated UTF-16 string that outlives the call.
    let ok = unsafe { SetDllDirectoryW(text.as_ptr()) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Shows a modal native error box. Used only when the app cannot start, before any window exists.
pub fn error_box(title: &str, text: &str) {
    let title = wide(title);
    let text = wide(text);
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call, and a null owner
    // window is allowed.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK_ERROR,
        );
    }
}

/// Reads a `REG_SZ` value (read-only). `None` when the key or value is missing or too long.
#[must_use]
pub fn registry_string(hive: isize, sub_key: &str, value: &str) -> Option<String> {
    let sub_key = wide(sub_key);
    let value = wide(value);
    let mut buffer = [0u16; REG_STRING_MAX_UNITS];
    let mut len_bytes = (buffer.len() * 2) as u32;
    // SAFETY: both names are NUL-terminated UTF-16 that outlive the call, `buffer` is valid for
    // `len_bytes` bytes of writes and `len_bytes` holds exactly its size; the type pointer may
    // be null.
    let status = unsafe {
        RegGetValueW(
            hive,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast::<c_void>(),
            &raw mut len_bytes,
        )
    };
    if status != 0 {
        return None;
    }
    // `len_bytes` includes the terminating NUL.
    let units = (len_bytes as usize / 2).saturating_sub(1).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..units]))
}

/// Reads a `REG_DWORD` value (read-only). `None` when the key or value is missing.
#[must_use]
pub fn registry_dword(hive: isize, sub_key: &str, value: &str) -> Option<u32> {
    let sub_key = wide(sub_key);
    let value = wide(value);
    let mut data = 0u32;
    let mut len_bytes = 4u32;
    // SAFETY: both names are NUL-terminated UTF-16 that outlive the call and `data` is a writable
    // 4-byte buffer whose size is in `len_bytes`; the type pointer may be null.
    let status = unsafe {
        RegGetValueW(
            hive,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut data).cast::<c_void>(),
            &raw mut len_bytes,
        )
    };
    (status == 0).then_some(data)
}

/// Whether the High Contrast theme of Windows is on. `false` when it cannot be read.
#[must_use]
pub fn high_contrast_on() -> bool {
    let mut info = HighContrast {
        size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        default_scheme: std::ptr::null_mut(),
    };
    // SAFETY: `info` is a `HIGHCONTRASTW` with its size set; the call fills `flags` and leaves the
    // scheme pointer alone when it is null, which is how this asks for the flags only.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.size,
            (&raw mut info).cast::<c_void>(),
            0,
        )
    };
    ok != 0 && info.flags & HCF_HIGHCONTRASTON != 0
}

/// Fills `buffer` with bytes from the system random generator.
///
/// # Errors
/// The generator failed.
pub fn random_bytes(buffer: &mut [u8]) -> io::Result<()> {
    let len = u32::try_from(buffer.len()).map_err(|_| io::Error::other("buffer too long"))?;
    // SAFETY: `buffer` is valid for `len` bytes of writes; a null algorithm with the system
    // preferred flag is the documented way to ask for the default generator.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            len,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("BCryptGenRandom: {status:#x}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // REQ-059: hardening removes any extra DLL directory (the current directory included).
    #[test]
    fn hardening_clears_the_extra_dll_directory() {
        set_extra_dll_directory(r"C:\Windows").expect("set");
        assert!(extra_dll_directory_len() > 0);
        harden_dll_search(true).expect("harden");
        assert_eq!(extra_dll_directory_len(), 0);
        // Idempotent.
        harden_dll_search(true).expect("harden twice");
    }

    #[test]
    fn registry_reads_missing_keys_as_none() {
        assert_eq!(
            registry_string(HKEY_CURRENT_USER, r"Software\Spacewise\NoExiste", "x"),
            None
        );
    }

    #[test]
    fn registry_reads_a_known_string() {
        let name = registry_string(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "ProductName",
        );
        assert!(name.is_some_and(|n| n.contains("Windows")));
    }
}
