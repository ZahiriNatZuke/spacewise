//! Raw entries produced by the walk (T6) and the parser of the directory
//! records returned by `GetFileInformationByHandleEx`.

use crate::reparse::{self, ATTR_DIRECTORY, ATTR_REPARSE_POINT, ReparseKind, SkipReason};

/// Index of an entry in [`crate::walk::ScanResult::entries`].
pub type EntryId = u32;

/// Parent of the root entry.
pub const NO_PARENT: EntryId = EntryId::MAX;

/// Why a directory was listed but its subtree was cut (REQ-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TruncateReason {
    /// Deeper than [`crate::walk::ScanConfig::max_depth`].
    MaxDepth,
    /// Its full path would exceed [`crate::walk::ScanConfig::max_path_chars`].
    PathTooLong,
    /// The entry budget ([`crate::walk::ScanConfig::max_entries`]) ran out.
    TooManyEntries,
}

/// Outcome for an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryStatus {
    /// Listed (and entered, for directories).
    Ok,
    /// The directory could not be listed: «sin acceso» (REQ-004).
    AccessDenied,
    /// Directory listed but deliberately not entered (REQ-003).
    Skipped(SkipReason),
    /// Directory listed but its subtree was cut (REQ-061).
    Truncated(TruncateReason),
    /// Another Win32 error while opening or listing the directory.
    Error(u32),
}

/// One file or directory, with the metadata the enumeration already gives.
///
/// 72 bytes: the name lives in the scan's [`crate::names::NameArena`]
/// (`name_off`, `name_len`) and the 128-bit `FileId` is split in two `u64`
/// so the struct is 8-aligned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    /// Parent entry, or [`NO_PARENT`] for the root.
    pub parent: EntryId,
    /// Offset of the file name in the name arena (UTF-16, may be unpaired;
    /// the root holds its full path). While a directory batch is being
    /// parsed it is relative to the batch's own name buffer.
    pub name_off: u32,
    /// Length of the name in UTF-16 units.
    pub name_len: u16,
    /// `FILE_ATTRIBUTE_*` bits.
    pub attributes: u32,
    /// Reparse tag, or 0 when not a reparse point.
    pub reparse_tag: u32,
    /// `EndOfFile`: logical size in bytes.
    pub logical_size: u64,
    /// `AllocationSize`: bytes reserved on disk (T7 refines it).
    pub allocation_size: u64,
    pub(crate) file_id_lo: u64,
    pub(crate) file_id_hi: u64,
    /// `LastWriteTime` as a `FILETIME` value.
    pub last_write: i64,
    /// Outcome.
    pub status: EntryStatus,
}

impl RawEntry {
    /// An entry with the given links and attributes, `Ok` status and every
    /// size, time and id zero (set the public fields for the rest).
    #[must_use]
    pub const fn new(parent: EntryId, name_off: u32, name_len: u16, attributes: u32) -> Self {
        Self {
            parent,
            name_off,
            name_len,
            attributes,
            reparse_tag: 0,
            logical_size: 0,
            allocation_size: 0,
            file_id_lo: 0,
            file_id_hi: 0,
            last_write: 0,
            status: EntryStatus::Ok,
        }
    }

    /// `FileId` (128-bit on NTFS/ReFS; 64-bit zero-extended on the fallback).
    #[must_use]
    pub const fn file_id(&self) -> u128 {
        ((self.file_id_hi as u128) << 64) | self.file_id_lo as u128
    }

    /// Sets the `FileId`.
    pub const fn set_file_id(&mut self, id: u128) {
        self.file_id_lo = id as u64;
        self.file_id_hi = (id >> 64) as u64;
    }

    /// Directory attribute set (reparse points to folders included).
    #[must_use]
    pub const fn is_dir(&self) -> bool {
        self.attributes & ATTR_DIRECTORY != 0
    }

    /// Reparse attribute set.
    #[must_use]
    pub const fn is_reparse_point(&self) -> bool {
        self.attributes & ATTR_REPARSE_POINT != 0
    }

    /// Reparse kind, if any.
    #[must_use]
    pub const fn reparse_kind(&self) -> Option<ReparseKind> {
        reparse::kind(self.attributes, self.reparse_tag)
    }
}

/// Layout of the record class being parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    /// `FILE_ID_EXTD_DIR_INFO`.
    Extd,
    /// `FILE_ID_BOTH_DIR_INFO`.
    Both,
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// Parses the chained records of one batch and calls `f` for each entry,
/// skipping `.` and `..`. The names are appended to `names` (each entry
/// holds its offset into it). Malformed input stops the parse (never panics).
pub(crate) fn parse_records(
    bytes: &[u8],
    layout: Layout,
    names: &mut Vec<u16>,
    mut f: impl FnMut(RawEntry),
) {
    let (id_at, name_at) = match layout {
        Layout::Extd => (72, 88),
        Layout::Both => (96, 104),
    };
    let mut off = 0usize;
    loop {
        let Some(rec) = bytes.get(off..) else { return };
        let Some(entry) = parse_one(rec, layout, id_at, name_at, names) else {
            return;
        };
        let name = names.get(entry.name_off as usize..).unwrap_or(&[]);
        if name == [u16::from(b'.')] || name == [u16::from(b'.'); 2] {
            names.truncate(entry.name_off as usize);
        } else {
            f(entry);
        }
        match u32_at(rec, 0) {
            Some(0) | None => return,
            Some(next) => off = off.saturating_add(next as usize),
        }
    }
}

