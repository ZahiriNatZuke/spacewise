#![allow(clippy::unwrap_used)]

use super::super::record::tests::Builder;
use super::*;

const FILE: u16 = 1;
const FOLDER: u16 = 3;

const fn at(number: u64, sequence: u16) -> Reference {
    Reference { number, sequence }
}

const TOP: Reference = at(5, 5);

/// An MFT with these records; the others are free.
fn blocks(records: Vec<(usize, Builder)>) -> (Index, Facts) {
    let len = records.iter().map(|r| r.0 + 1).max().unwrap_or(0);
    let mut bytes = vec![0u8; len * 1024];
    for (number, record) in records {
        bytes[number * 1024..(number + 1) * 1024].copy_from_slice(&record.build());
    }
    let mut index = Index {
        nodes: vec![Node::default(); len],
        ..Index::default()
    };
    let facts = parse_block(&mut bytes, 1024, 0, &mut index.nodes);
    (index, facts)
}

/// `folder/name` with its sizes, in the order the listings are sent.
fn sent(mut index: Index) -> Vec<(u64, String, u64, u64, u32, u32)> {
    index.group();
    let mut out = Vec::new();
    assert!(index.send(&CancelToken::new(), &mut |l| {
        for e in &l.entries {
            out.push((
                l.dir & 0xFFFF_FFFF_FFFF,
                String::from_utf16_lossy(l.name(e)),
                e.logical_size,
                e.allocation_size,
                e.attributes,
                e.reparse_tag,
            ));
        }
        true
    }));
    out
}

fn root() -> (usize, Builder) {
    (5, Builder::new(5, FOLDER, 0).name(TOP, 3, "."))
}

#[test]
fn records_become_the_listing_of_each_folder() {
    let (mut index, facts) = blocks(vec![
        // NTFS's own files are never listed.
        (0, Builder::new(1, FILE, 0).name(TOP, 3, "$MFT")),
        root(),
        (11, Builder::new(11, FOLDER, 0).name(TOP, 3, "$Extend")),
        (
            20,
            Builder::new(2, FILE, 0)
                .standard(9, 0x20)
                .name(at(21, 1), 1, "long.txt")
                .name(at(21, 1), 2, "LONG~1.TXT")
                .name(TOP, 0, "link")
                .resident(record::DATA, b"abc"),
        ),
        (21, Builder::new(1, FOLDER, 0).name(TOP, 3, "folder")),
        // Its folder was deleted and the record is another folder now.
        (22, Builder::new(1, FILE, 0).name(at(21, 9), 3, "lost")),
        // Free: it keeps the old contents.
        (23, Builder::new(1, 0, 0).name(TOP, 3, "deleted")),
        // Inside a file of NTFS.
        (24, Builder::new(1, FILE, 0).name(at(11, 11), 3, "$Quota")),
    ]);
    index.join(vec![facts], vec![], |_| None).unwrap();
    assert_eq!(
        sent(index),
        [
            (5, "link".to_owned(), 3, 8, 0x20, 0),
            (5, "folder".to_owned(), 0, 0, ATTR_DIRECTORY, 0),
            (21, "long.txt".to_owned(), 3, 8, 0x20, 0),
        ]
    );
}

#[test]
fn a_file_can_continue_in_other_records() {
    let (mut index, facts) = blocks(vec![
        root(),
        (
            20,
            Builder::new(4, FILE, 0)
                .standard(0, ATTR_REPARSE_POINT)
                .name(TOP, 3, "one"),
        ),
        (
            21,
            Builder::new(1, FILE, at(20, 4).id())
                .name(TOP, 0, "two")
                .outside(record::DATA, 0, (8192, 5000, None), &[0x11, 2, 9, 0]),
        ),
        // The second half of its contents: no size of its own.
        (
            22,
            Builder::new(1, FILE, at(20, 4).id()).outside(
                record::DATA,
                2,
                (8192, 1, None),
                &[0x11, 2, 9, 0],
            ),
        ),
        (
            23,
            Builder::new(1, FILE, at(20, 4).id()).outside(
                0xC0,
                0,
                (4096, 900, None),
                &[0x11, 1, 0x33, 0],
            ),
        ),
        // Left from an earlier file in record 20.
        (
            24,
            Builder::new(1, FILE, at(20, 3).id()).name(TOP, 0, "old"),
        ),
    ]);
    index
        .join(vec![facts], vec![], |cluster| {
            (cluster == 0x33).then_some(0x8000_0013)
        })
        .unwrap();
    let row = |name: &str| {
        (
            5,
            name.to_owned(),
            5000,
            8192,
            ATTR_REPARSE_POINT,
            0x8000_0013,
        )
    };
    assert_eq!(sent(index), [row("one"), row("two")]);
}

