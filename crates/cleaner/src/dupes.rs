//! Duplicate files over the live scan (REQ-095, REQ-096; T8).
//!
//! [`find`] works on the tree of the live scan: candidates are files of equal size (at least
//! [`FindConfig::min_size`]), then equal SHA-256 of their first [`PARTIAL_BYTES`], then equal
//! SHA-256 of the whole file, all with CNG ([`crate::ffi::cng`]; no hashing crate). Left out on
//! purpose: cloud files (their attributes are read by path, the file is never opened, REQ-033),
//! anything in the `System` tier, files with more than one hard link (removing one frees
//! nothing), reparse points and excluded paths. Every file is opened with
//! `FILE_FLAG_OPEN_REPARSE_POINT`, read-only and with full sharing.
//!
//! [`prepare_removal`] turns the copies the user chose into [`ReadyItem`]s for
//! [`crate::manual::run`]: at least one copy of every group stays (checked here, never trusted
//! from the UI), and right before each move the copy's identity, size and modification time
//! must be the ones of the analysis, and so must those of a copy that stays (REQ-096).

#![cfg(windows)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

use spacewise_rules::protected::{ProtectedSet, Tier};
use spacewise_scanner::cloud::is_cloud_only;
use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT, is_cloud};
use spacewise_scanner::tree::{NodeFlags, NodeId, Tree};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

use crate::engine::CancelToken;
use crate::ffi::cng::Sha256;
use crate::ffi::file_info;
use crate::manual::{ExpectedContent, ExpertMode, KeptCopy, MAX_ITEMS, ManualItem, ReadyItem};
use crate::revalidate::FileIdentity;

/// Default smallest file considered (REQ-095).
pub const DEFAULT_MIN_SIZE: u64 = 1024 * 1024;
/// Smallest value the user can set.
pub const MIN_MIN_SIZE: u64 = 64 * 1024;
/// Largest value the user can set.
pub const MAX_MIN_SIZE: u64 = 1024 * 1024 * 1024;
/// Bytes of the partial hash.
pub const PARTIAL_BYTES: u64 = 64 * 1024;
/// Most groups kept in a report, largest recoverable space first (bounds memory and IPC).
pub const MAX_GROUPS: usize = 2000;

/// `FILE_READ_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE`: read only.
const READ_ACCESS: u32 = 0x0001 | 0x0080 | 0x0010_0000;
const READ_CHUNK: usize = 1024 * 1024;

/// What the search uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindConfig {
    /// Smallest file size in bytes, clamped to [`MIN_MIN_SIZE`]..=[`MAX_MIN_SIZE`].
    pub min_size: u64,
}

impl Default for FindConfig {
    fn default() -> Self {
        Self {
            min_size: DEFAULT_MIN_SIZE,
        }
    }
}

impl FindConfig {
    /// The size threshold inside its allowed range.
    #[must_use]
    pub const fn clamped_min_size(&self) -> u64 {
        if self.min_size < MIN_MIN_SIZE {
            MIN_MIN_SIZE
        } else if self.min_size > MAX_MIN_SIZE {
            MAX_MIN_SIZE
        } else {
            self.min_size
        }
    }
}

/// Phase of the search, for the progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Grouping by size (no file opened).
    Sizes,
    /// Hashing the first 64 KiB.
    Partial,
    /// Hashing whole files.
    Full,
}

impl Phase {
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Sizes => "sizes",
            Self::Partial => "partial",
            Self::Full => "full",
        }
    }
}

/// Progress of the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Files left out, by reason.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skipped {
    pub cloud: u64,
    pub system: u64,
    pub hardlinks: u64,
    pub reparse: u64,
    pub excluded: u64,
    /// Could not be opened or read, or changed while reading.
    pub unreadable: u64,
}

/// One copy of a duplicate group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub node: NodeId,
    pub path: String,
    /// Bytes on disk as the scan measured them.
    pub on_disk: u64,
    /// `LastWriteTime` read during the analysis (100-ns intervals since 1601).
    pub modified: u64,
    pub identity: FileIdentity,
    /// Tier of the path: `UserData` copies need expert mode to be removed.
    pub tier: Option<Tier>,
}

/// Files with the same size and the same SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Logical size of each copy.
    pub size: u64,
    pub sha256: [u8; 32],
    /// Copies, oldest first.
    pub copies: Vec<Copy>,
}

