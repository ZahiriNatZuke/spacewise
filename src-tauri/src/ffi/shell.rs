//! Opens things with the shell: a URL or a Settings page (`ShellExecuteW`, verb `open`) and an
//! item selected in Windows Explorer (`SHOpenFolderAndSelectItems`).
//!
//! The caller decides what may be opened (a closed list in `shell_open.rs`); these functions only
//! refuse what cannot be a single clean argument.

use std::io;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW,
};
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

/// Balances a successful `CoInitializeEx` of this thread when dropped.
struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful `CoInitializeEx` of this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Opens Windows Explorer on the parent folder of `path` with the item selected
/// (`SHOpenFolderAndSelectItems`). No process is spawned and no command line is built.
///
/// The caller decides which paths may be shown (the ones of the last scan); this function only
/// refuses what cannot be a single clean path.
///
/// # Errors
/// `InvalidInput` for an empty path or one with a control character, `NotFound` when the shell
/// cannot resolve it (it no longer exists), otherwise the error of the shell call.
pub fn reveal_in_explorer(path: &str) -> io::Result<()> {
    if path.is_empty() || path.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ruta no válida",
        ));
    }
    let wide_path = wide(path);
    // SAFETY: plain COM initialization of this thread; a failure means it was already
    // initialized by someone else, which is fine and must not be balanced.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _com = ComGuard(init.is_ok());
    // SAFETY: `wide_path` is a NUL-terminated UTF-16 string that outlives the call.
    let item = unsafe { ILCreateFromPathW(PCWSTR(wide_path.as_ptr())) };
    if item.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "el shell no reconoce la ruta",
        ));
    }
    // SAFETY: `item` is a valid item id list from `ILCreateFromPathW`; with no child items the
    // shell selects the item itself in its parent folder. It is freed right after, once.
    let result = unsafe { SHOpenFolderAndSelectItems(item, None, 0) };
    // SAFETY: `item` came from `ILCreateFromPathW` and is not used again.
    unsafe { ILFree(Some(item)) };
    result.map_err(|e| io::Error::other(format!("SHOpenFolderAndSelectItems falló: {e}")))
}
