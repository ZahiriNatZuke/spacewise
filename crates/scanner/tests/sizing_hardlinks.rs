//! REQ-008: hardlinks counted once, attribution deterministic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use spacewise_scanner::hardlinks::attribute;
use spacewise_scanner::sizing::{SizeFlags, subtree_totals};
use spacewise_testkit::tree::SyntheticTree;

const FIFTY_MIB: usize = 50 * 1024 * 1024;

fn four_links() -> SyntheticTree {
    let t = SyntheticTree::new().unwrap();
    let first = t.file(r"scan\z\orig.bin", &vec![9u8; FIFTY_MIB]).unwrap();
    t.hardlink(r"scan\b\link2.bin", &first).unwrap();
    t.hardlink(r"scan\a\link1.bin", &first).unwrap();
    t.hardlink(r"scan\m\link3.bin", &first).unwrap();
    t
}

fn owner_name(s: &common::Scanned) -> std::ffi::OsString {
    let i = (0..s.scan.entries.len())
        .find(|&i| {
            !s.scan.entries[i].is_dir() && !s.report.sizes[i].flags.contains(SizeFlags::HARDLINK)
        })
        .unwrap();
    s.scan.name_os(&s.scan.entries[i])
}

#[test]
fn four_hardlinks_of_50_mib_count_once() {
    let t = four_links();

    let s = common::scanned(&t.path("scan"));

    assert!(!s.report.hardlinks_not_deduplicated);
    let totals = subtree_totals(&s.scan.entries, &s.report);
    assert_eq!(totals[0].0, FIFTY_MIB as u64, "50 MiB, not 200 MiB");
    let dups: Vec<_> = s
        .report
        .sizes
        .iter()
        .filter(|z| z.flags.contains(SizeFlags::HARDLINK))
        .collect();
    assert_eq!(dups.len(), 3);
    assert!(dups.iter().all(|z| z.logical == 0 && z.on_disk == 0));
    assert!(dups.iter().all(|z| z.reported_logical == FIFTY_MIB as u64));
}

#[test]
fn the_owner_is_the_first_path_in_ordinal_order_and_is_stable() {
    let t = four_links();

    let first = common::scanned(&t.path("scan"));
    let second = common::scanned(&t.path("scan"));

    // `scan\a\link1.bin` sorts before `b`, `m` and `z`.
    assert_eq!(owner_name(&first), "link1.bin");
    assert_eq!(owner_name(&second), "link1.bin");
}

#[test]
fn a_volume_without_stable_ids_is_not_deduplicated() {
    let t = four_links();
    let s = common::scanned(&t.path("scan"));

    let r = attribute(&s.scan.entries, &s.scan.names, None);

    assert!(r.not_deduplicated);
    assert!(r.duplicates.is_empty());
}

#[test]
fn files_with_zero_file_id_are_never_merged() {
    let t = SyntheticTree::new().unwrap();
    t.file(r"scan\x", b"1").unwrap();
    t.file(r"scan\y", b"2").unwrap();
    let mut s = common::scanned(&t.path("scan"));
    for e in &mut s.scan.entries {
        e.set_file_id(0);
    }

    let r = attribute(&s.scan.entries, &s.scan.names, Some(1));

    assert!(!r.not_deduplicated);
    assert!(r.duplicates.is_empty());
}

#[test]
fn the_tree_marks_every_path_of_a_hardlink_group_and_no_other_file() {
    let t = four_links();
    t.file(r"scan\plain.bin", b"alone").unwrap();
    let scan = common::scan_default(&t.path("scan"));

    let tree = spacewise_scanner::tree::Tree::from_scan(scan);

    assert!(tree.links_known());
    let files: Vec<u32> = (0..u32::try_from(tree.len()).unwrap())
        .filter(|&i| !tree.is_dir(i))
        .collect();
    let linked: Vec<&u32> = files.iter().filter(|&&i| tree.has_scan_links(i)).collect();
    assert_eq!(files.len(), 5);
    assert_eq!(
        linked.len(),
        4,
        "owner and three duplicates, not the plain file"
    );
    assert!(
        linked
            .iter()
            .all(|&&i| tree.name_lossy(i).contains("link") || tree.name_lossy(i) == "orig.bin")
    );
}

#[test]
fn a_tree_built_by_hand_does_not_know_its_links() {
    let tree = spacewise_scanner::tree::TreeBuilder::new().finish();

    assert!(!tree.links_known());
}
