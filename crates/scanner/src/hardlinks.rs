//! Hardlink attribution by `(VolumeSerial, FileId)` (REQ-008).
//!
//! The enumeration does not report the link count, so every file whose
//! `FileId` repeats within the scan is a hardlink group. Exactly one path of
//! each group keeps the bytes: the first one in ordinal order of its path
//! components (UTF-16 code units, root first), so two scans of the same tree
//! attribute the same path regardless of the order the parallel walk found
//! them in. The others are returned as duplicates and count 0 bytes.

use crate::chunked::Entries;
use crate::cloud;
use crate::entry::{EntryId, NO_PARENT, RawEntry};
use crate::names::NameArena;

/// Result of the attribution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hardlinks {
    /// Entries that are not the owner of their group, ascending.
    pub duplicates: Vec<EntryId>,
    /// Every group with more than one path in the scan: its entries, owner first.
    pub groups: Vec<Vec<EntryId>>,
    /// The volume gave no stable `FileId` (no volume serial): nothing was
    /// deduplicated (`HardlinksNotDeduplicated`).
    pub not_deduplicated: bool,
}

/// Compact sortable stand-in for a 128-bit id; collisions are resolved by
/// comparing the real ids.
const fn fold(id: u128) -> u64 {
    let lo = id as u64;
    let hi = (id >> 64) as u64;
    lo ^ hi.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Largest prefilter: 2^27 bits per bitset (16 MiB each).
const MAX_FILTER_BITS: u32 = 27;
/// Smallest prefilter: 2^16 bits.
const MIN_FILTER_BITS: u32 = 16;

/// Slot of a folded id in a prefilter of `2^bits` slots.
const fn slot(folded: u64, bits: u32) -> usize {
    (folded.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize
}

/// Candidate for hardlink grouping: not a directory, with an id, with local data.
fn candidate(e: &RawEntry) -> bool {
    !e.is_dir() && e.file_id() != 0 && !cloud::is_cloud_only(e.attributes)
}

/// Indexes of the files whose folded id may repeat. Two bitsets (seen, seen
/// twice, 16 slots per file, at most 32 MiB in total) keep the sort below from holding 16 bytes
/// per file of the whole volume: only the (few) entries whose slot was hit
/// twice get a key, which includes every real duplicate.
fn repeated_candidates(entries: &Entries) -> Vec<(u64, u32)> {
    let bits = (entries.len().max(1) * 16)
        .next_power_of_two()
        .trailing_zeros()
        .clamp(MIN_FILTER_BITS, MAX_FILTER_BITS);
    let words = 1usize << (bits - 6);
    let mut seen = vec![0u64; words];
    let mut twice = vec![0u64; words];
    for e in entries.iter().filter(|e| candidate(e)) {
        let s = slot(fold(e.file_id()), bits);
        let (w, bit) = (s >> 6, 1u64 << (s & 63));
        if seen[w] & bit != 0 {
            twice[w] |= bit;
        }
        seen[w] |= bit;
    }
    drop(seen);
    let mut keyed = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if !candidate(e) {
            continue;
        }
        let folded = fold(e.file_id());
        let s = slot(folded, bits);
        if twice[s >> 6] & (1u64 << (s & 63)) != 0
            && let Ok(i) = u32::try_from(i)
        {
            keyed.push((folded, i));
        }
    }
    keyed
}

/// Path components of `id` from the root down.
fn components<'a>(entries: &Entries, names: &'a NameArena, id: EntryId) -> Vec<&'a [u16]> {
    let mut v = Vec::new();
    let mut cur = id;
    while cur != NO_PARENT {
        let Some(e) = entries.get(cur as usize) else {
            break;
        };
        v.push(names.get(e.name_off, e.name_len));
        cur = e.parent;
    }
    v.reverse();
    v
}

/// Finds the hardlink duplicates of a scan. `volume_serial` is
/// [`crate::walk::ScanResult::volume_serial`].
#[must_use]
pub fn attribute(entries: &Entries, names: &NameArena, volume_serial: Option<u64>) -> Hardlinks {
    if volume_serial.is_none() {
        return Hardlinks {
            duplicates: Vec::new(),
            groups: Vec::new(),
            not_deduplicated: true,
        };
    }
    let mut keyed = repeated_candidates(entries);
    keyed.sort_unstable();

    let mut duplicates = Vec::new();
    let mut groups = Vec::new();
    let mut start = 0;
    while start < keyed.len() {
        let key = keyed[start].0;
        let end = start + keyed[start..].partition_point(|k| k.0 == key);
        if end - start > 1 {
            group(
                entries,
                names,
                &keyed[start..end],
                &mut duplicates,
                &mut groups,
            );
        }
        start = end;
    }
    duplicates.sort_unstable();
    Hardlinks {
        duplicates,
        groups,
        not_deduplicated: false,
    }
}

/// Splits one fold-bucket by real `FileId` and marks all but the first path.
fn group(
    entries: &Entries,
    names: &NameArena,
    bucket: &[(u64, u32)],
    out: &mut Vec<EntryId>,
    groups: &mut Vec<Vec<EntryId>>,
) {
    let mut ids: Vec<EntryId> = bucket.iter().map(|k| k.1).collect();
    ids.sort_unstable_by_key(|&i| entries[i as usize].file_id());
    let mut s = 0;
    while s < ids.len() {
        let fid = entries[ids[s] as usize].file_id();
        let e = s + ids[s..].partition_point(|&i| entries[i as usize].file_id() == fid);
        if e - s > 1 {
            let mut members: Vec<(Vec<&[u16]>, EntryId)> = ids[s..e]
                .iter()
                .map(|&i| (components(entries, names, i), i))
                .collect();
            members.sort();
            out.extend(members.iter().skip(1).map(|m| m.1));
            groups.push(members.iter().map(|m| m.1).collect());
        }
        s = e;
    }
}
