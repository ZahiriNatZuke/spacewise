//! REQ-061: pathological trees end, and the cut subtree is marked.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{named, no_errors, parents_consistent, scan_default, scan_with};
use spacewise_scanner::entry::{EntryStatus, TruncateReason};
use spacewise_scanner::ffi::dir::{ERROR_FILENAME_EXCED_RANGE, open_dir};
use spacewise_scanner::walk::{DEFAULT_MAX_DEPTH, ScanConfig, ScanResult, to_extended};
use spacewise_testkit::tree::SyntheticTree;

fn truncated(r: &ScanResult, why: TruncateReason) -> usize {
    r.entries
        .iter()
        .filter(|e| e.status == EntryStatus::Truncated(why))
        .count()
}

#[test]
fn thousand_levels_stop_at_max_depth_and_mark_the_node() {
    let t = SyntheticTree::new().unwrap();
    let rel = format!("scan/{}", "a/".repeat(1000));
    t.dir(&rel).unwrap();
    t.file(&format!("{rel}bottom.txt"), b"x").unwrap();

    let r = scan_default(&t.path("scan"));

    assert!(no_errors(&r) && parents_consistent(&r));
    assert_eq!(named(&r, "a").len(), DEFAULT_MAX_DEPTH as usize + 1);
    assert_eq!(truncated(&r, TruncateReason::MaxDepth), 1);
    assert!(named(&r, "bottom.txt").is_empty());

    let shallow = scan_with(
        &t.path("scan"),
        &ScanConfig {
            max_depth: 10,
            ..ScanConfig::default()
        },
    );
    assert_eq!(named(&shallow, "a").len(), 11);
    assert_eq!(truncated(&shallow, TruncateReason::MaxDepth), 1);
}

#[test]
fn long_paths_are_walked_and_over_limit_paths_are_marked() {
    let t = SyntheticTree::new().unwrap();
    let deep = t.long_path_file(1200).unwrap();
    assert!(deep.as_os_str().len() > 1200);

    // Default limit: a path far beyond MAX_PATH (260) is walked to the end.
    let full = scan_default(t.root());
    assert!(no_errors(&full));
    assert_eq!(named(&full, "deep.txt").len(), 1);
    assert_eq!(truncated(&full, TruncateReason::PathTooLong), 0);

    // A lower limit stands in for 32 767, which cannot exist on disk.
    let cut = scan_with(
        t.root(),
        &ScanConfig {
            max_path_chars: 600,
            ..ScanConfig::default()
        },
    );
    assert!(named(&cut, "deep.txt").is_empty());
    assert_eq!(truncated(&cut, TruncateReason::PathTooLong), 1);
}

#[test]
fn path_beyond_32767_is_refused_and_marked_truncated() {
    let t = SyntheticTree::new().unwrap();
    let over = t.over_limit_path();
    assert_eq!(
        open_dir(&to_extended(&over)).unwrap_err(),
        ERROR_FILENAME_EXCED_RANGE
    );
    let r = scan_default(&over);
    assert_eq!(r.entries.len(), 1);
    assert_eq!(
        r.entries[0].status,
        EntryStatus::Truncated(TruncateReason::PathTooLong)
    );
}

#[test]
fn entry_budget_caps_the_result() {
    let t = SyntheticTree::new().unwrap();
    for i in 0..20 {
        t.file(&format!("scan/f{i}.txt"), b"1").unwrap();
    }
    let r = scan_with(
        &t.path("scan"),
        &ScanConfig {
            max_entries: 5,
            ..ScanConfig::default()
        },
    );
    assert_eq!(r.entries.len(), 5);
    assert_eq!(
        r.entries[0].status,
        EntryStatus::Truncated(TruncateReason::TooManyEntries)
    );
}
