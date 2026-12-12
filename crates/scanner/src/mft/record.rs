//! Parser of NTFS file records, the 1 KiB (or 4 KiB) rows of the `$MFT`. Pure: it only sees
//! bytes. They come from a disk that may be damaged, so every offset is checked and nothing here
//! panics.

/// `$STANDARD_INFORMATION`.
const STANDARD_INFORMATION: u32 = 0x10;
/// `$ATTRIBUTE_LIST`.
pub const ATTRIBUTE_LIST: u32 = 0x20;
const FILE_NAME: u32 = 0x30;
/// `$DATA`.
pub const DATA: u32 = 0x80;
/// `$BITMAP`.
pub const BITMAP: u32 = 0xB0;
/// `$REPARSE_POINT`.
const REPARSE_POINT: u32 = 0xC0;
const END: u32 = u32::MAX;

/// The fixups protect every 512 bytes, whatever the sector size of the disk.
const STRIDE: usize = 512;
/// A name that only exists for DOS programs: the long one is in another attribute.
const NAMESPACE_DOS: u8 = 2;
/// Bits of the flags of an attribute: compressed (any method) and sparse.
const COMPRESSED_OR_SPARSE: u16 = 0x80FF;
/// Stream with the real contents of a file that Windows compressed as a whole (`compact /exe`,
/// Compact OS): its main one is an empty shell with the original length.
const WOF_STREAM: &str = "WofCompressedData";

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*b.get(at..)?.first_chunk()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*b.get(at..)?.first_chunk()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(*b.get(at..)?.first_chunk()?))
}

/// A file reference: record number (48 bits) and the sequence number that changes each time the
/// record is used for another file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    pub number: u64,
    pub sequence: u16,
}

impl Reference {
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self {
            number: raw & 0xFFFF_FFFF_FFFF,
            sequence: (raw >> 48) as u16,
        }
    }

    /// The file id Windows gives for it.
    #[must_use]
    pub const fn id(self) -> u64 {
        self.number | (self.sequence as u64) << 48
    }
}

/// Puts back the bytes that NTFS replaced at the end of each 512 bytes. `false` when the record
/// is not one, or it was read while it was being written.
pub fn fix(record: &mut [u8]) -> bool {
    if record.get(..4) != Some(b"FILE") {
        return false;
    }
    let (Some(at), Some(count)) = (u16_at(record, 4), u16_at(record, 6)) else {
        return false;
    };
    let (at, sectors) = (usize::from(at), record.len() / STRIDE);
    if usize::from(count) != sectors + 1 || at + 2 * usize::from(count) > STRIDE - 2 {
        return false;
    }
    let Some(check) = u16_at(record, at) else {
        return false;
    };
    for i in 0..sectors {
        let end = (i + 1) * STRIDE - 2;
        let Some(original) = u16_at(record, at + 2 * (i + 1)) else {
            return false;
        };
        if u16_at(record, end) != Some(check) {
            return false;
        }
        if let Some(slot) = record.get_mut(end..end + 2) {
            slot.copy_from_slice(&original.to_le_bytes());
        }
    }
    true
}

/// A record whose fixups are already undone.
#[derive(Debug, Clone, Copy)]
pub struct Record<'a> {
    bytes: &'a [u8],
    pub sequence: u16,
    pub is_dir: bool,
    /// The record this one continues (a file whose attributes do not fit in one record).
    pub base: Option<Reference>,
    first: usize,
}

