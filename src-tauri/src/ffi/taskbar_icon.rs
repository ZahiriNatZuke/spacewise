//! Big window icon for the taskbar: the webview window only gets the small one from the runtime,
//! so the taskbar shows a generic square. The icon is loaded from the `.exe` resources.

use std::io;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, ICON_BIG, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CYICON,
    SendMessageW, WM_SETICON,
};
use windows::core::PCWSTR;

/// Resource id of the application icon that `tauri-build` embeds in the `.exe`.
const APP_ICON_RESOURCE: usize = 32512;

/// Sets the big icon (taskbar, Alt+Tab) of `hwnd` to the application icon of the `.exe`.
///
/// # Errors
/// The icon resource cannot be loaded.
pub fn set_big_icon(hwnd: isize) -> io::Result<()> {
    // SAFETY: the module handle is the one of this process; the resource id is passed as an
    // integer resource (`MAKEINTRESOURCE`), which `LoadImageW` accepts in place of a name.
    let icon = unsafe {
        let module = GetModuleHandleW(None).map_err(|e| io::Error::other(e.to_string()))?;
        LoadImageW(
            Some(module.into()),
            PCWSTR(APP_ICON_RESOURCE as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        )
        .map_err(|e| io::Error::other(e.to_string()))?
    };
    // SAFETY: `hwnd` is a live window of this process; `WM_SETICON` takes an HICON in `lparam`
    // and the system copies nothing, so the icon lives until the process ends (it is never freed).
    unsafe {
        SendMessageW(
            HWND(hwnd as *mut _),
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(icon.0 as isize)),
        );
    }
    Ok(())
}
