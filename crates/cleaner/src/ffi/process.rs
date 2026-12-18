//! Process launch for allow-listed external tools (REQ-024, REQ-077).
//!
//! `CreateProcessW` is called directly (never through a shell or `cmd.exe`) with:
//! - an explicit application path and a command line built by the caller;
//! - `bInheritHandles = TRUE` limited by `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` to a null `stdin` and
//!   the two output pipes, so no other inheritable handle of the parent leaks into the child;
//! - `CREATE_NO_WINDOW`, `CREATE_UNICODE_ENVIRONMENT` and `CREATE_SUSPENDED` (the child only runs
//!   after it is inside a kill-on-close job object);
//! - a caller-built environment block and working directory (never the parent's).
//!
//! On timeout the whole job (the child and its descendants) is terminated.

#![cfg(windows)]

use std::ffi::{OsStr, c_void};
use std::fs::File;
use std::io::{self, Read};
use std::mem::{size_of, size_of_val, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation, WAIT_TIMEOUT,
};
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAndIoAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES,
    STARTUPINFOEXW, STARTUPINFOW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

use crate::live::{LiveSink, LiveText, LiveUpdate, Stream};

/// Result of one launch.
#[derive(Debug)]
pub struct RawOutcome {
    /// Exit code, or `None` when it could not be read.
    pub exit_code: Option<u32>,
    /// The time limit expired and the job was terminated.
    pub timed_out: bool,
    /// Captured `stdout` (at most `cap` bytes).
    pub stdout: Vec<u8>,
    /// Captured `stderr` (at most `cap` bytes).
    pub stderr: Vec<u8>,
    /// More than `cap` bytes were written to `stdout`.
    pub stdout_truncated: bool,
    /// More than `cap` bytes were written to `stderr`.
    pub stderr_truncated: bool,
    /// The job was ended early, before it exited by itself or timed out.
    pub stopped: Option<Stopped>,
}

/// Why a launch was ended early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The person stopped the cleanup.
    Cancelled,
    /// The tool said it waits for another program to release a lock, and it was still waiting
    /// after the grace time.
    InUse,
}

/// What the launch watches while the child runs.
pub struct Watch<'a> {
    /// Set when the person stops the cleanup: the job is ended at once.
    pub cancel: Option<&'a AtomicBool>,
    /// Lowercase text a tool prints when it waits for a lock another program holds.
    pub lock_markers: &'static [&'static str],
    /// How long a tool may wait on a lock before the job is ended.
    pub lock_grace: Duration,
    /// The longest a launch may last, even if it is working all the time.
    pub max_time: Duration,
    /// Hears what the tool prints while it runs.
    pub live: Option<&'a LiveSink<'a>>,
}

/// How often the wait looks at the cancel flag and the lock markers.
const POLL: Duration = Duration::from_millis(200);
/// Bytes kept from the end of the last chunk, so a marker split across two reads is found.
const MARKER_TAIL: usize = 256;

/// Owns a Win32 handle and closes it on drop.
struct Handle(HANDLE);

impl Handle {
    fn is_valid(&self) -> bool {
        !self.0.is_invalid() && !self.0.0.is_null()
    }

