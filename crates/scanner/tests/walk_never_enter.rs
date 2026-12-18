//! Folders that the walk must list but never open: the layers of Windows containers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;

use common::{file_bytes, named, one, parents_consistent, scan_with};
use spacewise_scanner::entry::EntryStatus;
use spacewise_scanner::reparse::SkipReason;
use spacewise_scanner::walk::{ScanConfig, container_layers};
use spacewise_testkit::tree::SyntheticTree;

fn never(folders: &[PathBuf]) -> ScanConfig {
    ScanConfig {
        never_enter: folders.to_vec(),
        ..ScanConfig::default()
    }
}

#[test]
fn a_folder_of_the_list_is_shown_but_not_opened() {
    let t = SyntheticTree::new().unwrap();
    t.file("c/Layers/one/inside.txt", b"0123456789").unwrap();
    t.file("c/LayersOld/kept.txt", b"01234").unwrap();
    t.file("c/Storages/disk.vhdx", b"012").unwrap();
    // Windows paths ignore case, so the list does too.
    let cfg = never(&[t.path("c").join("LAYERS")]);

    let r = scan_with(&t.path("c"), &cfg);

    assert!(parents_consistent(&r));
    assert_eq!(
        one(&r, "Layers").status,
        EntryStatus::Skipped(SkipReason::ContainerLayers)
    );
    assert!(named(&r, "one").is_empty() && named(&r, "inside.txt").is_empty());
    assert_eq!(one(&r, "LayersOld").status, EntryStatus::Ok);
    assert_eq!(file_bytes(&r), 8, "the neighbours are still measured");
}

#[test]
fn scanning_the_folder_itself_or_one_inside_opens_nothing() {
    let t = SyntheticTree::new().unwrap();
    t.file("c/Layers/one/inside.txt", b"0123456789").unwrap();
    let cfg = never(&[t.path("c").join("Layers")]);

    for root in ["c/Layers", "c/Layers/one"] {
        let r = scan_with(&t.path(root), &cfg);
        assert_eq!(r.entries.len(), 1, "{root}");
        assert_eq!(
            r.entries.iter().next().unwrap().status,
            EntryStatus::Skipped(SkipReason::ContainerLayers)
        );
    }
}

#[test]
fn every_scan_leaves_out_the_layers_of_windows() {
    let data = PathBuf::from(std::env::var_os("ProgramData").unwrap());
    let containers = data.join("Microsoft").join("Windows").join("Containers");
    let list = ScanConfig::default().never_enter;
    assert_eq!(list, container_layers());
    assert!(list.contains(&containers.join("Layers")));
    assert!(list.contains(&containers.join("BaseImages")));
}
