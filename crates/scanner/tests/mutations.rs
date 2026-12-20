//! REQ-010: altered input never panics. A saved scan truncated at many points and with bytes
//! changed, and NTFS records, attribute lists and folder listings with bytes changed, give an
//! error or a value that is valid to use, never a panic. A panic reports the seed and the case so
//! it can be replayed. The generator is a fixed-seed xorshift, so a run is always the same one.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use spacewise_scanner::entry::RawEntry;
use spacewise_scanner::mft::DirListing;
use spacewise_scanner::mft::record::{self, DATA, Fact, Record, Reference};
use spacewise_scanner::persist::{self, HEADER_LEN, ScanMeta};
use spacewise_scanner::tree::{NodeFlags, NodeInfo, Tree, TreeBuilder};
use spacewise_scanner::volumes::VolumeClass;

const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// Deterministic xorshift64: no dependencies and the same sequence on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap()
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[0]
    }
}

/// Changes one to four bytes of `bytes`; half of the time inside the first `head` bytes.
fn alter(rng: &mut Rng, bytes: &mut [u8], head: usize) {
    for _ in 0..=rng.below(4) {
        let limit = if rng.below(2) == 0 {
            head.min(bytes.len())
        } else {
            bytes.len()
        };
        let at = rng.below(limit);
        match rng.below(3) {
            0 => bytes[at] ^= 1 << rng.below(8),
            1 => bytes[at] = rng.byte(),
            _ => bytes[at] = if rng.below(2) == 0 { 0 } else { 0xFF },
        }
    }
}

/// Runs `f`; if it panics, fails naming the seed and the case.
fn no_panic(what: &str, case: usize, f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        panic!("{what} panicked on mutation {case} (seed {SEED:#x})");
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn sample_tree() -> Tree {
    let node = |flags: NodeFlags, logical: u64| NodeInfo {
        flags,
        logical,
        on_disk: logical.div_ceil(4096) * 4096,
    };
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), node(NodeFlags::DIR, 0)).unwrap();
    for d in 0..6u64 {
        let dir = b
            .add(Some(root), &w(&format!("dir-{d}")), node(NodeFlags::DIR, 0))
            .unwrap();
        for f in 0..12u64 {
            b.add(
                Some(dir),
                &w(&format!("file-{d}-{f}.dat")),
                node(NodeFlags::NONE, d * 1000 + f),
            )
            .unwrap();
        }
    }
    b.finish()
}

