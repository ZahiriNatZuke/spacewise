//! «Liberar espacio (se queda en la nube)» (REQ-088).
//!
//! A candidate is a file under a registered sync root whose provider dehydrates on request,
//! that is a placeholder in sync with the cloud, fully on the disk and not marked «Mantener
//! siempre en este dispositivo». The only action is a change of attributes: `PINNED` off and
//! `UNPINNED` on, with `SetFileAttributesW`, the same switch as «Liberar espacio» in the File
//! Explorer. The data is never opened, nothing is deleted and no shell operation runs: the sync
//! engine frees the local copy itself and the file stays in the cloud.
//!
//! The pure parts (which files qualify, the new attributes, the grouping and the bytes freed)
//! are here; the file system is reached through [`PlaceholderFs`], so a test can prove that the
//! only write is the attribute change.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use spacewise_scanner::entry::NO_PARENT;
use spacewise_scanner::reparse;
use spacewise_scanner::syncroots::{ATTR_PINNED, ATTR_UNPINNED};
use spacewise_scanner::walk::ScanResult;

/// `CF_PLACEHOLDER_STATE_PLACEHOLDER`.
pub const STATE_PLACEHOLDER: u32 = 0x1;
/// `CF_PLACEHOLDER_STATE_IN_SYNC`.
pub const STATE_IN_SYNC: u32 = 0x8;
/// `CF_PLACEHOLDER_STATE_PARTIAL`: part of the content is not on the disk.
pub const STATE_PARTIAL: u32 = 0x10;
/// `CF_PLACEHOLDER_STATE_PARTIALLY_ON_DISK`.
pub const STATE_PARTIALLY_ON_DISK: u32 = 0x20;
/// `CF_PLACEHOLDER_STATE_INVALID`.
pub const STATE_INVALID: u32 = 0xFFFF_FFFF;

const ATTR_READONLY: u32 = 0x1;
const ATTR_HIDDEN: u32 = 0x2;
const ATTR_SYSTEM: u32 = 0x4;
const ATTR_ARCHIVE: u32 = 0x20;
const ATTR_TEMPORARY: u32 = 0x100;
const ATTR_NOT_CONTENT_INDEXED: u32 = 0x2000;
/// The attributes `SetFileAttributesW` takes and that must be kept as they are.
const KEPT_ATTRIBUTES: u32 = ATTR_READONLY
    | ATTR_HIDDEN
    | ATTR_SYSTEM
    | ATTR_ARCHIVE
    | ATTR_TEMPORARY
    | ATTR_NOT_CONTENT_INDEXED;

/// Why a file is not a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ineligible {
    Folder,
    /// Not a Cloud Files placeholder (a plain file inside the folder).
    NotPlaceholder,
    /// Changes not uploaded yet: freeing it could lose them.
    NotInSync,
    /// Its content is (partly) only in the cloud already.
    AlreadyOnline,
    /// «Mantener siempre en este dispositivo».
    Pinned,
    /// Already asked to free up; the sync engine has not done it yet.
    AlreadyRequested,
}

/// Whether a file listed with `attributes` and Cloud Files `state` may be freed up.
///
/// # Errors
/// Why it may not.
pub const fn eligibility(attributes: u32, state: u32) -> Result<(), Ineligible> {
    if attributes & reparse::ATTR_DIRECTORY != 0 {
        return Err(Ineligible::Folder);
    }
    if state == STATE_INVALID || state & STATE_PLACEHOLDER == 0 {
        return Err(Ineligible::NotPlaceholder);
    }
    if state & STATE_IN_SYNC == 0 {
        return Err(Ineligible::NotInSync);
    }
    if state & (STATE_PARTIAL | STATE_PARTIALLY_ON_DISK) != 0
        || spacewise_scanner::cloud::is_cloud_only(attributes)
    {
        return Err(Ineligible::AlreadyOnline);
    }
    if attributes & ATTR_PINNED != 0 {
        return Err(Ineligible::Pinned);
    }
    if attributes & ATTR_UNPINNED != 0 {
        return Err(Ineligible::AlreadyRequested);
    }
    Ok(())
}

