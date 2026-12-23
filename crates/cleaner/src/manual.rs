//! Manual removals chosen item by item: «Enviar a la Papelera» of expert mode (REQ-089 to
//! REQ-091, T6) and the copies of a duplicate group (REQ-096, T8).
//!
//! The UI names node ids of the live scan, never paths. [`resolve_expert_order`] turns them into
//! [`ManualItem`]s from the tree and refuses the whole order when any node is in the `System`
//! tier, holds anything of it below (the tree is walked, not only the node), is a cloud file or
//! has folders that were not read. Then, per item, right before acting:
//!
//! 1. the REQ-031 revalidation ([`crate::revalidate::revalidate`]) with a context whose
//!    protected list enforces the `System` tier ([`ProtectedSet::system_tier_only`]): identity
//!    `(VolumeSerial, FileId)` read before the native confirmation, no reparse point on the
//!    way or on the item, fixed volume, final path not in the `System` tier;
//! 2. for duplicates, the size and modification time read on the revalidated handle, and the
//!    identity, size and modification time of a copy that stays;
//! 3. the Recycle Bin through `IFileOperation` ([`crate::recycle::recycle_item`]): a folder
//!    that now holds something of the `System` tier or a cloud file stays, and only its other
//!    entries go. Never a permanent delete.
//!
//! Every item is written to the operations log under the cleanup mutex, with the expert-mode
//! marker when it applies.

#![cfg(windows)]

use std::collections::{BTreeSet, HashMap};
use std::fs::OpenOptions;
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use spacewise_rules::normalize::{NormalizedPath, ShortNames, UpCase, normalize};
use spacewise_rules::protected::{ProtectedSet, Tier};
use spacewise_scanner::cloud::is_cloud_only;
use spacewise_scanner::tree::{NodeFlags, NodeId, ROOT, Tree};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

use crate::decide::{Decision, Refusal, RejectReason, SkipReason};
use crate::delete::{CleanOutcome, Target};
use crate::dry_run::{ItemResult, with_sent};
use crate::dupes::verbatim;
use crate::engine::CancelToken;
use crate::ffi::file_info;
use crate::lock::{CleanupGuard, CleanupLock, LockError, TryAcquire};
use crate::oplog::{OpAction, OpLog, OpRecord};
use crate::recycle::{self, Recycler};
use crate::revalidate::{self, Context, Expected, FileIdentity, OpenMode};

/// Most items in one order (REQ-091).
pub const MAX_ITEMS: usize = 50;

/// Rule id written to the log for an expert-mode removal.
pub const EXPERT_RULE_ID: &str = "expert-mode";

/// Rule id written to the log for a duplicate copy.
pub const DUPLICATES_RULE_ID: &str = "duplicates";

/// The expert-mode switch as the backend holds it (REQ-090). Off at every start; only the
/// backend turns it on, after its native confirmation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExpertMode {
    #[default]
    Off,
    On,
}

impl ExpertMode {
    #[must_use]
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }
}

/// Why a whole order is refused before anything is read on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderRejected {
    /// Expert mode is off (REQ-091).
    ExpertModeOff,
    /// No node was named.
    Empty,
    /// More than [`MAX_ITEMS`] nodes.
    TooMany(usize),
    /// The same node twice.
    Repeated(NodeId),
    /// The node is not in the tree.
    UnknownNode(NodeId),
    /// The scan root (the drive itself) is never an item.
    ScanRoot(NodeId),
    /// The node lies inside another node of the same order.
    Nested(NodeId),
    /// The node is in the `System` tier (REQ-089).
    SystemTier(NodeId),
    /// Something below the node is in the `System` tier.
    ContainsSystem(NodeId),
    /// The node is a cloud file without a local copy (REQ-033).
    Cloud(NodeId),
    /// The node, or a folder below it, was not read whole (no access, link not entered, cut by
    /// a limit): what it holds is not known, so it is never sent.
    Incomplete(NodeId),
    /// The node is in the `UserData` tier and expert mode is off (duplicates, REQ-096).
    UserDataNeedsExpert(NodeId),
}

