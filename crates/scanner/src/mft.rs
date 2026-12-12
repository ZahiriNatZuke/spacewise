//! Scan of a whole NTFS volume from its MFT (REQ-094).
//!
//! Two halves that run in different processes:
//!
//! - [`produce`] runs in the elevated helper. `FSCTL_ENUM_USN_DATA` gives every folder of the
//!   volume at once, without walking paths; each folder is then listed by its id, which is where
//!   the names, sizes, attributes and ids of its entries come from (the MFT enumeration has no
//!   sizes and only one name per file, so it cannot see hardlinks). Folders are sent parents
//!   first.
//! - [`Assembler`] runs in the app, without admin. It turns the listings into the very same
//!   [`ScanResult`] the directory walk gives, with the same decisions about reparse points, so
//!   [`crate::tree::Tree::from_scan`] and everything after it do not know which scan it was.
//!
//! A listing travels as bytes ([`DirListing::encode`]); [`DirListing::decode`] validates every
//! length and never panics.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rayon::prelude::*;

use crate::cancel::CancelToken;
use crate::categorize::{self, Category};
use crate::chunked::Entries;
use crate::entry::{
    EntryId, EntryStatus, Layout, NO_PARENT, RawEntry, TruncateReason, parse_records,
};
use crate::ffi::dir::{self, InfoClass};
use crate::ffi::volume::VolumeHandle;
use crate::names::NameArena;
use crate::progress::{Clock, ProgressSink, Reporter, TopSlot};
use crate::reparse::{self, ATTR_DIRECTORY, ATTR_RECALL_ON_OPEN, Decision};
use crate::walk::{DEFAULT_MAX_DEPTH, MAX_PATH_CHARS, ScanResult, to_extended};

/// Bytes of one buffer of the MFT enumeration and of one folder listing.
const BUFFER_BYTES: usize = 64 * 1024;
/// Folders listed in parallel before their listings are sent, in order.
const CHUNK: usize = 1024;
/// Fixed part of an encoded entry.
const RECORD_BYTES: usize = 42;
const HEADER_BYTES: usize = 17;

/// The direct entries of one folder.
#[derive(Debug, Clone, Default)]
pub struct DirListing {
    /// File id of the folder.
    pub dir: u64,
    /// Win32 error when the folder could not be listed (0 = listed).
    pub error: u32,
    /// The folder was created, renamed or moved since the saved scan: nothing a saved tree
    /// holds under its name is about it (only the USN rescan sets it).
    pub fresh: bool,
    /// Entries; `name_off` points into [`Self::names`] and `parent` is unused.
    pub entries: Vec<RawEntry>,
    /// Names of the entries.
    pub names: Vec<u16>,
}

impl DirListing {
    /// Name of one of [`Self::entries`].
    #[must_use]
    pub fn name(&self, e: &RawEntry) -> &[u16] {
        let start = e.name_off as usize;
        self.names
            .get(start..start + usize::from(e.name_len))
            .unwrap_or(&[])
    }