#[test]
fn what_windows_answers_replaces_what_the_disk_said() {
    let (mut index, old) = blocks(vec![
        root(),
        (20, Builder::new(1, FILE, 0).name(TOP, 3, "before")),
        (21, Builder::new(1, FILE, 0).name(TOP, 3, "deleted since")),
    ]);
    let mut record = Builder::new(1, FILE, 0)
        .name(TOP, 3, "after")
        .resident(record::DATA, b"12345")
        .build();
    assert!(record::fix(&mut record));
    let mut node = Node::default();
    let mut new = Facts::default();
    new.add(20, &Record::parse(&record).unwrap(), &mut node);
    node.flags |= REFRESHED;
    index.nodes[20] = node;
    index.nodes[21] = Node {
        flags: REFRESHED,
        ..Node::default()
    };
    index.join(vec![old], vec![new], |_| None).unwrap();
    assert_eq!(sent(index), [(5, "after".to_owned(), 5, 8, 0, 0)]);
}

#[test]
fn links_are_listed_but_not_entered_and_cloud_files_are_marked() {
    let cloud = 0x9000_101Au32;
    let (mut index, facts) = blocks(vec![
        root(),
        (
            20,
            Builder::new(1, FOLDER, 0)
                .standard(0, ATTR_REPARSE_POINT)
                .name(TOP, 3, "junction")
                .resident(0xC0, &reparse::TAG_MOUNT_POINT.to_le_bytes()),
        ),
        (21, Builder::new(1, FILE, 0).name(at(20, 1), 3, "never")),
        (
            22,
            Builder::new(1, FILE, 0)
                .standard(0, ATTR_REPARSE_POINT)
                .name(TOP, 3, "online.docx")
                .outside(record::DATA, 0, (8192, 5000, Some(0)), &[0])
                .resident(0xC0, &cloud.to_le_bytes()),
        ),
        // «Has extended attributes» is the same bit as «opening it downloads it».
        (
            23,
            Builder::new(1, FOLDER, 0)
                .standard(0, ATTR_RECALL_ON_OPEN)
                .name(TOP, 3, "linux"),
        ),
        (24, Builder::new(1, FILE, 0).name(at(23, 1), 3, "inside")),
    ]);
    index.join(vec![facts], vec![], |_| None).unwrap();
    let got = sent(index);
    let names: Vec<_> = got.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(names, ["junction", "online.docx", "linux", "inside"]);
    assert_eq!(got[0].5, reparse::TAG_MOUNT_POINT);
    assert!(crate::cloud::is_cloud_only(got[1].4));
    assert_eq!(got[2].4, ATTR_DIRECTORY);
}

#[test]
fn a_file_compressed_by_windows_takes_what_its_hidden_stream_takes() {
    let shell = |b: Builder| b.outside(record::DATA, 0, (1 << 20, 900_000, Some(0)), &[0]);
    let packed = |b: Builder| {
        b.outside(record::DATA, 0, (200_704, 200_000, None), &[0x11, 49, 9, 0])
            .named("WofCompressedData")
    };
    let other = |b: Builder| {
        b.outside(record::DATA, 0, (4096, 50, None), &[0x11, 1, 9, 0])
            .named("Zone.Identifier")
    };
    let head = |name| {
        Builder::new(1, FILE, 0)
            .standard(0, 0x20 | ATTR_REPARSE_POINT | ATTR_SPARSE)
            .name(TOP, 3, name)
            .resident(0xC0, &reparse::TAG_WOF.to_le_bytes())
    };
    let (mut index, facts) = blocks(vec![
        root(),
        (20, other(packed(shell(head("one record"))))),
        (21, shell(head("two records"))),
        (22, packed(Builder::new(1, FILE, at(21, 1).id()))),
    ]);
    index.join(vec![facts], vec![], |_| None).unwrap();
    let row = |name: &str| (5, name.to_owned(), 900_000, 200_704, 0x20, 0);
    assert_eq!(sent(index), [row("one record"), row("two records")]);
}

