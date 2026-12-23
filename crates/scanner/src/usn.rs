//! Rescan from the USN journal (REQ-094).
//!
//! The elevated helper runs [`changes`]: it reads the records since the position a saved scan
//! holds and lists the folders with a change, plus every folder above them. The app applies the
//! listings with [`crate::tree::Tree::patched`]. Whenever the journal cannot vouch for the whole
//! interval the answer is a [`Gap`] and the volume is scanned whole.
//!
//! **What a saved scan needs**: a [`JournalCursor`] taken with [`cursor`] *before* the scan
//! starts (so what changes while it runs is seen by the next rescan) and the tree. After a
//! rescan, the cursor to keep is the one [`Changes::Done`] returns.

use std::collections::{HashMap, HashSet};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use rayon::prelude::*;

use crate::cancel::CancelToken;
use crate::ffi::dir;
use crate::ffi::volume::{JournalInfo, VolumeHandle};
use crate::mft::{self, DirListing};
use crate::reparse::{self, Decision};
use crate::walk;

/// A position in the journal of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalCursor {
    /// `UsnJournalID`.
    pub journal_id: u64,
    /// First USN that has not been applied yet.
    pub next_usn: i64,
}

/// Why the journal cannot say everything that changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// The volume has no active journal.
    NoJournal,
    /// The journal is another one (`UsnJournalID` changed) or went back.
    JournalChanged,
    /// Records after the saved position are already gone.
    Overflowed,
    /// So much changed that a whole scan is cheaper.
    TooManyChanges,
}

/// How [`changes`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changes {
    /// Every listing was sent; the tree will be up to date to this position.
    Done(JournalCursor),
    /// A whole scan is needed.
    Gap(Gap),
    /// The token was cancelled or `emit` refused a listing.
    Stopped,
}

/// Bytes of the buffer of one journal read.
const BUFFER_BYTES: usize = 256 * 1024;
/// Limits of one rescan; above them a whole scan is cheaper.
const MAX_FOLDERS: usize = 200_000;
const MAX_FILES: usize = 1_000_000;
const MAX_ENTRIES: usize = 2_000_000;

const REASON_FILE_CREATE: u32 = 0x0000_0100;
const REASON_RENAME_NEW_NAME: u32 = 0x0000_2000;

/// Current position of the journal of a drive. Needs no admin; `None` when the volume has no
/// journal (FAT, exFAT, network) or it cannot be queried.
#[must_use]
pub fn cursor(letter: char) -> Option<JournalCursor> {
    // Through the root folder: without access rights the volume itself refuses the question.
    let info = VolumeHandle::open_root(letter)
        .and_then(|v| v.query_journal())
        .ok()?;
    Some(JournalCursor {
        journal_id: info.journal_id,
        next_usn: info.next_usn,
    })
}

/// Checks that the journal still holds everything since `from`.
///
/// # Errors
/// The [`Gap`].
pub const fn check(from: JournalCursor, now: JournalInfo) -> Result<(), Gap> {
    if from.journal_id != now.journal_id || from.next_usn > now.next_usn || from.next_usn < 0 {
        return Err(Gap::JournalChanged);
    }
    if from.next_usn < now.first_usn {
        return Err(Gap::Overflowed);
    }
    Ok(())
}

/// Folders and files named by the records.
#[derive(Debug, Default)]
struct Touched {
    /// Folders to list.
    folders: HashSet<u64>,
    /// Folders created, renamed or moved.
    fresh: HashSet<u64>,
    /// Of those, the renamed or moved: their contents have no records of their own.
    renamed: Vec<u64>,
    files: HashSet<u64>,
}

impl Touched {
    fn add(&mut self, r: &mft::UsnRecord) {
        self.folders.insert(r.parent_id);
        if !r.is_dir() {
            self.files.insert(r.file_id);
            return;
        }
        self.folders.insert(r.file_id);
        if r.reason & (REASON_FILE_CREATE | REASON_RENAME_NEW_NAME) != 0 {
            self.fresh.insert(r.file_id);
        }
        if r.reason & REASON_RENAME_NEW_NAME != 0 {
            self.renamed.push(r.file_id);
        }
    }

    fn too_many(&self) -> bool {
        self.folders.len() > MAX_FOLDERS || self.files.len() > MAX_FILES
    }
}