fn meta() -> ScanMeta {
    ScanMeta {
        volume_serial: 0xDEAD_BEEF_0000_0001,
        letter: 'C',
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

/// Loads `bytes` as a saved scan; `Err` and a loaded tree are both fine.
fn load_bytes(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
    if let Ok((_, tree)) = persist::load(path) {
        // A loaded tree has to be usable: walk it.
        for id in 0..u32::try_from(tree.len()).unwrap() {
            let _ = (tree.path(id), tree.logical(id), tree.on_disk(id));
        }
    }
    let _ = persist::read_header(path);
}

#[test]
fn a_truncated_or_altered_saved_scan_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.sws");
    persist::save(&good, &meta(), &sample_tree()).unwrap();
    let original = fs::read(&good).unwrap();
    assert!(original.len() > HEADER_LEN);
    assert!(persist::load(&good).is_ok(), "the unaltered file loads");
    let probe = dir.path().join("probe.sws");
    let mut cases = 0;

    // Truncated at every byte of the header, then at many points of the body.
    let mut cuts: Vec<usize> = (0..=HEADER_LEN.min(original.len())).collect();
    let mut rng = Rng(SEED);
    cuts.extend((0..700).map(|_| rng.below(original.len())));
    for cut in cuts {
        no_panic("persist::load", cases, || {
            load_bytes(&probe, &original[..cut])
        });
        cases += 1;
    }

    // Altered bytes, most of them in the header where the lengths and counts are.
    for _ in 0..1_500 {
        let mut bytes = original.clone();
        alter(&mut rng, &mut bytes, HEADER_LEN);
        no_panic("persist::load", cases, || load_bytes(&probe, &bytes));
        cases += 1;
    }

    // Altered and cut.
    for _ in 0..300 {
        let mut bytes = original.clone();
        alter(&mut rng, &mut bytes, HEADER_LEN);
        bytes.truncate(rng.below(original.len()));
        no_panic("persist::load", cases, || load_bytes(&probe, &bytes));
        cases += 1;
    }
    assert!(cases >= 2_000, "only {cases} mutations ran");
}

/// A 1 KiB file record as NTFS writes it: a standard-information, a file-name and a resident
/// data attribute, the fixups in place.
fn disk_record() -> Vec<u8> {
    const STRIDE: usize = 512;
    let mut bytes = vec![0u8; 1024];
    bytes[..4].copy_from_slice(b"FILE");
    bytes[4..6].copy_from_slice(&48u16.to_le_bytes());
    bytes[6..8].copy_from_slice(&3u16.to_le_bytes());
    bytes[16..18].copy_from_slice(&1u16.to_le_bytes());
    bytes[20..22].copy_from_slice(&56u16.to_le_bytes());
    bytes[22..24].copy_from_slice(&1u16.to_le_bytes());
    let mut at = 56;
    let mut push = |kind: u32, value: &[u8], bytes: &mut Vec<u8>| {
        let len = (24 + value.len()).next_multiple_of(8);
        bytes[at..at + 4].copy_from_slice(&kind.to_le_bytes());
        bytes[at + 4..at + 8].copy_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
        bytes[at + 16..at + 20].copy_from_slice(&u32::try_from(value.len()).unwrap().to_le_bytes());
        bytes[at + 20..at + 22].copy_from_slice(&24u16.to_le_bytes());
        bytes[at + 24..at + 24 + value.len()].copy_from_slice(value);
        at += len;
    };
    let mut standard = [0u8; 72];
    standard[8..16].copy_from_slice(&1_000_000i64.to_le_bytes());
    standard[32..36].copy_from_slice(&0x20u32.to_le_bytes());
    push(0x10, &standard, &mut bytes);
    let units: Vec<u8> = "report.txt"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut name = vec![0u8; 66];
    name[..8].copy_from_slice(&Reference::new(5 | (5 << 48)).id().to_le_bytes());
    name[64] = 10;
    name[65] = 1;
    name.extend(units);
    push(0x30, &name, &mut bytes);
    push(DATA, &[7u8; 600], &mut bytes);
    // A non-resident named stream with data runs, to reach the run parser.
    let head = 72;
    let runs = [0x21u8, 0x10, 0x05, 0x00, 0x11, 0x08, 0x02, 0x00];
    let len = (head + runs.len()).next_multiple_of(8);
    bytes[at..at + 4].copy_from_slice(&DATA.to_le_bytes());
    bytes[at + 4..at + 8].copy_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
    bytes[at + 8] = 1;
    bytes[at + 32..at + 34].copy_from_slice(&72u16.to_le_bytes());
    bytes[at + 40..at + 48].copy_from_slice(&(1u64 << 16).to_le_bytes());
    bytes[at + 48..at + 56].copy_from_slice(&40_000u64.to_le_bytes());
    bytes[at + head..at + head + runs.len()].copy_from_slice(&runs);
    at += len;
    bytes[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes[24..28].copy_from_slice(&u32::try_from(at + 8).unwrap().to_le_bytes());
    // Fixups: the last two bytes of each 512 move to the array, the check value takes their place.
    bytes[48..50].copy_from_slice(&0xABCDu16.to_le_bytes());
    for i in 0..2 {
        let end = (i + 1) * STRIDE - 2;
        let original = [bytes[end], bytes[end + 1]];
        bytes[50 + 2 * i..52 + 2 * i].copy_from_slice(&original);
        bytes[end..end + 2].copy_from_slice(&0xABCDu16.to_le_bytes());
    }
    bytes
}

/// Everything the scan does with one record, without looking at the result.
fn read_record(disk: &[u8]) {
    let mut bytes = disk.to_vec();
    if !record::fix(&mut bytes) {
        return;
    }
    let Some(rec) = Record::parse(&bytes) else {
        return;
    };
    let _ = (rec.has_parts_outside(), rec.base.map(|b| b.id()));
    for attribute in rec.attributes() {
        let _ = (
            attribute.unnamed(),
            attribute.resident(),
            attribute.runs(),
            attribute.outside_size(),
        );
        if let Some(Fact::Name { name, .. }) = attribute.fact() {
            assert_eq!(name.len() % 2, 0);
        }
        if let Some(list) = attribute.resident() {
            let _ = record::listed_records(list);
        }
    }
}

#[test]
fn an_altered_mft_record_is_refused_or_skipped_never_a_panic() {
    let disk = disk_record();
    // The unaltered record reads: the case below is a mutation of something that works.
    let mut check = disk.clone();
    assert!(record::fix(&mut check));
    let rec = Record::parse(&check).expect("a record");
    let facts: Vec<_> = rec.attributes().filter_map(|a| a.fact()).collect();
    assert!(
        facts
            .iter()
            .any(|f| matches!(f, Fact::Name { name, .. } if name.len() == 20)),
        "the base record has its name: {facts:?}"
    );

    let mut rng = Rng(SEED ^ 0xA5A5);
    let mut cases = 0;
    for cut in 0..=disk.len() {
        no_panic("the MFT record reader", cases, || read_record(&disk[..cut]));
        cases += 1;
    }
    for _ in 0..4_000 {
        let mut bytes = disk.clone();
        alter(&mut rng, &mut bytes, 160);
        // Half the cases keep the fixups valid, so the attributes are reached.
        let mut readable = bytes.clone();
        for i in 0..2 {
            let end = (i + 1) * 512 - 2;
            readable[end..end + 2].copy_from_slice(&0xABCDu16.to_le_bytes());
        }
        readable[48..50].copy_from_slice(&0xABCDu16.to_le_bytes());
        let input = if rng.below(2) == 0 { bytes } else { readable };
        no_panic("the MFT record reader", cases, || read_record(&input));
        cases += 1;
    }
    assert!(cases >= 2_000, "only {cases} mutations ran");
}

#[test]
fn an_altered_folder_listing_is_refused_never_a_panic() {
    let listing = {
        let mut names = Vec::new();
        let mut entries = Vec::new();
        for i in 0..8u16 {
            let name = w(&format!("entry-{i}"));
            let off = u32::try_from(names.len()).unwrap();
            entries.push(RawEntry::new(
                0,
                off,
                u16::try_from(name.len()).unwrap(),
                0x20,
            ));
            names.extend(name);
        }
        DirListing {
            dir: 5,
            error: 0,
            fresh: false,
            entries,
            names,
        }
    };
    let mut disk = Vec::new();
    listing.encode(&mut disk);
    let mut rng = Rng(SEED ^ 0x5A5A);
    let mut cases = 0;
    let read = |bytes: &[u8]| {
        let mut rest = bytes;
        while let Some(l) = DirListing::decode(&mut rest) {
            assert!(
                l.entries
                    .iter()
                    .all(|e| l.name(e).len() == usize::from(e.name_len))
            );
            if rest.is_empty() {
                break;
            }
        }
    };
    for cut in 0..=disk.len() {
        no_panic("DirListing::decode", cases, || read(&disk[..cut]));
        cases += 1;
    }
    for _ in 0..2_000 {
        let mut bytes = disk.clone();
        alter(&mut rng, &mut bytes, 17);
        no_panic("DirListing::decode", cases, || read(&bytes));
        cases += 1;
    }
    assert!(cases >= 2_000, "only {cases} mutations ran");
}