fn parse_one(
    rec: &[u8],
    layout: Layout,
    id_at: usize,
    name_at: usize,
    names: &mut Vec<u16>,
) -> Option<RawEntry> {
    let attributes = u32_at(rec, 56)?;
    let name_len = u32_at(rec, 60)? as usize;
    let tag_field = match layout {
        Layout::Extd => u32_at(rec, 68)?,
        // FILE_ID_BOTH_DIR_INFO carries the tag in EaSize for reparse points.
        Layout::Both => u32_at(rec, 64)?,
    };
    let file_id = match layout {
        Layout::Extd => u128::from_le_bytes(rec.get(id_at..id_at + 16)?.try_into().ok()?),
        Layout::Both => u128::from(u64_at(rec, id_at)?),
    };
    let raw_name = rec.get(name_at..name_at.checked_add(name_len)?)?;
    let logical_size = u64_at(rec, 40)?;
    let allocation_size = u64_at(rec, 48)?;
    let last_write = u64_at(rec, 24)? as i64;
    let name_off = u32::try_from(names.len()).ok()?;
    let units = raw_name.as_chunks::<2>().0;
    let name_len = u16::try_from(units.len()).unwrap_or(u16::MAX);
    names.extend(
        units
            .iter()
            .take(usize::from(name_len))
            .map(|c| u16::from_le_bytes(*c)),
    );
    Some(RawEntry {
        parent: NO_PARENT,
        name_off,
        name_len,
        attributes,
        reparse_tag: if attributes & ATTR_REPARSE_POINT != 0 {
            tag_field
        } else {
            0
        },
        logical_size,
        allocation_size,
        file_id_lo: file_id as u64,
        file_id_hi: (file_id >> 64) as u64,
        last_write,
        status: EntryStatus::Ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(layout: Layout, name: &str, attrs: u32, tag: u32, size: u64, last: bool) -> Vec<u8> {
        let (id_at, name_at) = match layout {
            Layout::Extd => (72, 88),
            Layout::Both => (96, 104),
        };
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let len = (name_at + wide.len()).next_multiple_of(8);
        let mut r = vec![0u8; len];
        let next = if last { 0 } else { len as u32 };
        r[0..4].copy_from_slice(&next.to_le_bytes());
        r[24..32].copy_from_slice(&7i64.to_le_bytes());
        r[40..48].copy_from_slice(&size.to_le_bytes());
        r[48..56].copy_from_slice(&size.next_multiple_of(4096).to_le_bytes());
        r[56..60].copy_from_slice(&attrs.to_le_bytes());
        r[60..64].copy_from_slice(&(wide.len() as u32).to_le_bytes());
        let tag_at = if layout == Layout::Extd { 68 } else { 64 };
        r[tag_at..tag_at + 4].copy_from_slice(&tag.to_le_bytes());
        r[id_at..id_at + 8].copy_from_slice(&42u64.to_le_bytes());
        r[name_at..name_at + wide.len()].copy_from_slice(&wide);
        r
    }

    fn parse(bytes: &[u8], layout: Layout) -> (Vec<RawEntry>, Vec<u16>) {
        let (mut out, mut names) = (Vec::new(), Vec::new());
        parse_records(bytes, layout, &mut names, |e| out.push(e));
        (out, names)
    }

    fn name_of(e: &RawEntry, names: &[u16]) -> String {
        let s = e.name_off as usize;
        String::from_utf16_lossy(&names[s..s + usize::from(e.name_len)])
    }

    #[test]
    fn size_of_raw_entry_is_72_bytes() {
        assert_eq!(std::mem::size_of::<RawEntry>(), 72);
    }

    #[test]
    fn parses_both_layouts_and_skips_dot_entries() {
        for layout in [Layout::Extd, Layout::Both] {
            let mut buf = record(layout, ".", ATTR_DIRECTORY, 0, 0, false);
            buf.extend(record(layout, "..", ATTR_DIRECTORY, 0, 0, false));
            buf.extend(record(layout, "a.txt", 0x20, 0x1234, 10, false));
            buf.extend(record(
                layout,
                "j",
                ATTR_DIRECTORY | ATTR_REPARSE_POINT,
                reparse::TAG_MOUNT_POINT,
                0,
                true,
            ));
            let (got, names) = parse(&buf, layout);
            assert_eq!(got.len(), 2, "{layout:?}");
            assert_eq!(names.len(), 6, "dot names are not kept");
            assert_eq!(name_of(&got[0], &names), "a.txt");
            assert_eq!(name_of(&got[1], &names), "j");
            assert_eq!(got[0].logical_size, 10);
            assert_eq!(got[0].allocation_size, 4096);
            assert_eq!(got[0].reparse_tag, 0, "tag ignored without the attribute");
            assert_eq!(got[0].file_id(), 42);
            assert_eq!(got[0].last_write, 7);
            assert_eq!(got[1].reparse_kind(), Some(ReparseKind::MountPoint));
            assert!(got[1].is_dir() && got[1].is_reparse_point());
        }
    }

    #[test]
    fn malformed_records_stop_without_panic() {
        let mut buf = record(Layout::Extd, "ok", 0x20, 0, 1, false);
        // Truncated second record and a name length pointing past the end.
        let mut bad = record(Layout::Extd, "zz", 0x20, 0, 1, true);
        bad[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
        buf.extend(&bad[..70]);
        assert_eq!(parse(&buf, Layout::Extd).0.len(), 1);
        assert!(parse(&[], Layout::Extd).0.is_empty());
        assert!(parse(&[1, 2, 3], Layout::Both).0.is_empty());
    }
}