impl std::fmt::Display for OrderRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ExpertModeOff => f.write_str("expert mode is off"),
            Self::Empty => f.write_str("no item was chosen"),
            Self::TooMany(n) => write!(f, "{n} items (at most {MAX_ITEMS})"),
            Self::Repeated(id) => write!(f, "node {id} is repeated"),
            Self::UnknownNode(id) => write!(f, "node {id} is not in this scan"),
            Self::ScanRoot(id) => write!(f, "node {id} is the drive itself"),
            Self::Nested(id) => write!(f, "node {id} is inside another chosen item"),
            Self::SystemTier(id) => write!(f, "node {id} is protected system data"),
            Self::ContainsSystem(id) => write!(f, "node {id} holds protected system data"),
            Self::Cloud(id) => write!(f, "node {id} is a cloud file"),
            Self::Incomplete(id) => write!(f, "node {id} holds folders that were not read"),
            Self::UserDataNeedsExpert(id) => {
                write!(f, "node {id} is personal data: it needs expert mode")
            }
        }
    }
}

/// One item of a manual order, resolved from the live tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualItem {
    pub node: NodeId,
    /// Absolute path built from the tree.
    pub path: String,
    /// Bytes on disk of the subtree, as the scan measured them.
    pub size_on_disk: u64,
    pub is_dir: bool,
    /// Tier of the path (`None` when it is not protected at all).
    pub tier: Option<Tier>,
}

/// Flags that mean the subtree of a folder is not fully known.
const UNKNOWN_CONTENT: [NodeFlags; 3] = [
    NodeFlags::UNREADABLE,
    NodeFlags::NOT_ENTERED,
    NodeFlags::TRUNCATED,
];

fn unknown_content(flags: NodeFlags) -> bool {
    UNKNOWN_CONTENT.iter().any(|&f| flags.contains(f))
}

/// The ids are 1 to [`MAX_ITEMS`], all different and all in the tree.
///
/// # Errors
/// The first problem found.
pub fn check_ids(tree: &Tree, ids: &[NodeId]) -> Result<(), OrderRejected> {
    if ids.is_empty() {
        return Err(OrderRejected::Empty);
    }
    if ids.len() > MAX_ITEMS {
        return Err(OrderRejected::TooMany(ids.len()));
    }
    let mut seen = BTreeSet::new();
    for &id in ids {
        if !seen.insert(id) {
            return Err(OrderRejected::Repeated(id));
        }
        if !tree.contains(id) {
            return Err(OrderRejected::UnknownNode(id));
        }
        if id == ROOT || tree.parent(id).is_none() {
            return Err(OrderRejected::ScanRoot(id));
        }
    }
    Ok(())
}

/// True when some node of `ids` other than `id` is an ancestor of `id`.
fn nested_in_order(tree: &Tree, id: NodeId, ids: &BTreeSet<NodeId>) -> bool {
    let mut cur = tree.parent(id);
    while let Some(p) = cur {
        if ids.contains(&p) {
            return true;
        }
        cur = tree.parent(p);
    }
    false
}

/// Walks the subtree of `id` (below it) and refuses it when any descendant is in the `System`
/// tier or was not read whole. Paths are built incrementally from the node's own path.
///
/// # Errors
/// [`OrderRejected::ContainsSystem`] or [`OrderRejected::Incomplete`].
pub fn check_subtree(
    tree: &Tree,
    id: NodeId,
    path: &str,
    protected: &ProtectedSet,
) -> Result<(), OrderRejected> {
    // A tree root of the `System` tier below the node (for example `.ssh` of a profile) is
    // found without walking.
    if protected.covers_tier(path, Tier::System) {
        return Err(OrderRejected::ContainsSystem(id));
    }
    let mut stack: Vec<(NodeId, String)> = tree
        .children(id)
        .map(|c| (c, format!("{path}\\{}", tree.name_lossy(c))))
        .collect();
    while let Some((node, node_path)) = stack.pop() {
        if protected.tier_of(&node_path) == Some(Tier::System) {
            return Err(OrderRejected::ContainsSystem(id));
        }
        if tree.is_dir(node) && unknown_content(tree.flags(node)) {
            return Err(OrderRejected::Incomplete(id));
        }
        for c in tree.children(node) {
            stack.push((c, format!("{node_path}\\{}", tree.name_lossy(c))));
        }
    }
    Ok(())
}