    /// Appends the listing to `out`.
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.reserve(HEADER_BYTES + self.entries.len() * RECORD_BYTES + self.names.len() * 2);
        out.extend_from_slice(&self.dir.to_le_bytes());
        out.extend_from_slice(&self.error.to_le_bytes());
        out.push(u8::from(self.fresh));
        let count = u32::try_from(self.entries.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&count.to_le_bytes());
        for e in &self.entries {
            let name = self.name(e);
            out.extend_from_slice(&(e.file_id() as u64).to_le_bytes());
            out.extend_from_slice(&e.attributes.to_le_bytes());
            out.extend_from_slice(&e.reparse_tag.to_le_bytes());
            out.extend_from_slice(&e.logical_size.to_le_bytes());
            out.extend_from_slice(&e.allocation_size.to_le_bytes());
            out.extend_from_slice(&e.last_write.to_le_bytes());
            out.extend_from_slice(&u16::try_from(name.len()).unwrap_or(0).to_le_bytes());
            for unit in name {
                out.extend_from_slice(&unit.to_le_bytes());
            }
        }
    }

    /// Reads one listing from the front of `bytes` and moves `bytes` past it. `None` when the
    /// bytes are not a whole listing.
    pub fn decode(bytes: &mut &[u8]) -> Option<Self> {
        let dir = u64::from_le_bytes(take(bytes)?);
        let error = u32::from_le_bytes(take(bytes)?);
        let [fresh] = take(bytes)?;
        let count = u32::from_le_bytes(take(bytes)?) as usize;
        // A count that the remaining bytes cannot hold is refused before anything is reserved.
        if count.checked_mul(RECORD_BYTES)? > bytes.len() {
            return None;
        }
        let mut listing = Self {
            dir,
            error,
            fresh: fresh != 0,
            entries: Vec::with_capacity(count),
            names: Vec::new(),
        };
        for _ in 0..count {
            let file_id = u64::from_le_bytes(take(bytes)?);
            let attributes = u32::from_le_bytes(take(bytes)?);
            let reparse_tag = u32::from_le_bytes(take(bytes)?);
            let logical_size = u64::from_le_bytes(take(bytes)?);
            let allocation_size = u64::from_le_bytes(take(bytes)?);
            let last_write = i64::from_le_bytes(take(bytes)?);
            let name_len = u16::from_le_bytes(take(bytes)?);
            let (raw, rest) = bytes.split_at_checked(usize::from(name_len) * 2)?;
            *bytes = rest;
            let name_off = u32::try_from(listing.names.len()).ok()?;
            listing.names.extend(
                raw.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c)),
            );
            let mut e = RawEntry::new(NO_PARENT, name_off, name_len, attributes);
            e.reparse_tag = reparse_tag;
            e.logical_size = logical_size;
            e.allocation_size = allocation_size;
            e.last_write = last_write;
            e.set_file_id(u128::from(file_id));
            listing.entries.push(e);
        }
        Some(listing)
    }
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = bytes.split_first_chunk::<N>()?;
    *bytes = rest;
    Some(*head)
}

/// The fields of a `USN_RECORD_V2` that the scan and the rescan use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsnRecord {
    pub file_id: u64,
    pub parent_id: u64,
    /// `USN_REASON_*` bits; zero in the MFT enumeration.
    pub reason: u32,
    pub attributes: u32,
}

impl UsnRecord {
    /// The record is about a folder.
    #[must_use]
    pub const fn is_dir(&self) -> bool {
        self.attributes & ATTR_DIRECTORY != 0
    }
}

/// Splits an output buffer of the two USN control codes into its leading `u64` (the next start)
/// and its records. Malformed input ends the list and never panics; a record of another version
/// is an error, because skipping it would lose a change without notice.
///
/// # Errors
/// The buffer has no header or holds a record that is not version 2.
pub fn parse_usn(bytes: &[u8]) -> io::Result<(u64, Vec<UsnRecord>)> {
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_owned());
    let u64_at = |b: &[u8], at: usize| {
        b.get(at..at + 8)
            .and_then(|s| s.try_into().ok())
            .map(u64::from_le_bytes)
    };
    let u32_at = |b: &[u8], at: usize| {
        b.get(at..at + 4)
            .and_then(|s| s.try_into().ok())
            .map(u32::from_le_bytes)
    };
    let next = u64_at(bytes, 0).ok_or_else(|| bad("USN buffer without a header"))?;
    let mut records = Vec::new();
    let mut rest = bytes.get(8..).unwrap_or(&[]);
    while !rest.is_empty() {
        let len = u32_at(rest, 0).ok_or_else(|| bad("cut USN record"))? as usize;
        let version = u32_at(rest, 4).ok_or_else(|| bad("cut USN record"))? & 0xFFFF;
        if version != 2 {
            return Err(bad("USN record of an unknown version"));
        }
        let (Some(record), Some(after)) = (rest.get(..len), rest.get(len..)) else {
            return Err(bad("cut USN record"));
        };
        let (Some(file_id), Some(parent_id), Some(reason), Some(attributes)) = (
            u64_at(record, 8),
            u64_at(record, 16),
            u32_at(record, 40),
            u32_at(record, 52),
        ) else {
            return Err(bad("short USN record"));
        };
        records.push(UsnRecord {
            file_id,
            parent_id,
            reason,
            attributes,
        });
        rest = after;
    }
    Ok((next, records))
}

