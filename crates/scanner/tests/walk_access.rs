//! REQ-002 (metadata only, locked file) and REQ-004 («sin acceso»).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Mutex;

use common::{no_errors, one, parents_consistent, scan_default};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::entry::EntryStatus;
use spacewise_scanner::progress::{Progress, SystemClock};
use spacewise_scanner::walk::{ScanConfig, scan};
use spacewise_testkit::tree::SyntheticTree;

#[test]
fn file_locked_exclusively_is_listed_with_its_size() {
    let t = SyntheticTree::new().unwrap();
    let locked = t.file("scan/locked.bin", &[7u8; 5000]).unwrap();
    t.file("scan/other.txt", b"abc").unwrap();
    // No sharing at all: any open of the file by the scanner would fail.
    let _hold = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&locked)
        .unwrap();

    let r = scan_default(&t.path("scan"));

    assert!(no_errors(&r) && parents_consistent(&r));
    let e = one(&r, "locked.bin");
    assert_eq!(e.status, EntryStatus::Ok);
    assert_eq!(e.logical_size, 5000);
    assert!(e.allocation_size >= 5000);
    assert_ne!(e.file_id(), 0);
    assert_eq!(one(&r, "other.txt").logical_size, 3);
    assert!(r.volume_serial.is_some());
}

#[test]
fn denied_folder_becomes_access_denied_and_scan_continues() {
    let mut t = SyntheticTree::new().unwrap();
    t.file("scan/secret/inner.txt", b"hidden").unwrap();
    t.denied_dir("scan/secret").unwrap();
    t.file("scan/ok/visible.txt", b"visible").unwrap();

    let events = Mutex::new(Vec::<Progress>::new());
    let sink = |p: &Progress| events.lock().unwrap().push(p.clone());
    let r = scan(
        &t.path("scan"),
        &ScanConfig::default(),
        &CancelToken::new(),
        &sink,
        &SystemClock::new(),
    )
    .unwrap();

    assert_eq!(one(&r, "secret").status, EntryStatus::AccessDenied);
    assert!(common::named(&r, "inner.txt").is_empty());
    assert_eq!(one(&r, "visible.txt").logical_size, 7);
    assert_eq!(one(&r, "ok").status, EntryStatus::Ok);
    let last = events.lock().unwrap().last().cloned().unwrap();
    assert!(last.done);
    assert_eq!(last.access_denied, 1);
}
