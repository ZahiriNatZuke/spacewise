//! REQ-003: reparse points are listed, never followed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fs::File;

use common::{file_bytes, no_errors, one, parents_consistent, scan_default};
use spacewise_scanner::entry::EntryStatus;
use spacewise_scanner::reparse::{ReparseKind, SkipReason};
use spacewise_testkit::tree::SyntheticTree;

const HUNDRED_MIB: u64 = 100 * 1024 * 1024;

#[test]
fn junction_symlink_and_loop_are_not_followed() {
    let t = SyntheticTree::new().unwrap();
    // `mklink` reads `/x` as a switch: link paths use backslashes.
    let outside = t.dir("outside").unwrap();
    File::create(t.path("outside/big.bin"))
        .unwrap()
        .set_len(HUNDRED_MIB)
        .unwrap();
    t.file("scan/small.txt", b"0123456789").unwrap();
    t.junction(r"scan\j", &outside).unwrap();
    let symlink = t.symlink_dir(r"scan\s", &outside).unwrap();
    let sub = t.dir(r"scan\sub").unwrap();
    t.junction(r"scan\sub\loop", &sub).unwrap();

    let r = scan_default(&t.path("scan"));

    assert!(!r.cancelled && r.threads_stopped);
    assert!(no_errors(&r) && parents_consistent(&r));
    assert_eq!(
        file_bytes(&r),
        10,
        "the 100 MiB behind the links is not counted"
    );
    assert!(common::named(&r, "big.bin").is_empty());

    for name in ["j", "loop"] {
        let e = one(&r, name);
        assert_eq!(e.status, EntryStatus::Skipped(SkipReason::NameSurrogate));
        assert_eq!(e.reparse_kind(), Some(ReparseKind::MountPoint));
        assert!(e.logical_size < 4096, "near-zero size");
    }
    let id_of = |name: &str| r.entries.iter().position(|e| r.name_os(e) == name).unwrap() as u32;
    let target = r
        .reparse_targets
        .iter()
        .find(|(id, _)| *id == id_of("j"))
        .map(|(_, p)| p.clone())
        .expect("junction target resolved");
    assert!(target.ends_with("outside"), "{}", target.display());

    if symlink.is_some() {
        let s = one(&r, "s");
        assert_eq!(s.status, EntryStatus::Skipped(SkipReason::NameSurrogate));
        assert_eq!(s.reparse_kind(), Some(ReparseKind::Symlink));
        assert!(r.reparse_targets.iter().any(|(id, _)| *id == id_of("s")));
    } else {
        eprintln!("symlink part skipped: no SeCreateSymbolicLinkPrivilege (developer mode off)");
    }
}

#[test]
fn root_that_is_a_junction_is_not_entered() {
    let t = SyntheticTree::new().unwrap();
    let outside = t.dir("outside").unwrap();
    t.file("outside/a.bin", &[0u8; 100]).unwrap();
    let j = t.junction("j", &outside).unwrap();

    let r = scan_default(&j);

    assert_eq!(r.entries.len(), 1);
    assert_eq!(
        r.entries[0].status,
        EntryStatus::Skipped(SkipReason::NameSurrogate)
    );
}
