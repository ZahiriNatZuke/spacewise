//! REQ-086: digests of finished scans, rotation to 30 per volume, strict validation of the file
//! and the folders that grew and shrank between two digests.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use spacewise_scanner::digest::{
    Digest, DigestError, FolderSize, HistoryFile, MAX_DIGESTS, MAX_FOLDERS, MIN_FOLDER_BYTES,
    append, diff, push_rotating, read_history, validate,
};
use spacewise_scanner::tree::{NodeFlags, NodeId, NodeInfo, Tree, TreeBuilder};

const MIB: u64 = MIN_FOLDER_BYTES;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn dir() -> NodeInfo {
    NodeInfo {
        flags: NodeFlags::DIR,
        ..NodeInfo::default()
    }
}

fn file(bytes: u64) -> NodeInfo {
    NodeInfo {
        flags: NodeFlags::NONE,
        logical: bytes,
        on_disk: bytes,
    }
}

fn add_dir(b: &mut TreeBuilder, parent: NodeId, name: &str) -> NodeId {
    b.add(Some(parent), &w(name), dir()).unwrap()
}

/// `C:\Users\user\AppData\Local\big` (deeper than 3), `C:\Users\user\Docs`, `C:\Windows`, a tiny
/// folder and a file at the root.
fn tree() -> Tree {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), dir()).unwrap();
    let users = add_dir(&mut b, root, "Users");
    let x = add_dir(&mut b, users, "user");
    let appdata = add_dir(&mut b, x, "AppData");
    let local = add_dir(&mut b, appdata, "Local");
    let big = add_dir(&mut b, local, "big");
    b.add(Some(big), &w("blob"), file(40 * MIB)).unwrap();
    let docs = add_dir(&mut b, x, "Docs");
    b.add(Some(docs), &w("a.pdf"), file(5 * MIB)).unwrap();
    let windows = add_dir(&mut b, root, "Windows");
    b.add(Some(windows), &w("kernel"), file(100 * MIB)).unwrap();
    let tiny = add_dir(&mut b, root, "tiny");
    b.add(Some(tiny), &w("t"), file(10)).unwrap();
    b.add(Some(root), &w("pagefile.sys"), file(8 * MIB))
        .unwrap();
    b.finish()
}

fn folder(path: &str, mib: u64) -> FolderSize {
    FolderSize(path.to_owned(), mib * MIB)
}

fn digest(at: u64, folders: Vec<FolderSize>) -> Digest {
    Digest {
        taken_at_ms: at,
        capacity: 1000 * MIB,
        used: 500 * MIB,
        categories: [1, 2, 3, 4, 5, 6, 7, 8],
        truncated: false,
        folders,
    }
}

#[test]
fn a_digest_lists_folders_down_to_depth_three_with_relative_paths() {
    let d = Digest::from_tree(&tree(), 1_700_000_000_000, 1000 * MIB, 2000 * MIB);
    let paths: Vec<(&str, u64)> = d
        .folders
        .iter()
        .map(|f| (f.path(), f.on_disk() / MIB))
        .collect();
    assert_eq!(
        paths,
        [
            ("Windows", 100),
            ("Users", 45),
            (r"Users\user", 45),
            (r"Users\user\AppData", 40),
            (r"Users\user\Docs", 5),
        ]
    );
    // `tiny` is under the floor; files and depth 4 are not listed.
    assert!(!d.truncated);
    assert_eq!(d.capacity, 1000 * MIB);
    assert_eq!(d.used, 1000 * MIB, "used never exceeds the capacity");
    assert_eq!(d.categories.iter().sum::<u64>(), 153 * MIB + 10);
    validate(&HistoryFile {
        version: 1,
        digests: vec![d],
    })
    .unwrap();
}

#[test]
fn rotation_keeps_the_thirty_most_recent() {
    let mut digests = Vec::new();
    for at in (1..=45u64).rev() {
        push_rotating(&mut digests, digest(at * 1000, Vec::new()));
    }
    assert_eq!(digests.len(), MAX_DIGESTS);
    assert_eq!(digests.first().unwrap().taken_at_ms, 16_000);
    assert_eq!(digests.last().unwrap().taken_at_ms, 45_000);
    assert!(
        digests
            .windows(2)
            .all(|p| p[0].taken_at_ms < p[1].taken_at_ms)
    );
}

#[test]
fn append_rotates_on_disk_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history").join("C.json");
    assert!(read_history(&path).unwrap().is_empty());
    for at in 1..=32u64 {
        assert!(!append(&path, digest(at * 1000, vec![folder("Users", at)])).unwrap());
    }
    let back = read_history(&path).unwrap();
    assert_eq!(back.len(), MAX_DIGESTS);
    assert_eq!(back[0].taken_at_ms, 3000);
    assert_eq!(back[29].folders, vec![folder("Users", 32)]);
    assert!(!path.with_extension("json.tmp").exists());
}

#[test]
fn a_corrupt_file_is_not_trusted_and_append_starts_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("C.json");
    std::fs::write(&path, br#"{"version":1,"digests":[{"taken_at_ms":"#).unwrap();
    assert!(matches!(
        read_history(&path),
        Err(DigestError::Malformed(_))
    ));
    assert!(append(&path, digest(5000, Vec::new())).unwrap());
    assert_eq!(read_history(&path).unwrap().len(), 1);
}

