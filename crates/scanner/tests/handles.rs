//! REQ-009: a whole normal scan leaves at most 64 more handles open than there were before it.
//! The first scan warms up the thread pool (which opens handles the first time); the second is
//! the one that is measured. This binary holds a single test so nothing else in the process
//! opens or closes handles while it counts.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::walk::{ScanConfig, ScanResult, scan};
use spacewise_testkit::process_handle_count;
use spacewise_testkit::tree::SyntheticTree;

/// Handles a scan may leave behind, for the pool and the allocator, never one per folder.
const ALLOWED_EXTRA: u32 = 64;

fn run(root: &std::path::Path) -> ScanResult {
    scan(
        root,
        &ScanConfig::default(),
        &CancelToken::new(),
        &NoProgress,
        &SystemClock::new(),
    )
    .expect("scan starts")
}

#[test]
fn a_full_scan_does_not_leak_handles() {
    let t = SyntheticTree::new().unwrap();
    for d in 0..300 {
        for f in 0..3 {
            t.file(&format!("scan/g{}/d{d}/sub/f{f}.bin", d % 10), &[1u8; 100])
                .unwrap();
        }
    }
    let root = t.path("scan");

    let warm = run(&root);
    assert!(warm.entries.len() > 1_000, "the tree was scanned");
    drop(warm);

    let before = process_handle_count().unwrap();
    let measured = run(&root);
    assert!(measured.entries.len() > 1_000, "the tree was scanned");
    drop(measured);
    let after = process_handle_count().unwrap();

    assert!(
        after <= before + ALLOWED_EXTRA,
        "handles before the scan: {before}, after: {after} (more than {ALLOWED_EXTRA} extra)"
    );
}
