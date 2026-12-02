//! Logical and on-disk sizes per entry (REQ-007, REQ-008, REQ-009, REQ-010).
//!
//! Everything comes from what the T6 enumeration already returned
//! (`EndOfFile`, `AllocationSize`, attributes, `FileId`): no file is opened.
//! On NTFS `AllocationSize` already reflects compression and sparse holes, so
//! the compressed and sparse cases need no extra call; the opt-in plan B is
//! [`crate::ffi::size::compressed_file_size`].

use crate::chunked::Entries;
use crate::cloud;
use crate::entry::{NO_PARENT, RawEntry};
use crate::hardlinks;
use crate::walk::ScanResult;

/// `FILE_ATTRIBUTE_SPARSE_FILE`.
pub const ATTR_SPARSE: u32 = 0x200;
/// `FILE_ATTRIBUTE_COMPRESSED`.
pub const ATTR_COMPRESSED: u32 = 0x800;

/// Marks on an entry's size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SizeFlags(u8);

impl SizeFlags {
    /// Not the owner of its hardlink group: 0 bytes attributed.
    pub const HARDLINK: Self = Self(1);
    /// Cloud file with no local copy: 0 local bytes, never opened.
    pub const CLOUD_ONLY: Self = Self(2);
    /// NTFS sparse file.
    pub const SPARSE: Self = Self(4);
    /// NTFS compressed file.
    pub const COMPRESSED: Self = Self(8);

    /// True when every bit of `other` is set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Sizes of one entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntrySize {
    /// Logical bytes attributed to this path (0 for hardlink duplicates and
    /// cloud-only files).
    pub logical: u64,
    /// Bytes on disk attributed to this path (same rules).
    pub on_disk: u64,
    /// `EndOfFile` as reported, for display.
    pub reported_logical: u64,
    /// Marks.
    pub flags: SizeFlags,
}

/// Sizes of a whole scan, index-aligned with [`ScanResult::entries`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SizeReport {
    /// One per entry (directories carry 0: use [`subtree_totals`]).
    pub sizes: Vec<EntrySize>,
    /// The volume has no stable `FileId`: hardlinks were not deduplicated
    /// (`HardlinksNotDeduplicated`).
    pub hardlinks_not_deduplicated: bool,
}

/// Size of a single entry before hardlink attribution.
#[must_use]
pub fn entry_size(e: &RawEntry) -> EntrySize {
    if e.is_dir() {
        return EntrySize::default();
    }
    let mut flags = SizeFlags::default();
    if e.attributes & ATTR_SPARSE != 0 {
        flags = flags.with(SizeFlags::SPARSE);
    }
    if e.attributes & ATTR_COMPRESSED != 0 {
        flags = flags.with(SizeFlags::COMPRESSED);
    }
    if cloud::is_cloud_only(e.attributes) {
        return EntrySize {
            logical: 0,
            on_disk: 0,
            reported_logical: e.logical_size,
            flags: flags.with(SizeFlags::CLOUD_ONLY),
        };
    }
    EntrySize {
        logical: e.logical_size,
        on_disk: e.allocation_size,
        reported_logical: e.logical_size,
        flags,
    }
}

/// Computes the sizes of every entry of a scan, deduplicating hardlinks.
#[must_use]
pub fn compute(scan: &ScanResult) -> SizeReport {
    let mut sizes: Vec<EntrySize> = scan.entries.iter().map(entry_size).collect();
    let links = hardlinks::attribute(&scan.entries, &scan.names, scan.volume_serial);
    for &id in &links.duplicates {
        if let Some(s) = sizes.get_mut(id as usize) {
            s.logical = 0;
            s.on_disk = 0;
            s.flags = s.flags.with(SizeFlags::HARDLINK);
        }
    }
    SizeReport {
        sizes,
        hardlinks_not_deduplicated: links.not_deduplicated,
    }
}

/// Per-entry `(logical, on_disk)` including the subtree. Relies on parents
/// coming before their children, which the walk guarantees.
#[must_use]
pub fn subtree_totals(entries: &Entries, report: &SizeReport) -> Vec<(u64, u64)> {
    let mut totals: Vec<(u64, u64)> = report
        .sizes
        .iter()
        .map(|s| (s.logical, s.on_disk))
        .collect();
    for i in (0..entries.len().min(totals.len())).rev() {
        let p = entries[i].parent;
        if p != NO_PARENT && (p as usize) < i {
            let (l, d) = totals[i];
            totals[p as usize].0 += l;
            totals[p as usize].1 += d;
        }
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::EntryStatus;

    fn file(attrs: u32, logical: u64, alloc: u64) -> RawEntry {
        RawEntry {
            parent: 0,
            name_off: 0,
            name_len: 1,
            attributes: attrs,
            reparse_tag: 0,
            logical_size: logical,
            allocation_size: alloc,
            file_id_lo: 7,
            file_id_hi: 0,
            last_write: 0,
            status: EntryStatus::Ok,
        }
    }

    #[test]
    fn plain_file_keeps_both_sizes() {
        let s = entry_size(&file(0x20, 1, 4096));
        assert_eq!((s.logical, s.on_disk), (1, 4096));
    }

    #[test]
    fn cloud_file_counts_zero_local_bytes_but_keeps_reported_size() {
        for a in [0x40_0000, 0x4_0000, 0x1000] {
            let s = entry_size(&file(a, 500, 500));
            assert_eq!((s.logical, s.on_disk, s.reported_logical), (0, 0, 500));
            assert!(s.flags.contains(SizeFlags::CLOUD_ONLY));
        }
    }

    #[test]
    fn sparse_and_compressed_are_flagged_and_use_allocation() {
        let s = entry_size(&file(ATTR_SPARSE | ATTR_COMPRESSED, 1 << 30, 1 << 20));
        assert_eq!(s.on_disk, 1 << 20);
        assert!(s.flags.contains(SizeFlags::SPARSE) && s.flags.contains(SizeFlags::COMPRESSED));
    }
}
