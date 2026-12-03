//! T15: Recycle Bin with `IFileOperation`, never a silent permanent delete (REQ-028, REQ-031).
//!
//! Two tests use the real Recycle Bin of the volume of `%TEMP%`, only with files of their own:
//! one with a unique name that is sent there and then removed from it (its `$R` and `$I`
//! entries), and one locked file that must stay where it is. Nothing else in the Recycle Bin is
//! read or touched. The "too big for the Recycle Bin" case is fed to the real progress sink as a
//! simulated notification; the real case with a VHD needs admin rights (manual test of T39).

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use spacewise_cleaner::decide::Decision;
use spacewise_cleaner::delete::Target;
use spacewise_cleaner::ffi::shell_recycle::{
    RECYCLE_IF_POSSIBLE, ShellReport, SinkReport, probe_pre_delete,
};
use spacewise_cleaner::recycle::{NotRecycledReason, RecycleOutcome, Recycler, classify};
use spacewise_testkit::tree::SyntheticTree;

const DELETE: u32 = 0x0001_0000;
const SYNCHRONIZE: u32 = 0x0010_0000;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const SHARE_ALL: u32 = 0x7;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const E_ABORT: i32 = 0x8000_4004_u32.cast_signed();
const SHARING_VIOLATION: i32 = 0x8007_0020_u32.cast_signed();

fn open(path: &Path, access: u32) -> File {
    OpenOptions::new()
        .access_mode(access)
        .share_mode(SHARE_ALL)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .unwrap()
}

/// The handle as the revalidation leaves it for a cleanup (`OpenMode::ForDelete`).
fn revalidated(path: &Path) -> Target {
    Target::from_handle(open(path, FILE_READ_ATTRIBUTES | SYNCHRONIZE | DELETE)).unwrap()
}

/// Runs one recycle with a time limit, so a shell dialog can never hang the suite.
fn recycle_with_limit(decision: Decision, target: Target) -> RecycleOutcome {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let recycler = Recycler::start().unwrap();
        let _ = tx.send(recycler.recycle(decision, target));
    });
    rx.recv_timeout(Duration::from_secs(120))
        .expect("the Recycle Bin operation did not finish in time")
}

fn unique_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("spacewise-t15-{}-{nanos}.tmp", std::process::id())
}

/// `$I` twin of a `$R` entry of the Recycle Bin.
fn info_entry(bin_path: &Path) -> PathBuf {
    let name = bin_path.file_name().unwrap().to_string_lossy();
    let rest = name.strip_prefix("$R").unwrap();
    bin_path.with_file_name(format!("$I{rest}"))
}

// REQ-028: the real sink cancels the item when Windows announces a permanent delete (flags
// without `TSF_DELETE_RECYCLE_IF_POSSIBLE`, as for an item too big for the Recycle Bin).
#[test]
fn sink_cancels_an_item_windows_would_delete_for_good() {
    let (go_on, seen) = probe_pre_delete(0);
    assert!(!go_on);
    assert!(seen.blocked_permanent);
    assert_eq!(seen.pre_delete_flags, Some(0));

    let (go_on, seen) = probe_pre_delete(RECYCLE_IF_POSSIBLE);
    assert!(go_on);
    assert!(!seen.blocked_permanent);
}

// REQ-028: the cancelled item is still in place, so the outcome is `NotRecycled`.
#[test]
fn cancelled_item_still_in_place_is_not_recycled() {
    let report = ShellReport {
        perform_hr: E_ABORT,
        any_aborted: true,
        sink: SinkReport {
            pre_delete_flags: Some(0),
            blocked_permanent: true,
            ..SinkReport::default()
        },
    };
    let here = Path::new(r"\\?\C:\Users\usuario\AppData\Local\Temp\big.iso");
    assert_eq!(
        classify(&report, here, Some(here)),
        RecycleOutcome::NotRecycled(NotRecycledReason::WouldDeletePermanently)
    );
    // Gone and not in the Recycle Bin: never reported as recycled.
    assert_eq!(
        classify(&report, here, None),
        RecycleOutcome::Unverified { shell: report }
    );
}

