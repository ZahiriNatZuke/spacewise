//! Processes: the elevated launch, who is on the other end, and the hardening of this one.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessId, OpenProcess, OpenProcessToken,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, SW_HIDE,
};
use windows::core::{PCWSTR, PWSTR, w};

use super::{wide, win32_error};

/// An open process. Closed on drop.
#[derive(Debug)]
pub struct Process {
    handle: HANDLE,
    pid: u32,
}

// SAFETY: a kernel handle is valid from any thread.
unsafe impl Send for Process {}
// SAFETY: as above; the calls below keep no state.
unsafe impl Sync for Process {}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

impl Process {
    /// Opens a process to ask for its image and whether it is alive.
    ///
    /// # Errors
    /// The Win32 error.
    pub fn open(pid: u32) -> io::Result<Self> {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        // SAFETY: no pointers; the handle is owned by the result.
        let handle = unsafe { OpenProcess(access, false, pid) }.map_err(|e| win32_error(&e))?;
        Ok(Self { handle, pid })
    }

    #[must_use]
    pub const fn pid(&self) -> u32 {
        self.pid
    }

    /// It has not ended.
    #[must_use]
    pub fn is_running(&self) -> bool {
        // SAFETY: the handle is open with SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.handle, 0) == WAIT_TIMEOUT }
    }

    /// Waits for its end; `false` when the time runs out.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> bool {
        let ms = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is open with SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.handle, ms) == WAIT_OBJECT_0 }
    }

    /// Ends it, if Windows lets this process do it. A helper whose pipe is closed leaves by
    /// itself anyway.
    pub fn terminate(&self) {
        // SAFETY: the handle is open; without the right the call fails and nothing happens.
        let _ = unsafe { TerminateProcess(self.handle, 1) };
    }

    /// Path of its executable, as Windows knows it.
    ///
    /// # Errors
    /// The Win32 error.
    pub fn image(&self) -> io::Result<PathBuf> {
        let mut buf = vec![0u16; 32_768];
        let mut len = 32_768u32;
        // SAFETY: the handle has PROCESS_QUERY_LIMITED_INFORMATION; `buf` holds `len` units and
        // `len` is a live in/out pointer.
        unsafe {
            QueryFullProcessImageNameW(
                self.handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        }
        .map_err(|e| win32_error(&e))?;
        let text = buf.get(..len as usize).unwrap_or(&[]);
        Ok(PathBuf::from(String::from_utf16_lossy(text)))
    }
}

/// The active window when it belongs to this process: the UAC prompt goes over it.
fn own_active_window() -> HWND {
    // SAFETY: no arguments.
    let window = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    // SAFETY: an invalid window makes the call return 0; `pid` is a live out pointer.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    // SAFETY: no arguments.
    if pid == unsafe { GetCurrentProcessId() } {
        window
    } else {
        HWND::default()
    }
}

/// Starts `exe` with the `runas` verb (UAC prompt) and waits until the user answers it.
///
/// # Errors
/// The Win32 error; `ERROR_CANCELLED` (1223) when the user says no.
pub fn run_elevated(exe: &Path, arguments: &str) -> io::Result<Process> {
    let exe = exe.to_string_lossy().into_owned();
    let arguments = arguments.to_owned();
    let window = own_active_window().0 as isize;
    // The shell may need a single-threaded apartment: a thread of its own gives it one.
    std::thread::spawn(move || launch(&exe, &arguments, window))
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("the launch failed")))
}

fn launch(exe: &str, arguments: &str, window: isize) -> io::Result<Process> {
    struct Apartment(bool);
    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: balances the successful CoInitializeEx of this thread.
                unsafe { CoUninitialize() };
            }
        }
    }
    // SAFETY: first COM call of a new thread.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let _apartment = Apartment(com.is_ok());

    let (exe, arguments) = (wide(exe), wide(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: HWND(window as *mut _),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the strings are NUL-terminated and, like `info`, live past the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| win32_error(&e))?;
    if info.hProcess.is_invalid() {
        return Err(io::Error::other("no process handle"));
    }
    // SAFETY: the handle has just been returned and is open.
    let pid = unsafe { GetProcessId(info.hProcess) };
    Ok(Process {
        handle: info.hProcess,
        pid,
    })
}

/// This process runs elevated.
#[must_use]
pub fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle of this process and a live out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: the token is open for query; the buffer is a live TOKEN_ELEVATION of its size.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    // SAFETY: opened above and closed once.
    let _ = unsafe { CloseHandle(token) };
    ok.is_ok() && elevation.TokenIsElevated != 0
}

/// 128 random bits from the system generator.
///
/// # Errors
/// The generator failed.
pub fn random_u128() -> io::Result<u128> {
    let mut bytes = [0u8; 16];
    // SAFETY: no algorithm handle is needed with the system-preferred flag; `bytes` is live.
    let status = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status.is_err() {
        return Err(io::Error::other("no random numbers"));
    }
    Ok(u128::from_ne_bytes(bytes))
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
    fn SetDllDirectoryW(path: *const u16) -> i32;
}

/// Limits the DLL search to System32.
///
/// # Errors
/// The OS error of the call that failed.
pub fn harden_dll_search() -> io::Result<()> {
    const SEARCH_SYSTEM32: u32 = 0x0000_0800;
    // SAFETY: an integer argument only.
    if unsafe { SetDefaultDllDirectories(SEARCH_SYSTEM32) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let empty = [0u16];
    // SAFETY: a NUL-terminated string that outlives the call; empty removes the current folder.
    if unsafe { SetDllDirectoryW(empty.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
