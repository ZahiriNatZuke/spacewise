//! Revalidation of one item right before it is cleaned (REQ-030, REQ-031, REQ-032, REQ-033;
//! T14).
//!
//! Between the preview and the confirmation the disk can change: a folder replaced by a
//! junction, a file replaced by another with the same name, a volume mounted in a folder, a
//! USB disk in place of the scanned one. Right before acting, [`revalidate`]:
//!
//! 1. normalizes the requested path and rejects it if it is protected, has an alternate data
//!    stream, `.`/`..`, is a drive root or is not below the rule root (no disk access);
//! 2. reads the class of the volume of the rule root now and rejects anything but `Fixed` (or a
//!    removable drive the user confirmed by name, REQ-098, see [`ConfirmedRemovable`]);
//! 3. reads the attributes of the item by path (no handle on the file) and skips cloud files;
//! 4. checks that no folder from the rule root down to the item is a reparse point;
//! 5. opens the item with `FILE_FLAG_OPEN_REPARSE_POINT` (a link is never followed) and, on
//!    that handle, checks the attributes again, the `(VolumeSerial, FileId)` saved in the
//!    preview, the volume of the rule root and the final path (`GetFinalPathNameByHandleW`),
//!    normalized like the protected list: it must be exactly the expected path below the final
//!    path of the rule root and not protected.
//!
//! The handle stays open in [`Revalidated`] so T15 deletes on it (REQ-031). Nothing here
//! deletes anything.

#![cfg(windows)]

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use spacewise_rules::normalize::{NormalizedPath, ShortNames, UpCase, normalize};
use spacewise_rules::protected::ProtectedSet;
use spacewise_scanner::cloud::is_cloud_only;
use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT, is_cloud, is_name_surrogate};
use spacewise_scanner::volumes::{self, DRIVE_FIXED, VolumeClass};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, SYNCHRONIZE,
};

use crate::decide::{Decision, Order, Refusal, RejectReason, SkipReason, decide};
use crate::ffi::{file_info, final_path};

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_PATH_NOT_FOUND: i32 = 3;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;

/// `(VolumeSerial, FileId)`: the identity of an entry (REQ-008, REQ-031), as `FileIdInfo`
/// returns it (64-bit serial, 128-bit id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub volume_serial: u64,
    pub file_id: u128,
}

/// What the preview saved for one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expected<'a> {
    /// Absolute path of the item, as listed in the preview.
    pub path: &'a str,
    /// Root of the rule that proposed it (the resolved pattern root).
    pub rule_root: &'a str,
    /// Identity read when the preview was built ([`identify`]).
    pub identity: FileIdentity,
    /// The preview listed the item itself as a link (junction or symlink): it is removed as an
    /// entry, never followed (REQ-032).
    pub is_link: bool,
}

/// Class of a lettered volume at the time of cleaning.
pub trait VolumeProbe {
    /// `None` when the drive is not a fixed, removable or network disk (CD, RAM, missing).
    fn class(&self, letter: char) -> Option<VolumeClass>;
}

/// The real volumes, classified like the scanner does (REQ-001). A removable drive is always
/// `Removable` here, never cleaned: only [`ConfirmedRemovable`] lifts that, for the one drive
/// the user confirmed by name.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemVolumes;

/// A removable drive the user confirmed in the native dialog that names it (REQ-098): its letter
/// and the volume serial the preview read (`FileIdInfo`, 64-bit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovableGrant {
    pub letter: char,
    pub volume_serial: u64,
}

/// What [`ConfirmedRemovable`] reads now about a removable drive.
pub trait RemovableProbe {
    /// File system name (`NTFS`, `exFAT`...), `None` when it cannot be read.
    fn filesystem(&self, letter: char) -> Option<String>;
    /// The drive has an active Recycle Bin.
    fn recycle_bin_active(&self, letter: char) -> bool;
    /// 64-bit serial of the volume (as `FileIdInfo` reports it), `None` when unreadable.
    fn volume_serial(&self, letter: char) -> Option<u64>;
}

/// The volumes of [`SystemVolumes`], except that the one confirmed removable drive is
/// `RemovableWithBin` while it is still the drive of the preview: same letter, same serial,
/// NTFS and with an active Recycle Bin, all read again now (REQ-098, F4-14).
pub struct ConfirmedRemovable<'a> {
    pub inner: &'a dyn VolumeProbe,
    pub probe: &'a dyn RemovableProbe,
    pub grant: RemovableGrant,
}

impl std::fmt::Debug for ConfirmedRemovable<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfirmedRemovable")
            .field("grant", &self.grant)
            .finish_non_exhaustive()
    }
}

