#![allow(unsafe_code)]
//! FFI boundary of the CLI: the only place where `unsafe` is allowed.

use std::os::windows::io::AsRawHandle;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE,
    STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;

/// `PeakWorkingSetSize` of this process in bytes, or `None` if the query fails.
pub fn peak_working_set_bytes() -> Option<u64> {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that needs no closing, and
    // `counters` is a valid, writable `PROCESS_MEMORY_COUNTERS` whose size is passed in `size`.
    let result = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    result.ok()?;
    u64::try_from(counters.PeakWorkingSetSize).ok()
}

/// Attaches to the console of the parent process, if there is one, so that a person who runs
/// the `windows` subsystem binary from a terminal sees its output. A no-op when launched by the
/// Task Scheduler or with redirected streams. Never fails: without a console, output is dropped.
pub fn attach_parent_console() {
    // SAFETY: `AttachConsole` takes no pointers; it only changes the console of this process.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_err() {
        return;
    }
    redirect_if_unset(STD_OUTPUT_HANDLE);
    redirect_if_unset(STD_ERROR_HANDLE);
}

/// Points a standard handle to the console output if the process started without one
/// (a GUI-subsystem process launched from a terminal gets null handles).
fn redirect_if_unset(which: STD_HANDLE) {
    // SAFETY: `GetStdHandle` takes a constant selector and returns a handle value to inspect.
    let current = unsafe { GetStdHandle(which) };
    if current
        .as_ref()
        .is_ok_and(|h| !h.is_invalid() && !h.0.is_null())
    {
        return;
    }
    let Ok(console) = std::fs::OpenOptions::new().write(true).open("CONOUT$") else {
        return;
    };
    let raw = HANDLE(console.as_raw_handle());
    // SAFETY: `raw` is a valid open handle; ownership is leaked on purpose (`forget`) so it
    // stays open for the life of the process as the standard handle.
    if unsafe { SetStdHandle(which, raw) }.is_ok() {
        std::mem::forget(console);
    }
}

// --- DLL search hardening (REQ-070): same policy as the app (`src-tauri/src/ffi/mod.rs`) ---

const SEARCH_APPLICATION_DIR: u32 = 0x0000_0200;
const SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
    fn SetDllDirectoryW(path: *const u16) -> i32;
}

/// Limits the DLL search to `System32` (plus the application folder when `include_app_dir`) and
/// removes the current directory from it. Must run before anything else loads a DLL (before
/// `AttachConsole`). The portable build leaves the application folder out (REQ-079): it can be any
/// folder, for example Downloads.
///
/// # Errors
/// The OS error of the call that failed.
pub fn harden_dll_search(include_app_dir: bool) -> std::io::Result<()> {
    let flags = if include_app_dir {
        SEARCH_SYSTEM32 | SEARCH_APPLICATION_DIR
    } else {
        SEARCH_SYSTEM32
    };
    // SAFETY: plain Win32 call with an integer argument; it reads no memory of ours.
    if unsafe { SetDefaultDllDirectories(flags) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let empty = [0u16];
    // SAFETY: `empty` is a NUL-terminated UTF-16 string that outlives the call; an empty string
    // removes the current directory from the DLL search path.
    if unsafe { SetDllDirectoryW(empty.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

// --- `cli-running` probe and process control for `wait-idle` (REQ-072) ---

/// Whether a named mutex exists, i.e. some process still holds a handle to it. Opens it only to
/// synchronize (never takes ownership), and closes the handle right away.
#[must_use]
pub fn named_mutex_exists(name: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    use windows::core::PCWSTR;

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that lives through the call.
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(wide.as_ptr())) } {
        Ok(handle) => {
            // SAFETY: `handle` was just opened by this call and is closed once.
            let _ = unsafe { CloseHandle(handle) };
            true
        }
        Err(_) => false,
    }
}

/// Ids of the processes the system lists (empty when the call fails).
#[must_use]
pub fn list_process_ids() -> Vec<u32> {
    use windows::Win32::System::ProcessStatus::EnumProcesses;

    let mut pids = vec![0u32; 4096];
    let mut needed = 0u32;
    let bytes = u32::try_from(pids.len() * std::mem::size_of::<u32>()).unwrap_or(u32::MAX);
    // SAFETY: `pids` is writable for `bytes` bytes and `needed` is a valid out pointer.
    if unsafe { EnumProcesses(pids.as_mut_ptr(), bytes, &mut needed) }.is_err() {
        return Vec::new();
    }
    let count = (needed as usize / std::mem::size_of::<u32>()).min(pids.len());
    pids.truncate(count);
    pids.retain(|p| *p != 0);
    pids
}

/// Full path of the executable image behind an open process handle.
fn image_of_handle(handle: windows::Win32::Foundation::HANDLE) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Threading::{PROCESS_NAME_WIN32, QueryFullProcessImageNameW};
    use windows::core::PWSTR;

    let mut buffer = vec![0u16; 32_768];
    let mut len = u32::try_from(buffer.len()).ok()?;
    // SAFETY: `buffer` is writable for `len` UTF-16 units; `len` is updated with the written size;
    // `handle` is a valid process handle with query access owned by the caller.
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    let text = String::from_utf16_lossy(buffer.get(..len as usize)?);
    Some(std::path::PathBuf::from(text))
}

/// Full path of the executable image of a process (`QueryFullProcessImageNameW`), or `None` when
/// it cannot be opened or read.
#[must_use]
pub fn process_image(pid: u32) -> Option<std::path::PathBuf> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    // SAFETY: plain call with integer arguments; the handle is closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let image = image_of_handle(handle);
    // SAFETY: `handle` was opened above and is closed once.
    let _ = unsafe { CloseHandle(handle) };
    image
}

