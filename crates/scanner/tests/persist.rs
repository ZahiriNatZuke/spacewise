//! REQ-082, REQ-085: the saved scan file. Round trip node by node, atomic replacement, and
//! rejection of truncated, altered or foreign files (the structural checks on forged files with a
//! valid hash live in the unit tests of `persist`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;

use spacewise_scanner::persist::{
    self, FORMAT_VERSION, HEADER_LEN, PersistError, ScanMeta, file_name, temp_path,
};
use spacewise_scanner::tree::{NodeFlags, NodeId, NodeInfo, ROOT, Tree, TreeBuilder};
use spacewise_scanner::volumes::VolumeClass;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn dir(extra: NodeFlags) -> NodeInfo {
    NodeInfo {
        flags: NodeFlags::DIR.with(extra),
        ..NodeInfo::default()
    }
}

fn file(logical: u64, on_disk: u64, flags: NodeFlags) -> NodeInfo {
    NodeInfo {
        flags,
        logical,
        on_disk,
    }
}

fn meta(letter: char) -> ScanMeta {
    ScanMeta {
        volume_serial: 0xDEAD_BEEF_0000_0001,
        letter,
        volume_class: VolumeClass::Fixed,
        usn_journal_id: None,
        last_usn: None,
        elevated: false,
        finished_at_ms: 1_765_500_000_000,
        elapsed_ms: 12_345,
        capacity: 512 * 1024 * 1024 * 1024,
        free_bytes: 100 * 1024 * 1024 * 1024,
    }
}

/// A tree with nested folders deeper than 8 levels, every mark, odd names (an unpaired
/// surrogate, non-ASCII) and enough files to span several compressed blocks.
fn synthetic() -> Tree {
    synthetic_with_deepest().0
}

/// [`synthetic`] and its deepest node.
fn synthetic_with_deepest() -> (Tree, NodeId) {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), dir(NodeFlags::NONE)).unwrap();
    let users = b
        .add(Some(root), &w("Users"), dir(NodeFlags::NONE))
        .unwrap();
    let mut parent = users;
    for depth in 0..12 {
        parent = b
            .add(
                Some(parent),
                &w(&format!("nivel-{depth}-ñ")),
                dir(NodeFlags::NONE),
            )
            .unwrap();
        b.add(
            Some(parent),
            &w(&format!("f{depth}.bin")),
            file(depth * 1000 + 1, 4096, NodeFlags::NONE),
        )
        .unwrap();
    }
    let deepest = b
        .add(
            Some(parent),
            &[0xD800, u16::from(b'x')],
            file(1, 1, NodeFlags::NONE),
        )
        .unwrap();
    let marks = b
        .add(Some(root), &w("marks"), dir(NodeFlags::TRUNCATED))
        .unwrap();
    for (i, f) in [
        NodeFlags::HARDLINK,
        NodeFlags::CLOUD_ONLY,
        NodeFlags::COMPRESSED,
        NodeFlags::SPARSE,
        NodeFlags::UNREADABLE,
        NodeFlags::NOT_ENTERED,
    ]
    .into_iter()
    .enumerate()
    {
        b.add(Some(marks), &w(&format!("m{i}")), file(7, 0, f))
            .unwrap();
    }
    let bulk = b.add(Some(root), &w("Temp"), dir(NodeFlags::NONE)).unwrap();
    for i in 0..60_000u64 {
        b.add(
            Some(bulk),
            &w(&format!("cache-entry-{i:08}.tmp")),
            file(i, i.div_ceil(4096) * 4096, NodeFlags::NONE),
        )
        .unwrap();
    }
    (b.finish(), deepest)
}

fn assert_same(a: &Tree, b: &Tree) {
    assert_eq!(a.len(), b.len());
    for id in 0..a.len() {
        let id = NodeId::try_from(id).unwrap();
        assert_eq!(a.name(id), b.name(id), "name {id}");
        assert_eq!(a.parent(id), b.parent(id), "parent {id}");
        assert_eq!(a.flags(id), b.flags(id), "flags {id}");
        assert_eq!(a.category(id), b.category(id), "category {id}");
        assert_eq!(a.logical(id), b.logical(id), "logical {id}");
        assert_eq!(a.on_disk(id), b.on_disk(id), "on_disk {id}");
        assert!(
            a.children(id).eq(b.children(id)),
            "children of {id} in the same order"
        );
    }
    assert_eq!(a.links_known(), b.links_known());
    assert_eq!(a.category_totals(), b.category_totals());
}

fn saved(dir: &Path, tree: &Tree) -> std::path::PathBuf {
    let path = dir.join("scans").join(file_name(meta('C').volume_serial));
    persist::save(&path, &meta('C'), tree).unwrap();
    path
}

#[test]
fn req082_a_tree_round_trips_node_by_node() {
    let (tree, deepest) = synthetic_with_deepest();
    let tmp = tempfile::tempdir().unwrap();
    let path = saved(tmp.path(), &tree);
    let (header, back) = persist::load(&path).unwrap();
    assert_eq!(header.meta, meta('C'));
    assert_eq!(header.summary.nodes as usize, tree.len());
    assert_eq!(header.summary.on_disk, tree.on_disk(ROOT));
    assert_eq!(header.summary.categories_on_disk, tree.category_totals());
    assert_same(&tree, &back);
    // Deeper than the 8 levels of the 0.2.1 folder map.
    assert!(back.path(deepest).matches('\\').count() > 8);
    assert!(back.name_lossy(deepest).starts_with('\u{FFFD}'));
    // The header alone answers the Summary.
    assert_eq!(persist::read_header(&path).unwrap(), header);
}