impl VolumeProbe for ConfirmedRemovable<'_> {
    fn class(&self, letter: char) -> Option<VolumeClass> {
        let class = self.inner.class(letter)?;
        if !class.is_removable() || !letter.eq_ignore_ascii_case(&self.grant.letter) {
            return Some(class.unattended());
        }
        let still_same = self.probe.volume_serial(letter) == Some(self.grant.volume_serial);
        let fs = self.probe.filesystem(letter).unwrap_or_default();
        let bin = self.probe.recycle_bin_active(letter);
        if still_same {
            Some(volumes::refine_removable(VolumeClass::Removable, &fs, bin))
        } else {
            Some(VolumeClass::Removable)
        }
    }
}

impl VolumeProbe for SystemVolumes {
    fn class(&self, letter: char) -> Option<VolumeClass> {
        use spacewise_scanner::ffi::r#enum as sys;
        let drive_type = sys::drive_type(&format!("{letter}:\\"));
        let bus = if drive_type == DRIVE_FIXED {
            sys::bus_type(letter)
        } else {
            None
        };
        volumes::classify(drive_type, bus).map(VolumeClass::unattended)
    }
}

/// The real removable drives, read now.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRemovable;

impl RemovableProbe for SystemRemovable {
    fn filesystem(&self, letter: char) -> Option<String> {
        spacewise_scanner::ffi::r#enum::volume_information(&format!("{letter}:\\"))
            .map(|(_, fs)| fs)
    }

    fn recycle_bin_active(&self, letter: char) -> bool {
        crate::ffi::recycle_probe::recycle_bin_active(letter)
    }

    fn volume_serial(&self, letter: char) -> Option<u64> {
        let root = verbatim(&format!("{letter}:\\"));
        let dir = open(&root, OpenMode::Inspect, false).ok()?;
        file_info::file_id(&dir).ok().map(|(serial, _)| serial)
    }
}

/// What the revalidation compares against: the compiled protected list, the same
/// normalization (volume case table and 8.3 expansion) and the volume classes.
pub struct Context<'a> {
    pub protected: &'a ProtectedSet,
    pub upcase: &'a dyn UpCase,
    pub short: &'a dyn ShortNames,
    pub volumes: &'a dyn VolumeProbe,
}

impl std::fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("protected", &self.protected)
            .finish_non_exhaustive()
    }
}

impl Context<'_> {
    /// The final path of an entry (as `GetFinalPathNameByHandleW` or a folder walk returns it),
    /// normalized like the list, is protected (REQ-030, REQ-031). A path that does not
    /// normalize counts as protected: it is never cleaned.
    #[must_use]
    pub fn protects(&self, final_path: &Path) -> bool {
        match normalize(&final_path.to_string_lossy(), self.upcase, self.short) {
            Ok(p) => self.protected.is_protected_normalized(&p),
            Err(_) => true,
        }
    }

    /// The item is the root of its rule (`%TEMP%` for `user-temp`): only its contents are
    /// cleaned, never the folder itself (REQ-030). When a path does not normalize the answer is
    /// `true`, the safe side.
    #[must_use]
    pub fn is_rule_root(&self, expected: &Expected<'_>) -> bool {
        match (
            normalize(expected.path, self.upcase, self.short),
            normalize(expected.rule_root, self.upcase, self.short),
        ) {
            (Ok(path), Ok(root)) => path == root,
            _ => true,
        }
    }
}

/// Rights of the revalidated handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// `FILE_READ_ATTRIBUTES` only (dry run, REQ-027).
    Inspect,
    /// Adds `DELETE`, so T15 can delete on this same handle (REQ-031, REQ-050).
    ForDelete,
}

/// An item that passed every check, with its handle still open.
#[derive(Debug)]
pub struct Revalidated {
    file: File,
    final_path: PathBuf,
    normalized: NormalizedPath,
    identity: FileIdentity,
    volume: VolumeClass,
    is_dir: bool,
    is_link: bool,
}

impl Revalidated {
    /// The handle opened with `FILE_FLAG_OPEN_REPARSE_POINT` that was checked.
    #[must_use]
    pub const fn file(&self) -> &File {
        &self.file
    }

    /// Gives the handle away (T15 deletes on it).
    #[must_use]
    pub fn into_file(self) -> File {
        self.file
    }

    /// Final path of the handle as Windows returned it (`\\?\`-prefixed).
    #[must_use]
    pub fn final_path(&self) -> &Path {
        &self.final_path
    }

    /// Final path in the normalized comparison form.
    #[must_use]
    pub const fn normalized(&self) -> &NormalizedPath {
        &self.normalized
    }