/// The elevated half: sends to `emit` the listing of every folder that changed on the drive
/// since `from`, and of the folders above them. Their order means nothing.
///
/// # Errors
/// The volume cannot be opened (it needs admin) or read.
pub fn changes(
    letter: char,
    from: JournalCursor,
    cancel: &CancelToken,
    emit: &mut dyn FnMut(DirListing) -> bool,
) -> io::Result<Changes> {
    let volume = VolumeHandle::open_volume(letter)?;
    let Ok(now) = volume.query_journal() else {
        return Ok(Changes::Gap(Gap::NoJournal));
    };
    if let Err(gap) = check(from, now) {
        return Ok(Changes::Gap(gap));
    }
    let touched = match read(&volume, from, now, cancel) {
        Ok(t) => t,
        Err(Stop::Gap(gap)) => return Ok(Changes::Gap(gap)),
        Err(Stop::Cancelled) => return Ok(Changes::Stopped),
        Err(Stop::Io(e)) => return Err(e),
    };
    let root = mft::root_identity(letter)?;
    let never_enter = walk::container_layers();
    Ok(
        match send(&volume, root, touched, &never_enter, cancel, emit) {
            Ok(()) => Changes::Done(JournalCursor {
                journal_id: now.journal_id,
                next_usn: now.next_usn,
            }),
            Err(Stop::Gap(gap)) => Changes::Gap(gap),
            Err(Stop::Cancelled) => Changes::Stopped,
            Err(Stop::Io(e)) => return Err(e),
        },
    )
}

enum Stop {
    Gap(Gap),
    Cancelled,
    Io(io::Error),
}

fn read(
    volume: &VolumeHandle,
    from: JournalCursor,
    now: JournalInfo,
    cancel: &CancelToken,
) -> Result<Touched, Stop> {
    const ERROR_JOURNAL_DELETE_IN_PROGRESS: i32 = 1178;
    const ERROR_JOURNAL_NOT_ACTIVE: i32 = 1179;
    const ERROR_JOURNAL_ENTRY_DELETED: i32 = 1181;
    let mut touched = Touched::default();
    let mut buf = vec![0u64; BUFFER_BYTES / 8];
    let mut at = from.next_usn;
    while at < now.next_usn {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let n = volume
            .read_journal(from.journal_id, at, &mut buf)
            .map_err(|e| match e.raw_os_error() {
                Some(ERROR_JOURNAL_ENTRY_DELETED) => Stop::Gap(Gap::Overflowed),
                Some(ERROR_JOURNAL_DELETE_IN_PROGRESS | ERROR_JOURNAL_NOT_ACTIVE) => {
                    Stop::Gap(Gap::JournalChanged)
                }
                _ => Stop::Io(e),
            })?;
        let (next, records) =
            mft::parse_usn(dir::as_bytes(&buf).get(..n).unwrap_or(&[])).map_err(Stop::Io)?;
        for r in &records {
            touched.add(r);
        }
        if touched.too_many() {
            return Err(Stop::Gap(Gap::TooManyChanges));
        }
        let next = next.cast_signed();
        if next <= at {
            break;
        }
        at = next;
    }
    Ok(touched)
}

