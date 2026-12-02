//! REQ-041: the memory a scan needs per entry stays under a fixed ceiling.
//!
//! A counting allocator measures the live heap while (a) a real walk of a
//! directory tree fills the result and (b) `Tree::from_scan` turns a large
//! synthetic result into the compact tree. On a 7 M entry volume the process
//! peak must stay below 1 GB, i.e. well under ~140 bytes per entry.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;
#[path = "ffi/counting_alloc.rs"]
mod counting_alloc;

use spacewise_scanner::chunked::Entries;
use spacewise_scanner::entry::{NO_PARENT, RawEntry};
use spacewise_scanner::names::NameArena;
use spacewise_scanner::reparse::ATTR_DIRECTORY;
use spacewise_scanner::tree::{NODE_BYTES, ROOT, Tree};
use spacewise_scanner::walk::ScanResult;
use spacewise_testkit::tree::SyntheticTree;

#[global_allocator]
static ALLOC: counting_alloc::Counting = counting_alloc::Counting;

/// Crosses several block and name-chunk growths.
const SYNTHETIC_ENTRIES: usize = 400_000;
const DIR_FANOUT: usize = 10;
const ATTR_ARCHIVE: u32 = 0x20;

/// Directories of ten files, hardlink pairs among the files, 15-unit names.
fn synthetic_scan(entries: usize) -> ScanResult {
    let mut names = NameArena::new();
    let mut all = Entries::new();
    let (off, len) = names
        .push(&r"C:\".encode_utf16().collect::<Vec<_>>())
        .unwrap();
    all.push(RawEntry::new(NO_PARENT, off, len, ATTR_DIRECTORY));
    let mut dir = 0u32;
    while all.len() < entries {
        let id = all.len();
        let n = format!("folder_{id:07}");
        let w: Vec<u16> = n.encode_utf16().collect();
        let (off, len) = names.push(&w).unwrap();
        // Parents come first; spread directories over earlier directories.
        let parent = dir % u32::try_from(id).unwrap();
        let mut d = RawEntry::new(parent, off, len, ATTR_DIRECTORY);
        d.set_file_id(id as u128 + 1);
        let did = u32::try_from(all.len()).unwrap();
        all.push(d);
        dir = did;
        for k in 0..DIR_FANOUT {
            if all.len() >= entries {
                break;
            }
            let fid = all.len();
            let w: Vec<u16> = format!("file_{fid:08}.dat").encode_utf16().collect();
            let (off, len) = names.push(&w).unwrap();
            let mut f = RawEntry::new(did, off, len, ATTR_ARCHIVE);
            f.logical_size = 1000 + k as u64;
            f.allocation_size = 4096;
            // Every 50th file shares the id of the previous one (a hardlink).
            f.set_file_id(if fid.is_multiple_of(50) {
                fid as u128
            } else {
                fid as u128 + 1
            });
            all.push(f);
        }
    }
    ScanResult {
        entries: all,
        names,
        volume_serial: Some(1),
        ..ScanResult::default()
    }
}

#[test]
fn memory_per_entry_stays_under_the_ceiling() {
    // Layout facts the budget relies on.
    assert_eq!(std::mem::size_of::<RawEntry>(), 72);
    assert_eq!(NODE_BYTES, 40);

    // (b) Raw result -> compact tree, in place.
    let before = counting_alloc::live();
    counting_alloc::reset_peak();
    let scan = synthetic_scan(SYNTHETIC_ENTRIES);
    let n = scan.entries.len();
    let raw_bytes = counting_alloc::live();
    // Filling the list (what the walk does) must not copy the whole block
    // on growth: a doubling `Vec` held ~170 B/entry here (old and new block).
    let per_entry_fill = (counting_alloc::peak() - before) / n;
    println!("fill: peak {per_entry_fill} B/entry");
    assert!(per_entry_fill <= 135, "fill peak {per_entry_fill} B/entry");
    counting_alloc::reset_peak();
    let tree = Tree::from_scan(scan);
    let extra_peak = counting_alloc::peak() - raw_bytes;
    let tree_bytes = counting_alloc::live();
    assert_eq!(tree.len(), n);
    assert!(tree.logical(ROOT) > 0);
    let per_entry_raw = raw_bytes / n;
    let per_entry_during = (raw_bytes + extra_peak) / n;
    let per_entry_tree = tree_bytes / n;
    println!(
        "from_scan: raw {per_entry_raw} B/entry, peak {per_entry_during} B/entry, \
         tree {per_entry_tree} B/entry"
    );
    // Raw blocks drain into nodes reserved once (counted whole here, though
    // untouched pages cost nothing): no copy of either list.
    assert!(
        per_entry_during <= 150,
        "from_scan peak {per_entry_during} B/entry"
    );
    assert!(per_entry_tree <= 100, "tree {per_entry_tree} B/entry");
    drop(tree);

    // (a) A real walk, minus the fixed cost (thread buffers) of a tiny one.
    let t = SyntheticTree::new().unwrap();
    t.file(r"tinyone.dat", b"x").unwrap();
    let tiny_base = counting_alloc::live();
    counting_alloc::reset_peak();
    let tiny = common::scan_default(&t.path("tiny"));
    let fixed = counting_alloc::peak() - tiny_base;
    drop(tiny);
    for d in 0..40 {
        for f in 0..250 {
            t.file(&format!(r"scan\d{d:03}\file_{f:05}.dat"), b"x")
                .unwrap();
        }
    }
    let base = counting_alloc::live();
    counting_alloc::reset_peak();
    let scan = common::scan_default(&t.path("scan"));
    let walk_peak = counting_alloc::peak().saturating_sub(base + fixed);
    let count = scan.entries.len();
    assert!(count >= 10_000);
    let per_entry_walk = walk_peak / count;
    println!("walk: peak {per_entry_walk} B/entry over {count} entries");
    // The result (72 B + ~32 B of name) plus the Vec growth transient.
    assert!(per_entry_walk <= 350, "walk peak {per_entry_walk} B/entry");
}