    #[must_use]
    pub const fn identity(&self) -> FileIdentity {
        self.identity
    }

    /// Class of the volume, read at the time of cleaning (always `Fixed` here).
    #[must_use]
    pub const fn volume(&self) -> VolumeClass {
        self.volume
    }

    #[must_use]
    pub const fn is_dir(&self) -> bool {
        self.is_dir
    }

    /// The item is itself a link, removed as an entry (REQ-032).
    #[must_use]
    pub const fn is_link(&self) -> bool {
        self.is_link
    }
}

/// Result of the checks that need no access to the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prechecked {
    /// Normalized requested path.
    pub path: NormalizedPath,
    /// Normalized rule root.
    pub root: NormalizedPath,
    /// Class of the root's volume now.
    pub volume: VolumeClass,
    drive: char,
    /// Original components of the item below the drive (no `.`/`..`, no empty ones).
    parts: Vec<String>,
    /// Original components of the rule root below the drive.
    root_parts: Vec<String>,
}

/// What [`revalidate`] read from the open handle and the rule root, for [`check_observed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Observed<'a> {
    /// Attributes of the item read on the handle.
    pub attributes: u32,
    /// Reparse tag of the item read on the handle (0 when it is not a reparse point).
    pub reparse_tag: u32,
    /// Identity read on the handle.
    pub identity: FileIdentity,
    /// Volume serial of the rule root.
    pub root_volume_serial: u64,
    /// Final path of the rule root.
    pub root_final: &'a str,
    /// Final path of the item.
    pub item_final: &'a str,
}

/// Identity of `path` for the preview (REQ-031). Opens it with `FILE_READ_ATTRIBUTES` and
/// `FILE_FLAG_OPEN_REPARSE_POINT` only; a cloud file is not opened (REQ-033).
///
/// # Errors
/// The entry cannot be read, or it is a cloud file.
pub fn identify(path: &Path) -> io::Result<FileIdentity> {
    let os = verbatim(&path.to_string_lossy());
    let attrs = file_info::path_attributes(&os)?;
    if is_cloud_only(attrs) {
        return Err(io::Error::other("cloud file: not opened"));
    }
    let file = open(&os, OpenMode::Inspect, true)?;
    let (volume_serial, file_id) = file_info::file_id(&file)?;
    Ok(FileIdentity {
        volume_serial,
        file_id,
    })
}

/// Checks that need no access to the item: normalization, protected list, rule root and the
/// class of the volume now.
///
/// # Errors
/// The refusal; nothing on disk was opened.
pub fn precheck(ctx: &Context<'_>, expected: &Expected<'_>) -> Result<Prechecked, Refusal> {
    let reject = |r| Err(Refusal::Reject(r));
    let (Some((drive, parts)), Some((root_drive, root_parts))) = (
        split_drive_path(expected.path),
        split_drive_path(expected.rule_root),
    ) else {
        return reject(RejectReason::InvalidPath);
    };
    let Ok(path) = normalize(expected.path, ctx.upcase, ctx.short) else {
        return reject(RejectReason::InvalidPath);
    };
    if ctx.protected.is_protected_normalized(&path) {
        return reject(RejectReason::Protected);
    }
    let Ok(root) = normalize(expected.rule_root, ctx.upcase, ctx.short) else {
        return reject(RejectReason::InvalidPath);
    };
    if path.depth() == 0 || root.depth() == 0 {
        return reject(RejectReason::InvalidPath);
    }
    if !drive.eq_ignore_ascii_case(&root_drive) || !path.starts_with(&root) {
        return reject(RejectReason::OutsideRoot);
    }
    let volume = volume_class(ctx, drive)?;
    Ok(Prechecked {
        path,
        root,
        volume,
        drive,
        parts,
        root_parts,
    })
}