/// Lists the folders. Order: what each changed file needs, the renamed subtrees, the rest with
/// the folders above. A folder of `never_enter`, or below one, is never opened to be listed: the
/// answer is a [`Gap`], and the whole scan that follows reads the MFT, which opens no folder.
fn send(
    volume: &VolumeHandle,
    root: (u64, u64),
    touched: Touched,
    never_enter: &[PathBuf],
    cancel: &CancelToken,
    emit: &mut dyn FnMut(DirListing) -> bool,
) -> Result<(), Stop> {
    let Touched {
        mut folders,
        fresh,
        renamed,
        files,
    } = touched;
    // A write through one name changes the size shown under all of them, and a hardlink added or
    // removed changes who owns the bytes: every folder with a name of the file is listed. A file
    // that no longer exists is covered by the folder of its record.
    let files: Vec<u64> = files.into_iter().collect();
    for chunk in files.chunks(4096) {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let parents: Vec<Vec<u64>> = chunk
            .par_iter()
            .filter_map(|&f| volume.parents_of(f).ok())
            .filter(|p| p.len() > 1)
            .collect();
        folders.extend(parents.into_iter().flatten());
    }

    // With every folder above them, so one inside a never-entered folder brings that folder.
    let mut all = with_ancestors(folders, root.1, |id| {
        volume.parents_of(id).ok()?.first().copied()
    });
    let banned = never_entered(volume, root.0, never_enter)?;
    if !all.is_disjoint(&banned) {
        return Err(Stop::Gap(Gap::TooManyChanges));
    }

    let mut sent: HashSet<u64> = HashSet::new();
    let mut entries = 0usize;
    let mut out = |listing: DirListing, sent: &mut HashSet<u64>| {
        entries += listing.entries.len();
        sent.insert(listing.dir);
        if entries > MAX_ENTRIES || sent.len() > MAX_FOLDERS {
            return Err(Stop::Gap(Gap::TooManyChanges));
        }
        if cancel.is_cancelled() || !emit(listing) {
            return Err(Stop::Cancelled);
        }
        Ok(())
    };

    let mut level = renamed;
    while !level.is_empty() {
        let mut below = Vec::new();
        level.sort_unstable();
        level.dedup();
        // One whose folders above cannot be asked is not known to be outside the never-entered
        // ones.
        level.retain(|id| !sent.contains(id) && all.contains(id));
        for chunk in level.chunks(1024) {
            let listed: Vec<DirListing> = chunk
                .par_iter()
                .map(|&id| mft::list_folder(volume, id))
                .collect();
            for mut listing in listed {
                listing.fresh = true;
                below.extend(
                    listing
                        .entries
                        .iter()
                        .filter(|e| {
                            e.is_dir()
                                && reparse::decide(e.attributes, e.reparse_tag) == Decision::Enter
                        })
                        .map(|e| e.file_id() as u64),
                );
                out(listing, &mut sent)?;
            }
        }
        if below.iter().any(|id| banned.contains(id)) {
            return Err(Stop::Gap(Gap::TooManyChanges));
        }
        all.extend(below.iter().copied());
        level = below;
    }

    let mut ids: Vec<u64> = all.into_iter().filter(|id| !sent.contains(id)).collect();
    ids.sort_unstable();
    for chunk in ids.chunks(1024) {
        let listed: Vec<DirListing> = chunk
            .par_iter()
            .map(|&id| mft::list_folder(volume, id))
            .collect();
        for mut listing in listed {
            listing.fresh = fresh.contains(&listing.dir);
            out(listing, &mut sent)?;
        }
    }
    Ok(())
}

/// Ids of the folders of `never_enter` on the volume of serial `serial`. They are read from the
/// listing of the folder above, because they are not to be opened.
fn never_entered(
    volume: &VolumeHandle,
    serial: u64,
    never_enter: &[PathBuf],
) -> Result<HashSet<u64>, Stop> {
    let mut banned = HashSet::new();
    for folder in never_enter {
        let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
            continue;
        };
        // No folder above it: there is nothing to leave out. Ids repeat from one volume to
        // another, so a folder of another one says nothing here.
        let Ok((at, parent_id)) = mft::folder_identity(parent) else {
            continue;
        };
        if at != serial {
            continue;
        }
        let listing = mft::list_folder(volume, parent_id);
        if listing.error != 0 {
            return Err(Stop::Gap(Gap::TooManyChanges));
        }
        let name: Vec<u16> = name.encode_wide().collect();
        banned.extend(
            listing
                .entries
                .iter()
                .filter(|e| same_name(listing.name(e), &name))
                .map(|e| e.file_id() as u64),
        );
    }
    Ok(banned)
}

/// Equal names; ASCII case is ignored.
fn same_name(a: &[u16], b: &[u16]) -> bool {
    let lower = |c: &u16| match u8::try_from(*c) {
        Ok(byte) => u16::from(byte.to_ascii_lowercase()),
        Err(_) => *c,
    };
    a.iter().map(lower).eq(b.iter().map(lower))
}