impl<'a> Record<'a> {
    /// `None` when it is not a record or it is free.
    #[must_use]
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        const IN_USE: u16 = 1;
        const DIRECTORY: u16 = 2;
        if bytes.get(..4) != Some(b"FILE") {
            return None;
        }
        let flags = u16_at(bytes, 22)?;
        if flags & IN_USE == 0 {
            return None;
        }
        let base = u64_at(bytes, 32)?;
        let used = (u32_at(bytes, 24)? as usize).min(bytes.len());
        Some(Self {
            bytes: bytes.get(..used)?,
            sequence: u16_at(bytes, 16)?,
            is_dir: flags & DIRECTORY != 0,
            base: (base != 0).then(|| Reference::new(base)),
            first: usize::from(u16_at(bytes, 20)?),
        })
    }

    /// Its list of other records, or its reparse data, is outside the MFT.
    #[must_use]
    pub fn has_parts_outside(&self) -> bool {
        self.attributes()
            .any(|a| matches!(a.kind, ATTRIBUTE_LIST | REPARSE_POINT) && a.resident().is_none())
    }

    /// Its attributes; damaged ones end the list.
    pub fn attributes(&self) -> impl Iterator<Item = Attribute<'a>> + use<'a> {
        let mut rest = self.bytes.get(self.first..).unwrap_or(&[]);
        std::iter::from_fn(move || {
            let kind = u32_at(rest, 0)?;
            let len = u32_at(rest, 4)? as usize;
            if kind == END || len < 24 {
                return None;
            }
            let (bytes, after) = rest.split_at_checked(len)?;
            rest = after;
            Some(Attribute { kind, bytes })
        })
    }
}

/// One attribute of a record.
#[derive(Debug, Clone, Copy)]
pub struct Attribute<'a> {
    pub kind: u32,
    bytes: &'a [u8],
}

/// What the scan uses of an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact<'a> {
    /// Last write and `FILE_ATTRIBUTE_*`.
    Standard {
        last_write: i64,
        attributes: u32,
    },
    /// One name: UTF-16 units as bytes.
    Name {
        parent: Reference,
        name: &'a [u8],
    },
    /// Size of the contents.
    Size {
        logical: u64,
        allocated: u64,
    },
    /// What the contents take, when they are in [`WOF_STREAM`].
    Packed {
        allocated: u64,
    },
    ReparseTag(u32),
    /// The reparse data is outside the record, at the start of this cluster.
    ReparseAt {
        cluster: u64,
    },
}

impl<'a> Attribute<'a> {
    /// The main stream of its kind, not a named one.
    #[must_use]
    pub fn unnamed(&self) -> bool {
        self.bytes.get(9) == Some(&0)
    }