/// Checks what was read on the handle against the preview. Pure: used by [`revalidate`] and
/// testable with simulated values (another volume, another `FileId`, a moved final path).
///
/// # Errors
/// The refusal.
pub fn check_observed(
    ctx: &Context<'_>,
    expected: &Expected<'_>,
    pre: &Prechecked,
    seen: &Observed<'_>,
) -> Result<VolumeClass, Refusal> {
    let skip = |r| Err(Refusal::Skip(r));
    if is_cloud_only(seen.attributes) || is_cloud(seen.reparse_tag) {
        return skip(SkipReason::Cloud);
    }
    if seen.attributes & ATTR_REPARSE_POINT != 0
        && !(expected.is_link && is_name_surrogate(seen.reparse_tag))
    {
        return skip(SkipReason::ReparseItem);
    }
    // The item is on another volume than the one of the preview (a USB drive swapped for
    // another under the same letter, F4-14): the order itself is refused.
    if seen.identity.volume_serial != expected.identity.volume_serial {
        return Err(Refusal::Reject(RejectReason::VolumeChanged));
    }
    if seen.identity != expected.identity {
        return skip(SkipReason::IdentityChanged);
    }
    if seen.identity.volume_serial != seen.root_volume_serial {
        return skip(SkipReason::OtherVolume);
    }
    let Ok(root_final) = normalize(seen.root_final, ctx.upcase, ctx.short) else {
        return skip(SkipReason::RootUnavailable);
    };
    let Ok(item_final) = normalize(seen.item_final, ctx.upcase, ctx.short) else {
        return skip(SkipReason::PathChanged);
    };
    // The expected final path: the final root plus the requested components below the root.
    let mut want = root_final.as_str().to_owned();
    for part in components(&pre.path).skip(pre.root.depth()) {
        want.push('\\');
        want.push_str(part);
    }
    if item_final.as_str() != want || !item_final.starts_with(&root_final) {
        return skip(SkipReason::PathChanged);
    }
    if item_final.depth() == 0 {
        return Err(Refusal::Reject(RejectReason::InvalidPath));
    }
    if ctx.protected.is_protected_normalized(&item_final) {
        return Err(Refusal::Reject(RejectReason::Protected));
    }
    let Some(letter) = item_final.as_str().chars().next() else {
        return skip(SkipReason::PathChanged);
    };
    let class = volume_class(ctx, letter)?;
    // On a removable drive the letter must also be the one of the preview (REQ-098).
    if class.is_removable() && !letter.eq_ignore_ascii_case(&pre.drive) {
        return Err(Refusal::Reject(RejectReason::VolumeChanged));
    }
    Ok(class)
}

/// Revalidates one item right before cleaning it. On success the handle is open with the
/// rights of `mode` and every check of REQ-031 passed.
///
/// # Errors
/// Why the item is skipped or the order rejected. Nothing is deleted either way.
pub fn revalidate(
    ctx: &Context<'_>,
    expected: &Expected<'_>,
    mode: OpenMode,
) -> Result<Revalidated, Refusal> {
    let pre = precheck(ctx, expected)?;
    let item_os = verbatim(&join_drive(pre.drive, &pre.parts));

    // The item itself, by path only: a cloud file is never opened (REQ-033).
    let attrs = file_info::path_attributes(&item_os).map_err(skip_for)?;
    if is_cloud_only(attrs) {
        return Err(Refusal::Skip(SkipReason::Cloud));
    }
    // From the rule root down to the parent of the item: no junction, symlink or mount point.
    for depth in pre.root_parts.len()..pre.parts.len() {
        let Some(prefix) = pre.parts.get(..depth) else {
            break;
        };
        let attrs = file_info::path_attributes(&verbatim(&join_drive(pre.drive, prefix)))
            .map_err(skip_for)?;
        if attrs & ATTR_REPARSE_POINT != 0 {
            return Err(Refusal::Skip(SkipReason::ReparseComponent));
        }
        if is_cloud_only(attrs) {
            return Err(Refusal::Skip(SkipReason::Cloud));
        }
    }

    let file = open(&item_os, mode, true).map_err(skip_for)?;
    let (attributes, reparse_tag) = file_info::attribute_tag(&file).map_err(skip_for)?;
    let (volume_serial, file_id) = file_info::file_id(&file).map_err(skip_for)?;
    let identity = FileIdentity {
        volume_serial,
        file_id,
    };

    // The rule root, resolved (it may itself be redirected; its final path is what counts).
    let root_os = verbatim(&join_drive(pre.drive, &pre.root_parts));
    let root = open(&root_os, OpenMode::Inspect, false)
        .map_err(|_| Refusal::Skip(SkipReason::RootUnavailable))?;
    let (root_volume_serial, _) =
        file_info::file_id(&root).map_err(|_| Refusal::Skip(SkipReason::RootUnavailable))?;
    let root_final =
        final_path::final_path(&root).map_err(|_| Refusal::Skip(SkipReason::RootUnavailable))?;
    let item_final =
        final_path::final_path(&file).map_err(|_| Refusal::Skip(SkipReason::PathChanged))?;
    let root_final = root_final.to_string_lossy();
    let item_final_text = item_final.to_string_lossy();

    let seen = Observed {
        attributes,
        reparse_tag,
        identity,
        root_volume_serial,
        root_final: &root_final,
        item_final: &item_final_text,
    };
    let volume = check_observed(ctx, expected, &pre, &seen)?;
    let normalized = normalize(&item_final_text, ctx.upcase, ctx.short)
        .map_err(|_| Refusal::Skip(SkipReason::PathChanged))?;
    Ok(Revalidated {
        file,
        final_path: item_final.clone(),
        normalized,
        identity,
        volume,
        is_dir: attributes & ATTR_DIRECTORY != 0,
        is_link: attributes & ATTR_REPARSE_POINT != 0,
    })
}