impl Group {
    /// Space freed by keeping only the copy that takes most space on disk.
    #[must_use]
    pub fn recoverable(&self) -> u64 {
        let total: u64 = self.copies.iter().map(|c| c.on_disk).sum();
        let max = self.copies.iter().map(|c| c.on_disk).max().unwrap_or(0);
        total.saturating_sub(max)
    }
}

/// Result of a search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Largest recoverable space first, at most [`MAX_GROUPS`].
    pub groups: Vec<Group>,
    /// Groups found beyond [`MAX_GROUPS`].
    pub groups_dropped: u64,
    pub skipped: Skipped,
    pub cancelled: bool,
}

impl Report {
    /// Space the groups of the report could free.
    #[must_use]
    pub fn recoverable(&self) -> u64 {
        self.groups.iter().map(Group::recoverable).sum()
    }
}

/// What a candidate looked like when it was hashed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    identity: FileIdentity,
    modified: u64,
}

struct Candidate {
    node: NodeId,
    path: String,
    tier: Option<Tier>,
    seen: Option<Seen>,
}

/// `\\?\` form, so a path past 260 characters works. There `/` is no separator any more.
pub(crate) fn verbatim(path: &str) -> OsString {
    let path = path.replace('/', "\\");
    if path.starts_with(r"\\?\") {
        OsString::from(path)
    } else {
        OsString::from(format!(r"\\?\{path}"))
    }
}

/// Why a file was not hashed.
enum OpenSkip {
    Cloud,
    Reparse,
    Hardlinks,
    Unreadable,
}

/// Opens a candidate read-only without following links, after checking by path that it is not
/// a cloud file (never opened, REQ-033), and checks on the handle that it is a plain file of
/// `size` bytes with one link.
fn open_checked(path: &str, size: u64) -> Result<(File, Seen), OpenSkip> {
    let os = verbatim(path);
    let attrs = file_info::path_attributes(&os).map_err(|_| OpenSkip::Unreadable)?;
    if is_cloud_only(attrs) {
        return Err(OpenSkip::Cloud);
    }
    if attrs & ATTR_REPARSE_POINT != 0 {
        return Err(OpenSkip::Reparse);
    }
    if attrs & ATTR_DIRECTORY != 0 {
        return Err(OpenSkip::Unreadable);
    }
    let file = OpenOptions::new()
        .access_mode(READ_ACCESS)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_SEQUENTIAL_SCAN.0)
        .open(&os)
        .map_err(|_| OpenSkip::Unreadable)?;
    let (attrs, tag) = file_info::attribute_tag(&file).map_err(|_| OpenSkip::Unreadable)?;
    if is_cloud_only(attrs) || is_cloud(tag) {
        return Err(OpenSkip::Cloud);
    }
    if attrs & ATTR_REPARSE_POINT != 0 {
        return Err(OpenSkip::Reparse);
    }
    let (len, links) = file_info::size_and_links(&file).map_err(|_| OpenSkip::Unreadable)?;
    if links > 1 {
        return Err(OpenSkip::Hardlinks);
    }
    if len != size {
        return Err(OpenSkip::Unreadable);
    }
    let (volume_serial, file_id) = file_info::file_id(&file).map_err(|_| OpenSkip::Unreadable)?;
    let modified = file
        .metadata()
        .map_err(|_| OpenSkip::Unreadable)?
        .last_write_time();
    Ok((
        file,
        Seen {
            identity: FileIdentity {
                volume_serial,
                file_id,
            },
            modified,
        },
    ))
}

/// SHA-256 of the first `limit` bytes of `file` (all of it with `u64::MAX`). `None` when
/// cancelled. `tick` gets the bytes read since the last call.
fn hash_prefix(
    file: &mut File,
    limit: u64,
    cancel: &CancelToken,
    tick: &mut dyn FnMut(u64),
) -> io::Result<Option<[u8; 32]>> {
    let mut hasher = Sha256::new()?;
    let mut buf = vec![0u8; READ_CHUNK];
    let mut left = limit;
    while left > 0 {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let want = usize::try_from(left.min(READ_CHUNK as u64)).unwrap_or(READ_CHUNK);
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n])?;
        left = left.saturating_sub(n as u64);
        tick(n as u64);
    }
    hasher.finish().map(Some)
}

