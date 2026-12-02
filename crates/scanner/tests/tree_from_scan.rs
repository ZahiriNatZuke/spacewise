//! T8: the compact tree built from a real scan agrees with `sizing`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use spacewise_scanner::categorize::Category;
use spacewise_scanner::sizing::{self, subtree_totals};
use spacewise_scanner::tree::{NodeFlags, ROOT, Tree};
use spacewise_testkit::tree::SyntheticTree;

#[test]
fn tree_totals_and_hardlinks_match_sizing() {
    let t = SyntheticTree::new().unwrap();
    let orig = t.file(r"scan\a\orig.bin", &vec![1u8; 300_000]).unwrap();
    t.hardlink(r"scan\b\link.bin", &orig).unwrap();
    t.file(r"scan\Documents\doc.bin", &vec![2u8; 70_000])
        .unwrap();
    t.file(r"scan\Temp\junk.bin", &vec![3u8; 5_000]).unwrap();

    let scan = common::scan_default(&t.path("scan"));
    let report = sizing::compute(&scan);
    let expected = subtree_totals(&scan.entries, &report);
    let names: Vec<_> = scan.entries.iter().map(|e| scan.name_os(e)).collect();
    let n = scan.entries.len();

    let tree = Tree::from_scan(scan);

    assert_eq!(tree.len(), n);
    assert_eq!((tree.logical(ROOT), tree.on_disk(ROOT)), expected[0]);
    for (i, e) in expected.iter().enumerate() {
        let id = u32::try_from(i).unwrap();
        assert_eq!((tree.logical(id), tree.on_disk(id)), *e, "{i}");
    }
    let dups = (0..n)
        .filter(|&i| {
            tree.flags(u32::try_from(i).unwrap())
                .contains(NodeFlags::HARDLINK)
        })
        .count();
    assert_eq!(dups, 1, "one of the two links is the duplicate");

    let find = |name: &str| {
        let i = (0..n).find(|&i| names[i] == name).unwrap();
        u32::try_from(i).unwrap()
    };
    assert_eq!(tree.category(find("doc.bin")), Category::Personal);
    assert_eq!(tree.category(find("junk.bin")), Category::Cache);
    assert!(tree.path(find("doc.bin")).ends_with(r"Documents\doc.bin"));
    assert_eq!(tree.children(ROOT).count(), 4);
}