/// Checks one node of an order against the tree and the compiled list (full set: both tiers).
///
/// # Errors
/// Why the node is not allowed.
pub fn check_node(
    tree: &Tree,
    id: NodeId,
    protected: &ProtectedSet,
) -> Result<ManualItem, OrderRejected> {
    let path = tree.path(id);
    let tier = protected.tier_of(&path);
    if tier == Some(Tier::System) {
        return Err(OrderRejected::SystemTier(id));
    }
    let flags = tree.flags(id);
    if flags.contains(NodeFlags::CLOUD_ONLY) {
        return Err(OrderRejected::Cloud(id));
    }
    let is_dir = tree.is_dir(id);
    if is_dir {
        if unknown_content(flags) {
            return Err(OrderRejected::Incomplete(id));
        }
        check_subtree(tree, id, &path, protected)?;
    }
    Ok(ManualItem {
        node: id,
        size_on_disk: tree.on_disk(id),
        path,
        is_dir,
        tier,
    })
}

/// Resolves an expert-mode order (REQ-091): expert mode on, 1 to 50 different nodes of the
/// live tree, none the drive itself or inside another one of the order, none in the `System`
/// tier or holding anything of it, none a cloud file. `protected` is the full compiled list.
///
/// # Errors
/// The first problem found; nothing on disk is read.
pub fn resolve_expert_order(
    tree: &Tree,
    ids: &[NodeId],
    protected: &ProtectedSet,
    mode: ExpertMode,
) -> Result<Vec<ManualItem>, OrderRejected> {
    if !mode.is_on() {
        return Err(OrderRejected::ExpertModeOff);
    }
    check_ids(tree, ids)?;
    let all: BTreeSet<NodeId> = ids.iter().copied().collect();
    ids.iter()
        .map(|&id| {
            if nested_in_order(tree, id, &all) {
                return Err(OrderRejected::Nested(id));
            }
            check_node(tree, id, protected)
        })
        .collect()
}

/// `C:\Users` for `C:\Users\user\Downloads\x`, or the item itself right below the drive: the
/// anchor the revalidation checks from (no reparse point from there down to the item).
#[must_use]
pub fn anchor(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut parts = rest.split('\\').filter(|c| !c.is_empty());
    let drive = parts.next()?;
    let first = parts.next()?;
    Some(format!("{drive}\\{first}"))
}

/// Identity of each item, read right before the native confirmation (REQ-031): the same object
/// must be there when the item is acted on. A cloud file is never opened.
///
/// # Errors
/// The item cannot be read (it vanished, it is a cloud file...).
pub fn identify(item: &ManualItem) -> io::Result<FileIdentity> {
    revalidate::identify(Path::new(&item.path))
}

/// What a copy of a duplicate group must still be: the size and modification time of the analysis
/// (REQ-096). The identity is checked by the revalidation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedContent {
    pub size: u64,
    /// `LastWriteTime` (100-ns intervals since 1601).
    pub modified: u64,
}

impl ExpectedContent {
    fn matches(&self, meta: &std::fs::Metadata) -> bool {
        meta.file_size() == self.size && meta.last_write_time() == self.modified
    }
}

/// A copy that stays, as the analysis saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCopy {
    pub path: String,
    pub identity: FileIdentity,
    pub content: ExpectedContent,
}

impl KeptCopy {
    /// Still the same object with the size and modification time of the analysis. A cloud file
    /// is never opened and does not count.
    fn is_unchanged(&self) -> bool {
        self.probe().is_ok_and(|same| same)
    }

