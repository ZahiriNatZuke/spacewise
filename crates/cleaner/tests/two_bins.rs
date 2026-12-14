//! REQ-012 of 0.4 on the real shell: emptying the Recycle Bin of one drive leaves the one of
//! another drive as it was. It needs two throwaway drives, so it is `#[ignore]` by default:
//! `e2e/two-bins/run.ps1` makes two virtual disks, runs it and removes them.
//!
//! It only touches drives with the labels of that script: a real disk is never emptied.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use spacewise_cleaner::command::{CommandError, RunExpectation, RunOutcome};
use spacewise_cleaner::decide::{Decision, Order};
use spacewise_cleaner::delete::CleanOutcome;
use spacewise_cleaner::delete::Target;
use spacewise_cleaner::engine::{Cleaner, EmptyBinError, Executor};
use spacewise_cleaner::lock::CleanupLock;
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::plan::{PlannedCommand, PlannedItem};
use spacewise_cleaner::recycle::{RecycleOutcome, Recycler};
use spacewise_cleaner::recycle_bin::{BinInfo, BinRoot, RecycleBin, SystemRecycleBin};
use spacewise_scanner::volumes::{self, Volume};

/// Emptying a bin runs no item.
struct Nothing;

impl Executor for Nothing {
    fn clean_file(&self, _item: &PlannedItem, _order: &Order<'_>) -> CleanOutcome {
        unreachable!("no item is cleaned")
    }

    fn run_command(
        &self,
        _command: &PlannedCommand,
        _expect: &RunExpectation,
    ) -> Result<RunOutcome, CommandError> {
        unreachable!("no command runs")
    }
}

/// The throwaway drive with that label; anything else stops the test.
fn throwaway(label: &str) -> Volume {
    let mut found: Vec<Volume> = volumes::enumerate()
        .into_iter()
        .filter(|v| v.label == label)
        .collect();
    assert_eq!(found.len(), 1, "one drive labelled {label}");
    let volume = found.remove(0);
    assert!(volume.total_bytes < 1 << 30, "a small virtual disk");
    volume
}

fn send_to_bin(recycler: &Recycler, path: &Path, len: usize) {
    const DELETE_SYNC_ATTRIBUTES: u32 = 0x0011_0080;
    const BACKUP_AND_REPARSE: u32 = 0x0220_0000;
    fs::write(path, vec![7u8; len]).unwrap();
    let file: File = OpenOptions::new()
        .access_mode(DELETE_SYNC_ATTRIBUTES)
        .share_mode(0x7)
        .custom_flags(BACKUP_AND_REPARSE)
        .open(path)
        .unwrap();
    let outcome = recycler.recycle(Decision::Recycle, Target::from_handle(file).unwrap());
    assert!(
        matches!(outcome, RecycleOutcome::Recycled { .. }),
        "{outcome:?}"
    );
    assert!(!path.exists());
}

#[test]
#[ignore = "needs the two virtual disks of e2e/two-bins/run.ps1"]
fn req012_emptying_one_drive_leaves_the_other_bin_alone() {
    let (a, b) = (throwaway("SW-PRUEBA-A"), throwaway("SW-PRUEBA-B"));
    let bin = SystemRecycleBin;
    let root = |v: &Volume| BinRoot::of(v, bin.serial(v.letter).unwrap()).unwrap();
    let (root_a, root_b) = (root(&a), root(&b));

    let recycler = Recycler::start().unwrap();
    for (volume, names) in [(&a, ["a1.bin", "a2.bin"]), (&b, ["b1.bin", "b2.bin"])] {
        for name in names {
            send_to_bin(&recycler, &Path::new(&volume.root).join(name), 1 << 20);
        }
    }
    let (full_a, full_b) = (bin.query(&root_a).unwrap(), bin.query(&root_b).unwrap());
    assert_eq!((full_a.items, full_b.items), (2, 2));
    assert!(full_a.bytes >= 2 << 20 && full_b.bytes >= 2 << 20);

    let data = tempfile::tempdir().unwrap();
    let lock = CleanupLock::with_name(&format!("spacewise-two-bins-{}", std::process::id()));
    let (lock, log) = (lock.unwrap(), OpLog::new(data.path()));
    let cleaner = Cleaner::new(&lock, &log, &Nothing);

    // More in the bin than what was accepted: nothing goes.
    let less = BinInfo { items: 1, ..full_a };
    let refused = cleaner.empty_recycle_bin(&bin, &root_a, Some(less));
    assert!(matches!(refused, Err(EmptyBinError::Grew)));
    assert_eq!(bin.query(&root_a).unwrap(), full_a);

    let before = volumes::free_bytes(a.letter).unwrap();
    let done = cleaner
        .empty_recycle_bin(&bin, &root_a, Some(full_a))
        .unwrap();
    let won = volumes::free_bytes(a.letter)
        .unwrap()
        .saturating_sub(before);
    assert_eq!((done.items, done.bytes), (full_a.items, full_a.bytes));
    assert_eq!(bin.query(&root_a).unwrap().items, 0);
    assert_eq!(bin.query(&root_b).unwrap(), full_b, "the other bin changed");
    println!(
        "{}: vaciada, {} elementos, {} bytes, {won} bytes más libres; {}: intacta, {} elementos, {} bytes",
        a.letter, done.items, done.bytes, b.letter, full_b.items, full_b.bytes
    );
}