    /// Gives the handle to std as a `File`; the guard no longer closes it.
    fn into_file(mut self) -> File {
        let raw = std::mem::replace(&mut self.0, HANDLE(null_mut()));
        // SAFETY: `raw` is a valid handle we own; ownership moves to the `OwnedHandle` and
        // `self.0` was reset so `Drop` does not close it twice.
        let owned = unsafe { OwnedHandle::from_raw_handle(raw.0) };
        File::from(owned)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if self.is_valid() {
            // SAFETY: the handle is valid and owned by this guard; it is closed exactly once.
            // A failed close cannot be recovered here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Frees a process attribute list on drop.
struct AttrList {
    _storage: Vec<u64>,
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
}

impl Drop for AttrList {
    fn drop(&mut self) {
        // SAFETY: `list` was initialised by `InitializeProcThreadAttributeList` over `_storage`,
        // which is still alive at this point, and it is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.list) };
    }
}

fn os_err(e: &windows::core::Error) -> io::Error {
    io::Error::other(e.to_string())
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn inheritable() -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: true.into(),
    }
}

/// Pipe whose write end is inheritable and whose read end is not.
fn make_pipe() -> io::Result<(Handle, Handle)> {
    let sa = inheritable();
    let mut read = HANDLE::default();
    let mut write = HANDLE::default();
    // SAFETY: both out-pointers point to live locals and `sa` outlives the call.
    unsafe { CreatePipe(&mut read, &mut write, Some(&sa), 0) }.map_err(|e| os_err(&e))?;
    let (read, write) = (Handle(read), Handle(write));
    // SAFETY: `read` is the valid handle just created; clearing the inherit flag is always allowed.
    unsafe { SetHandleInformation(read.0, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) }
        .map_err(|e| os_err(&e))?;
    Ok((read, write))
}

/// Inheritable read-only handle to `NUL` for the child's `stdin`.
fn open_nul() -> io::Result<Handle> {
    let sa = inheritable();
    let name = wide(OsStr::new("NUL"));
    // SAFETY: `name` is a NUL-terminated wide string that outlives the call; `sa` is valid.
    let h = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            Some(&sa),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|e| os_err(&e))?;
    Ok(Handle(h))
}

/// Job object that kills every process in it when the last handle closes.
fn make_job() -> io::Result<Handle> {
    // SAFETY: no attributes and no name; the returned handle is owned by the guard.
    let job = Handle(unsafe { CreateJobObjectW(None, PCWSTR::null()) }.map_err(|e| os_err(&e))?);
    // SAFETY: an all-zero JOBOBJECT_EXTENDED_LIMIT_INFORMATION is a valid value (plain integers).
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: `info` is live, correctly typed for the class, and the length matches its size.
    unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast::<c_void>(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    }
    .map_err(|e| os_err(&e))?;
    Ok(job)
}

/// Attribute list restricting inheritance to `handles`.
fn handle_list(handles: &[HANDLE; 3]) -> io::Result<AttrList> {
    let mut size = 0usize;
    // SAFETY: the first call only queries the required size; it is expected to fail with
    // ERROR_INSUFFICIENT_BUFFER, so its result is ignored.
    let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
    if size == 0 {
        return Err(io::Error::other("attribute list size query returned 0"));
    }
    let mut storage = vec![0u64; size.div_ceil(8)];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast::<c_void>());
    // SAFETY: `storage` is at least `size` bytes, 8-aligned, and lives as long as the `AttrList`.
    unsafe { InitializeProcThreadAttributeList(Some(list), 1, None, &mut size) }
        .map_err(|e| os_err(&e))?;
    let attr = AttrList {
        _storage: storage,
        list,
    };
    // SAFETY: `list` is initialised; `handles` is a live array of valid inheritable handles and
    // the caller keeps it alive until `CreateProcessW` returns (Windows reads it by pointer).
    unsafe {
        UpdateProcThreadAttribute(
            attr.list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(handles.as_ptr().cast::<c_void>()),
            size_of_val(handles),
            None,
            None,
        )
    }
    .map_err(|e| os_err(&e))?;
    Ok(attr)
}

/// Lowercase ASCII copy of `bytes` holds one of `markers`.
fn has_marker(bytes: &[u8], markers: &[&str]) -> bool {
    let lower = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    markers.iter().any(|m| lower.contains(m))
}

fn read_capped(
    mut file: File,
    cap: usize,
    markers: &'static [&'static str],
    saw_marker: &AtomicBool,
    live: Option<(&Mutex<LiveText>, Stream)>,
) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut truncated = false;
    let mut buf = [0u8; 8192];
    let mut tail: Vec<u8> = Vec::new();
    // Keeps draining past `cap` so the child never blocks on a full pipe.
    while let Ok(n) = file.read(&mut buf) {
        if n == 0 {
            break;
        }
        if let Some((text, stream)) = live {
            lock(text).push(stream, &buf[..n]);
        }
        if !markers.is_empty() {
            tail.extend_from_slice(&buf[..n]);
            if has_marker(&tail, markers) {
                saw_marker.store(true, Ordering::SeqCst);
                // Seen once: the same words must not count again with the next output.
                tail.clear();
            } else {
                // New output with no wait in it: the tool got the lock and is working.
                saw_marker.store(false, Ordering::SeqCst);
                let keep = tail.len().saturating_sub(MARKER_TAIL);
                tail.drain(..keep);
            }
        }
        let room = cap.saturating_sub(out.len());
        if room >= n {
            out.extend_from_slice(&buf[..n]);
        } else {
            out.extend_from_slice(&buf[..room]);
            truncated = true;
        }
    }
    (out, truncated)
}

fn lock(text: &Mutex<LiveText>) -> MutexGuard<'_, LiveText> {
    text.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the whole job has done so far: CPU time (100 ns units) and file operations. A tool that
