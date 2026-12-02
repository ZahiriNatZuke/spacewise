//! REQ-007 and REQ-010: logical and on-disk size per file, cloud files.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use spacewise_scanner::ffi::size::compressed_file_size;
use spacewise_scanner::sizing::{EntrySize, SizeFlags, subtree_totals};
use spacewise_testkit::tree::SyntheticTree;

const TEN_MIB: usize = 10 * 1024 * 1024;

fn size_of(s: &common::Scanned, name: &str) -> EntrySize {
    s.report.sizes[s.index_of(name)]
}

#[test]
fn one_byte_and_ten_mib_files_match_the_reference_sizes() {
    let t = SyntheticTree::new().unwrap();
    t.file(r"scan\one.bin", b"x").unwrap();
    t.file(r"scan\ten.bin", &vec![7u8; TEN_MIB]).unwrap();

    let s = common::scanned(&t.path("scan"));

    let one_b = size_of(&s, "one.bin");
    let ten = size_of(&s, "ten.bin");
    assert_eq!(one_b.logical, 1);
    assert_eq!(ten.logical, TEN_MIB as u64);
    // GetCompressedFileSizeW returns the logical size for plain files...
    assert_eq!(
        compressed_file_size(&t.path(r"scan\ten.bin")).unwrap(),
        ten.logical
    );
    assert_eq!(
        compressed_file_size(&t.path(r"scan\one.bin")).unwrap(),
        one_b.logical
    );
    // ...and the disk size is whole clusters, except a file resident in the MFT, which the
    // enumeration reports with a tiny allocation (8 bytes seen on NTFS) instead of a cluster.
    assert!(ten.on_disk >= ten.logical && ten.on_disk.is_multiple_of(512));
    assert!(
        ten.on_disk - ten.logical < 1024 * 1024,
        "within one cluster run"
    );
    assert!(
        one_b.on_disk <= 16 || one_b.on_disk >= 512,
        "resident (tiny) or at least one cluster, got {}",
        one_b.on_disk
    );
    assert!(!one_b.flags.contains(SizeFlags::HARDLINK));
}

#[test]
fn directory_totals_add_their_files() {
    let t = SyntheticTree::new().unwrap();
    t.file(r"scan\a\f1", &vec![1u8; 100_000]).unwrap();
    t.file(r"scan\a\b\f2", &vec![1u8; 50_000]).unwrap();
    t.file(r"scan\f3", &vec![1u8; 10_000]).unwrap();

    let s = common::scanned(&t.path("scan"));
    let totals = subtree_totals(&s.scan.entries, &s.report);

    assert_eq!(totals[0].0, 160_000, "root logical");
    let a = s.index_of("a");
    assert_eq!(totals[a].0, 150_000);
    let on_disk_files: u64 = s.report.sizes.iter().map(|z| z.on_disk).sum();
    assert_eq!(totals[0].1, on_disk_files);
}

#[test]
fn cloud_placeholder_counts_zero_and_is_not_touched() {
    let t = SyntheticTree::new().unwrap();
    t.file(r"scan\real.bin", &vec![1u8; 20_000]).unwrap();
    let cloud = t
        .cloud_placeholder(r"scan\cloud.bin", &vec![2u8; 300_000])
        .unwrap();
    let before = std::fs::symlink_metadata(&cloud).unwrap();

    let s = common::scanned(&t.path("scan"));

    let c = size_of(&s, "cloud.bin");
    assert!(c.flags.contains(SizeFlags::CLOUD_ONLY));
    assert_eq!((c.logical, c.on_disk), (0, 0));
    assert_eq!(c.reported_logical, 300_000, "reported size is kept");
    let totals = subtree_totals(&s.scan.entries, &s.report);
    assert_eq!(totals[0].0, 20_000, "only the local file counts");
    // The scan and the sizing never opened it: same access stamp, same size.
    let after = std::fs::symlink_metadata(&cloud).unwrap();
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
    assert_eq!(before.len(), after.len());
}