    fn probe(&self) -> io::Result<bool> {
        let path = verbatim(&self.path);
        if is_cloud_only(file_info::path_attributes(&path)?) {
            return Ok(false);
        }
        // Everything is read from one handle, which gives no access to the data.
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&path)?;
        let (volume_serial, file_id) = file_info::file_id(&file)?;
        let now = FileIdentity {
            volume_serial,
            file_id,
        };
        Ok(now == self.identity && self.content.matches(&file.metadata()?))
    }
}

/// One item ready to run: what the tree said plus what was read before the confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyItem {
    pub item: ManualItem,
    pub identity: FileIdentity,
    /// Only for duplicate copies.
    pub content: Option<ExpectedContent>,
    /// Only for duplicate copies: the copies that stay; at least one must still be the
    /// one of the analysis.
    pub keep: Vec<KeptCopy>,
}

/// What kind of manual order runs (for the log).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualKind {
    /// «Enviar a la Papelera» of expert mode.
    Expert,
    /// Copies of a duplicate group; `expert` when expert mode was on for the order.
    Duplicates { expert: bool },
}

impl ManualKind {
    const fn rule_id(self) -> &'static str {
        match self {
            Self::Expert => EXPERT_RULE_ID,
            Self::Duplicates { .. } => DUPLICATES_RULE_ID,
        }
    }

    const fn expert(self) -> bool {
        match self {
            Self::Expert => true,
            Self::Duplicates { expert } => expert,
        }
    }
}

/// Result of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualItemReport {
    pub node: NodeId,
    pub path: String,
    pub size_on_disk: u64,
    pub result: ItemResult,
    /// Bytes of the scan that a folder sent entry by entry left in place on purpose
    /// (protected, excluded or cloud). Zero until [`ManualReport::measure`].
    pub kept_bytes: u64,
    /// Bytes of the scan that stayed because the Recycle Bin did not take them, or not
    /// verifiably. Zero until [`ManualReport::measure`].
    pub failed_bytes: u64,
}

impl ManualItemReport {
    fn measure(&mut self, ctx: &Context<'_>, tree: &Tree) {
        let ItemResult::ContentsMovedToRecycleBin {
            kept_paths,
            failed_paths,
            ..
        } = &self.result
        else {
            return;
        };
        let names = (ctx.upcase, ctx.short);
        self.kept_bytes = scan_bytes_at(names, tree, self.node, kept_paths).min(self.size_on_disk);
        self.failed_bytes = scan_bytes_at(names, tree, self.node, failed_paths)
            .min(self.size_on_disk.saturating_sub(self.kept_bytes));
    }

    /// Bytes of this item now in the Recycle Bin: what stayed inside a folder is not counted.
    #[must_use]
    pub fn sent_bytes(&self) -> u64 {
        match self.result {
            ItemResult::MovedToRecycleBin { .. } | ItemResult::ContentsMovedToRecycleBin { .. } => {
                self.size_on_disk
                    .saturating_sub(self.kept_bytes)
                    .saturating_sub(self.failed_bytes)
            }
            _ => 0,
        }
    }
}

/// Result of a manual order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualReport {
    pub items: Vec<ManualItemReport>,
    pub cancelled: bool,
    pub lock_was_abandoned: bool,
    pub log_errors: u32,
}

impl ManualReport {
    /// Bytes now in the Recycle Bin (sizes of the scan), without what stayed inside the
    /// folders: call [`Self::measure`] first.
    #[must_use]
    pub fn moved_to_recycle_bin_bytes(&self) -> u64 {
        self.items
            .iter()
            .map(ManualItemReport::sent_bytes)
            .fold(0, u64::saturating_add)
    }

    /// Bytes left in place on purpose inside the folders of the order.
    #[must_use]
    pub fn kept_bytes(&self) -> u64 {
        self.items
            .iter()
            .map(|i| i.kept_bytes)
            .fold(0, u64::saturating_add)
    }

    /// Sizes, from the scan `tree` the order came from, what each folder sent entry by entry
    /// left in place. `ctx` normalizes the paths the walk saw the way the tree's are compared.
    /// An entry the scan does not know (created after it) counts as zero.
    pub fn measure(&mut self, ctx: &Context<'_>, tree: &Tree) {
        for item in &mut self.items {
            item.measure(ctx, tree);
        }
    }
}

