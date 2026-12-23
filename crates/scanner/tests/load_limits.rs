//! REQ-010: a saved scan whose header lies about its sizes is refused without reserving the
//! memory it asks for. A counting allocator measures the peak while every field of the header,
//! and of the header of a block, is replaced by huge values.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "ffi/counting_alloc.rs"]
mod counting_alloc;

use std::fs;

use spacewise_scanner::persist::{self, HEADER_LEN, ScanMeta};
use spacewise_scanner::tree::{NodeFlags, NodeInfo, TreeBuilder};
use spacewise_scanner::volumes::VolumeClass;

#[global_allocator]
static ALLOC: counting_alloc::Counting = counting_alloc::Counting;

/// What loading a file of a few KB may reserve at most, whatever its header says.
const CEILING: usize = 64 * 1024 * 1024;
/// Bytes of the header of each block of the payload.
const BLOCK_HEADER: usize = 12;

#[test]
fn a_header_that_lies_about_sizes_never_reserves_what_it_asks_for() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.sws");
    let mut b = TreeBuilder::new();
    let name = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let info = |flags, logical| NodeInfo {
        flags,
        logical,
        on_disk: logical,
    };
    let root = b.add(None, &name(r"C:\"), info(NodeFlags::DIR, 0)).unwrap();
    for f in 0..40u64 {
        b.add(
            Some(root),
            &name(&format!("file-{f}.dat")),
            info(NodeFlags::NONE, f),
        )
        .unwrap();
    }
    let meta = ScanMeta {
        volume_serial: 1,
        letter: 'C',
        volume_class: VolumeClass::Fixed,
        usn_journal_id: None,
        last_usn: None,
        elevated: false,
        finished_at_ms: 1,
        elapsed_ms: 1,
        capacity: 1 << 40,
        free_bytes: 1 << 30,
    };
    persist::save(&good, &meta, &b.finish()).unwrap();
    let original = fs::read(&good).unwrap();
    assert!(persist::load(&good).is_ok());

    let probe = dir.path().join("probe.sws");
    let mut worst = 0usize;
    let mut cases = 0u32;
    // The largest count the format allows, one past it, and all bits set, as u32 and as u64.
    let huge: [&[u8]; 4] = [
        &persist::MAX_NODES.to_le_bytes(),
        &(persist::MAX_NODES + 1).to_le_bytes(),
        &u32::MAX.to_le_bytes(),
        &u64::MAX.to_le_bytes(),
    ];
    for at in 0..HEADER_LEN {
        for value in huge {
            if at + value.len() > HEADER_LEN {
                continue;
            }
            let mut bytes = original.clone();
            bytes[at..at + value.len()].copy_from_slice(value);
            fs::write(&probe, &bytes).unwrap();
            counting_alloc::reset_peak();
            let before = counting_alloc::peak();
            let _ = persist::load(&probe);
            let _ = persist::read_header(&probe);
            worst = worst.max(counting_alloc::peak().saturating_sub(before));
            cases += 1;
        }
    }
    println!("{cases} headers, worst peak {worst} bytes");
    // The header of the first block (raw, stored and method, four bytes each) follows the file
    // header. The smallest lie goes first, so a failure stops before reserving gigabytes.
    let block: [&[u8]; 3] = [
        &(2 * CEILING as u32).to_le_bytes(),
        &u32::MAX.to_le_bytes(),
        &0u32.to_le_bytes(),
    ];
    for value in block {
        for at in HEADER_LEN..HEADER_LEN + BLOCK_HEADER {
            if at + value.len() > HEADER_LEN + BLOCK_HEADER {
                continue;
            }
            let mut bytes = original.clone();
            bytes[at..at + value.len()].copy_from_slice(value);
            fs::write(&probe, &bytes).unwrap();
            counting_alloc::reset_peak();
            let before = counting_alloc::peak();
            assert!(persist::load(&probe).is_err(), "byte {at}: loaded");
            let peak = counting_alloc::peak().saturating_sub(before);
            assert!(
                peak < CEILING,
                "byte {at}: a block header that lies reserved {peak} bytes"
            );
        }
    }
    assert!(cases > 400, "only {cases} headers ran");
    assert!(
        worst < CEILING,
        "loading a few KB reserved {worst} bytes after a header that lies"
    );
}