fn bump(skipped: &mut Skipped, why: &OpenSkip) {
    match why {
        OpenSkip::Cloud => skipped.cloud += 1,
        OpenSkip::Reparse => skipped.reparse += 1,
        OpenSkip::Hardlinks => skipped.hardlinks += 1,
        OpenSkip::Unreadable => skipped.unreadable += 1,
    }
}

/// Searches the live tree for duplicate files.
///
/// `is_excluded` answers for a path the user excluded (REQ-097): such files are never
/// candidates. `progress` is called often (the caller throttles it).
#[must_use]
pub fn find(
    tree: &Tree,
    protected: &ProtectedSet,
    config: FindConfig,
    is_excluded: &dyn Fn(&str) -> bool,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(&Progress),
) -> Report {
    let min = config.clamped_min_size();
    let mut report = Report::default();

    // 1. Sizes, from the tree only: no file is opened.
    let mut by_size: BTreeMap<u64, Vec<NodeId>> = BTreeMap::new();
    for i in 0..tree.len() {
        let Ok(id) = NodeId::try_from(i) else { break };
        if tree.is_dir(id) {
            continue;
        }
        let flags = tree.flags(id);
        if flags.contains(NodeFlags::CLOUD_ONLY) {
            report.skipped.cloud += 1;
            continue;
        }
        let size = tree.logical(id);
        if size < min {
            continue;
        }
        if flags.contains(NodeFlags::HARDLINK) || (tree.links_known() && tree.has_scan_links(id)) {
            report.skipped.hardlinks += 1;
            continue;
        }
        by_size.entry(size).or_default().push(id);
    }
    progress(&Progress {
        phase: Phase::Sizes,
        files_done: 0,
        files_total: 0,
        bytes_done: 0,
        bytes_total: 0,
    });

    // 2. Paths, tiers and exclusions only for sizes seen twice or more.
    let mut sized: Vec<(u64, Vec<Candidate>)> = Vec::new();
    for (size, ids) in by_size {
        if ids.len() < 2 {
            continue;
        }
        let mut list = Vec::new();
        for id in ids {
            let path = tree.path(id);
            let tier = protected.tier_of(&path);
            if tier == Some(Tier::System) {
                report.skipped.system += 1;
                continue;
            }
            // Single call site for the user exclusions (REQ-097).
            if is_excluded(&path) {
                report.skipped.excluded += 1;
                continue;
            }
            list.push(Candidate {
                node: id,
                path,
                tier,
                seen: None,
            });
        }
        if list.len() >= 2 {
            sized.push((size, list));
        }
    }
    if cancel.is_cancelled() {
        report.cancelled = true;
        return report;
    }

    // 3. Partial hash.
    let files_total: u64 = sized.iter().map(|(_, l)| l.len() as u64).sum();
    let bytes_total: u64 = sized
        .iter()
        .map(|(s, l)| s.min(&PARTIAL_BYTES) * l.len() as u64)
        .sum();
    let mut p = Progress {
        phase: Phase::Partial,
        files_done: 0,
        files_total,
        bytes_done: 0,
        bytes_total,
    };
    let mut partial: Vec<(u64, Vec<Candidate>)> = Vec::new();
    for (size, list) in sized {
        let mut by_digest: HashMap<[u8; 32], Vec<Candidate>> = HashMap::new();
        for mut c in list {
            if cancel.is_cancelled() {
                report.cancelled = true;
                return report;
            }
            let digest = match open_checked(&c.path, size) {
                Ok((mut file, seen)) => {
                    let mut tick = |n: u64| {
                        p.bytes_done = p.bytes_done.saturating_add(n);
                    };
                    match hash_prefix(&mut file, PARTIAL_BYTES, cancel, &mut tick) {
                        Ok(Some(d)) => {
                            c.seen = Some(seen);
                            Some(d)
                        }
                        Ok(None) => {
                            report.cancelled = true;
                            return report;
                        }
                        Err(_) => {
                            report.skipped.unreadable += 1;
                            None
                        }
                    }
                }
                Err(why) => {
                    bump(&mut report.skipped, &why);
                    None
                }
            };
            p.files_done += 1;
            progress(&p);
            if let Some(d) = digest {
                by_digest.entry(d).or_default().push(c);
            }
        }
        for (_, group) in by_digest {
            if group.len() >= 2 {
                partial.push((size, group));
            }
        }
    }

    // 4. Full hash (a file no bigger than the partial read is already whole).
    let mut p = Progress {
        phase: Phase::Full,
        files_done: 0,
        files_total: partial.iter().map(|(_, l)| l.len() as u64).sum(),
        bytes_done: 0,
        bytes_total: partial
            .iter()
            .filter(|(s, _)| *s > PARTIAL_BYTES)
            .map(|(s, l)| s * l.len() as u64)
            .sum(),
    };
    progress(&p);
    let mut groups: Vec<Group> = Vec::new();
    for (size, list) in partial {
        let mut by_digest: HashMap<[u8; 32], Vec<(Candidate, Seen)>> = HashMap::new();
        for c in list {
            if cancel.is_cancelled() {
                report.cancelled = true;
                return report;
            }
            let Some(before) = c.seen else { continue };
            let digest = match open_checked(&c.path, size) {
                // The file must be the one of the partial pass, unchanged.
                Ok((_, now)) if now != before => {
                    report.skipped.unreadable += 1;
                    None
                }
                Ok((mut file, _)) if size > PARTIAL_BYTES => {
                    let mut tick = |n: u64| {
                        p.bytes_done = p.bytes_done.saturating_add(n);
                    };
                    match hash_prefix(&mut file, u64::MAX, cancel, &mut tick) {
                        Ok(Some(d)) => Some(d),
                        Ok(None) => {
                            report.cancelled = true;
                            return report;
                        }
                        Err(_) => {
                            report.skipped.unreadable += 1;
                            None
                        }
                    }
                }
                Ok((mut file, _)) => {
                    match hash_prefix(&mut file, PARTIAL_BYTES, cancel, &mut |_| {}) {
                        Ok(Some(d)) => Some(d),
                        Ok(None) => {
                            report.cancelled = true;
                            return report;
                        }
                        Err(_) => {
                            report.skipped.unreadable += 1;
                            None
                        }
                    }
                }
                Err(why) => {
                    bump(&mut report.skipped, &why);
                    None
                }
            };
            p.files_done += 1;
            progress(&p);
            if let Some(d) = digest {
                by_digest.entry(d).or_default().push((c, before));
            }
        }
        for (sha256, members) in by_digest {
            let mut ids = BTreeSet::new();
            let mut copies: Vec<Copy> = members
                .into_iter()
                // The same object reached twice is one copy.
                .filter(|(_, seen)| {
                    ids.insert((seen.identity.volume_serial, seen.identity.file_id))
                })
                .map(|(c, seen)| Copy {
                    node: c.node,
                    on_disk: tree.on_disk(c.node),
                    path: c.path,
                    modified: seen.modified,
                    identity: seen.identity,
                    tier: c.tier,
                })
                .collect();
            if copies.len() >= 2 {
                copies.sort_by(|a, b| a.modified.cmp(&b.modified).then(a.path.cmp(&b.path)));
                groups.push(Group {
                    size,
                    sha256,
                    copies,
                });
            }
        }
    }
    groups.sort_by(|a, b| {
        b.recoverable()
            .cmp(&a.recoverable())
            .then(a.copies[0].path.cmp(&b.copies[0].path))
    });
    if groups.len() > MAX_GROUPS {
        report.groups_dropped = (groups.len() - MAX_GROUPS) as u64;
        groups.truncate(MAX_GROUPS);
    }
    report.groups = groups;
    report
}

