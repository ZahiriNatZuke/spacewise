//! `cli-running` and `wait-idle` (REQ-072).
//!
//! Every run except `wait-idle` keeps a named object `Local\Spacewise-<SID>-cli-running` open for
//! its whole life ([`RunningMarker`]); the kernel closes the handle when the process ends, also
//! if it dies. `wait-idle` only checks whether the object still exists (it never creates it), so
//! the installer can wait for a running `spacewise-cli` and, after the deadline, end only the
//! processes whose image is exactly this installed `spacewise-cli.exe`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::Args;
use spacewise_cleaner::lock::CleanupLock;

use crate::ffi;

/// `wait-idle`: nothing was running (or it finished by itself).
pub const EXIT_FREE: u8 = 0;
/// `wait-idle`: the deadline passed and the processes were ended.
pub const EXIT_KILLED: u8 = 3;
/// `wait-idle`: the deadline passed and it could not be released.
pub const EXIT_STUCK: u8 = 4;

/// Name of the `cli-running` object for the user with SID `sid`.
#[must_use]
pub fn running_name(sid: &str) -> String {
    format!(r"Local\Spacewise-{sid}-cli-running")
}

/// Keeps `cli-running` open while it lives. Not owned by anyone, so any number of runs can hold it.
#[derive(Debug)]
pub struct RunningMarker {
    _object: CleanupLock,
}

impl RunningMarker {
    /// Creates (or opens) the named object `name` and keeps it.
    ///
    /// # Errors
    /// The object could not be created.
    pub fn hold(name: &str) -> Result<Self, String> {
        CleanupLock::with_name(name)
            .map(|object| Self { _object: object })
            .map_err(|e| format!("cannot take cli-running: {e}"))
    }

    /// The marker of the current user.
    ///
    /// # Errors
    /// The SID or the object could not be obtained.
    pub fn for_current_user() -> Result<Self, String> {
        let sid = spacewise_cleaner::ffi::mutex::current_user_sid()
            .map_err(|e| format!("cannot read the user SID: {e}"))?;
        Self::hold(&running_name(&sid))
    }
}

/// Arguments of `wait-idle`.
#[derive(Debug, Args)]
pub struct WaitIdleArgs {
    /// Seconds to wait for running instances to finish.
    #[arg(long, default_value_t = 60)]
    pub timeout: u64,
    /// When the deadline passes, end the processes of this very executable.
    #[arg(long)]
    pub kill_on_timeout: bool,
}

/// Whether a `spacewise-cli` run holds `cli-running`.
pub trait RunningProbe {
    /// Some run is alive.
    fn busy(&self) -> bool;
}

/// A process as the system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    /// Process id.
    pub pid: u32,
    /// Full image path, when readable.
    pub image: Option<PathBuf>,
}

/// The system's process table and its termination.
pub trait Processes {
    /// All the processes.
    fn list(&self) -> Vec<ProcessInfo>;
    /// Ends the process `pid` only if its image, checked on the very handle used to end it, is
    /// `own_exe` (H8: a reused PID must not end a stranger); `true` when it did.
    fn terminate_if_image(&self, pid: u32, own_exe: &Path) -> bool;
}

/// Time source, so the tests do not wait.
pub trait Clock {
    /// Monotonic now.
    fn now(&self) -> Instant;
    /// Waits.
    fn sleep(&self, d: Duration);
}

/// Real clock.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// Probe of the real `cli-running` object.
#[derive(Debug)]
pub struct SystemProbe {
    name: String,
}

impl SystemProbe {
    /// The probe for the current user.
    ///
    /// # Errors
    /// The user SID could not be read.
    pub fn for_current_user() -> Result<Self, String> {
        let sid = spacewise_cleaner::ffi::mutex::current_user_sid()
            .map_err(|e| format!("cannot read the user SID: {e}"))?;
        Ok(Self {
            name: running_name(&sid),
        })
    }