/// Terminates the process `pid` only if its image satisfies `is_expected` (REQ-072, H8). It opens
/// the process ONCE, with query and terminate access, checks the image on that handle and ends the
/// process through the same handle, so a PID reused between listing and ending cannot make it
/// end a stranger. `true` when it was terminated.
#[must_use]
pub fn terminate_if_image(pid: u32, is_expected: impl FnOnce(&std::path::Path) -> bool) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };

    // SAFETY: plain call with integer arguments; the handle is closed below.
    let Ok(handle) = (unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
            false,
            pid,
        )
    }) else {
        return false;
    };
    let ok = match image_of_handle(handle) {
        // SAFETY: `handle` is a process handle with terminate access, opened above.
        Some(image) if is_expected(&image) => unsafe { TerminateProcess(handle, 1) }.is_ok(),
        _ => false,
    };
    // SAFETY: `handle` was opened above and is closed once.
    let _ = unsafe { CloseHandle(handle) };
    ok
}

/// Initializes the Windows Runtime on this thread (needed before the toast APIs). Failure is not
/// fatal: the toast call that follows reports its own error.
pub fn init_winrt() {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
    // SAFETY: plain call with an integer argument; calling it twice on a thread is allowed and
    // the matching uninitialize is not needed for a process that exits right after.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use std::process::{Child, Command, Stdio};

    use super::*;

    /// A harmless child that sleeps for a while (`ping` to the loopback).
    fn sleeper() -> Child {
        Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .expect("ping starts")
    }

    /// H8: the image is checked on the same handle that ends the process; a different image ends
    /// nothing.
    #[test]
    fn a_process_whose_image_does_not_match_is_not_terminated() {
        let mut child = sleeper();
        assert!(!terminate_if_image(child.id(), |_| false));
        assert!(
            child.try_wait().expect("status").is_none(),
            "the process must still be alive"
        );
        let own = std::env::current_exe().expect("exe");
        assert!(!terminate_if_image(child.id(), |image| image == own));
        assert!(child.try_wait().expect("status").is_none());
        // With the right image it ends.
        let seen = process_image(child.id()).expect("image readable");
        assert!(terminate_if_image(child.id(), |image| image == seen));
        let status = child.wait().expect("wait");
        assert_eq!(status.code(), Some(1));
    }
}