/// The attributes to set: the ones `SetFileAttributesW` accepts kept as they are, `PINNED` off
/// and `UNPINNED` on.
#[must_use]
pub const fn unpinned_attributes(attributes: u32) -> u32 {
    (attributes & KEPT_ATTRIBUTES & !ATTR_PINNED) | ATTR_UNPINNED
}

/// A file that can be freed up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Full path (`C:\Users\…\OneDrive\Fotos\a.jpg`).
    pub path: String,
    /// Its folder.
    pub folder: String,
    /// Bytes on the disk the scan saw (`AllocationSize`).
    pub bytes: u64,
}

/// The candidates of one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderGroup {
    pub folder: String,
    pub bytes: u64,
    /// Largest first.
    pub files: Vec<Candidate>,
}

/// The candidates of a walk of a sync root (entry 0 holds the root's full path), with the
/// Cloud Files state of each file given by `state_of(attributes, reparse_tag)`. Only files under
/// folders the walk entered count; folders that are links (junctions, symbolic links) were not
/// entered by the walk, so nothing behind them is listed.
#[must_use]
pub fn candidates_from_scan(
    scan: &ScanResult,
    state_of: impl Fn(u32, u32) -> u32,
) -> Vec<Candidate> {
    let mut dirs: HashMap<u32, String> = HashMap::new();
    let mut out = Vec::new();
    for (i, e) in scan.entries.iter().enumerate() {
        let Ok(id) = u32::try_from(i) else { break };
        let name = String::from_utf16_lossy(scan.names.get(e.name_off, e.name_len));
        let is_dir = e.attributes & reparse::ATTR_DIRECTORY != 0;
        let path = if e.parent == NO_PARENT {
            name.trim_start_matches(r"\\?\").to_owned()
        } else {
            let Some(parent) = dirs.get(&e.parent) else {
                continue;
            };
            format!("{}\\{name}", parent.trim_end_matches('\\'))
        };
        if is_dir {
            if e.parent == NO_PARENT
                || reparse::decide(e.attributes, e.reparse_tag) == reparse::Decision::Enter
            {
                dirs.insert(id, path);
            }
            continue;
        }
        if eligibility(e.attributes, state_of(e.attributes, e.reparse_tag)).is_ok() {
            let folder = dirs.get(&e.parent).cloned().unwrap_or_default();
            out.push(Candidate {
                path,
                folder,
                bytes: e.allocation_size,
            });
        }
    }
    out
}

/// Groups candidates by folder: folders by bytes, largest first, and the files of each the same
/// way. Ties keep the order by path so the list is stable.
#[must_use]
pub fn group_by_folder(candidates: Vec<Candidate>) -> Vec<FolderGroup> {
    let mut map: HashMap<String, Vec<Candidate>> = HashMap::new();
    for c in candidates {
        map.entry(c.folder.clone()).or_default().push(c);
    }
    let mut groups: Vec<FolderGroup> = map
        .into_iter()
        .map(|(folder, mut files)| {
            files.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
            let bytes = files
                .iter()
                .map(|f| f.bytes)
                .fold(0u64, u64::saturating_add);
            FolderGroup {
                folder,
                bytes,
                files,
            }
        })
        .collect();
    groups.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.folder.cmp(&b.folder)));
    groups
}

/// A file as its folder lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed {
    pub attributes: u32,
    pub reparse_tag: u32,
    pub allocation_size: u64,
}

/// What tells whether one entry still qualifies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryState {
    pub attributes: u32,
    pub reparse_tag: u32,
}

