#![allow(unsafe_code)]
//! FFI boundary of the CLI: the only place where `unsafe` is allowed.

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
