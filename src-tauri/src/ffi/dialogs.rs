//! Native Windows dialogs opened by Rust, never by the UI (REQ-034, REQ-050, REQ-076).
//!
//! `TaskDialogIndirect` lives in comctl32 v6, which only the app manifest activates, so it is
//! resolved at run time: a process without the manifest (a test binary) gets an error instead of
//! failing to start. The save dialog is `IFileSaveDialog`.

use std::io;
use std::path::PathBuf;

use spacewise_cleaner::language::Language;
use spacewise_cleaner::texts::text;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOG_FLAGS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_WARNING_ICON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW, TDM_ENABLE_BUTTON, TDN_CREATED,
    TDN_VERIFICATION_CLICKED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
    FileSaveDialog, IFileOpenDialog, IFileSaveDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, SendMessageW,
};
use windows::core::{BOOL, HRESULT, PCWSTR, s, w};

use super::wide;

/// The visible top-level window of this process, to own the native dialogs (REQ-050, REQ-076):
/// a dialog without an owner can stay behind the app and is not modal to it. `HWND::default()`
/// when there is none (tests, start-up).
fn owner_window() -> HWND {
    struct Found(HWND);

    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0_u32;
        // SAFETY: `hwnd` comes from `EnumWindows`; `pid` is a valid out pointer.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
        // SAFETY: same handle, queried right away.
        let top_level = unsafe { IsWindowVisible(hwnd).as_bool() }
            && unsafe { GetWindow(hwnd, GW_OWNER) }.is_err();
        if pid == std::process::id() && top_level {
            // SAFETY: `found` is the `&mut Found` that `owner_window` passed below and it
            // outlives the synchronous `EnumWindows` call.
            unsafe { (*(found.0 as *mut Found)).0 = hwnd };
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut found = Found(HWND::default());
    // SAFETY: the callback is `extern "system"`, only runs during this call and receives a
    // pointer to `found`, which lives until it returns. A stopped enumeration is not an error.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM((&raw mut found) as isize)) };
    found.0
}

/// Button id of the dialog's primary action.
const PRIMARY_ID: i32 = 1001;
/// `IDCANCEL`: also what Esc and the window's close button return.
const CANCEL_ID: i32 = 2;
/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`.
const CANCELLED: HRESULT = HRESULT(0x8007_04C7_u32 as i32);

/// What a task dialog shows.
pub struct TaskDialogSpec<'a> {
    pub title: &'a str,
    pub instruction: &'a str,
    pub content: &'a str,
    /// Text of the collapsible details area, when there is one.
    pub details: Option<&'a str>,
    /// Text of the verification check box, when the dialog asks for one (unchecked at start).
    pub checkbox: Option<&'a str>,
    /// Label of the primary button.
    pub primary: &'a str,
    /// Label of the cancel button, which is the default one.
    pub cancel: &'a str,
}

/// What the user did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDialogResult {
    /// The primary button was pressed (not cancel, not Esc, not the close button).
    pub primary: bool,
    /// The check box was ticked when the dialog closed.
    pub checked: bool,
}

/// Keeps the primary button off until the check box is ticked, so pressing it can never be read
/// as a silent «Cancelar» (0.4.1). Only installed when the dialog has a check box.
unsafe extern "system" fn gate_primary(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
    _data: isize,
) -> HRESULT {
    let enable = |on: bool| {
        // SAFETY: `hwnd` is the live task dialog that sent this notification; `TDM_ENABLE_BUTTON`
        // takes the button id and a BOOL and reads no pointer.
        unsafe {
            SendMessageW(
                hwnd,
                TDM_ENABLE_BUTTON.0.cast_unsigned(),
                Some(WPARAM(PRIMARY_ID.cast_unsigned() as usize)),
                Some(LPARAM(isize::from(on))),
            )
        };
    };
    let msg = msg.cast_signed();
    if msg == TDN_CREATED.0 {
        enable(false);
    } else if msg == TDN_VERIFICATION_CLICKED.0 {
        enable(wparam.0 != 0);
    }
    HRESULT(0)
}

type TaskDialogIndirectFn =
    unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

fn task_dialog_fn() -> io::Result<TaskDialogIndirectFn> {
    // SAFETY: the argument is a NUL-terminated literal; the DLL search is already restricted to
    // System32 and the application folder by `harden_dll_search`.
    let module: HMODULE = unsafe { LoadLibraryW(w!("comctl32.dll")) }
        .map_err(|e| io::Error::other(format!("comctl32: {e}")))?;
    // SAFETY: `module` is a valid loaded module and the name is a NUL-terminated literal.
    let proc = unsafe { GetProcAddress(module, s!("TaskDialogIndirect")) };
    let Some(proc) = proc else {
        return Err(io::Error::other("TaskDialogIndirect is not available"));
    };
    // SAFETY: `TaskDialogIndirect` has exactly this signature (commctrl.h); only the pointer
    // type changes.
    Ok(unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, TaskDialogIndirectFn>(proc)
    })
}

/// Shows a modal task dialog with the cancel button as default and waits for it.
///
/// # Errors
/// The dialog could not be shown (the caller must treat that as cancelled).
pub fn task_dialog(spec: &TaskDialogSpec<'_>) -> io::Result<TaskDialogResult> {
    let call = task_dialog_fn()?;
    let title = wide(spec.title);
    let instruction = wide(spec.instruction);
    let content = wide(spec.content);
    let details = spec.details.map(wide);
    let checkbox = spec.checkbox.map(wide);
    let primary = wide(spec.primary);
    let cancel = wide(spec.cancel);
    let buttons = [
        TASKDIALOG_BUTTON {
            nButtonID: PRIMARY_ID,
            pszButtonText: PCWSTR(primary.as_ptr()),
        },
        TASKDIALOG_BUTTON {
            nButtonID: CANCEL_ID,
            pszButtonText: PCWSTR(cancel.as_ptr()),
        },
    ];
    let mut config = TASKDIALOGCONFIG {
        cbSize: u32::try_from(std::mem::size_of::<TASKDIALOGCONFIG>()).unwrap_or(0),
        // Centered over the app window, not over the monitor, so it reads as part of the app.
        dwFlags: TASKDIALOG_FLAGS(
            TDF_ALLOW_DIALOG_CANCELLATION.0 | TDF_POSITION_RELATIVE_TO_WINDOW.0,
        ),
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(instruction.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: 2,
        pButtons: buttons.as_ptr(),
        hwndParent: owner_window(),
        nDefaultButton: CANCEL_ID,
        ..TASKDIALOGCONFIG::default()
    };
    config.Anonymous1 = TASKDIALOGCONFIG_0 {
        pszMainIcon: TD_WARNING_ICON,
    };
    if let Some(text) = &details {
        config.pszExpandedInformation = PCWSTR(text.as_ptr());
    }
    if let Some(text) = &checkbox {
        config.pszVerificationText = PCWSTR(text.as_ptr());
        config.pfCallback = Some(gate_primary);
    }
    let mut pressed = 0_i32;
    let mut checked = BOOL(0);
    // SAFETY: `config` and every buffer it points to (`title`, `instruction`, `content`,
    // `details`, `checkbox`, `buttons` and the label vectors) live until the call returns; the
    // two out pointers are valid; the radio-button out pointer may be null.
    let result = unsafe {
        call(
            &raw const config,
            &raw mut pressed,
            std::ptr::null_mut(),
            &raw mut checked,
        )
    };
    result
        .ok()
        .map_err(|e| io::Error::other(format!("TaskDialogIndirect: {e}")))?;
    Ok(TaskDialogResult {
        primary: pressed == PRIMARY_ID,
        checked: checked.as_bool(),
    })
}

/// Uninitializes COM on drop, when this thread initialized it.
struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful `CoInitializeEx` of this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Shows the native «Guardar como» dialog and returns the chosen path, or `None` when the user
/// cancelled.
///
/// # Errors
/// The dialog could not be created or read.
pub fn save_file_dialog(suggested_name: &str, language: Language) -> io::Result<Option<PathBuf>> {
    let fail = |what: &str, e: windows::core::Error| io::Error::other(format!("{what}: {e}"));
    // SAFETY: plain COM initialization of this thread; a changed-mode answer means COM was
    // already initialized by someone else, which is fine and must not be balanced.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _com = ComGuard(init.is_ok());
    // SAFETY: `FileSaveDialog` is the documented class id of `IFileSaveDialog`.
    let dialog: IFileSaveDialog =
        unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| fail("IFileSaveDialog", e))?;
    let name = wide(suggested_name);
    let jsonl_name = wide(&text(language, "dialog.save.filter_jsonl", &[]));
    let jsonl_spec = wide("*.jsonl");
    let all_name = wide(&text(language, "dialog.save.filter_all", &[]));
    let all_spec = wide("*.*");
    let filters = [
        COMDLG_FILTERSPEC {
            pszName: PCWSTR(jsonl_name.as_ptr()),
            pszSpec: PCWSTR(jsonl_spec.as_ptr()),
        },
        COMDLG_FILTERSPEC {
            pszName: PCWSTR(all_name.as_ptr()),
            pszSpec: PCWSTR(all_spec.as_ptr()),
        },
    ];
    // SAFETY: the dialog is a valid COM object of this thread; every string and the filter
    // array outlive the calls (the dialog copies them).
    unsafe {
        dialog
            .SetFileTypes(&filters)
            .map_err(|e| fail("SetFileTypes", e))?;
        dialog
            .SetDefaultExtension(w!("jsonl"))
            .map_err(|e| fail("SetDefaultExtension", e))?;
        dialog
            .SetFileName(PCWSTR(name.as_ptr()))
            .map_err(|e| fail("SetFileName", e))?;
        dialog
            .SetOptions(FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST)
            .map_err(|e| fail("SetOptions", e))?;
    }
    // SAFETY: modal call on the owning thread; the owner is the app window, or none.
    if let Err(e) = unsafe { dialog.Show(Some(owner_window())) } {
        if e.code() == CANCELLED {
            return Ok(None);
        }
        return Err(fail("Show", e));
    }
    // SAFETY: `GetResult` returns a shell item we own; the display name is a COM-allocated
    // NUL-terminated UTF-16 string that is copied and then freed with `CoTaskMemFree`.
    let chosen = unsafe {
        let item = dialog.GetResult().map_err(|e| fail("GetResult", e))?;
        let raw = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|e| fail("GetDisplayName", e))?;
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast_const().cast()));
        text.map_err(|e| io::Error::other(format!("path is not valid UTF-16: {e}")))?
    };
    Ok(Some(PathBuf::from(chosen)))
}

/// Shows the native folder picker (REQ-020: the user points the app at a folder it could not
/// find) and returns the chosen folder, or `None` when the user cancelled.
///
/// # Errors
/// The dialog could not be created or read.
pub fn pick_folder_dialog(title: &str) -> io::Result<Option<PathBuf>> {
    let fail = |what: &str, e: windows::core::Error| io::Error::other(format!("{what}: {e}"));
    // SAFETY: plain COM initialization of this thread; see `save_file_dialog`.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _com = ComGuard(init.is_ok());
    // SAFETY: `FileOpenDialog` is the documented class id of `IFileOpenDialog`.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| fail("IFileOpenDialog", e))?;
    let title = wide(title);
    // SAFETY: the dialog is a valid COM object of this thread; the title outlives the call.
    unsafe {
        dialog
            .SetTitle(PCWSTR(title.as_ptr()))
            .map_err(|e| fail("SetTitle", e))?;
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .map_err(|e| fail("SetOptions", e))?;
    }
    // SAFETY: modal call on the owning thread; the owner is the app window, or none.
    if let Err(e) = unsafe { dialog.Show(Some(owner_window())) } {
        if e.code() == CANCELLED {
            return Ok(None);
        }
        return Err(fail("Show", e));
    }
    // SAFETY: as in `save_file_dialog`: a shell item we own and a COM-allocated string that is
    // copied and then freed with `CoTaskMemFree`.
    let chosen = unsafe {
        let item = dialog.GetResult().map_err(|e| fail("GetResult", e))?;
        let raw = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|e| fail("GetDisplayName", e))?;
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast_const().cast()));
        text.map_err(|e| io::Error::other(format!("path is not valid UTF-16: {e}")))?
    };
    Ok(Some(PathBuf::from(chosen)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A process with no visible window (the test binary) has no owner: the dialogs fall back to
    // `HWND::default()` as before.
    #[test]
    fn a_process_without_a_window_has_no_owner() {
        assert_eq!(owner_window(), HWND::default());
    }
}