/// The copies to remove from one group: `(group index, copy indices)`.
pub type Selection = (u32, Vec<u32>);

/// Why a removal order is refused before anything is touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalRejected {
    /// Nothing chosen.
    Empty,
    /// More than [`MAX_ITEMS`] copies in one order.
    TooMany(usize),
    /// The group is not in the report.
    UnknownGroup(u32),
    /// The same group twice in the order.
    RepeatedGroup(u32),
    /// The copy is not in its group.
    UnknownCopy(u32, u32),
    /// The same copy twice.
    RepeatedCopy(u32, u32),
    /// Every copy of the group was chosen: at least one must stay (REQ-096).
    NoCopyLeft(u32),
    /// The copy is personal data and expert mode is off (REQ-096).
    NeedsExpert(u32, u32),
    /// The copy is in the `System` tier now (the list is compiled, so this means the report is
    /// not from this list).
    System(u32, u32),
}

impl std::fmt::Display for RemovalRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("no copy was chosen"),
            Self::TooMany(n) => write!(f, "{n} copies (at most {MAX_ITEMS})"),
            Self::UnknownGroup(g) => write!(f, "group {g} is not in the analysis"),
            Self::RepeatedGroup(g) => write!(f, "group {g} is repeated"),
            Self::UnknownCopy(g, c) => write!(f, "copy {c} is not in group {g}"),
            Self::RepeatedCopy(g, c) => write!(f, "copy {c} of group {g} is repeated"),
            Self::NoCopyLeft(g) => write!(f, "group {g} would keep no copy"),
            Self::NeedsExpert(g, c) => {
                write!(
                    f,
                    "copy {c} of group {g} is personal data: it needs expert mode"
                )
            }
            Self::System(g, c) => write!(f, "copy {c} of group {g} is protected system data"),
        }
    }
}

