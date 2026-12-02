//! T18 (early part): `scan` on a synthetic tree, and stdout reaching a pipe from the
//! `windows`-subsystem binary. `tasks remove-all` is covered with a fake in `src/tasks.rs`
//! (never against the real Task Scheduler).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::process::Command;

use serde_json::Value;
use spacewise_testkit::tree::SyntheticTree;

/// REQ-066: `scan` runs the real engine and prints totals and the largest children as JSON,
/// through a pipe, even though the binary has the `windows` subsystem (REQ-067).
#[test]
fn scan_reports_totals_and_top_children_on_piped_stdout() {
    let t = SyntheticTree::new().unwrap();
    t.file(r"scan\a\f1.bin", &[1u8; 1000]).unwrap();
    t.file(r"scan\a\b\f2.bin", &[2u8; 2000]).unwrap();
    t.file(r"scan\f3.bin", &[3u8; 500]).unwrap();
    t.dir(r"scan\empty").unwrap();
    let root = t.path("scan");

    let out = Command::new(env!("CARGO_BIN_EXE_spacewise-cli"))
        .args(["scan", root.to_str().unwrap(), "--top", "2"])
        .output()
        .expect("binary runs");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is one JSON document");
    assert_eq!(v["entries"], 7);
    assert_eq!(v["directories"], 4);
    assert_eq!(v["logical_bytes"], 3500);
    assert_eq!(v["cancelled"], false);
    let top = v["top"].as_array().unwrap();
    assert_eq!(top.len(), 2);
    assert_eq!(top[0]["name"], "a");
    assert_eq!(top[0]["logical_bytes"], 3000);
}

#[test]
fn scan_of_a_missing_folder_fails_with_stderr() {
    let t = SyntheticTree::new().unwrap();
    let missing = t.path("nope");
    let out = Command::new(env!("CARGO_BIN_EXE_spacewise-cli"))
        .args(["scan", missing.to_str().unwrap()])
        .output()
        .expect("binary runs");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a readable folder"));
    assert!(out.stdout.is_empty());
}

/// REQ-067: the binary is a GUI-subsystem executable (no console window when a task runs it).
#[cfg(windows)]
#[test]
fn binary_has_the_windows_gui_subsystem() {
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_spacewise-cli")).unwrap();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    // Optional header starts at pe + 24; `Subsystem` is at offset 68 of it.
    let subsystem = u16::from_le_bytes(bytes[pe + 24 + 68..pe + 24 + 70].try_into().unwrap());
    assert_eq!(subsystem, 2, "IMAGE_SUBSYSTEM_WINDOWS_GUI");
}
