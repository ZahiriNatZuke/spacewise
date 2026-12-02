//! Hardlink attribution by `(VolumeSerial, FileId)` (REQ-008).
//!
//! The enumeration does not report the link count, so every file whose
//! `FileId` repeats within the scan is a hardlink group. Exactly one path of
//! each group keeps the bytes: the first one in ordinal order of its path
//! components (UTF-16 code units, root first), so two scans of the same tree
//! attribute the same path regardless of the order the parallel walk found
//! them in. The others are returned as duplicates and count 0 bytes.

use crate::cloud;
use crate::entry::{EntryId, NO_PARENT, RawEntry};

/// Result of the attribution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hardlinks {
    /// Entries that are not the owner of their group, ascending.
    pub duplicates: Vec<EntryId>,
    /// The volume gave no stable `FileId` (no volume serial): nothing was
    /// deduplicated (`HardlinksNotDeduplicated`).
    pub not_deduplicated: bool,
}

/// Compact sortable stand-in for a 128-bit id; collisions are resolved by
/// comparing the real ids, so it only bounds the transient memory (16 B/file).
const fn fold(id: u128) -> u64 {
    let lo = id as u64;
    let hi = (id >> 64) as u64;
    lo ^ hi.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Path components of `id` from the root down.
fn components(entries: &[RawEntry], id: EntryId) -> Vec<&[u16]> {
    let mut v = Vec::new();
    let mut cur = id;
    while cur != NO_PARENT {
        let Some(e) = entries.get(cur as usize) else {
            break;
        };
        v.push(&e.name[..]);
        cur = e.parent;
    }
    v.reverse();
    v
}

/// Finds the hardlink duplicates of a scan. `volume_serial` is
/// [`crate::walk::ScanResult::volume_serial`].
#[must_use]
pub fn attribute(entries: &[RawEntry], volume_serial: Option<u64>) -> Hardlinks {
    if volume_serial.is_none() {
        return Hardlinks {
            duplicates: Vec::new(),
            not_deduplicated: true,
        };
    }
    let mut keyed: Vec<(u64, u32)> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if e.is_dir() || e.file_id == 0 || cloud::is_cloud_only(e.attributes) {
            continue;
        }
        if let Ok(i) = u32::try_from(i) {
            keyed.push((fold(e.file_id), i));
        }
    }
    keyed.sort_unstable();

    let mut duplicates = Vec::new();
    let mut start = 0;
    while start < keyed.len() {
        let key = keyed[start].0;
        let end = start + keyed[start..].partition_point(|k| k.0 == key);
        if end - start > 1 {
            group(entries, &keyed[start..end], &mut duplicates);
        }
        start = end;
    }
    duplicates.sort_unstable();
    Hardlinks {
        duplicates,
        not_deduplicated: false,
    }
}

/// Splits one fold-bucket by real `FileId` and marks all but the first path.
fn group(entries: &[RawEntry], bucket: &[(u64, u32)], out: &mut Vec<EntryId>) {
    let mut ids: Vec<EntryId> = bucket.iter().map(|k| k.1).collect();
    ids.sort_unstable_by_key(|&i| entries[i as usize].file_id);
    let mut s = 0;
    while s < ids.len() {
        let fid = entries[ids[s] as usize].file_id;
        let e = s + ids[s..].partition_point(|&i| entries[i as usize].file_id == fid);
        if e - s > 1 {
            let mut members: Vec<(Vec<&[u16]>, EntryId)> = ids[s..e]
                .iter()
                .map(|&i| (components(entries, i), i))
                .collect();
            members.sort();
            out.extend(members.iter().skip(1).map(|m| m.1));
        }
        s = e;
    }
}