#[test]
fn folders_that_contain_each_other_do_not_hang_the_scan() {
    let (mut index, facts) = blocks(vec![
        root(),
        (
            20,
            Builder::new(1, FOLDER, 0)
                .name(TOP, 3, "a")
                .name(at(21, 1), 3, "loop"),
        ),
        (21, Builder::new(1, FOLDER, 0).name(at(20, 1), 3, "b")),
    ]);
    index.join(vec![facts], vec![], |_| None).unwrap();
    assert_eq!(sent(index).len(), 3);
}

#[test]
fn half_written_records_are_asked_again() {
    let mut bytes = [
        Builder::new(1, FILE, 0).name(TOP, 3, "good").build(),
        Builder::new(1, FILE, 0).name(TOP, 3, "torn").build(),
        vec![0; 1024],
    ]
    .concat();
    bytes[1024 + 510] ^= 0xFF;
    let mut nodes = vec![Node::default(); 3];
    let facts = parse_block(&mut bytes, 1024, 100, &mut nodes);
    assert_eq!(facts.torn, [101]);
    assert_eq!(facts.names.len(), 1);
    assert_eq!(nodes[1].flags, 0);
}

fn map(clusters: u64, runs: Vec<Run>, used: Vec<u8>) -> MftMap {
    MftMap {
        shape: NtfsData {
            cluster_bytes: 4096,
            record_bytes: 1024,
            mft_bytes: clusters * 4096,
        },
        runs,
        used,
    }
}

#[test]
fn a_block_can_be_in_several_places_of_the_disk() {
    let run = |cluster, clusters| Run { cluster, clusters };
    let m = map(10, vec![run(100, 4), run(50, 6)], vec![]);
    let pieces = |at: u64, len| m.pieces(at * 4096, len).ok();
    assert_eq!(pieces(0, 8192), Some(vec![(100 * 4096, 8192)]));
    assert_eq!(
        pieces(3, 3 * 4096),
        Some(vec![(103 * 4096, 4096), (50 * 4096, 8192)])
    );
    assert_eq!(pieces(9, 1024), Some(vec![(55 * 4096, 4096)]));
    assert_eq!(pieces(9, 8192), None, "past the end");
}

// REQ-017: every block starts in a cluster, also with the largest ones.
#[test]
fn a_block_holds_a_cluster_of_2_mib() {
    const CLUSTER: u64 = 2 << 20;
    let mut m = map(
        0,
        vec![Run {
            cluster: 7,
            clusters: 3,
        }],
        vec![],
    );
    m.shape.cluster_bytes = CLUSTER;
    let size = 2 << 20;
    assert_eq!(BLOCK_BYTES % size, 0, "a block starts inside a cluster");
    assert_eq!(
        m.pieces(BLOCK_BYTES as u64, 1024).ok(),
        Some(vec![(7 * CLUSTER + BLOCK_BYTES as u64, size)])
    );
}

#[test]
fn a_missing_piece_of_a_stream_is_noticed() {
    let run = |cluster, clusters| Run { cluster, clusters };
    let (a, b) = ((0, vec![run(9, 4)]), (4, vec![run(1, 2), run(70, 1)]));
    assert_eq!(
        in_order(vec![b.clone(), a.clone()]),
        Some((vec![run(9, 4), run(1, 2), run(70, 1)], 7))
    );
    assert_eq!(in_order(vec![b]), None);
    assert_eq!(
        in_order(vec![(0, vec![run(9, 3)]), (4, vec![run(1, 2)])]),
        None
    );
}

#[test]
fn only_blocks_with_records_in_use_are_read() {
    let m = map(0, vec![], vec![0, 0, 0b100, 0]);
    assert!(!m.any_used(0, 16));
    assert!(m.any_used(16, 8));
    assert!(!m.any_used(24, 8));
    assert!(m.any_used(24, 16), "unknown past the end of the bitmap");
    assert!(map(0, vec![], vec![]).any_used(0, 8), "no bitmap");
}