/// Sum of the scan sizes of `paths` (each the item at `node` or an entry below it). A path
/// that is not in the tree, or that does not normalize, counts as zero.
#[must_use]
pub fn scan_bytes_at(
    (upcase, short): (&dyn UpCase, &dyn ShortNames),
    tree: &Tree,
    node: NodeId,
    paths: &[PathBuf],
) -> u64 {
    if paths.is_empty() || !tree.contains(node) {
        return 0;
    }
    let Ok(top) = normalize(&tree.path(node), upcase, short) else {
        return 0;
    };
    let mut names = FoldedNames::new();
    paths
        .iter()
        .filter_map(|p| normalize(&p.to_string_lossy(), upcase, short).ok())
        .filter_map(|want| node_below(upcase, tree, &mut names, (node, &top), &want))
        .map(|id| tree.on_disk(id))
        .fold(0, u64::saturating_add)
}

/// The entries of each folder already visited, by folded name: a flat folder with thousands of
/// entries is listed once, not once per path.
type FoldedNames = HashMap<NodeId, HashMap<String, NodeId>>;

/// The node of `want`, found from `node` (whose normalized path is `top`) one component at a
/// time, comparing the names of the tree folded like the list.
fn node_below(
    upcase: &dyn UpCase,
    tree: &Tree,
    names: &mut FoldedNames,
    (node, top): (NodeId, &NormalizedPath),
    want: &NormalizedPath,
) -> Option<NodeId> {
    if !want.starts_with(top) {
        return None;
    }
    let depth = top.as_str().split('\\').filter(|c| !c.is_empty()).count();
    let mut id = node;
    for component in want
        .as_str()
        .split('\\')
        .filter(|c| !c.is_empty())
        .skip(depth)
    {
        id = *names
            .entry(id)
            .or_insert_with(|| {
                tree.children(id)
                    .map(|c| (upcase.upper(&tree.name_lossy(c)), c))
                    .collect()
            })
            .get(component)?;
    }
    Some(id)
}

/// Why a manual order did not run.
#[derive(Debug)]
pub enum RunError {
    /// Another cleanup holds the mutex (REQ-078); nothing was touched.
    Busy,
    /// The mutex could not be used.
    Lock(LockError),
}

/// The checks of one duplicate copy on the revalidated handle and on the copy that stays.
fn check_copy(ready: &ReadyItem, file: &std::fs::File) -> Result<(), SkipReason> {
    if let Some(want) = ready.content {
        let meta = file.metadata().map_err(|_| SkipReason::ContentChanged)?;
        if !want.matches(&meta) {
            return Err(SkipReason::ContentChanged);
        }
    }
    if !ready.keep.is_empty() && !ready.keep.iter().any(KeptCopy::is_unchanged) {
        return Err(SkipReason::KeptCopyMissing);
    }
    Ok(())
}

/// Revalidates and recycles one item. `ctx` enforces the `System` tier (and, for duplicates
/// without expert mode, both tiers): see [`ProtectedSet::system_tier_only`].
#[must_use]
pub fn recycle_one(ctx: &Context<'_>, recycler: &Recycler, ready: &ReadyItem) -> ItemResult {
    let Some(root) = anchor(&ready.item.path) else {
        return ItemResult::Rejected(RejectReason::InvalidPath);
    };
    let expected = Expected {
        path: &ready.item.path,
        rule_root: &root,
        identity: ready.identity,
        // A link is never an item here: the revalidation refuses a reparse point.
        is_link: false,
    };
    let checked = match revalidate::revalidate(ctx, &expected, OpenMode::ForDelete) {
        Ok(item) => item,
        Err(Refusal::Skip(r)) => return ItemResult::Skipped(r),
        Err(Refusal::Reject(r)) => return ItemResult::Rejected(r),
    };
    if let Err(reason) = check_copy(ready, checked.file()) {
        return ItemResult::Skipped(reason);
    }
    let target = match Target::from_revalidated(checked) {
        Ok(t) => t,
        Err(e) => return ItemResult::Failed(e.raw_os_error().unwrap_or(-1)),
    };
    let outcome = recycle::recycle_item(ctx, recycler, Decision::Recycle, target, false);
    ItemResult::from_clean(CleanOutcome::Recycled(outcome))
}