    /// Contents, when they are inside the record.
    #[must_use]
    pub fn resident(&self) -> Option<&'a [u8]> {
        if *self.bytes.get(8)? != 0 {
            return None;
        }
        let len = u32_at(self.bytes, 16)? as usize;
        let at = usize::from(u16_at(self.bytes, 20)?);
        self.bytes.get(at..at.checked_add(len)?)
    }

    /// `(first cluster of the stream covered, runs)`, when the contents are outside the record.
    #[must_use]
    pub fn runs(&self) -> Option<(u64, Vec<Run>)> {
        if *self.bytes.get(8)? != 1 {
            return None;
        }
        let first = u64_at(self.bytes, 16)?;
        let at = usize::from(u16_at(self.bytes, 32)?);
        Some((first, runs(self.bytes.get(at..)?)?))
    }

    /// Bytes of contents that are outside the record; only the first part of a stream has it.
    #[must_use]
    pub fn outside_size(&self) -> Option<u64> {
        (*self.bytes.get(8)? == 1 && u64_at(self.bytes, 16)? == 0)
            .then(|| u64_at(self.bytes, 48))
            .flatten()
    }

    fn is_named(&self, name: &str) -> bool {
        let named = || {
            let len = usize::from(*self.bytes.get(9)?) * 2;
            let at = usize::from(u16_at(self.bytes, 10)?);
            let units = self.bytes.get(at..at + len)?.as_chunks::<2>().0;
            Some(
                units
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .eq(name.encode_utf16()),
            )
        };
        named().unwrap_or(false)
    }

    /// Length of the stream and what it takes; only the first part of a stream has them.
    fn sizes(&self) -> Option<(u64, u64)> {
        if let Some(v) = self.resident() {
            let logical = v.len() as u64;
            // What a folder listing says of contents kept in the record.
            return Some((logical, logical.next_multiple_of(8)));
        }
        let logical = self.outside_size()?;
        let holes = u16_at(self.bytes, 12)? & COMPRESSED_OR_SPARSE != 0;
        Some((logical, u64_at(self.bytes, if holes { 64 } else { 40 })?))
    }

    /// What it says, if it is one of the attributes the scan reads.
    #[must_use]
    pub fn fact(&self) -> Option<Fact<'a>> {
        match self.kind {
            STANDARD_INFORMATION => {
                let v = self.resident()?;
                Some(Fact::Standard {
                    last_write: u64_at(v, 8)?.cast_signed(),
                    attributes: u32_at(v, 32)?,
                })
            }
            FILE_NAME => {
                let v = self.resident()?;
                if *v.get(65)? == NAMESPACE_DOS {
                    return None;
                }
                let len = usize::from(*v.get(64)?) * 2;
                Some(Fact::Name {
                    parent: Reference::new(u64_at(v, 0)?),
                    name: v.get(66..66 + len)?,
                })
            }
            DATA if self.unnamed() => {
                let (logical, allocated) = self.sizes()?;
                Some(Fact::Size { logical, allocated })
            }
            DATA if self.is_named(WOF_STREAM) => {
                let (_, allocated) = self.sizes()?;
                Some(Fact::Packed { allocated })
            }
            REPARSE_POINT => {
                if let Some(v) = self.resident() {
                    return Some(Fact::ReparseTag(u32_at(v, 0)?));
                }
                let (0, runs) = self.runs()? else { return None };
                let cluster = runs.first()?.cluster;
                Some(Fact::ReparseAt { cluster })
            }
            _ => None,
        }
    }
}

/// Consecutive clusters of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub cluster: u64,
    pub clusters: u64,
}

/// Decodes a run list. `None` when it is damaged or has holes (nothing read here may have them).
fn runs(mut b: &[u8]) -> Option<Vec<Run>> {
    let mut out = Vec::new();
    let mut at = 0i64;
    loop {
        let (&head, rest) = b.split_first()?;
        if head == 0 {
            return Some(out);
        }
        let (len_bytes, off_bytes) = (usize::from(head & 15), usize::from(head >> 4));
        if !(1..=8).contains(&len_bytes) || !(1..=8).contains(&off_bytes) {
            return None;
        }
        let (len, rest) = rest.split_at_checked(len_bytes)?;
        let (off, rest) = rest.split_at_checked(off_bytes)?;
        b = rest;
        let clusters = number(len, false);
        at = at.checked_add(number(off, true))?;
        if clusters <= 0 || at < 0 {
            return None;
        }
        out.push(Run {
            cluster: at.cast_unsigned(),
            clusters: clusters.cast_unsigned(),
        });
    }
}

/// Little-endian number of up to 8 bytes.
fn number(b: &[u8], signed: bool) -> i64 {
    let negative = signed && b.last().is_some_and(|&x| x & 0x80 != 0);
    let mut all = if negative { [0xFF; 8] } else { [0; 8] };
    for (to, from) in all.iter_mut().zip(b) {
        *to = *from;
    }
    i64::from_le_bytes(all)
}

/// Records named by the contents of an `$ATTRIBUTE_LIST`, each once.
#[must_use]
pub fn listed_records(mut list: &[u8]) -> Vec<Reference> {
    let mut out: Vec<Reference> = Vec::new();
    while let (Some(len), Some(raw)) = (u16_at(list, 4), u64_at(list, 16)) {
        let reference = Reference::new(raw);
        if !out.contains(&reference) {
            out.push(reference);
        }
        match list.get(usize::from(len)..) {
            Some(rest) if len >= 26 => list = rest,
            _ => break,
        }
    }
    out
}

#[cfg(test)]
pub(super) mod tests;