/// Lists one folder by id. A folder that cannot be opened or read gives a listing with the error.
#[must_use]
pub fn list_folder(volume: &VolumeHandle, id: u64) -> DirListing {
    let mut listing = DirListing {
        dir: id,
        ..DirListing::default()
    };
    let handle = match volume.open_dir_by_id(id) {
        Ok(h) => h,
        Err(code) => {
            listing.error = code;
            return listing;
        }
    };
    let mut buf = vec![0u64; BUFFER_BYTES / 8];
    loop {
        match handle.read_batch(InfoClass::IdExtdDirectory, &mut buf) {
            Ok(true) => {
                let DirListing { entries, names, .. } = &mut listing;
                parse_records(dir::as_bytes(&buf), Layout::Extd, names, |e| {
                    entries.push(e);
                });
            }
            Ok(false) => return listing,
            Err(code) => {
                listing.error = code;
                return listing;
            }
        }
    }
}

/// `(file id, parent id)` of every folder in the MFT.
fn folders_of(volume: &VolumeHandle, cancel: &CancelToken) -> io::Result<Vec<(u64, u64)>> {
    let mut buf = vec![0u64; BUFFER_BYTES / 8];
    let mut start = 0u64;
    let mut out = Vec::new();
    while !cancel.is_cancelled() {
        let Some(n) = volume.enum_usn(start, &mut buf)? else {
            break;
        };
        let (next, records) = parse_usn(dir::as_bytes(&buf).get(..n).unwrap_or(&[]))?;
        out.extend(
            records
                .iter()
                // Opening a folder that needs a recall would download it: the walk skips it too.
                .filter(|r| r.is_dir() && r.attributes & ATTR_RECALL_ON_OPEN == 0)
                .map(|r| (r.file_id, r.parent_id)),
        );
        // The enumeration only moves forward; anything else would loop for ever.
        if next <= start {
            break;
        }
        start = next;
    }
    Ok(out)
}

/// Ids of the folders reachable from `root`, parents always before their children.
#[must_use]
pub fn parents_first(mut folders: Vec<(u64, u64)>, root: u64) -> Vec<u64> {
    // The root is its own parent in the MFT.
    folders.retain(|&(id, _)| id != root);
    folders.sort_unstable_by_key(|&(id, parent)| (parent, id));
    folders.dedup();
    let mut order = Vec::with_capacity(folders.len() + 1);
    order.push(root);
    let mut at = 0;
    while let Some(&parent) = order.get(at) {
        at += 1;
        let from = folders.partition_point(|&(_, p)| p < parent);
        let children = folders.get(from..).unwrap_or(&[]);
        order.extend(
            children
                .iter()
                .take_while(|&&(_, p)| p == parent)
                .map(|&(id, _)| id),
        );
    }
    order
}

/// Lists `ids` in parallel and hands the listings to `emit` in the order of `ids`. Stops when
/// `emit` returns `false` or the token is cancelled; returns whether it got to the end.
pub fn list_all(
    volume: &VolumeHandle,
    ids: &[u64],
    cancel: &CancelToken,
    emit: &mut dyn FnMut(DirListing) -> bool,
) -> bool {
    for chunk in ids.chunks(CHUNK) {
        if cancel.is_cancelled() {
            return false;
        }
        let listed: Vec<DirListing> = chunk
            .par_iter()
            .map(|&id| list_folder(volume, id))
            .collect();
        for listing in listed {
            if !emit(listing) {
                return false;
            }
        }
    }
    true
}