/// What «Liberar espacio» needs from the file system. Nothing here opens a file's data.
pub trait PlaceholderFs {
    /// The entry `path` alone, without listing its folder; `None` when it is not there.
    ///
    /// # Errors
    /// The parent folder cannot be read.
    fn entry(&self, path: &Path) -> io::Result<Option<EntryState>>;
    /// Every entry of `folder`, by name.
    ///
    /// # Errors
    /// The folder cannot be listed.
    fn list(&self, folder: &Path) -> io::Result<Vec<(OsString, Listed)>>;
    /// Cloud Files state from the listing (`CfGetPlaceholderStateFromAttributeTag`).
    fn placeholder_state(&self, attributes: u32, reparse_tag: u32) -> u32;
    /// The sync root that holds `path` dehydrates on request (registered provider with
    /// support). Asked for every file just before its attributes change.
    fn dehydrates(&self, path: &Path) -> bool;
    /// `SetFileAttributesW`.
    ///
    /// # Errors
    /// The Win32 error.
    fn set_attributes(&self, path: &Path, attributes: u32) -> io::Result<()>;
}

/// What happened to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `UNPINNED` set; the sync engine frees it.
    Requested,
    /// Not touched: it no longer qualifies (changed since the preview, gone, behind a link,
    /// outside a sync root that dehydrates).
    Skipped(&'static str),
    /// `SetFileAttributesW` failed.
    Failed(String),
}

impl Outcome {
    /// Stable token for the log.
    #[must_use]
    pub fn token(&self) -> &str {
        match self {
            Self::Requested => "requested",
            Self::Skipped(why) => why,
            Self::Failed(_) => "failed",
        }
    }
}

/// One file of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileResult {
    pub path: String,
    /// Bytes on the disk the preview showed.
    pub bytes: u64,
    pub outcome: Outcome,
}

const fn ineligible_token(why: Ineligible) -> &'static str {
    match why {
        Ineligible::Folder => "folder",
        Ineligible::NotPlaceholder => "not_placeholder",
        Ineligible::NotInSync => "not_in_sync",
        Ineligible::AlreadyOnline => "already_online",
        Ineligible::Pinned => "pinned",
        Ineligible::AlreadyRequested => "already_requested",
    }
}

/// Every folder between `root` (excluded) and `path` (excluded), outermost first; `None` when
/// `path` is not below `root`.
fn folders_between(root: &Path, path: &Path) -> Option<Vec<PathBuf>> {
    let rest = path.strip_prefix(root).ok()?;
    let mut out = Vec::new();
    let mut cur = root.to_path_buf();
    let mut parts: Vec<_> = rest.components().collect();
    parts.pop()?;
    for part in parts {
        cur.push(part);
        out.push(cur.clone());
    }
    Some(out)
}

/// Frees up `files`, all below the sync root `root`. Each file is checked again just before its
/// attributes change (REQ-031's spirit: what the preview showed may have changed): it must still
/// be listed, still qualify, no folder on its way from the root may be a link, and its sync root
/// must still dehydrate. The only write is [`PlaceholderFs::set_attributes`].
pub fn free_up(fs: &dyn PlaceholderFs, root: &Path, files: &[Candidate]) -> Vec<FileResult> {
    let mut link_free: HashMap<PathBuf, bool> = HashMap::new();
    files
        .iter()
        .map(|c| {
            let path = Path::new(&c.path);
            let outcome = check_and_request(fs, root, path, &mut link_free);
            FileResult {
                path: c.path.clone(),
                bytes: c.bytes,
                outcome,
            }
        })
        .collect()
}

