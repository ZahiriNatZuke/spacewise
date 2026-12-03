//! REQ-072 between real processes: a `spacewise-cli` that is running holds
//! `Local\Spacewise-<SID>-cli-running`, and another `spacewise-cli wait-idle` sees it.
//!
//! The "running" CLI is a `scan --top 400` of a synthetic folder in a `TempDir`: its report is far
//! bigger than a pipe buffer, so with stdout piped and not read it blocks writing it, alive and
//! holding the marker, until the test drains the pipe. Nothing outside the `TempDir` is touched.
//!
//! The tests share one machine-wide named object, so they run one at a time (`SERIAL`). The
//! `--kill-on-timeout` test runs a *copy* of the binary inside the sandbox: `wait-idle` ends only
//! processes whose image is exactly its own executable, so no other `spacewise-cli` is at risk.
#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use spacewise_testkit::sandbox::SandboxRoot;
use spacewise_testkit::tree::SyntheticTree;

static SERIAL: Mutex<()> = Mutex::new(());

const LIMIT: Duration = Duration::from_secs(60);

/// Kills the children it owns when dropped, also if the test fails.
struct Kids(Vec<Child>);

impl Kids {
    fn add(&mut self, child: Child) -> usize {
        self.0.push(child);
        self.0.len() - 1
    }
}

