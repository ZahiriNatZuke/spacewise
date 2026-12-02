//! Chunked list of [`RawEntry`] (REQ-041).
//!
//! Entries live in fixed-size blocks that never move, so growing the list
//! copies nothing: a single contiguous `Vec` that doubles would hold the old
//! and the new block at once (hundreds of MiB for a whole system volume).
//! Consuming the list frees each block as soon as it is drained, which lets
//! [`crate::tree::Tree::from_scan`] build the tree without the raw list and
//! the tree ever being fully alive together.

use std::ops::{Index, IndexMut};

use crate::entry::RawEntry;

/// log2 of the block size in entries (65 536 entries = 4.5 MiB).
const BLOCK_BITS: u32 = 16;
const BLOCK: usize = 1 << BLOCK_BITS;
const MASK: usize = BLOCK - 1;

/// Append-only list of entries in fixed blocks, indexed like a slice.
#[derive(Debug, Default)]
pub struct Entries {
    blocks: Vec<Vec<RawEntry>>,
    len: usize,
}

impl Entries {
    /// Empty list.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            blocks: Vec::new(),
            len: 0,
        }
    }

    /// Number of entries.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// No entries.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Appends one entry.
    pub fn push(&mut self, e: RawEntry) {
        if self.blocks.last().is_none_or(|b| b.len() == BLOCK) {
            // Only the last block is ever grown; earlier ones are full and final.
            if let Some(last) = self.blocks.last_mut() {
                last.shrink_to_fit();
            }
            self.blocks.push(Vec::new());
        }
        if let Some(b) = self.blocks.last_mut() {
            b.push(e);
            self.len += 1;
        }
    }

    /// Appends all of `v`, consuming it.
    pub fn extend_vec(&mut self, v: Vec<RawEntry>) {
        for e in v {
            self.push(e);
        }
    }

    /// Entry `i`, if it exists.
    #[must_use]
    pub fn get(&self, i: usize) -> Option<&RawEntry> {
        self.blocks.get(i >> BLOCK_BITS)?.get(i & MASK)
    }

    /// Mutable entry `i`, if it exists.
    pub fn get_mut(&mut self, i: usize) -> Option<&mut RawEntry> {
        self.blocks.get_mut(i >> BLOCK_BITS)?.get_mut(i & MASK)
    }

    /// Entries in order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &RawEntry> + '_ {
        self.blocks.iter().flat_map(|b| b.iter())
    }

    /// Mutable entries in order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut RawEntry> + '_ {
        self.blocks.iter_mut().flat_map(|b| b.iter_mut())
    }

    /// Keeps the first `n` entries.
    pub fn truncate(&mut self, n: usize) {
        if n >= self.len {
            return;
        }
        let keep = n.div_ceil(BLOCK);
        self.blocks.truncate(keep);
        if let Some(b) = self.blocks.last_mut() {
            b.truncate(n - ((keep - 1) << BLOCK_BITS));
        }
        self.len = n;
    }

    /// Releases the unused room of the last block.
    pub fn shrink_to_fit(&mut self) {
        if let Some(b) = self.blocks.last_mut() {
            b.shrink_to_fit();
        }
        self.blocks.shrink_to_fit();
    }

    /// Consumes the list; each block is freed once drained.
    pub fn drain_all(self) -> impl Iterator<Item = RawEntry> {
        self.blocks.into_iter().flatten()
    }
}

impl Index<usize> for Entries {
    type Output = RawEntry;
    fn index(&self, i: usize) -> &RawEntry {
        &self.blocks[i >> BLOCK_BITS][i & MASK]
    }
}

impl IndexMut<usize> for Entries {
    fn index_mut(&mut self, i: usize) -> &mut RawEntry {
        &mut self.blocks[i >> BLOCK_BITS][i & MASK]
    }
}

impl<'a> IntoIterator for &'a mut Entries {
    type Item = &'a mut RawEntry;
    type IntoIter = Box<dyn Iterator<Item = &'a mut RawEntry> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter_mut())
    }
}

impl FromIterator<RawEntry> for Entries {
    fn from_iter<I: IntoIterator<Item = RawEntry>>(it: I) -> Self {
        let mut e = Self::new();
        for x in it {
            e.push(x);
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::NO_PARENT;

    fn e(n: u32) -> RawEntry {
        RawEntry::new(NO_PARENT, n, 0, 0)
    }

    #[test]
    fn indexes_across_blocks_and_truncates() {
        let n = BLOCK * 2 + 5;
        let mut v: Entries = (0..n as u32).map(e).collect();
        assert_eq!(v.len(), n);
        assert_eq!(v[BLOCK].name_off, BLOCK as u32);
        assert!(v.get(n).is_none());
        v[n - 1].name_off = 7;
        assert_eq!(v.iter().last().map(|x| x.name_off), Some(7));
        v.truncate(BLOCK + 1);
        assert_eq!(v.len(), BLOCK + 1);
        assert_eq!(v.iter().count(), BLOCK + 1);
        v.truncate(BLOCK);
        assert_eq!(v.iter().count(), BLOCK);
        assert_eq!(v.drain_all().count(), BLOCK);
    }
}
