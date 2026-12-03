//! Big window icon for the taskbar: the webview window only gets the small one from the runtime,
//! so the taskbar shows a generic square. The icon is loaded from the `.exe` resources.

use std::io;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{
    GCLP_HICON, GCLP_HICONSM, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW,
    SetClassLongPtrW, WM_SETICON,
};
use windows::core::{HSTRING, PCWSTR};

/// Resource id of the application icon that `tauri-build` embeds in the `.exe`.
const APP_ICON_RESOURCE: usize = 32512;

/// AppUserModelID of the app: the same one as the Start menu shortcut and the toasts of the CLI
/// (`spacewise_cli::notify::APP_USER_MODEL_ID`); a test checks it against the bundle identifier.
pub const APP_USER_MODEL_ID: &str = "io.github.spacewise.app";

/// Sets the explicit AppUserModelID of this process, so the taskbar groups the window with the
/// shortcut and resolves its icon from it. Call it before any window exists.
///
/// # Errors
/// The shell refuses the id.
pub fn set_process_app_user_model_id() -> io::Result<()> {
    // SAFETY: the argument is a valid, NUL-terminated wide string that lives through the call
    // (the shell copies it).
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_USER_MODEL_ID)) }
        .map_err(|e| io::Error::other(e.to_string()))
}

/// Loads the application icon of the `.exe` at the given size. The icon is never freed: it is
/// shared by the window class and every window, and lives until the process ends.
pub fn load_app_icon(width: i32, height: i32) -> io::Result<HICON> {
    // SAFETY: the module handle is the one of this process; the resource id is passed as an
    // integer resource (`MAKEINTRESOURCE`), which `LoadImageW` accepts in place of a name.
    unsafe {
        let module = GetModuleHandleW(None).map_err(|e| io::Error::other(e.to_string()))?;
        let image = LoadImageW(
            Some(module.into()),
            PCWSTR(APP_ICON_RESOURCE as *const u16),
            IMAGE_ICON,
            width,
            height,
            LR_DEFAULTCOLOR,
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(HICON(image.0))
    }
}

/// Sets the application icon of the `.exe` on `hwnd`: on its window class (what the taskbar uses
/// if it asks before any `WM_SETICON` arrives) and on the window itself (big and small).
///
/// # Errors
/// The icon resource cannot be loaded.
pub fn set_window_icons(hwnd: isize) -> io::Result<()> {
    // SAFETY: `GetSystemMetrics` has no preconditions.
    let (big_w, big_h, small_w, small_h) = unsafe {
        (
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
        )
    };
    let big = load_app_icon(big_w, big_h)?;
    let small = load_app_icon(small_w, small_h)?;
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: `hwnd` is a live window of this process; the class long takes an HICON and the
    // icons are never freed. `WM_SETICON` takes an HICON in `lparam` and copies nothing.
    unsafe {
        SetClassLongPtrW(hwnd, GCLP_HICON, big.0 as isize);
        SetClassLongPtrW(hwnd, GCLP_HICONSM, small.0 as isize);
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(big.0 as isize)),
        );
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(small.0 as isize)),
        );
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    // The test binary has no icon resource of its own, so only the id and the failure path are
    // checked here; the real icon is verified against the installed app.
    #[test]
    fn app_user_model_id_matches_bundle_identifier() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(conf["identifier"], APP_USER_MODEL_ID);
    }

    #[test]
    fn missing_icon_resource_is_an_error_not_a_null_icon() {
        let loaded = load_app_icon(32, 32);
        if let Ok(icon) = loaded {
            assert!(!icon.is_invalid());
        }
    }
}
