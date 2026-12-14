//! T6 of 0.4 (REQ-028, REQ-029): the map of a cloud virtual drive can only be looked at, and the
//! storage page comes from the closed list.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::super::error::ErrorCode;
use super::super::scan::{EventSink, Outcome, ScanSource};
use super::super::{clean, cloud, elevated, manual, open, read, scan};
use super::{Fixture, WAIT, code, fixture, populate, recorder, scan_and_wait};
use crate::native_confirm::testing::{ScriptedDialog, YES};
use crate::shell_open::testing::RecordingShell;

/// A drive `G:` of Google Drive next to the others.
fn cloud_fixture() -> Fixture {
    let f = fixture();
    populate(&f.tree);
    f.platform.cloud.store(true, Ordering::SeqCst);
    f
}

/// The map of `G:`, finished.
fn map(f: &Fixture) -> u64 {
    let (sink, rx) = recorder();
    let started = read::start_cloud_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, "g")
        .expect("start");
    let finished = rx.recv_timeout(WAIT).expect("finished");
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(finished.scan_id, started.scan_id);
    assert!(finished.entries > 0);
    started.scan_id
}

#[test]
fn req029_the_map_is_read_apart_and_the_scan_of_the_disk_stays() {
    let f = cloud_fixture();
    let (live, _, _) = scan_and_wait(&f, "C");
    let files = |dir: &str| fs::read_dir(f.data.path().join(dir)).map_or(0, Iterator::count);
    let (scans, history) = (files("scans"), files("history"));
    assert!(scans > 0 && history > 0);

    let id = map(&f);
    assert_eq!(
        f.state.hub.loaded(id).expect("map").source,
        ScanSource::Cloud
    );
    let root = read::get_node(&f.state, id, 0, None).expect("node").root;
    assert!(root.logical >= 150_000, "{root:?}");
    let page = read::get_recommendations(&f.state, id, 0, 500).expect("page");
    assert!(page.total == 0 && page.items.is_empty() && page.protected_zones.is_empty());

    // The scan of the disk is still the live one, with its candidates.
    assert!(scan::require_live_scan(&f.state, live).is_ok());
    assert_eq!(f.state.hub.in_memory().expect("scan").scan_id, live);
    let page = read::get_recommendations(&f.state, live, 0, 500).expect("page");
    assert!(page.total > 0);

    // Nothing was written: a later scan waits for pending saves, so this one would show.
    let _ = scan_and_wait(&f, "C");
    assert_eq!((files("scans"), files("history")), (scans, history));
    // A new map replaces the old one only.
    let next = map(&f);
    assert!(f.state.hub.loaded(id).is_err() && f.state.hub.loaded(next).is_ok());
}

#[test]
fn req029_no_cleanup_starts_from_the_map() {
    let mut f = cloud_fixture();
    // Expert mode asks with a native dialog: a double says yes, nothing is shown.
    f.state.dialog = Arc::new(ScriptedDialog::new(vec![YES]));
    let id = map(&f);
    let rejected = ErrorCode::Rejected;
    assert_eq!(code(clean::build_preview(&f.state, id, &[0])), rejected);
    assert_eq!(code(cloud::get_free_up(&f.state, id)), rejected);
    assert_eq!(code(cloud::run_free_up(&f.state, id, &[0])), rejected);
    assert_eq!(
        code(elevated::run_elevated_rules(&f.state, id, &[0], &|_| ())),
        rejected
    );
    manual::set_expert_mode(&f.state, true).expect("expert mode");
    assert_eq!(code(manual::expert_recycle(&f.state, id, &[1])), rejected);
    assert_eq!(
        code(f.state.hub.require_live(id).map(|l| l.scan_id)),
        rejected
    );
    assert_eq!(
        code(f.state.hub.current_live().map(|l| l.scan_id)),
        rejected
    );
}

#[test]
fn req029_each_kind_of_drive_has_its_own_order() {
    let f = cloud_fixture();
    let (sink, _rx) = recorder();
    let sink = sink as Arc<dyn EventSink>;
    let start = |letter: &str| read::start_cloud_scan(&f.state, Arc::clone(&sink), letter);
    assert_eq!(code(start("C")), ErrorCode::Rejected);
    assert_eq!(code(start("Q")), ErrorCode::NotFound);
    assert_eq!(code(start(r"G:\")), ErrorCode::InvalidArgument);
    // REQ-087 stays: the scan that can be cleaned refuses the cloud drive.
    assert_eq!(
        code(read::start_scan(&f.state, sink.clone(), "G")),
        ErrorCode::Rejected
    );
}

#[test]
fn req028_the_storage_page_comes_from_the_closed_list() {
    let mut f = cloud_fixture();
    let shell = Arc::new(RecordingShell::default());
    f.state.shell = Arc::clone(&shell) as _;
    for (letter, error) in [
        ("C", ErrorCode::Rejected),
        ("Q", ErrorCode::NotFound),
        ("https://example.com", ErrorCode::InvalidArgument),
    ] {
        assert_eq!(code(open::open_cloud_storage(&f.state, letter)), error);
    }
    assert!(shell.calls().is_empty());
    open::open_cloud_storage(&f.state, "G").expect("open");
    assert_eq!(shell.calls(), ["https://drive.google.com/drive/quota"]);
}
