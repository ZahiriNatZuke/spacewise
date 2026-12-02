//! Helpers shared by the `walk_*` integration tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::entry::{EntryStatus, RawEntry};
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::walk::{ScanConfig, ScanResult, scan};

pub fn scan_with(root: &Path, cfg: &ScanConfig) -> ScanResult {
    scan(
        root,
        cfg,
        &CancelToken::new(),
        &NoProgress,
        &SystemClock::new(),
    )
    .expect("scan starts")
}

pub fn scan_default(root: &Path) -> ScanResult {
    scan_with(root, &ScanConfig::default())
}

pub fn named<'a>(r: &'a ScanResult, name: &str) -> Vec<&'a RawEntry> {
    r.entries
        .iter()
        .skip(1)
        .filter(|e| r.name_os(e) == name)
        .collect()
}

pub fn one<'a>(r: &'a ScanResult, name: &str) -> &'a RawEntry {
    let v = named(r, name);
    assert_eq!(v.len(), 1, "expected one entry named {name}");
    v[0]
}

/// Sum of the logical sizes of every non-folder entry.
pub fn file_bytes(r: &ScanResult) -> u64 {
    r.entries
        .iter()
        .filter(|e| !e.is_dir())
        .map(|e| e.logical_size)
        .sum()
}

pub fn no_errors(r: &ScanResult) -> bool {
    r.entries
        .iter()
        .all(|e| !matches!(e.status, EntryStatus::Error(_)))
}

/// Every parent index points at an earlier folder entry.
pub fn parents_consistent(r: &ScanResult) -> bool {
    r.entries
        .iter()
        .enumerate()
        .skip(1)
        .all(|(i, e)| (e.parent as usize) < i && r.entries[e.parent as usize].is_dir())
}

/// A scan together with its computed sizes.
pub struct Scanned {
    pub scan: ScanResult,
    pub report: spacewise_scanner::sizing::SizeReport,
}

impl Scanned {
    /// Index of the only entry with this name.
    pub fn index_of(&self, name: &str) -> usize {
        let v: Vec<usize> = self
            .scan
            .entries
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, e)| self.scan.name_os(e) == name)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(v.len(), 1, "expected one entry named {name}");
        v[0]
    }
}

pub fn scanned(root: &Path) -> Scanned {
    let scan = scan_default(root);
    let report = spacewise_scanner::sizing::compute(&scan);
    Scanned { scan, report }
}