// REQ-028: a simulated shell failure leaves the item where it was and says why.
#[test]
fn shell_failure_is_not_recycled() {
    let report = ShellReport {
        perform_hr: SHARING_VIOLATION,
        any_aborted: false,
        sink: SinkReport::default(),
    };
    let here = Path::new(r"\\?\C:\Users\usuario\AppData\Local\Temp\x.tmp");
    assert_eq!(
        classify(&report, here, Some(here)),
        RecycleOutcome::NotRecycled(NotRecycledReason::ShellFailed(SHARING_VIOLATION))
    );
    let moved = Path::new(r"\\?\C:\Users\usuario\elsewhere\x.tmp");
    assert!(matches!(
        classify(&report, here, Some(moved)),
        RecycleOutcome::Unverified { .. }
    ));
}

// REQ-028: a real recycling failure (the file is open elsewhere without delete sharing): the
// file stays where it is with its content, and the outcome is `NotRecycled`.
#[test]
fn locked_file_is_not_recycled_and_stays() {
    let tree = SyntheticTree::new().unwrap();
    let path = tree.file(&unique_name(), b"locked").unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&path)
        .unwrap();
    // The lock refuses `DELETE` to everybody, so the target holds attributes only.
    let target = Target::from_handle(open(&path, FILE_READ_ATTRIBUTES | SYNCHRONIZE)).unwrap();

    let outcome = recycle_with_limit(Decision::Recycle, target);

    assert!(
        matches!(outcome, RecycleOutcome::NotRecycled(_)),
        "got {outcome:?}"
    );
    drop(lock);
    assert_eq!(fs::read(&path).unwrap(), b"locked");
}

// REQ-028, REQ-031: a file sent with the revalidated handle lands in the Recycle Bin (the same
// object, followed by its handle). The test removes its own entry from the Recycle Bin.
#[test]
fn file_sent_lands_in_the_recycle_bin() {
    let tree = SyntheticTree::new().unwrap();
    let path = tree.file(&unique_name(), b"to the bin").unwrap();

    let outcome = recycle_with_limit(Decision::Recycle, revalidated(&path));

    let RecycleOutcome::Recycled { bin_path } = outcome else {
        panic!("expected Recycled, got {outcome:?}");
    };
    assert!(!path.exists());
    assert_eq!(fs::read(&bin_path).unwrap(), b"to the bin");
    // Clean up only this test's own entry.
    fs::remove_file(&bin_path).unwrap();
    let info = info_entry(&bin_path);
    if info.exists() {
        fs::remove_file(&info).unwrap();
    }
}

// G1: Windows would turn `x.` into `x` for the shell; the item that was checked is `x.`.
#[test]
fn a_name_with_a_trailing_dot_is_unsupported_and_its_sibling_stays() {
    let tree = SyntheticTree::new().unwrap();
    let name = unique_name();
    let plain = tree.path(&name);
    let dotted = PathBuf::from(format!(r"\\?\{}.", plain.display()));
    fs::create_dir(&plain).unwrap();
    fs::create_dir(&dotted).unwrap();

    let outcome = recycle_with_limit(Decision::Recycle, revalidated(&dotted));

    assert_eq!(
        outcome,
        RecycleOutcome::NotRecycled(NotRecycledReason::UnsupportedPath)
    );
    assert!(plain.exists(), "the sibling without the dot was sent away");
    assert!(dotted.exists());
    fs::remove_dir(&dotted).unwrap();
}

// Only `Decision::Recycle` goes to the Recycle Bin; nothing else is touched.
#[test]
fn other_decisions_are_rejected() {
    let tree = SyntheticTree::new().unwrap();
    let path = tree.file("keep.bin", b"keep").unwrap();
    let recycler = Recycler::start().unwrap();
    for decision in [
        Decision::PermanentDelete,
        Decision::Skip(spacewise_cleaner::decide::SkipReason::Vanished),
    ] {
        assert_eq!(
            recycler.recycle(decision, revalidated(&path)),
            RecycleOutcome::Rejected
        );
    }
    assert_eq!(fs::read(&path).unwrap(), b"keep");
}