    /// A probe of an explicit name (tests).
    #[cfg(test)]
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

impl RunningProbe for SystemProbe {
    fn busy(&self) -> bool {
        ffi::named_mutex_exists(&self.name)
    }
}

/// The real process table.
#[derive(Debug, Clone, Copy)]
pub struct SystemProcesses;

impl Processes for SystemProcesses {
    fn list(&self) -> Vec<ProcessInfo> {
        ffi::list_process_ids()
            .into_iter()
            .map(|pid| ProcessInfo {
                pid,
                image: ffi::process_image(pid),
            })
            .collect()
    }
    fn terminate_if_image(&self, pid: u32, own_exe: &Path) -> bool {
        ffi::terminate_if_image(pid, |image| same_image(image, own_exe))
    }
}

fn same_image(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Pids to end: the processes whose image is exactly `own_exe` (never by name, never `self_pid`).
#[must_use]
pub fn select_victims(processes: &[ProcessInfo], own_exe: &Path, self_pid: u32) -> Vec<u32> {
    processes
        .iter()
        .filter(|p| p.pid != self_pid)
        .filter(|p| {
            p.image
                .as_deref()
                .is_some_and(|img| same_image(img, own_exe))
        })
        .map(|p| p.pid)
        .collect()
}

const POLL: Duration = Duration::from_millis(250);
const AFTER_KILL: Duration = Duration::from_secs(5);

/// Waits until `cli-running` is free. Returns [`EXIT_FREE`], [`EXIT_KILLED`] or [`EXIT_STUCK`]
/// and writes what it did to `out`.
pub fn wait_idle(
    probe: &dyn RunningProbe,
    processes: &dyn Processes,
    clock: &dyn Clock,
    own_exe: &Path,
    args: &WaitIdleArgs,
    out: &mut dyn Write,
) -> u8 {
    let deadline = clock.now() + Duration::from_secs(args.timeout);
    while probe.busy() {
        if clock.now() >= deadline {
            return after_deadline(probe, processes, clock, own_exe, args, out);
        }
        clock.sleep(POLL);
    }
    let _ = writeln!(out, "free");
    EXIT_FREE
}

fn after_deadline(
    probe: &dyn RunningProbe,
    processes: &dyn Processes,
    clock: &dyn Clock,
    own_exe: &Path,
    args: &WaitIdleArgs,
    out: &mut dyn Write,
) -> u8 {
    if !args.kill_on_timeout {
        let _ = writeln!(out, "not released after {} s", args.timeout);
        return EXIT_STUCK;
    }
    let victims = select_victims(&processes.list(), own_exe, std::process::id());
    let ended: Vec<u32> = victims
        .iter()
        .copied()
        .filter(|pid| processes.terminate_if_image(*pid, own_exe))
        .collect();
    let _ = writeln!(
        out,
        "deadline passed: ended {} of {} process(es) {:?}",
        ended.len(),
        victims.len(),
        ended
    );
    let until = clock.now() + AFTER_KILL;
    while probe.busy() {
        if clock.now() >= until {
            let _ = writeln!(out, "could not release cli-running");
            return EXIT_STUCK;
        }
        clock.sleep(POLL);
    }
    EXIT_KILLED
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::cell::{Cell, RefCell};

    use super::*;

    /// A clock that moves only when `sleep` is called.
    struct FakeClock {
        base: Instant,
        elapsed: Cell<Duration>,
    }

    impl FakeClock {
        fn new() -> Self {
            Self {
                base: Instant::now(),
                elapsed: Cell::new(Duration::ZERO),
            }
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            self.base + self.elapsed.get()
        }
        fn sleep(&self, d: Duration) {
            self.elapsed.set(self.elapsed.get() + d);
        }
    }

    /// Busy until the fake clock reaches `free_at` or the "kill" happened.
    struct FakeProbe<'a> {
        clock: &'a FakeClock,
        free_at: Option<Duration>,
        killed: &'a Cell<bool>,
        frees_on_kill: bool,
    }

    impl RunningProbe for FakeProbe<'_> {
        fn busy(&self) -> bool {
            if self.killed.get() && self.frees_on_kill {
                return false;
            }
            self.free_at.is_none_or(|t| self.clock.elapsed.get() < t)
        }
    }