/// The decision for one item together with its revalidated handle.
#[derive(Debug)]
pub struct Prepared {
    pub decision: Decision,
    /// `Some` only when the decision is [`Decision::Recycle`] or [`Decision::PermanentDelete`].
    pub item: Option<Revalidated>,
}

/// Revalidates and decides in one step, so the handle T15 uses is the one that was checked.
/// Use [`OpenMode::ForDelete`] for a real cleanup.
#[must_use]
pub fn prepare(
    ctx: &Context<'_>,
    expected: &Expected<'_>,
    order: &Order<'_>,
    mode: OpenMode,
) -> Prepared {
    let result = revalidate(ctx, expected, mode);
    let check = match &result {
        Ok(item) => Ok(item.volume()),
        Err(refusal) => Err(*refusal),
    };
    let decision = decide(order, check);
    let item = if decision.acts() { result.ok() } else { None };
    Prepared { decision, item }
}

fn volume_class(ctx: &Context<'_>, letter: char) -> Result<VolumeClass, Refusal> {
    match ctx.volumes.class(letter.to_ascii_uppercase()) {
        Some(VolumeClass::Fixed) => Ok(VolumeClass::Fixed),
        Some(VolumeClass::RemovableWithBin) => Ok(VolumeClass::RemovableWithBin),
        Some(VolumeClass::Removable) => Err(Refusal::Reject(RejectReason::RemovableVolume)),
        Some(VolumeClass::Network) => Err(Refusal::Reject(RejectReason::NetworkVolume)),
        None => Err(Refusal::Reject(RejectReason::UnknownVolume)),
    }
}

fn skip_for(e: io::Error) -> Refusal {
    Refusal::Skip(match e.raw_os_error() {
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => SkipReason::Vanished,
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => SkipReason::InUse,
        Some(code) => SkipReason::OpenFailed(code),
        None => SkipReason::OpenFailed(0),
    })
}

/// Opens with backup semantics (directories too) and full sharing, so nothing else is blocked
/// and the Recycle Bin can still move the item. `no_follow` adds `FILE_FLAG_OPEN_REPARSE_POINT`.
fn open(path: &OsString, mode: OpenMode, no_follow: bool) -> io::Result<File> {
    let mut access = FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0;
    if mode == OpenMode::ForDelete {
        access |= DELETE.0;
    }
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS.0;
    if no_follow {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT.0;
    }
    OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .custom_flags(flags)
        .open(path)
}

/// Components of a normalized path below its drive.
fn components(p: &NormalizedPath) -> impl Iterator<Item = &str> {
    p.as_str().split('\\').filter(|c| !c.is_empty()).skip(1)
}

/// `(drive letter, components)` of an absolute drive-letter path, with or without `\\?\`.
/// `None` for UNC, relative paths, `.`/`..` components or anything after the drive but `\`.
fn split_drive_path(input: &str) -> Option<(char, Vec<String>)> {
    let s = input.replace('/', "\\");
    let s = s
        .strip_prefix(r"\\?\")
        .or_else(|| s.strip_prefix(r"\??\"))
        .unwrap_or(&s);
    let mut chars = s.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next() != Some(':') {
        return None;
    }
    let rest = chars.as_str();
    if !rest.is_empty() && !rest.starts_with('\\') {
        return None;
    }
    let parts: Vec<String> = rest
        .split('\\')
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .collect();
    if parts.iter().any(|c| c == "." || c == "..") {
        return None;
    }
    Some((drive.to_ascii_uppercase(), parts))
}

fn join_drive(drive: char, parts: &[String]) -> String {
    let mut out = format!("{drive}:");
    if parts.is_empty() {
        out.push('\\');
    }
    for p in parts {
        out.push('\\');
        out.push_str(p);
    }
    out
}

/// `\\?\` form, so long paths open and nothing is reinterpreted on the way.
fn verbatim(path: &str) -> OsString {
    let s = path.replace('/', "\\");
    if s.starts_with(r"\\?\") {
        OsString::from(s)
    } else {
        OsString::from(format!(r"\\?\{s}"))
    }
}
