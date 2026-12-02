//! T9: `spacewise-cli bench` on a synthetic tree (never on a real drive).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::process::{Command, Output};

use serde_json::Value;
use spacewise_testkit::tree::SyntheticTree;

fn bench(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spacewise-cli"))
        .arg("bench")
        .args(args)
        .output()
        .expect("binary runs")
}

fn sample_tree() -> SyntheticTree {
    let t = SyntheticTree::new().unwrap();
    t.file(r"scan\a\f1.bin", &[1u8; 1000]).unwrap();
    t.file(r"scan\a\b\f2.bin", &[2u8; 2000]).unwrap();
    t.file(r"scan\f3.bin", &[3u8; 500]).unwrap();
    t.dir(r"scan\empty").unwrap();
    t
}

fn report(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("stdout is one JSON document")
}

#[test]
fn reports_all_fields_and_exact_totals() {
    let t = sample_tree();
    let root = t.path("scan");
    let v = report(&bench(&[root.to_str().unwrap()]));

    // root + a + b + empty + 3 files
    assert_eq!(v["entries"], 7);
    assert_eq!(v["directories"], 4);
    assert_eq!(v["logical_bytes"], 3500);
    assert!(v["on_disk_bytes"].as_u64().unwrap() >= 3500);
    assert_eq!(v["access_denied"], 0);
    assert_eq!(v["cancelled"], false);
    for key in ["scan_ms", "tree_ms", "view_ms", "total_ms"] {
        assert!(v[key].as_f64().unwrap() >= 0.0, "{key}");
    }
    assert!(v["total_ms"].as_f64().unwrap() >= v["scan_ms"].as_f64().unwrap());
    assert!(v["peak_working_set_bytes"].as_u64().unwrap() > 0);
    assert!(v["tree_memory_bytes"].as_u64().unwrap() > 0);
    // Present as a key; null or a non-negative number.
    assert!(v.get("first_progress_ms").is_some());
    assert!(v["first_progress_ms"].is_null() || v["first_progress_ms"].as_f64().unwrap() >= 0.0);
    assert_eq!(v["buffer_kb"], 64);
    assert!(matches!(
        v["strategy"].as_str(),
        Some("parallel" | "sequential")
    ));
}

#[test]
fn plan_b_options_are_applied_and_totals_do_not_change() {
    let t = sample_tree();
    let root = t.path("scan");
    let v = report(&bench(&[
        root.to_str().unwrap(),
        "--threads",
        "3",
        "--buffer-kb",
        "256",
        "--strategy",
        "parallel",
    ]));
    assert_eq!(v["threads"], 3);
    assert_eq!(v["buffer_kb"], 256);
    assert_eq!(v["strategy"], "parallel");
    assert_eq!(v["entries"], 7);
    assert_eq!(v["logical_bytes"], 3500);
}

#[test]
fn bench_is_read_only() {
    let t = sample_tree();
    let root = t.path("scan");
    let before: Vec<_> = walk(&root);
    report(&bench(&[root.to_str().unwrap()]));
    assert_eq!(before, walk(&root));
}

fn walk(dir: &std::path::Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let md = e.metadata().unwrap();
            out.push((e.path().display().to_string(), md.len()));
            if md.is_dir() {
                stack.push(e.path());
            }
        }
    }
    out.sort();
    out
}

#[test]
fn missing_target_and_zero_options_fail_without_stdout() {
    let missing = bench(&[r"Z:\definitely\not\here\spacewise"]);
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());

    let t = sample_tree();
    let root = t.path("scan");
    let zero = bench(&[root.to_str().unwrap(), "--threads", "0"]);
    assert!(!zero.status.success());
    assert!(zero.stdout.is_empty());
}
