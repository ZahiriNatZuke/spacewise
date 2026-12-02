//! T18: usage errors of `clean` (REQ-066) and `wait-idle` on an idle machine (REQ-072), through
//! the real binary. Nothing here scans a drive, cleans or touches the Task Scheduler.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::process::Command;

use spacewise_testkit::tree::SyntheticTree;

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_spacewise-cli"))
        .args(args)
        .output()
        .expect("binary runs")
}

/// REQ-066: `clean` with a path (or anything that is not a plan id) is a usage error: exit 2,
/// nothing on stdout, and the folder it names is untouched.
#[test]
fn clean_with_a_path_exits_two_and_touches_nothing() {
    let t = SyntheticTree::new().unwrap();
    let victim = t.file(r"CrashDumps\a.dmp", b"x").unwrap();
    for arg in [
        r"C:\algo",
        victim.to_str().unwrap(),
        t.root().to_str().unwrap(),
        "*",
    ] {
        let out = cli(&["clean", arg]);
        assert_eq!(out.status.code(), Some(2), "`{arg}`");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("never a path"), "{err}");
    }
    assert!(victim.exists());
}

/// REQ-066: `clean` with nothing, or with both a plan id and `--task`, is also exit 2 (clap).
#[test]
fn clean_without_arguments_or_with_both_exits_two() {
    assert_eq!(cli(&["clean"]).status.code(), Some(2));
    let id = "a".repeat(32);
    assert_eq!(cli(&["clean", &id, "--task", "t"]).status.code(), Some(2));
}

/// REQ-072: `wait-idle` with nothing running is free: code 0, and it does not hold `cli-running`
/// (a second probe right after still finds it free).
#[test]
fn wait_idle_on_an_idle_machine_returns_zero() {
    for _ in 0..2 {
        let out = cli(&["wait-idle", "--timeout", "1"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("free"));
    }
}