/// Runs a manual order: takes the cleanup mutex without waiting (`Busy` touches nothing), then
/// sends each item to the Recycle Bin after its revalidation, and logs every item.
///
/// # Errors
/// [`RunError`]; nothing was touched.
pub fn run(
    lock: &CleanupLock,
    log: &OpLog,
    ctx: &Context<'_>,
    recycler: &Recycler,
    (items, tree): (&[ReadyItem], &Tree),
    kind: ManualKind,
    cancel: &CancelToken,
) -> Result<ManualReport, RunError> {
    let guard = match lock.try_acquire().map_err(RunError::Lock)? {
        TryAcquire::Acquired(g) => g,
        TryAcquire::Busy => return Err(RunError::Busy),
    };
    Ok(run_locked(
        &guard,
        log,
        ctx,
        recycler,
        (items, tree),
        kind,
        cancel,
    ))
}

/// [`run`] with the mutex already held.
#[must_use]
pub fn run_locked(
    guard: &CleanupGuard<'_>,
    log: &OpLog,
    ctx: &Context<'_>,
    recycler: &Recycler,
    (items, tree): (&[ReadyItem], &Tree),
    kind: ManualKind,
    cancel: &CancelToken,
) -> ManualReport {
    let mut report = ManualReport {
        items: Vec::new(),
        cancelled: false,
        lock_was_abandoned: guard.was_abandoned(),
        log_errors: 0,
    };
    let write = |record: &OpRecord, errors: &mut u32| {
        if log.append(guard, record).is_err() {
            *errors += 1;
        }
    };
    if guard.was_abandoned() {
        write(
            &OpRecord::note(
                "mutex_abandoned",
                Some("the previous cleanup died without releasing the mutex".to_owned()),
            ),
            &mut report.log_errors,
        );
    }
    for ready in items {
        let result = if cancel.is_cancelled() {
            report.cancelled = true;
            ItemResult::NotStarted
        } else {
            recycle_one(ctx, recycler, ready)
        };
        let mut line = ManualItemReport {
            node: ready.item.node,
            path: ready.item.path.clone(),
            size_on_disk: ready.item.size_on_disk,
            result,
            kept_bytes: 0,
            failed_bytes: 0,
        };
        line.measure(ctx, tree);
        if line.result != ItemResult::NotStarted {
            let detail = line.result.detail();
            let (size, detail) = match line.result {
                ItemResult::ContentsMovedToRecycleBin { .. } => {
                    let sent = line.sent_bytes();
                    (sent, detail.map(|d| with_sent(&d, sent)))
                }
                _ => (line.size_on_disk, detail),
            };
            let record = OpRecord {
                rule_id: kind.rule_id().to_owned(),
                path: line.path.clone(),
                size,
                action: OpAction::Recycle,
                result: line.result.token(),
                dry_run: false,
                detail,
                sha256: None,
                approved_by_user: false,
                expert: kind.expert(),
            };
            write(&record, &mut report.log_errors);
        }
        report.items.push(line);
    }
    if report.cancelled {
        let not_started = report
            .items
            .iter()
            .filter(|i| i.result == ItemResult::NotStarted)
            .count();
        write(
            &OpRecord::note("cancelled", Some(format!("not_started={not_started}"))),
            &mut report.log_errors,
        );
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_is_the_first_folder_below_the_drive() {
        assert_eq!(
            anchor(r"C:\Users\user\Downloads\x").as_deref(),
            Some(r"C:\Users")
        );
        assert_eq!(
            anchor(r"\\?\D:\Downloads").as_deref(),
            Some(r"D:\Downloads")
        );
        assert_eq!(anchor(r"D:\"), None);
    }
}