fn check_and_request(
    fs: &dyn PlaceholderFs,
    root: &Path,
    path: &Path,
    link_free: &mut HashMap<PathBuf, bool>,
) -> Outcome {
    let Some(between) = folders_between(root, path) else {
        return Outcome::Skipped("outside_sync_root");
    };
    for folder in between {
        let ok = match link_free.get(&folder) {
            Some(ok) => *ok,
            None => {
                let ok = matches!(
                    fs.entry(&folder),
                    Ok(Some(l)) if l.attributes & reparse::ATTR_DIRECTORY != 0
                        && reparse::decide(l.attributes, l.reparse_tag) == reparse::Decision::Enter
                );
                link_free.insert(folder, ok);
                ok
            }
        };
        if !ok {
            return Outcome::Skipped("path_changed");
        }
    }
    let listed = match fs.entry(path) {
        Ok(Some(l)) => l,
        Ok(None) => return Outcome::Skipped("gone"),
        Err(_) => return Outcome::Skipped("unreadable"),
    };
    let state = fs.placeholder_state(listed.attributes, listed.reparse_tag);
    if let Err(why) = eligibility(listed.attributes, state) {
        return Outcome::Skipped(ineligible_token(why));
    }
    if !fs.dehydrates(path) {
        return Outcome::Skipped("outside_sync_root");
    }
    match fs.set_attributes(path, unpinned_attributes(listed.attributes)) {
        Ok(()) => Outcome::Requested,
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

/// The requested files that are still there, as their folders list them now. Each folder is
/// listed once.
fn requested_now<'r>(
    fs: &dyn PlaceholderFs,
    results: &'r [FileResult],
) -> Vec<(&'r FileResult, Listed)> {
    let mut by_folder: HashMap<&Path, Vec<(&OsStr, &FileResult)>> = HashMap::new();
    for r in results.iter().filter(|r| r.outcome == Outcome::Requested) {
        let path = Path::new(&r.path);
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            by_folder.entry(folder).or_default().push((name, r));
        }
    }
    let mut out = Vec::new();
    for (folder, files) in by_folder {
        let Ok(entries) = fs.list(folder) else {
            continue;
        };
        let now: HashMap<OsString, Listed> = entries.into_iter().collect();
        out.extend(
            files
                .into_iter()
                .filter_map(|(name, r)| now.get(name).map(|l| (r, *l))),
        );
    }
    out
}

/// Where the requested files are now, from one listing of each folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes freed so far: for each file, what the preview showed on the disk minus what the disk
    /// holds now (`AllocationSize`). A file the sync engine has not reached yet counts 0.
    pub freed_bytes: u64,
    /// Files that still hold data on the disk.
    pub pending: usize,
}

/// Measures the requested files of `results`.
#[must_use]
pub fn measure(fs: &dyn PlaceholderFs, results: &[FileResult]) -> Progress {
    let mut progress = Progress::default();
    for (r, now) in requested_now(fs, results) {
        progress.freed_bytes = progress
            .freed_bytes
            .saturating_add(r.bytes.saturating_sub(now.allocation_size));
        if now.allocation_size > 0 && !spacewise_scanner::cloud::is_cloud_only(now.attributes) {
            progress.pending += 1;
        }
    }
    progress
}

/// The system file system (Cloud Files API and `SetFileAttributesW`).
#[cfg(windows)]
#[derive(Debug, Default, Clone)]
pub struct SystemPlaceholderFs {
    roots: Vec<spacewise_scanner::syncroots::SyncRoot>,
}

#[cfg(windows)]
impl SystemPlaceholderFs {
    /// Reads the registered sync roots once for the whole run.
    #[must_use]
    pub fn new() -> Self {
        Self {
            roots: crate::syncroots::enumerate(),
        }
    }
}