    struct FakeProcesses<'a> {
        list: Vec<ProcessInfo>,
        /// Pids that now belong to another image than the listed one.
        reused: Vec<u32>,
        ended: RefCell<Vec<u32>>,
        killed: &'a Cell<bool>,
    }

    impl Processes for FakeProcesses<'_> {
        fn list(&self) -> Vec<ProcessInfo> {
            self.list.clone()
        }
        fn terminate_if_image(&self, pid: u32, own_exe: &Path) -> bool {
            // The image seen on the handle at ending time: the listed one unless the PID was reused.
            let now = if self.reused.contains(&pid) {
                None
            } else {
                self.list
                    .iter()
                    .find(|p| p.pid == pid)
                    .and_then(|p| p.image.clone())
            };
            if !now.is_some_and(|img| same_image(&img, own_exe)) {
                return false;
            }
            self.ended.borrow_mut().push(pid);
            self.killed.set(true);
            true
        }
    }

    fn proc(pid: u32, image: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            image: Some(PathBuf::from(image)),
        }
    }

    const OWN: &str = r"C:\Users\usuario\AppData\Local\Spacewise\spacewise-cli.exe";

    fn args(timeout: u64, kill: bool) -> WaitIdleArgs {
        WaitIdleArgs {
            timeout,
            kill_on_timeout: kill,
        }
    }

    /// REQ-072: it frees before the deadline: code 0 and nobody is ended.
    #[test]
    fn freed_before_the_deadline_returns_zero_without_ending_anything() {
        let clock = FakeClock::new();
        let killed = Cell::new(false);
        let probe = FakeProbe {
            clock: &clock,
            free_at: Some(Duration::from_secs(10)),
            killed: &killed,
            frees_on_kill: false,
        };
        let procs = FakeProcesses {
            list: vec![proc(10, OWN)],
            reused: Vec::new(),
            ended: RefCell::default(),
            killed: &killed,
        };
        let mut out = Vec::new();
        let code = wait_idle(
            &probe,
            &procs,
            &clock,
            Path::new(OWN),
            &args(60, true),
            &mut out,
        );
        assert_eq!(code, EXIT_FREE);
        assert!(procs.ended.borrow().is_empty());
    }

    /// REQ-072: deadline passed with `--kill-on-timeout`: ends only the exact image, code 3.
    #[test]
    fn deadline_with_kill_ends_only_the_exact_image_and_returns_three() {
        let clock = FakeClock::new();
        let killed = Cell::new(false);
        let probe = FakeProbe {
            clock: &clock,
            free_at: None,
            killed: &killed,
            frees_on_kill: true,
        };
        let procs = FakeProcesses {
            list: vec![
                proc(10, OWN),
                // Same file name, another folder: never ended.
                proc(11, r"C:\Temp\spacewise-cli.exe"),
                // Same folder, another name.
                proc(
                    12,
                    r"C:\Users\usuario\AppData\Local\Spacewise\spacewise.exe",
                ),
                // Case and slashes do not matter for the same file.
                proc(13, &OWN.to_uppercase().replace('\\', "/")),
                ProcessInfo {
                    pid: 14,
                    image: None,
                },
            ],
            reused: Vec::new(),
            ended: RefCell::default(),
            killed: &killed,
        };
        let mut out = Vec::new();
        let code = wait_idle(
            &probe,
            &procs,
            &clock,
            Path::new(OWN),
            &args(60, true),
            &mut out,
        );
        assert_eq!(code, EXIT_KILLED);
        assert_eq!(*procs.ended.borrow(), vec![10, 13]);
    }

    /// REQ-072 / H8: a PID reused between listing and ending (its image no longer matches on the
    /// handle) is not ended; the other one is.
    #[test]
    fn a_reused_pid_whose_image_no_longer_matches_is_not_ended() {
        let clock = FakeClock::new();
        let killed = Cell::new(false);
        let probe = FakeProbe {
            clock: &clock,
            free_at: None,
            killed: &killed,
            frees_on_kill: true,
        };
        let procs = FakeProcesses {
            list: vec![proc(10, OWN), proc(11, OWN)],
            reused: vec![10],
            ended: RefCell::default(),
            killed: &killed,
        };
        let mut out = Vec::new();
        let _ = wait_idle(
            &probe,
            &procs,
            &clock,
            Path::new(OWN),
            &args(60, true),
            &mut out,
        );
        assert_eq!(*procs.ended.borrow(), vec![11]);
    }

    /// REQ-072: it never ends itself, even if its own image matches.
    #[test]
    fn it_never_ends_its_own_process() {
        let me = std::process::id();
        let list = [proc(me, OWN), proc(me + 1, OWN)];
        assert_eq!(select_victims(&list, Path::new(OWN), me), vec![me + 1]);
    }

    /// REQ-072: without `--kill-on-timeout`, or when the kill does not free it: code 4.
    #[test]
    fn not_released_returns_four() {
        let clock = FakeClock::new();
        let killed = Cell::new(false);
        let probe = FakeProbe {
            clock: &clock,
            free_at: None,
            killed: &killed,
            frees_on_kill: false,
        };
        let procs = FakeProcesses {
            list: vec![proc(10, OWN)],
            reused: Vec::new(),
            ended: RefCell::default(),
            killed: &killed,
        };
        let mut out = Vec::new();
        assert_eq!(
            wait_idle(
                &probe,
                &procs,
                &clock,
                Path::new(OWN),
                &args(5, false),
                &mut out
            ),
            EXIT_STUCK
        );
        assert!(procs.ended.borrow().is_empty());
        assert_eq!(
            wait_idle(
                &probe,
                &procs,
                &clock,
                Path::new(OWN),
                &args(5, true),
                &mut out
            ),
            EXIT_STUCK
        );
        assert_eq!(*procs.ended.borrow(), vec![10]);
    }

    /// REQ-072: with the real named object, a held marker is seen and a dropped one is not; the
    /// probe itself never creates it.
    #[test]
    fn a_held_marker_is_seen_and_released_on_drop() {
        let name = format!(
            r"Local\Spacewise-test-cli-running-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let probe = SystemProbe::named(&name);
        assert!(!probe.busy());
        assert!(!probe.busy(), "probing must not create the object");
        let first = RunningMarker::hold(&name).unwrap();
        let second = RunningMarker::hold(&name).unwrap();
        assert!(probe.busy());
        drop(first);
        assert!(probe.busy(), "still held by the second run");
        drop(second);
        assert!(!probe.busy());
    }
}
