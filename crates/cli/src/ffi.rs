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
