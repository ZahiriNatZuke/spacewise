//! Chunked arena of UTF-16 names shared by the walk and the tree (REQ-041).
//!
//! Names are appended to fixed-size chunks and never move, so growing the
//! arena never copies more than one chunk (no transient double buffer) and a name costs exactly
//! its UTF-16 units: no per-name allocation or heap header. A name is
//! addressed by a `u32` offset (`chunk << CHUNK_BITS | position`) and a `u16`
//! length; a name never straddles two chunks.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

/// log2 of the chunk size in UTF-16 units (1 Mi units = 2 MiB).
const CHUNK_BITS: u32 = 20;
const CHUNK_UNITS: usize = 1 << CHUNK_BITS;

/// Append-only chunked arena of UTF-16 names.
#[derive(Debug, Clone, Default)]
pub struct NameArena {
    chunks: Vec<Vec<u16>>,
}

impl NameArena {
    /// Empty arena.
    #[must_use]
    pub const fn new() -> Self {
        Self { chunks: Vec::new() }
    }

    /// Appends `name` (cut to `u16::MAX` units) and returns its offset and
    /// stored length, or `None` when the 32-bit offset space is exhausted.
    pub fn push(&mut self, name: &[u16]) -> Option<(u32, u16)> {
        let name = &name[..name.len().min(usize::from(u16::MAX))];
        let fits = self
            .chunks
            .last()
            .is_some_and(|c| c.len() + name.len() <= CHUNK_UNITS);
        if !fits {
            if self.chunks.len() > (u32::MAX >> CHUNK_BITS) as usize {
                return None;
            }
            // Only the last chunk is ever grown; earlier ones are final.
            if let Some(last) = self.chunks.last_mut() {
                last.shrink_to_fit();
            }
            // Grows by doubling up to `CHUNK_UNITS`, so a small scan does not
            // pay for a whole chunk.
            self.chunks.push(Vec::new());
        }
        let idx = self.chunks.len() - 1;
        let chunk = self.chunks.last_mut()?;
        let pos = chunk.len();
        chunk.extend_from_slice(name);
        let off = u32::try_from((idx << CHUNK_BITS) | pos).ok()?;
        Some((off, u16::try_from(name.len()).unwrap_or(u16::MAX)))
    }

    /// The name stored at `off` with length `len` (empty when out of range).
    #[must_use]
    pub fn get(&self, off: u32, len: u16) -> &[u16] {
        let (idx, pos) = (
            (off >> CHUNK_BITS) as usize,
            off as usize & (CHUNK_UNITS - 1),
        );
        self.chunks
            .get(idx)
            .and_then(|c| c.get(pos..pos + usize::from(len)))
            .unwrap_or(&[])
    }

    /// Name as an `OsString` (lossless).
    #[must_use]
    pub fn os(&self, off: u32, len: u16) -> OsString {
        OsString::from_wide(self.get(off, len))
    }

    /// Releases the slack of the last chunk.
    pub fn shrink_to_fit(&mut self) {
        if let Some(last) = self.chunks.last_mut() {
            last.shrink_to_fit();
        }
        self.chunks.shrink_to_fit();
    }

    /// Bytes reserved by the arena (capacity, not length).
    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.chunks.iter().map(Vec::capacity).sum::<usize>() * std::mem::size_of::<u16>()
            + self.chunks.capacity() * std::mem::size_of::<Vec<u16>>()
    }

    /// Total UTF-16 units stored.
    #[must_use]
    pub fn units(&self) -> usize {
        self.chunks.iter().map(Vec::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn names_round_trip_across_chunks() {
        let mut a = NameArena::new();
        let big = vec![7u16; 60_000];
        let mut got = Vec::new();
        for i in 0..40 {
            let n = if i % 2 == 0 { big.clone() } else { w("abc") };
            got.push((a.push(&n).unwrap(), n));
        }
        assert!(a.chunks.len() > 1);
        for ((off, len), n) in got {
            assert_eq!(a.get(off, len), &n[..]);
        }
        assert_eq!(a.get(u32::MAX, 3), &[] as &[u16]);
    }

    #[test]
    fn overlong_names_are_cut() {
        let mut a = NameArena::new();
        let (off, len) = a.push(&vec![1u16; 70_000]).unwrap();
        assert_eq!(usize::from(len), usize::from(u16::MAX));
        assert_eq!(a.get(off, len).len(), usize::from(u16::MAX));
    }
}