/// Checks a removal order against the stored report and turns it into items for
/// [`crate::manual::run`]. `protected` is the full compiled list: the tier is checked again,
/// not taken from the report.
///
/// # Errors
/// The first problem; nothing is touched.
pub fn prepare_removal(
    report: &Report,
    selections: &[Selection],
    protected: &ProtectedSet,
    mode: ExpertMode,
) -> Result<Vec<ReadyItem>, RemovalRejected> {
    let total: usize = selections.iter().map(|(_, c)| c.len()).sum();
    if total == 0 {
        return Err(RemovalRejected::Empty);
    }
    if total > MAX_ITEMS {
        return Err(RemovalRejected::TooMany(total));
    }
    let mut groups_seen = BTreeSet::new();
    let mut out = Vec::new();
    for (g, chosen) in selections {
        if !groups_seen.insert(*g) {
            return Err(RemovalRejected::RepeatedGroup(*g));
        }
        let group = usize::try_from(*g)
            .ok()
            .and_then(|i| report.groups.get(i))
            .ok_or(RemovalRejected::UnknownGroup(*g))?;
        let mut picked = BTreeSet::new();
        for c in chosen {
            if !picked.insert(*c) {
                return Err(RemovalRejected::RepeatedCopy(*g, *c));
            }
            if usize::try_from(*c).map_or(true, |i| i >= group.copies.len()) {
                return Err(RemovalRejected::UnknownCopy(*g, *c));
            }
        }
        if picked.len() >= group.copies.len() {
            return Err(RemovalRejected::NoCopyLeft(*g));
        }
        let content = |copy: &Copy| ExpectedContent {
            size: group.size,
            modified: copy.modified,
        };
        let keep: Vec<KeptCopy> = group
            .copies
            .iter()
            .zip(0u32..)
            .filter(|(_, i)| !picked.contains(i))
            .map(|(copy, _)| KeptCopy {
                path: copy.path.clone(),
                identity: copy.identity,
                content: content(copy),
            })
            .collect();
        for c in &picked {
            let Some(copy) = usize::try_from(*c).ok().and_then(|i| group.copies.get(i)) else {
                return Err(RemovalRejected::UnknownCopy(*g, *c));
            };
            match protected.tier_of(&copy.path) {
                Some(Tier::System) => return Err(RemovalRejected::System(*g, *c)),
                Some(Tier::UserData) if !mode.is_on() => {
                    return Err(RemovalRejected::NeedsExpert(*g, *c));
                }
                _ => {}
            }
            out.push(ReadyItem {
                item: ManualItem {
                    node: copy.node,
                    path: copy.path.clone(),
                    size_on_disk: copy.on_disk,
                    is_dir: false,
                    tier: protected.tier_of(&copy.path),
                },
                identity: copy.identity,
                content: Some(content(copy)),
                keep: keep.clone(),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_size_is_clamped_to_its_range() {
        assert_eq!(FindConfig { min_size: 1 }.clamped_min_size(), MIN_MIN_SIZE);
        assert_eq!(
            FindConfig { min_size: u64::MAX }.clamped_min_size(),
            MAX_MIN_SIZE
        );
        assert_eq!(FindConfig::default().clamped_min_size(), DEFAULT_MIN_SIZE);
    }
}
