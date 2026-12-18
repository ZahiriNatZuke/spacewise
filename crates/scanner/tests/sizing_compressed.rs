//! REQ-009: compressed and sparse files count their real size on disk.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use spacewise_scanner::ffi::size::compressed_file_size;
use spacewise_scanner::sizing::SizeFlags;
use spacewise_testkit::tree::SyntheticTree;

/// Tolerance: one compression unit (16 clusters of 4 KiB).
const CLUSTER: u64 = 64 * 1024;

#[test]
fn sparse_gib_with_a_little_written_counts_the_real_size() {
    let t = SyntheticTree::new().unwrap();
    let p = t.sparse(r"scan\hole.bin", 1 << 30).unwrap();
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.write_all(&vec![5u8; 1 << 20]).unwrap();
        // Until the cache is written out, NTFS has given the file no clusters and its folder entry
        // can still say 0 (seen in CI on 2026-12-18).
        f.sync_all().unwrap();
    }

    let s = common::scanned(&t.path("scan"));

    let z = s.report.sizes[s.index_of("hole.bin")];
    let oracle = compressed_file_size(&p).unwrap();
    assert!(z.flags.contains(SizeFlags::SPARSE));
    assert_eq!(z.logical, 1 << 30);
    assert!(
        z.on_disk < (1 << 30) / 2,
        "far below logical: {}",
        z.on_disk
    );
    assert!(
        z.on_disk.abs_diff(oracle) <= CLUSTER,
        "enumeration {} vs GetCompressedFileSizeW {oracle}",
        z.on_disk
    );
}

#[test]
fn compressed_file_counts_its_compressed_size() {
    let t = SyntheticTree::new().unwrap();
    let p = t.compressed(r"scan\squeezed.txt", 8 * 1024 * 1024).unwrap();

    let s = common::scanned(&t.path("scan"));

    let z = s.report.sizes[s.index_of("squeezed.txt")];
    let oracle = compressed_file_size(&p).unwrap();
    assert!(z.flags.contains(SizeFlags::COMPRESSED));
    assert_eq!(z.logical, 8 * 1024 * 1024);
    assert!(z.on_disk < z.logical / 2, "compressed: {}", z.on_disk);
    assert!(
        z.on_disk.abs_diff(oracle) <= CLUSTER,
        "enumeration {} vs GetCompressedFileSizeW {oracle}",
        z.on_disk
    );
}