#[test]
fn hostile_files_are_rejected() {
    let ok = digest(5000, vec![folder(r"Users\user", 3)]);
    let mut cases: Vec<(&str, HistoryFile)> = Vec::new();
    let file = |digests: Vec<Digest>| HistoryFile {
        version: 1,
        digests,
    };
    cases.push((
        "version",
        HistoryFile {
            version: 2,
            digests: vec![ok.clone()],
        },
    ));
    cases.push(("count", file(vec![ok.clone(); MAX_DIGESTS + 1])));
    let mut d = ok.clone();
    d.taken_at_ms = 0;
    cases.push(("date", file(vec![d])));
    let mut d = ok.clone();
    d.used = d.capacity + 1;
    cases.push(("used", file(vec![d])));
    let mut d = ok.clone();
    d.categories[3] = u64::MAX;
    cases.push(("category", file(vec![d])));
    let mut d = ok.clone();
    d.folders = vec![folder("a", 1); MAX_FOLDERS + 1];
    cases.push(("folders", file(vec![d])));
    for bad in [
        r"a\b\c\d",
        r"..\Windows",
        r"C:\Windows",
        "",
        r"a\\b",
        "a\u{1}b",
        "a/b",
    ] {
        let mut d = ok.clone();
        d.folders = vec![folder(bad, 1)];
        cases.push(("path", file(vec![d])));
    }
    let mut d = ok.clone();
    d.folders = vec![FolderSize("x".repeat(256), 1)];
    cases.push(("long name", file(vec![d])));
    let mut d = ok.clone();
    d.folders = vec![folder("a", 1), folder("a", 2)];
    cases.push(("repeated", file(vec![d])));
    let mut d = ok;
    d.folders = vec![FolderSize("a".to_owned(), u64::MAX)];
    cases.push(("size", file(vec![d])));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("C.json");
    for (what, case) in cases {
        assert!(validate(&case).is_err(), "{what} was accepted");
        std::fs::write(&path, serde_json::to_vec(&case).unwrap()).unwrap();
        assert!(read_history(&path).is_err(), "{what} was read");
    }
    // Unknown fields and oversized files are rejected before anything is trusted.
    std::fs::write(&path, br#"{"version":1,"digests":[],"extra":1}"#).unwrap();
    assert!(read_history(&path).is_err());
    std::fs::write(&path, vec![b' '; 17 * 1024 * 1024]).unwrap();
    assert!(matches!(read_history(&path), Err(DigestError::TooLarge(_))));
}

#[test]
fn diff_lists_the_folders_that_grew_and_shrank_most() {
    let before = digest(
        1000,
        vec![
            folder("Games", 100),
            folder("Users", 50),
            folder(r"Users\user", 50),
            folder(r"Users\user\Downloads", 10),
            folder("Old", 30),
            folder("Same", 7),
        ],
    );
    let after = digest(
        2000,
        vec![
            folder("Games", 60),
            folder("Users", 80),
            folder(r"Users\user", 80),
            folder(r"Users\user\Downloads", 38),
            folder("New", 12),
            folder("Same", 7),
        ],
    );
    let g = diff(&before, &after, 10);
    let grew: Vec<(&str, i128)> = g
        .grew
        .iter()
        .map(|d| (d.path.as_str(), d.delta() / i128::from(MIB)))
        .collect();
    // `Users` and `Users\user` grew by 30 MiB, 28 of them in `Downloads`: only the child is listed.
    assert_eq!(grew, [(r"Users\user\Downloads", 28), ("New", 12)]);
    let shrank: Vec<(&str, i128)> = g
        .shrank
        .iter()
        .map(|d| (d.path.as_str(), d.delta() / i128::from(MIB)))
        .collect();
    assert_eq!(shrank, [("Games", -40), ("Old", -30)]);
    assert_eq!(g.shrank[1].after, 0);

    let limited = diff(&before, &after, 1);
    assert_eq!(limited.grew.len(), 1);
    assert_eq!(limited.shrank.len(), 1);
}

#[test]
fn diff_ignores_missing_folders_of_a_truncated_side() {
    let mut before = digest(1000, vec![folder("A", 10), folder("Gone", 5)]);
    let mut after = digest(2000, vec![folder("A", 12), folder("Fresh", 9)]);
    before.truncated = true;
    let g = diff(&before, &after, 10);
    assert_eq!(g.grew.len(), 1);
    assert_eq!(g.grew[0].path, "A");
    assert_eq!(g.shrank[0].path, "Gone");
    before.truncated = false;
    after.truncated = true;
    let g = diff(&before, &after, 10);
    let grew: Vec<&str> = g.grew.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(grew, ["Fresh", "A"]);
    assert!(g.shrank.is_empty());
}

#[test]
fn diff_of_a_digest_with_itself_is_empty() {
    let d = Digest::from_tree(&tree(), 1000, 1000 * MIB, 500 * MIB);
    assert_eq!(diff(&d, &d, 10), Default::default());
}
