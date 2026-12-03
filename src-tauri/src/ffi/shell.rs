//! Opens a URL or a Settings page with the shell (`ShellExecuteW`, verb `open`).
//!
//! The caller decides what may be opened (a closed list in `shell_open.rs`); this function only
//! refuses what cannot be a single clean argument.

use std::io;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use super::wide;

/// `ShellExecuteW` returns a value above 32 on success.
const SHELL_EXECUTE_OK: isize = 32;

/// Opens `target` with the default handler of its scheme.
///
/// # Errors
/// `InvalidInput` for an empty target or one with a NUL or a control character; otherwise the
/// error code of `ShellExecuteW`.
pub fn shell_open(target: &str) -> io::Result<()> {
    if target.is_empty() || target.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destino no válido",
        ));
    }
    let file = wide(target);
    // SAFETY: `file` is a NUL-terminated UTF-16 string that outlives the call; the verb is a
    // static wide literal, the parameters and the folder are null and a null owner is allowed.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code > SHELL_EXECUTE_OK {
        Ok(())
    } else {
        Err(io::Error::other(format!("ShellExecuteW devolvió {code}")))
    }
}