/// `folders` that still exist, with every folder above them up to `root`.
fn with_ancestors(
    folders: HashSet<u64>,
    root: u64,
    parent_of: impl Fn(u64) -> Option<u64>,
) -> HashSet<u64> {
    // Whether a folder hangs from the root.
    let mut known: HashMap<u64, bool> = std::iter::once((root, true)).collect();
    for folder in folders {
        let mut chain = Vec::new();
        let mut cur = folder;
        let reaches = loop {
            if let Some(&k) = known.get(&cur) {
                break k;
            }
            // A folder that is its own ancestor (moved meanwhile) ends here too.
            known.insert(cur, false);
            chain.push(cur);
            match parent_of(cur) {
                Some(p) => cur = p,
                None => break false,
            }
        };
        if reaches {
            for id in chain {
                known.insert(id, true);
            }
        }
    }
    known.retain(|_, reaches| *reaches);
    known.into_keys().collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::path::Path;

    use super::*;

    const NOW: JournalInfo = JournalInfo {
        journal_id: 7,
        first_usn: 100,
        next_usn: 900,
    };

    fn at(journal_id: u64, next_usn: i64) -> JournalCursor {
        JournalCursor {
            journal_id,
            next_usn,
        }
    }

    #[test]
    fn only_a_complete_interval_is_incremental() {
        assert_eq!(check(at(7, 100), NOW), Ok(()));
        assert_eq!(check(at(7, 900), NOW), Ok(()));
        assert_eq!(check(at(8, 500), NOW), Err(Gap::JournalChanged));
        assert_eq!(check(at(7, 901), NOW), Err(Gap::JournalChanged));
        assert_eq!(check(at(7, -1), NOW), Err(Gap::JournalChanged));
        assert_eq!(check(at(7, 99), NOW), Err(Gap::Overflowed));
    }

    #[test]
    fn ancestors_are_added_and_deleted_folders_dropped() {
        // 5 <- 10 <- 11 <- 12; 20's parent is gone; 30 and 31 are a loop.
        let parent = |id| match id {
            10 => Some(5),
            11 => Some(10),
            12 => Some(11),
            20 => Some(21),
            30 => Some(31),
            31 => Some(30),
            _ => None,
        };
        let got = with_ancestors([12, 20, 30].into_iter().collect(), 5, parent);
        let want: HashSet<u64> = [5, 10, 11, 12].into_iter().collect();
        assert_eq!(got, want);
    }

    /// Runs [`send`] on a temporary folder; needs no admin, since folders open by id from the
    /// root of the drive. Gives the gap, if any, and the ids of the listed folders.
    fn send_in(folder: &Path, never: &Path, touched: Touched) -> (Option<Gap>, HashSet<u64>) {
        let letter = folder.to_string_lossy().chars().next().unwrap();
        let volume = VolumeHandle::open_root(letter).unwrap();
        let root = mft::root_identity(letter).unwrap();
        let mut listed = HashSet::new();
        let never = [never.to_path_buf()];
        let end = send(
            &volume,
            root,
            touched,
            &never,
            &CancelToken::new(),
            &mut |l| {
                listed.insert(l.dir);
                true
            },
        );
        match end {
            Ok(()) => (None, listed),
            Err(Stop::Gap(gap)) => (Some(gap), listed),
            Err(_) => panic!("stopped"),
        }
    }

    // REQ-015: the rescan never opens a folder of the never-enter list, nor one below it.
    #[test]
    fn a_change_in_a_never_entered_folder_is_a_gap_and_is_not_listed() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().join("Containers");
        let layers = top.join("Layers");
        let layer = layers.join("layer-1");
        let other = tmp.path().join("other");
        for folder in [&layer, &other] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let id = |p: &Path| mft::folder_identity(p).unwrap().1;
        let banned = [id(&layers), id(&layer)];
        let folders = |ids: &[u64]| Touched {
            folders: ids.iter().copied().collect(),
            ..Touched::default()
        };

        let (gap, listed) = send_in(tmp.path(), &layers, folders(&[id(&other)]));
        assert_eq!(gap, None);
        assert!(listed.contains(&id(&other)));

        for changed in banned {
            let (gap, listed) = send_in(tmp.path(), &layers, folders(&[id(&other), changed]));
            assert_eq!(gap, Some(Gap::TooManyChanges));
            assert!(banned.iter().all(|b| !listed.contains(b)));
        }

        // A renamed folder above them: everything below it would be listed.
        let mut renamed = folders(&[id(&top)]);
        renamed.renamed = vec![id(&top)];
        let (gap, listed) = send_in(tmp.path(), &layers, renamed);
        assert_eq!(gap, Some(Gap::TooManyChanges));
        assert!(banned.iter().all(|b| !listed.contains(b)));
    }

    #[test]
    fn a_renamed_folder_is_listed_whole_and_a_created_one_is_fresh() {
        let mut t = Touched::default();
        let rec = |file_id, reason, attributes| mft::UsnRecord {
            file_id,
            parent_id: 1,
            reason,
            attributes,
            time: 0,
        };
        t.add(&rec(2, REASON_FILE_CREATE, reparse::ATTR_DIRECTORY));
        t.add(&rec(3, REASON_RENAME_NEW_NAME, reparse::ATTR_DIRECTORY));
        t.add(&rec(4, 0x8000_0000, reparse::ATTR_DIRECTORY));
        t.add(&rec(5, REASON_FILE_CREATE, 0));
        assert_eq!(t.folders, [1, 2, 3, 4].into_iter().collect());
        assert_eq!(t.fresh, [2, 3].into_iter().collect());
        assert_eq!(t.renamed, vec![3]);
        assert_eq!(t.files, [5].into_iter().collect());
    }
}