/// waits for a lock does neither; one that cleans does both. `None` when it cannot be read.
fn job_activity(job: &Handle) -> Option<(i64, u64)> {
    let mut info = JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION::default();
    // SAFETY: valid job handle; `info` is writable and its size is passed.
    unsafe {
        QueryInformationJobObject(
            Some(job.0),
            JobObjectBasicAndIoAccountingInformation,
            std::ptr::from_mut(&mut info).cast(),
            u32::try_from(size_of_val(&info)).ok()?,
            None,
        )
    }
    .ok()?;
    let io = info.IoInfo;
    Some((
        info.BasicInfo.TotalUserTime + info.BasicInfo.TotalKernelTime,
        io.ReadOperationCount + io.WriteOperationCount + io.OtherOperationCount,
    ))
}

/// Past this much CPU (100 ns units) or this many file operations in one poll, a tool that said
/// it waits is working: it got the lock (uv prunes a big cache without printing anything).
const WORKING_CPU: i64 = 200_000;
const WORKING_OPS: u64 = 50;
/// A silent tool is told to the observer this often, so the screen can say what it has freed.
const LIVE_EVERY: Duration = Duration::from_secs(1);

/// Launches `exe` with `command_line`, `env_block` and `cwd`, captures its output and waits up
/// to `timeout` without any activity (CPU or file operations) or `watch.max_time` in all, ending
/// the job early as `watch` says. The environment block must be UTF-16,
/// `NUL`-separated and double-`NUL` ended.
///
/// # Errors
/// Any Win32 failure while preparing or starting the process.
pub fn spawn_capture(
    exe: &Path,
    command_line: &str,
    env_block: &[u16],
    cwd: &Path,
    timeout: Duration,
    cap: usize,
    watch: &Watch<'_>,
) -> io::Result<RawOutcome> {
    let nul = open_nul()?;
    let (out_r, out_w) = make_pipe()?;
    let (err_r, err_w) = make_pipe()?;
    let job = make_job()?;

    let handles = [nul.0, out_w.0, err_w.0];
    let attrs = handle_list(&handles)?;

    // SAFETY: an all-zero STARTUPINFOEXW is a valid initial value (integers and null pointers).
    let mut si: STARTUPINFOEXW = unsafe { zeroed() };
    si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = nul.0;
    si.StartupInfo.hStdOutput = out_w.0;
    si.StartupInfo.hStdError = err_w.0;
    si.lpAttributeList = attrs.list;

    let exe_w = wide(exe.as_os_str());
    let mut cmd_w = wide(OsStr::new(command_line));
    let cwd_w = wide(cwd.as_os_str());
    // SAFETY: an all-zero PROCESS_INFORMATION is valid; it is filled by CreateProcessW.
    let mut pi: PROCESS_INFORMATION = unsafe { zeroed() };

    // SAFETY: every pointer refers to a live, NUL-terminated buffer that outlives the call
    // (`exe_w`, `cmd_w` (writable, as the API requires), `cwd_w`, `env_block` double-NUL ended by
    // contract); `si` really is a STARTUPINFOEXW (EXTENDED_STARTUPINFO_PRESENT) whose attribute
    // list is initialised; `pi` is a valid out-parameter.
    unsafe {
        CreateProcessW(
            PCWSTR(exe_w.as_ptr()),
            Some(PWSTR(cmd_w.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT
                | CREATE_SUSPENDED
                | EXTENDED_STARTUPINFO_PRESENT,
            Some(env_block.as_ptr().cast::<c_void>()),
            PCWSTR(cwd_w.as_ptr()),
            (&raw const si.StartupInfo).cast::<STARTUPINFOW>(),
            &mut pi,
        )
    }
    .map_err(|e| os_err(&e))?;
    let process = Handle(pi.hProcess);
    let thread_h = Handle(pi.hThread);
    drop(attrs);

    // The parent no longer needs the child's ends; closing them lets the readers see EOF.
    drop((nul, out_w, err_w));

    // SAFETY: both handles are valid; the child is still suspended, so it cannot spawn anything
    // outside the job before the assignment.
    let assigned = unsafe { AssignProcessToJobObject(job.0, process.0) };
    if let Err(e) = assigned {
        // SAFETY: valid process handle; the child never ran.
        let _ = unsafe { TerminateProcess(process.0, 1) };
        return Err(os_err(&e));
    }
    // SAFETY: valid handle of the suspended primary thread.
    if unsafe { ResumeThread(thread_h.0) } == u32::MAX {
        // SAFETY: valid process handle.
        let _ = unsafe { TerminateProcess(process.0, 1) };
        return Err(io::Error::other("ResumeThread failed"));
    }
    drop(thread_h);

    // One flag per stream: output on one stream does not clear a wait said on the other.
    let out_waits = Arc::new(AtomicBool::new(false));
    let err_waits = Arc::new(AtomicBool::new(false));
    let markers = watch.lock_markers;
    let text = watch
        .live
        .map(|_| Arc::new(Mutex::new(LiveText::default())));
    let tell = |lines: &[String]| {
        if let Some(live) = watch.live {
            live(&LiveUpdate { lines });
        }
    };
    let out_t = thread::spawn({
        let f = out_r.into_file();
        let saw = Arc::clone(&out_waits);
        let text = text.clone();
        move || {
            let live = text.as_deref().map(|t| (t, Stream::Out));
            read_capped(f, cap, markers, &saw, live)
        }
    });
    let err_t = thread::spawn({
        let f = err_r.into_file();
        let saw = Arc::clone(&err_waits);
        let text = text.clone();
        move || {
            let live = text.as_deref().map(|t| (t, Stream::Err));
            read_capped(f, cap, markers, &saw, live)
        }
    });

    let started = Instant::now();
    tell(&[]);
    let mut told = started;
    let mut last_work = started;
    let mut last_seen: Option<(i64, u64)> = None;
    let mut waiting_since: Option<Instant> = None;
    let mut last_activity: Option<(i64, u64)> = None;
    let mut stopped = None;
    let mut timed_out = false;
    loop {
        let slice = u32::try_from(POLL.as_millis()).unwrap_or(200);
        // SAFETY: valid process handle.
        if unsafe { WaitForSingleObject(process.0, slice) } != WAIT_TIMEOUT {
            break;
        }
        if watch.cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            stopped = Some(Stopped::Cancelled);
            break;
        }
        if let Some(text) = &text {
            let mut text = lock(text);
            let lines = text
                .take_fresh()
                .or_else(|| (told.elapsed() >= LIVE_EVERY).then(|| text.lines()));
            // The reader of the pipe must not wait for the observer.
            drop(text);
            if let Some(lines) = lines {
                tell(&lines);
                told = Instant::now();
            }
        }
        let now = job_activity(&job);
        if let Some((cpu, ops)) = now {
            let moved = last_seen.is_none_or(|(cpu_then, ops_then)| {
                cpu - cpu_then >= WORKING_CPU || ops != ops_then
            });
            if moved {
                last_work = Instant::now();
                last_seen = now;
            }
        }
        if out_waits.load(Ordering::SeqCst) || err_waits.load(Ordering::SeqCst) {
            // Busy since the last poll: it got the lock and works in silence.
            let working = match (last_activity, now) {
                (Some((cpu, ops)), Some((cpu_now, ops_now))) => {
                    cpu_now - cpu >= WORKING_CPU || ops_now.saturating_sub(ops) >= WORKING_OPS
                }
                _ => false,
            };
            last_activity = now;
            if working {
                waiting_since = None;
            }
            let since = *waiting_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= watch.lock_grace {
                stopped = Some(Stopped::InUse);
                break;
            }
        } else {
            // It said something else since: the grace starts again at the next wait.
            waiting_since = None;
            last_activity = None;
        }
        if last_work.elapsed() >= timeout || started.elapsed() >= watch.max_time {
            timed_out = true;
            break;
        }
    }
    if timed_out || stopped.is_some() {
        // SAFETY: valid job handle; kills the child and all its descendants.
        let _ = unsafe { TerminateJobObject(job.0, 1) };
        // SAFETY: valid process handle; bounded wait for the kill to land.
        let _ = unsafe { WaitForSingleObject(process.0, 5000) };
    }
    let mut code = 0u32;
    // SAFETY: valid process handle and a live out-pointer.
    let exit_code = unsafe { GetExitCodeProcess(process.0, &mut code) }
        .ok()
        .map(|()| code);

    // Closing the job kills leftover descendants that would keep the pipes open.
    drop(job);
    drop(process);
    let (stdout, stdout_truncated) = out_t.join().unwrap_or_default();
    let (stderr, stderr_truncated) = err_t.join().unwrap_or_default();
    // What it printed right before it ended.
    if let Some(lines) = text.and_then(|t| lock(&t).take_fresh()) {
        tell(&lines);
    }
    Ok(RawOutcome {
        exit_code,
        timed_out,
        stdout,
        stderr,
        stdout_truncated,
        stderr_truncated,
        stopped,
    })
}