/// The elevated half: lists every folder of the volume, parents first.
///
/// # Errors
/// The volume cannot be opened (it needs admin) or its MFT cannot be read.
pub fn produce(
    letter: char,
    cancel: &CancelToken,
    emit: &mut dyn FnMut(DirListing) -> bool,
) -> io::Result<bool> {
    let volume = VolumeHandle::open_volume(letter)?;
    let (_, root) = root_identity(letter)?;
    let ids = parents_first(folders_of(&volume, cancel)?, root);
    Ok(list_all(&volume, &ids, cancel, emit))
}

/// [`folder_identity`] of the root folder of a drive.
///
/// # Errors
/// As [`folder_identity`].
pub fn root_identity(letter: char) -> io::Result<(u64, u64)> {
    folder_identity(Path::new(&format!(r"{letter}:\")))
}

/// `(volume serial, file id)` of a folder. Needs no admin.
///
/// # Errors
/// The folder cannot be opened, or the file system has no ids.
pub fn folder_identity(folder: &Path) -> io::Result<(u64, u64)> {
    let path = to_extended(folder);
    let root =
        dir::open_dir(&path).map_err(|code| io::Error::from_raw_os_error(code.cast_signed()))?;
    root.id_info()
        .ok_or_else(|| io::Error::other("the volume has no file ids"))
}

/// Where the children of a folder go: its entry, its category and the top-level row it adds to.
#[derive(Clone, Copy)]
struct Place {
    entry: EntryId,
    category: Category,
    slot: u16,
    depth: u32,
    /// Length of the extended path, without the NUL.
    path_chars: usize,
}

const NO_SLOT: u16 = u16::MAX;

/// The unprivileged half: turns listings into a [`ScanResult`].
pub struct Assembler<'a> {
    entries: Entries,
    names: NameArena,
    places: std::collections::HashMap<u64, Place>,
    slots: Vec<Arc<TopSlot>>,
    reporter: Reporter<'a>,
    root: u64,
    serial: u64,
}

impl<'a> Assembler<'a> {
    /// `root_path` is the path the directory walk would use as the name of the root (`C:\`);
    /// `serial` and `root` come from [`root_identity`].
    #[must_use]
    pub fn new(
        root_path: &str,
        serial: u64,
        root: u64,
        progress: &'a dyn ProgressSink,
        clock: &'a dyn Clock,
        interval: Duration,
    ) -> Self {
        let name: Vec<u16> = root_path.encode_utf16().collect();
        let mut names = NameArena::new();
        let (off, len) = names.push(&name).unwrap_or((0, 0));
        let place = Place {
            entry: 0,
            category: categorize::classify_root(&name),
            slot: NO_SLOT,
            depth: 0,
            path_chars: name.len() + r"\\?\".len(),
        };
        Self {
            entries: std::iter::once(RawEntry::new(NO_PARENT, off, len, ATTR_DIRECTORY)).collect(),
            names,
            places: std::iter::once((root, place)).collect(),
            slots: Vec::new(),
            reporter: Reporter::new(progress, clock, interval),
            root,
            serial,
        }
    }

    /// Adds the entries of one folder. A folder that no earlier listing showed (it is inside a
    /// folder that is not entered, or it was created meanwhile) and a repeated one are ignored.
    pub fn add(&mut self, mut listing: DirListing) {
        let Some(place) = self.places.remove(&listing.dir) else {
            return;
        };
        if listing.error != 0 {
            let status = if listing.error == dir::ERROR_ACCESS_DENIED {
                self.reporter.add_denied();
                EntryStatus::AccessDenied
            } else {
                EntryStatus::Error(listing.error)
            };
            self.set_status(place.entry, status);
        }
        let top = listing.dir == self.root;
        let (mut dirs, mut logical, mut allocated) = (0u64, 0u64, 0u64);
        let mut by_category = [0u64; 8];
        let mut added = 0u64;
        let names = std::mem::take(&mut listing.names);
        for mut e in listing.entries.drain(..) {
            let start = e.name_off as usize;
            let name = names
                .get(start..start + usize::from(e.name_len))
                .unwrap_or(&[]);
            let id = EntryId::try_from(self.entries.len()).unwrap_or(NO_PARENT);
            let pushed = if id >= NO_PARENT - 1 {
                None
            } else {
                self.names.push(name)
            };
            let Some((off, len)) = pushed else {
                self.set_status(
                    place.entry,
                    EntryStatus::Truncated(TruncateReason::TooManyEntries),
                );
                break;
            };
            e.parent = place.entry;
            e.name_off = off;
            e.name_len = len;
            let category = if e.is_dir() {
                categorize::classify_dir(place.category, name)
            } else {
                categorize::classify_file(place.category, name)
            };
            let slot = if top {
                let initial = if e.is_dir() { 0 } else { e.allocation_size };
                let index = self.slots.len();
                self.slots.push(self.reporter.register_top(
                    String::from_utf16_lossy(name),
                    initial,
                    category,
                ));
                u16::try_from(index).unwrap_or(NO_SLOT)
            } else {
                place.slot
            };
            // The root already ends in a separator.
            let path_chars = place.path_chars + usize::from(!top) + name.len();
            if e.is_dir() {
                dirs += 1;
                match reparse::decide(e.attributes, e.reparse_tag) {
                    Decision::Skip(reason) => e.status = EntryStatus::Skipped(reason),
                    Decision::Enter if place.depth >= DEFAULT_MAX_DEPTH => {
                        e.status = EntryStatus::Truncated(TruncateReason::MaxDepth);
                    }
                    Decision::Enter if path_chars >= MAX_PATH_CHARS => {
                        e.status = EntryStatus::Truncated(TruncateReason::PathTooLong);
                    }
                    Decision::Enter => {
                        let child = Place {
                            entry: id,
                            category,
                            slot,
                            depth: place.depth + 1,
                            path_chars,
                        };
                        self.places.insert(e.file_id() as u64, child);
                    }
                }
            } else if self.reporter.first_sight(e.file_id()) {
                logical = logical.saturating_add(e.logical_size);
                allocated = allocated.saturating_add(e.allocation_size);
                if let Some(total) = by_category.get_mut(category.bar_index()) {
                    *total = total.saturating_add(e.allocation_size);
                }
            }
            self.entries.push(e);
            added += 1;
        }
        self.reporter.add(added, dirs, logical, allocated);
        self.reporter.add_categories(&by_category);
        if !top && let Some(slot) = self.slots.get(usize::from(place.slot)) {
            slot.add(allocated, &by_category);
        }
        if top {
            self.reporter.emit(false, false);
        } else {
            self.reporter.tick(String::new);
        }
    }

    fn set_status(&mut self, id: EntryId, status: EntryStatus) {
        if let Some(e) = self.entries.get_mut(id as usize) {
            e.status = status;
        }
    }

    /// Finishes the scan. Folders whose listing never came (deleted while the scan ran) stay
    /// empty, marked as an error.
    #[must_use]
    pub fn finish(mut self, cancelled: bool) -> ScanResult {
        const ERROR_FILE_NOT_FOUND: u32 = 2;
        let missing: Vec<EntryId> = self.places.values().map(|p| p.entry).collect();
        for id in missing {
            self.set_status(id, EntryStatus::Error(ERROR_FILE_NOT_FOUND));
        }
        self.reporter.emit(true, cancelled);
        self.names.shrink_to_fit();
        self.entries.shrink_to_fit();
        ScanResult {
            entries: self.entries,
            names: self.names,
            reparse_targets: Vec::new(),
            volume_serial: Some(self.serial),
            cancelled,
            used_fallback_layout: false,
            threads_stopped: true,
        }
    }
}