#[cfg(windows)]
impl PlaceholderFs for SystemPlaceholderFs {
    fn entry(&self, path: &Path) -> io::Result<Option<EntryState>> {
        let found = crate::ffi::cfapi::find_entry(path)?;
        Ok(found.map(|(attributes, reparse_tag)| EntryState {
            attributes,
            reparse_tag,
        }))
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<(OsString, Listed)>> {
        let entries = crate::ffi::cfapi::list_folder(folder)?;
        Ok(entries
            .into_iter()
            .map(|e| {
                let listed = Listed {
                    attributes: e.attributes,
                    reparse_tag: e.reparse_tag,
                    allocation_size: e.allocation_size,
                };
                (
                    std::os::windows::ffi::OsStringExt::from_wide(&e.name),
                    listed,
                )
            })
            .collect())
    }

    fn placeholder_state(&self, attributes: u32, reparse_tag: u32) -> u32 {
        crate::ffi::cfapi::placeholder_state(attributes, reparse_tag)
    }

    fn dehydrates(&self, path: &Path) -> bool {
        crate::syncroots::provider_in(&self.roots, path)
            .is_some_and(spacewise_scanner::syncroots::Provider::supports_dehydration)
    }

    fn set_attributes(&self, path: &Path, attributes: u32) -> io::Result<()> {
        crate::ffi::cfapi::set_attributes(path, attributes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const FILE: u32 = ATTR_ARCHIVE;
    const PLACE_SYNCED: u32 = STATE_PLACEHOLDER | STATE_IN_SYNC;

    /// REQ-088: the candidate filter with simulated states.
    #[test]
    fn only_synced_local_unpinned_placeholders_qualify() {
        assert_eq!(eligibility(FILE, PLACE_SYNCED), Ok(()));
        assert_eq!(
            eligibility(FILE | ATTR_PINNED, PLACE_SYNCED),
            Err(Ineligible::Pinned)
        );
        assert_eq!(
            eligibility(FILE, STATE_PLACEHOLDER),
            Err(Ineligible::NotInSync)
        );
        assert_eq!(
            eligibility(FILE | 0x0040_0000, PLACE_SYNCED),
            Err(Ineligible::AlreadyOnline)
        );
        assert_eq!(
            eligibility(FILE, PLACE_SYNCED | STATE_PARTIAL),
            Err(Ineligible::AlreadyOnline)
        );
        assert_eq!(
            eligibility(FILE | 0x1000, PLACE_SYNCED),
            Err(Ineligible::AlreadyOnline)
        );
        assert_eq!(eligibility(FILE, 0), Err(Ineligible::NotPlaceholder));
        assert_eq!(
            eligibility(FILE, STATE_INVALID),
            Err(Ineligible::NotPlaceholder)
        );
        assert_eq!(
            eligibility(reparse::ATTR_DIRECTORY, PLACE_SYNCED),
            Err(Ineligible::Folder)
        );
        assert_eq!(
            eligibility(FILE | ATTR_UNPINNED, PLACE_SYNCED),
            Err(Ineligible::AlreadyRequested)
        );
    }

    #[test]
    fn unpinning_keeps_ordinary_attributes() {
        let attrs = ATTR_READONLY | ATTR_HIDDEN | ATTR_ARCHIVE | ATTR_PINNED | 0x400 | 0x0040_0000;
        let out = unpinned_attributes(attrs);
        assert_eq!(
            out,
            ATTR_READONLY | ATTR_HIDDEN | ATTR_ARCHIVE | ATTR_UNPINNED
        );
        assert_eq!(out & ATTR_PINNED, 0);
    }

    #[test]
    fn grouping_sorts_folders_and_files_by_size() {
        let c = |p: &str, f: &str, b: u64| Candidate {
            path: p.to_owned(),
            folder: f.to_owned(),
            bytes: b,
        };
        let groups = group_by_folder(vec![
            c(r"R\a\1", r"R\a", 10),
            c(r"R\b\1", r"R\b", 5),
            c(r"R\a\2", r"R\a", 30),
            c(r"R\b\2", r"R\b", 50),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].folder, r"R\b");
        assert_eq!(groups[0].bytes, 55);
        assert_eq!(groups[0].files[0].path, r"R\b\2");
        assert_eq!(groups[1].files[0].path, r"R\a\2");
    }

    /// Records every call; the only write the trait has is `set_attributes`.
    #[derive(Default)]
    struct FakeFs {
        entries: HashMap<PathBuf, Listed>,
        no_dehydration: Vec<PathBuf>,
        calls: RefCell<Vec<String>>,
        listings: RefCell<Vec<PathBuf>>,
    }

    impl FakeFs {
        /// The folders listed since the last call, sorted.
        fn take_listings(&self) -> Vec<PathBuf> {
            let mut out = self.listings.take();
            out.sort();
            out
        }
        fn file(&mut self, path: &str, attributes: u32, alloc: u64) {
            self.entries.insert(
                PathBuf::from(path),
                Listed {
                    attributes,
                    reparse_tag: reparse::TAG_CLOUD,
                    allocation_size: alloc,
                },
            );
        }
        fn dir(&mut self, path: &str, tag: u32) {
            self.entries.insert(
                PathBuf::from(path),
                Listed {
                    attributes: reparse::ATTR_DIRECTORY
                        | if tag == 0 {
                            0
                        } else {
                            reparse::ATTR_REPARSE_POINT
                        },
                    reparse_tag: tag,
                    allocation_size: 0,
                },
            );
        }
    }

    impl PlaceholderFs for FakeFs {
        fn entry(&self, path: &Path) -> io::Result<Option<EntryState>> {
            self.calls
                .borrow_mut()
                .push(format!("entry {}", path.display()));
            Ok(self.entries.get(path).map(|l| EntryState {
                attributes: l.attributes,
                reparse_tag: l.reparse_tag,
            }))
        }
        fn list(&self, folder: &Path) -> io::Result<Vec<(OsString, Listed)>> {
            self.listings.borrow_mut().push(folder.to_path_buf());
            Ok(self
                .entries
                .iter()
                .filter(|(p, _)| p.parent() == Some(folder))
                .map(|(p, l)| (p.file_name().unwrap().to_owned(), *l))
                .collect())
        }
        fn placeholder_state(&self, _attributes: u32, _tag: u32) -> u32 {
            PLACE_SYNCED
        }
        fn dehydrates(&self, path: &Path) -> bool {
            self.calls
                .borrow_mut()
                .push(format!("dehydrates {}", path.display()));
            !self.no_dehydration.iter().any(|p| p == path)
        }
        fn set_attributes(&self, path: &Path, attributes: u32) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(format!("set {} {attributes:#x}", path.display()));
            Ok(())
        }
    }

    fn cand(path: &str, bytes: u64) -> Candidate {
        Candidate {
            path: path.to_owned(),
            folder: String::new(),
            bytes,
        }
    }

    /// REQ-088: the free-up path only lists and calls `SetFileAttributesW` with `UNPINNED`;
    /// pinned, changed or redirected files are skipped without a write.
    #[test]
    fn free_up_only_sets_attributes() {
        let root = r"C:\OneDrive";
        let mut fs = FakeFs::default();
        fs.dir(r"C:\OneDrive\Fotos", reparse::TAG_CLOUD);
        fs.dir(r"C:\OneDrive\Link", reparse::TAG_MOUNT_POINT);
        fs.file(r"C:\OneDrive\Fotos\a.jpg", FILE, 4096);
        fs.file(r"C:\OneDrive\Fotos\pinned.jpg", FILE | ATTR_PINNED, 4096);
        fs.file(r"C:\OneDrive\Link\b.jpg", FILE, 4096);
        fs.file(r"C:\OneDrive\c.txt", FILE | ATTR_READONLY, 100);
        fs.file(r"C:\OneDrive\d.txt", FILE, 100);
        fs.no_dehydration.push(PathBuf::from(r"C:\OneDrive\d.txt"));
        let files = [
            cand(r"C:\OneDrive\Fotos\a.jpg", 4096),
            cand(r"C:\OneDrive\Fotos\pinned.jpg", 4096),
            cand(r"C:\OneDrive\Link\b.jpg", 4096),
            cand(r"C:\OneDrive\c.txt", 100),
            cand(r"C:\OneDrive\gone.txt", 1),
            cand(r"D:\elsewhere.txt", 1),
            cand(r"C:\OneDrive\d.txt", 100),
        ];
        let results = free_up(&fs, Path::new(root), &files);
        let outcomes: Vec<&str> = results.iter().map(|r| r.outcome.token()).collect();
        assert_eq!(
            outcomes,
            vec![
                "requested",
                "pinned",
                "path_changed",
                "requested",
                "gone",
                "outside_sync_root",
                "outside_sync_root"
            ]
        );
        let writes: Vec<String> = fs
            .calls
            .borrow()
            .iter()
            .filter(|c| !c.starts_with("entry ") && !c.starts_with("dehydrates "))
            .cloned()
            .collect();
        assert_eq!(
            writes,
            vec![
                format!(
                    r"set C:\OneDrive\Fotos\a.jpg {:#x}",
                    ATTR_ARCHIVE | ATTR_UNPINNED
                ),
                format!(
                    r"set C:\OneDrive\c.txt {:#x}",
                    ATTR_READONLY | ATTR_ARCHIVE | ATTR_UNPINNED
                ),
            ]
        );
    }

    /// Each folder is listed at most once per pass, however many files it holds, and asking for a
    /// file lists no folder at all.
    #[test]
    fn a_pass_lists_each_folder_once() {
        let mut fs = FakeFs::default();
        let mut files = Vec::new();
        for folder in ["A", "B"] {
            fs.dir(&format!(r"C:\OneDrive\{folder}"), reparse::TAG_CLOUD);
            for i in 0..50 {
                let path = format!(r"C:\OneDrive\{folder}\{i}.jpg");
                fs.file(&path, FILE, 4096);
                files.push(cand(&path, 4096));
            }
        }
        let results = free_up(&fs, Path::new(r"C:\OneDrive"), &files);
        assert!(results.iter().all(|r| r.outcome == Outcome::Requested));
        assert_eq!(fs.take_listings(), Vec::<PathBuf>::new());
        let both = [r"C:\OneDrive\A", r"C:\OneDrive\B"].map(PathBuf::from);
        let none_yet = Progress {
            freed_bytes: 0,
            pending: 100,
        };
        assert_eq!(measure(&fs, &results), none_yet);
        assert_eq!(fs.take_listings(), both, "both figures in one pass");
    }

    /// On the real file system, one entry alone says the same as the listing of its folder.
    #[cfg(windows)]
    #[test]
    fn one_entry_matches_the_listing_of_its_folder() {
        let t = spacewise_testkit::tree::SyntheticTree::new().unwrap();
        t.dir(r"f\sub").unwrap();
        t.file(r"f\a long name.txt", b"x").unwrap();
        t.junction(r"f\link", &t.path(r"f\sub")).unwrap();
        let fs = SystemPlaceholderFs::default();
        let folder = t.path("f");
        let listed = fs.list(&folder).unwrap();
        assert_eq!(listed.len(), 3);
        for (name, l) in listed {
            let same = EntryState {
                attributes: l.attributes,
                reparse_tag: l.reparse_tag,
            };
            assert_eq!(fs.entry(&folder.join(name)).unwrap(), Some(same));
        }
        assert_eq!(fs.entry(&folder.join("gone")).unwrap(), None);
        assert_eq!(fs.entry(&folder.join("A LONG NAME.TXT")).unwrap(), None);
        assert!(fs.entry(&folder.join("*")).is_err());
        assert!(fs.entry(&folder.join(r"no\x")).is_err());
        let deep = t.long_path_file(300).unwrap();
        assert!(fs.entry(&deep).unwrap().is_some());
    }

    #[test]
    fn freed_bytes_compare_allocation_before_and_after() {
        let mut fs = FakeFs::default();
        fs.file(r"C:\OneDrive\a", FILE | 0x0040_0000, 0);
        fs.file(r"C:\OneDrive\b", FILE, 4096);
        let results = vec![
            FileResult {
                path: r"C:\OneDrive\a".to_owned(),
                bytes: 8192,
                outcome: Outcome::Requested,
            },
            FileResult {
                path: r"C:\OneDrive\b".to_owned(),
                bytes: 4096,
                outcome: Outcome::Requested,
            },
            FileResult {
                path: r"C:\OneDrive\c".to_owned(),
                bytes: 4096,
                outcome: Outcome::Skipped("pinned"),
            },
        ];
        let half = Progress {
            freed_bytes: 8192,
            pending: 1,
        };
        assert_eq!(measure(&fs, &results), half);
    }
}