#[test]
fn req082_usn_fields_are_kept_when_known() {
    let tree = synthetic();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(file_name(9));
    let m = ScanMeta {
        usn_journal_id: Some(0x01DB_0000_1234_5678),
        last_usn: Some(987_654_321),
        ..meta('D')
    };
    persist::save(&path, &m, &tree).unwrap();
    assert_eq!(persist::read_header(&path).unwrap().meta, m);
}

#[test]
fn a_file_from_before_0_5_counts_as_elevated_only_with_a_journal_position() {
    /// Magic, version, header length, flags, letter and class come before it.
    const READ_AS: usize = 8 + 4 + 4 + 4 + 2 + 1;
    let tree = synthetic();
    let tmp = tempfile::tempdir().unwrap();
    for (elevated, last_usn, old) in [
        (false, None, false),
        (true, Some(7), true),
        (true, None, false),
    ] {
        let path = tmp.path().join(file_name(9));
        let m = ScanMeta {
            usn_journal_id: last_usn.map(|_| 1),
            last_usn,
            elevated,
            ..meta('D')
        };
        persist::save(&path, &m, &tree).unwrap();
        assert_eq!(persist::read_header(&path).unwrap().meta, m);

        let mut bytes = std::fs::read(&path).unwrap();
        assert_ne!(bytes[READ_AS], 0);
        bytes[READ_AS] = 0;
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(persist::read_header(&path).unwrap().meta.elevated, old);
    }
}

#[test]
fn req082_saving_again_replaces_the_file_atomically() {
    let tmp = tempfile::tempdir().unwrap();
    let path = saved(tmp.path(), &synthetic());
    let mut b = TreeBuilder::new();
    b.add(None, &w(r"C:\"), dir(NodeFlags::NONE)).unwrap();
    let small = b.finish();
    persist::save(&path, &meta('C'), &small).unwrap();
    assert_eq!(persist::load(&path).unwrap().1.len(), 1);
    assert!(!temp_path(&path).exists());
}

#[test]
fn req082_a_write_that_fails_half_way_keeps_the_previous_file() {
    let tmp = tempfile::tempdir().unwrap();
    let tree = synthetic();
    let path = saved(tmp.path(), &tree);
    let before = fs::read(&path).unwrap();
    let mut b = TreeBuilder::new();
    b.add(None, &w(r"C:\"), dir(NodeFlags::NONE)).unwrap();
    for at in [0, 10, HEADER_LEN as u64 + 100, before.len() as u64 / 2] {
        let err = persist::save_failing_after(&path, &meta('C'), &tree, at).unwrap_err();
        assert!(matches!(err, PersistError::Io(_)), "{at}: {err}");
        assert_eq!(fs::read(&path).unwrap(), before, "{at}");
        assert!(!temp_path(&path).exists(), "{at}");
    }
    assert_same(&tree, &persist::load(&path).unwrap().1);
}

#[test]
fn req085_truncated_files_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let path = saved(tmp.path(), &synthetic());
    let bytes = fs::read(&path).unwrap();
    for len in [
        0,
        7,
        HEADER_LEN - 1,
        HEADER_LEN,
        HEADER_LEN + 20,
        bytes.len() / 2,
        bytes.len() - 1,
    ] {
        fs::write(&path, &bytes[..len]).unwrap();
        let err = persist::load(&path).unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{len}: {err}");
    }
}

#[test]
fn req085_an_altered_hash_or_payload_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let path = saved(tmp.path(), &synthetic());
    let bytes = fs::read(&path).unwrap();
    for at in [
        bytes.len() - 1,
        bytes.len() - 32,
        bytes.len() / 2,
        HEADER_LEN + 40,
        60,
    ] {
        let mut changed = bytes.clone();
        changed[at] ^= 0x5A;
        fs::write(&path, &changed).unwrap();
        let err = persist::load(&path).unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{at}: {err}");
    }
    // Extra bytes after the hash.
    let mut longer = bytes.clone();
    longer.push(0);
    fs::write(&path, &longer).unwrap();
    assert!(matches!(
        persist::load(&path).unwrap_err(),
        PersistError::Invalid(_)
    ));
}

#[test]
fn req085_declared_sizes_beyond_the_maximum_are_rejected_before_reading() {
    let tmp = tempfile::tempdir().unwrap();
    let path = saved(tmp.path(), &synthetic());
    let mut bytes = fs::read(&path).unwrap();
    // `node_count` (offset 80) above the hard maximum.
    bytes[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        persist::read_header(&path).unwrap_err(),
        PersistError::Invalid(_)
    ));
    assert!(matches!(
        persist::load(&path).unwrap_err(),
        PersistError::Invalid(_)
    ));
}

#[test]
fn req085_a_newer_format_is_left_alone_and_garbage_is_not_a_scan() {
    let tmp = tempfile::tempdir().unwrap();
    let path = saved(tmp.path(), &synthetic());
    let mut bytes = fs::read(&path).unwrap();
    bytes[8..12].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        persist::read_header(&path).unwrap_err(),
        PersistError::NewerVersion(v) if v == FORMAT_VERSION + 1
    ));
    fs::write(&path, vec![0u8; 4096]).unwrap();
    assert!(matches!(
        persist::load(&path).unwrap_err(),
        PersistError::Invalid(_)
    ));
}

#[test]
fn req082_an_empty_tree_is_not_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(file_name(3));
    let err = persist::save(&path, &meta('C'), &TreeBuilder::new().finish()).unwrap_err();
    assert!(matches!(err, PersistError::Unsupported(_)));
    assert!(!path.exists());
}