impl Drop for Kids {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Runs `exe` as the registered installation unless the test says otherwise (debug-only stand-in
/// for `InstallLocation`, REQ-079).
fn spawn(exe: &Path, args: &[&str]) -> Child {
    spawn_installed(exe, args)
}

/// Waits for `child` at most `limit`; `None` when it is still alive.
fn wait_limit(child: &mut Child, limit: Duration) -> Option<i32> {
    let end = Instant::now() + limit;
    loop {
        if let Some(st) = child.try_wait().expect("try_wait") {
            return st.code();
        }
        if Instant::now() >= end {
            return None;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Runs `exe wait-idle` args to completion (bounded) and returns code, stdout and elapsed time.
fn run_wait_idle(exe: &Path, args: &[&str]) -> (Option<i32>, String, Duration) {
    let mut all = vec!["wait-idle"];
    all.extend_from_slice(args);
    let start = Instant::now();
    let mut child = spawn(exe, &all);
    let code = wait_limit(&mut child, LIMIT);
    if code.is_none() {
        let _ = child.kill();
    }
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    let _ = child.wait();
    (code, out, start.elapsed())
}

/// A folder whose `scan` report is much larger than a pipe buffer.
fn big_tree() -> SyntheticTree {
    let t = SyntheticTree::new().unwrap();
    for i in 0..400 {
        t.file(&format!("{i:04}-{}.bin", "n".repeat(120)), b"x")
            .unwrap();
    }
    t
}

/// Starts a CLI that stays alive holding `cli-running` until its stdout is drained, and waits
/// until the marker really exists (a `wait-idle --timeout 0` answers 4).
fn start_holder(exe: &Path, tree: &SyntheticTree, kids: &mut Kids) -> usize {
    let target = tree.root().to_str().unwrap().to_owned();
    let idx = kids.add(spawn(exe, &["scan", &target, "--top", "400"]));
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let (code, _, _) = run_wait_idle(exe, &["--timeout", "0"]);
        if code == Some(4) {
            return idx;
        }
        assert!(
            Instant::now() < end,
            "the holder never took cli-running (last wait-idle code {code:?})"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_spacewise-cli"))
}

/// REQ-072: while a CLI runs, `wait-idle` waits and returns 4 at the deadline; once the CLI
/// finishes, a `wait-idle` that was already waiting returns 0 ("free").
#[test]
fn wait_idle_is_stuck_while_a_cli_runs_and_free_when_it_ends() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tree = big_tree();
    let mut kids = Kids(Vec::new());
    let exe = bin();
    let holder = start_holder(&exe, &tree, &mut kids);

    // Deadline passes with the holder alive: stuck, after having really waited.
    let (code, out, took) = run_wait_idle(&exe, &["--timeout", "2"]);
    assert_eq!(code, Some(4), "{out}");
    assert!(out.contains("not released after 2 s"), "{out}");
    assert!(
        took >= Duration::from_millis(1800),
        "returned too early: {took:?}"
    );
    assert!(
        kids.0[holder].try_wait().unwrap().is_none(),
        "without --kill-on-timeout the running CLI must stay alive"
    );

    // A waiting `wait-idle` gets "free" as soon as the holder ends.
    let mut waiter = spawn(&exe, &["wait-idle", "--timeout", "40"]);
    thread::sleep(Duration::from_millis(1000));
    assert!(
        waiter.try_wait().unwrap().is_none(),
        "it must still be waiting"
    );
    let mut sink = Vec::new();
    kids.0[holder]
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut sink)
        .unwrap();
    assert!(!sink.is_empty(), "the holder wrote its report");
    assert_eq!(wait_limit(&mut kids.0[holder], LIMIT), Some(0));
    let code = wait_limit(&mut waiter, LIMIT);
    let mut out = String::new();
    waiter
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    kids.add(waiter);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("free"), "{out}");

    // And nothing is left holding it.
    let (code, _, _) = run_wait_idle(&exe, &["--timeout", "0"]);
    assert_eq!(code, Some(0));
}

/// REQ-072: `--kill-on-timeout` ends the CLI whose image is exactly the running `wait-idle`
/// executable (a sandbox copy) and returns 3, and leaves any other process alone.
#[test]
fn kill_on_timeout_ends_only_the_cli_with_the_same_image() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let sandbox = SandboxRoot::new();
    let copy = sandbox.path().join("spacewise-cli.exe");
    std::fs::copy(bin(), &copy).expect("copy of the binary");
    assert!(sandbox.contains(&copy));

    let tree = big_tree();
    let mut kids = Kids(Vec::new());
    // A bystander with another image: it must survive.
    let ping = Path::new(&std::env::var("SystemRoot").unwrap())
        .join("System32")
        .join("ping.exe");
    let bystander = kids.add(
        Command::new(ping)
            .args(["-n", "60", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("ping"),
    );
    let holder = start_holder(&copy, &tree, &mut kids);

    let (code, out, _) = run_wait_idle(&copy, &["--timeout", "1", "--kill-on-timeout"]);
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("ended 1 of 1"), "{out}");

    assert!(
        wait_limit(&mut kids.0[holder], LIMIT).is_some(),
        "the holder was ended"
    );
    assert!(
        kids.0[bystander].try_wait().unwrap().is_none(),
        "a process with another image must not be touched"
    );
    let (code, _, _) = run_wait_idle(&copy, &["--timeout", "0"]);
    assert_eq!(code, Some(0));
}

/// Starts a CLI as the registered installation (debug-only stand-in for `InstallLocation`).
fn spawn_installed(exe: &Path, args: &[&str]) -> Child {
    Command::new(exe)
        .args(args)
        .env(
            spacewise_cleaner::data_dir::TEST_INSTALL_LOCATION_VAR,
            exe.parent().unwrap(),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn")
}

/// REQ-079: a portable CLI (not the registered installation) holds no `cli-running`, so a long
/// run of it does not make the installer's `wait-idle` wait: it answers 0 while the run is alive.
#[test]
fn a_running_portable_cli_does_not_block_wait_idle() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tree = big_tree();
    let mut kids = Kids(Vec::new());
    let exe = bin();
    let target = tree.root().to_str().unwrap().to_owned();
    // No debug stand-in variable: this copy is not the registered installation.
    let portable = Command::new(&exe)
        .args(["scan", &target, "--top", "400"])
        .env_remove(spacewise_cleaner::data_dir::TEST_INSTALL_LOCATION_VAR)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let idx = kids.add(portable);
    // Give it time to be well into its run (its report is bigger than a pipe, so it stays alive).
    thread::sleep(Duration::from_secs(2));
    assert!(
        kids.0[idx].try_wait().unwrap().is_none(),
        "the portable run must still be alive for the check to mean anything"
    );
    // The installer's wait-idle runs as the installed CLI; the portable run is invisible to it.
    let (code, out, _) = run_wait_idle(&exe, &["--timeout", "0"]);
    assert_eq!(code, Some(0), "{out}");
}
