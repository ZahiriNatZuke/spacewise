//! Real freeable space of a selection (REQ-021).
//!
//! A file with several hardlinks only frees space when **all** its links are inside the
//! selection; otherwise it counts 0 and the estimate says so. The link count is read by
//! opening only the candidate files (`ffi::links`), never the cloud-only ones (REQ-010). A file
//! with several links is attributed, deterministically, to the first path in ordinal order.

use std::collections::{HashMap, HashSet};

use rayon::prelude::*;
use spacewise_scanner::tree::{NodeFlags, NodeId, ROOT, Tree};

use crate::ffi::links::{self, LinkInfo};

/// Where the link count of a file comes from. Production uses [`SystemLinks`].
pub trait LinkSource: Sync {
    /// `None` when the file cannot be opened or queried.
    fn link_info(&self, path: &str) -> Option<LinkInfo>;
}

/// Link counts read from the file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemLinks;

impl LinkSource for SystemLinks {
    fn link_info(&self, path: &str) -> Option<LinkInfo> {
        links::query(path)
    }
}

/// How much a candidate really frees.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Estimate {
    /// Bytes on disk that deleting the candidate frees.
    pub on_disk: u64,
    /// Logical bytes of the same files.
    pub logical: u64,
    /// Files that add to the estimate.
    pub files: u64,
    /// Distinct files counted as 0 because some of their hardlinks stay outside the selection.
    pub shared_files: u64,
    /// Bytes on disk that those files would hold (not freed; shown to the user).
    pub shared_on_disk: u64,
    /// Cloud-only files: never opened, 0 bytes (REQ-010).
    pub cloud_files: u64,
    /// Files that could not be opened: counted as 0, the conservative answer.
    pub unreadable_files: u64,
    /// Counted from the tree alone, without opening any file: hardlinks were not checked, so
    /// the figure is an estimate (informative candidates over system folders).
    pub from_tree_only: bool,
}

impl Estimate {
    /// The candidate holds files that free less than they weigh (the UI must say so).
    #[must_use]
    pub fn has_shared(&self) -> bool {
        self.shared_files > 0
    }
}

/// What a file adds to the figure of its root, or why it adds nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileNote {
    /// Its bytes are in the figure.
    Counted,
    /// Only in the cloud: it takes no space here (REQ-010).
    Cloud,
    /// It could not be opened, so nothing is promised for it.
    Unreadable,
    /// Another name of the same file stays outside what is cleaned: deleting this one frees
    /// nothing.
    Shared,
    /// Another name of the same file already has its bytes.
    SameFile,
}

/// A file of a plan, as [`estimate_plan`] tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileShare {
    /// Index of the root it counts for.
    pub root: usize,
    pub node: NodeId,
    /// Bytes it adds to the figure of that root.
    pub bytes: u64,
    pub note: FileNote,
}

/// A cleanup of a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanRoot {
    pub node: NodeId,
    /// A tool cleans it: it runs after what is inside, and what it frees is only an upper bound.
    pub tool: bool,
}

struct FileItem {
    root: usize,
    node: NodeId,
    path: String,
    on_disk: u64,
    logical: u64,
}

fn ordinal_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn depth(tree: &Tree, node: NodeId) -> usize {
    let mut depth = 0;
    let mut current = node;
    while let Some(parent) = tree.parent(current) {
        depth += 1;
        current = parent;
    }
    depth
}

/// Estimates every root of a selection at once; the result has one entry per root, in order.
/// The hardlinks of a file count as inside the selection when all of them lie below some root
/// of `roots`. A file below two nested roots belongs to the outer one (and to the first of two equal roots),
/// so the sum of the entries never counts a file twice.
#[must_use]
pub fn estimate_selection(tree: &Tree, roots: &[NodeId], source: &dyn LinkSource) -> Vec<Estimate> {
    estimate_selection_excluding(tree, roots, source, &HashSet::new())
}

/// Same as [`estimate_selection`], leaving out the subtrees of `excluded`: protected entries
/// inside a candidate are never cleaned, so they free nothing (REQ-030). A hardlink of a file
/// that lies in an excluded subtree stays outside the selection.
#[must_use]
pub fn estimate_selection_excluding(
    tree: &Tree,
    roots: &[NodeId],
    source: &dyn LinkSource,
    excluded: &HashSet<NodeId>,
) -> Vec<Estimate> {
    estimate_selection_cancellable(tree, roots, source, excluded, &|| false)
}

/// Files whose link count is read from disk per parallel batch.
const IO_BATCH: usize = 2048;

/// The scan covered a whole volume (`C:` or `C:\`, maybe with the extended prefix), so every link
/// of a file lies inside the tree.
fn whole_volume(tree: &Tree) -> bool {
    let name = tree.name_lossy(ROOT);
    let name = name.strip_prefix(r"\\?\").unwrap_or(&name);
    let name = name.trim_end_matches('\\');
    name.len() == 2 && name.ends_with(':')
}

type Linked = HashMap<(u32, u64), (u32, Vec<FileItem>)>;

fn absorb(
    out: &mut [Estimate],
    linked: &mut Linked,
    tree: &Tree,
    (index, id): (usize, NodeId),
    path: String,
    info: Option<LinkInfo>,
    tell: &mut dyn FnMut(FileShare),
) {
    let est = &mut out[index];
    let mut tell = |bytes, note| {
        tell(FileShare {
            root: index,
            node: id,
            bytes,
            note,
        });
    };
    let Some(info) = info else {
        est.unreadable_files += 1;
        tell(0, FileNote::Unreadable);
        return;
    };
    let item = FileItem {
        root: index,
        node: id,
        path,
        on_disk: tree.on_disk(id),
        logical: tree.logical(id),
    };
    if info.links <= 1 {
        est.files += 1;
        est.on_disk = est.on_disk.saturating_add(item.on_disk);
        est.logical = est.logical.saturating_add(item.logical);
        tell(item.on_disk, FileNote::Counted);
    } else {
        linked
            .entry((info.volume_serial, info.file_index))
            .or_insert_with(|| (info.links, Vec::new()))
            .1
            .push(item);
    }
}

/// [`estimate_selection_excluding`] that stops early when `cancelled()` turns true (the result is
/// then partial and must be discarded).
///
/// When the tree comes from a whole-volume scan with stable `FileId`s, a file that shares its id
/// with no other path of the scan has one link and is counted without opening it; only the files
/// of a hardlink group (or every file, when the scan is partial or has no ids) are opened to read
/// their link count, in parallel batches.
#[must_use]
pub fn estimate_selection_cancellable(
    tree: &Tree,
    roots: &[NodeId],
    source: &dyn LinkSource,
    excluded: &HashSet<NodeId>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Vec<Estimate> {
    // Shallower roots first, so a file below two nested roots is attributed to the outer one no
    // matter the order of `roots` (the total never depends on it).
    let mut order: Vec<usize> = (0..roots.len()).collect();
    order.sort_by_key(|&i| (depth(tree, roots[i]), i));
    walk(
        tree,
        roots,
        (&order, &|_| false),
        source,
        excluded,
        cancelled,
        &mut |_| {},
    )
}

/// The figures of a plan, one per root and in their order, so that a file counts once and each
/// figure is the sum of what `tell` hears of its files (REQ-008 and REQ-031 of 0.4).
///
/// What is inside a tool counts for itself, not for the tool. A file with several names counts
/// when all of them are in the plan; if one of them is in what a tool cleans, it counts for the
/// tool, so the figure of a folder never depends on a tool that may not run.
#[must_use]
pub fn estimate_plan(
    tree: &Tree,
    roots: &[PlanRoot],
    source: &dyn LinkSource,
    excluded: &HashSet<NodeId>,
    tell: &mut dyn FnMut(FileShare),
) -> Vec<Estimate> {
    let nodes: Vec<NodeId> = roots.iter().map(|r| r.node).collect();
    // Deeper roots first, and a folder before a tool over that same folder.
    let mut order: Vec<usize> = (0..roots.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(depth(tree, nodes[i])), roots[i].tool, i));
    walk(
        tree,
        &nodes,
        (&order, &|i| roots[i].tool),
        source,
        excluded,
        &|| false,
        tell,
    )
}

/// The walk behind every figure. A file below two roots counts for the first one of `order`; a
/// complete hardlink group counts for the root that `last` picks, if it has one, and otherwise
/// for its first path.
fn walk(
    tree: &Tree,
    roots: &[NodeId],
    (order, last): (&[usize], &dyn Fn(usize) -> bool),
    source: &dyn LinkSource,
    excluded: &HashSet<NodeId>,
    cancelled: &(dyn Fn() -> bool + Sync),
    tell: &mut dyn FnMut(FileShare),
) -> Vec<Estimate> {
    let mut out = vec![Estimate::default(); roots.len()];
    // An excluded node is treated as already seen, so its subtree is never walked.
    let mut seen: HashSet<NodeId> = excluded.clone();
    let mut linked: Linked = HashMap::new();
    let skip_io = tree.links_known() && whole_volume(tree);
    let mut batch: Vec<(usize, NodeId)> = Vec::with_capacity(IO_BATCH);

    let flush = |batch: &mut Vec<(usize, NodeId)>,
                 out: &mut [Estimate],
                 linked: &mut Linked,
                 tell: &mut dyn FnMut(FileShare)| {
        let read: Vec<(String, Option<LinkInfo>)> = batch
            .par_iter()
            .map(|&(_, id)| {
                if cancelled() {
                    return (String::new(), None);
                }
                let path = tree.path(id);
                let info = source.link_info(&path);
                (path, info)
            })
            .collect();
        for (&key, (path, info)) in batch.iter().zip(read) {
            absorb(out, linked, tree, key, path, info, tell);
        }
        batch.clear();
    };

    'roots: for &index in order {
        let root = roots[index];
        let mut stack = vec![root];
        let mut visited = 0u32;
        while let Some(id) = stack.pop() {
            visited = visited.wrapping_add(1);
            if visited.is_multiple_of(1024) && cancelled() {
                break 'roots;
            }
            if !tree.contains(id) || !seen.insert(id) {
                continue;
            }
            if tree.is_dir(id) {
                stack.extend(tree.children(id));
                continue;
            }
            let flags = tree.flags(id);
            let est = &mut out[index];
            if flags.contains(NodeFlags::CLOUD_ONLY) {
                est.cloud_files += 1;
                tell(FileShare {
                    root: index,
                    node: id,
                    bytes: 0,
                    note: FileNote::Cloud,
                });
                continue;
            }
            if skip_io {
                match tree.scan_link_group(id) {
                    // One path in the whole volume: one link.
                    Some(None) => {
                        est.files += 1;
                        est.on_disk = est.on_disk.saturating_add(tree.on_disk(id));
                        est.logical = est.logical.saturating_add(tree.logical(id));
                        tell(FileShare {
                            root: index,
                            node: id,
                            bytes: tree.on_disk(id),
                            note: FileNote::Counted,
                        });
                        continue;
                    }
                    // A hardlink group: the links are the paths of the group in the scan.
                    Some(Some((group, links))) => {
                        linked
                            .entry((u32::MAX, u64::from(group)))
                            .or_insert_with(|| (links, Vec::new()))
                            .1
                            .push(FileItem {
                                root: index,
                                node: id,
                                path: tree.path(id),
                                on_disk: tree.on_disk(id),
                                logical: tree.logical(id),
                            });
                        continue;
                    }
                    None => {}
                }
            }
            batch.push((index, id));
            if batch.len() >= IO_BATCH {
                flush(&mut batch, &mut out, &mut linked, tell);
            }
        }
    }
    flush(&mut batch, &mut out, &mut linked, tell);
    if cancelled() {
        return out;
    }

    for (_, (links, mut members)) in linked {
        members.sort_by(|a, b| ordinal_cmp(&a.path, &b.path));
        // The tree keeps the size on one link only; the others hold 0.
        let on_disk = members.iter().map(|m| m.on_disk).max().unwrap_or(0);
        let logical = members.iter().map(|m| m.logical).max().unwrap_or(0);
        let chosen = members.iter().position(|m| last(m.root)).unwrap_or(0);
        let Some(first) = members.get(chosen) else {
            continue;
        };
        let est = &mut out[first.root];
        let complete = usize::try_from(links).is_ok_and(|l| l == members.len());
        for (i, member) in members.iter().enumerate() {
            let (bytes, note) = match (complete, i == chosen) {
                (true, true) => (on_disk, FileNote::Counted),
                (true, false) => (0, FileNote::SameFile),
                (false, _) => (0, FileNote::Shared),
            };
            tell(FileShare {
                root: member.root,
                node: member.node,
                bytes,
                note,
            });
        }
        if complete {
            est.files += 1;
            est.on_disk = est.on_disk.saturating_add(on_disk);
            est.logical = est.logical.saturating_add(logical);
        } else {
            est.shared_files += 1;
            est.shared_on_disk = est.shared_on_disk.saturating_add(on_disk);
        }
    }
    out
}

/// Estimate of one candidate on its own.
#[must_use]
pub fn estimate_one(tree: &Tree, root: NodeId, source: &dyn LinkSource) -> Estimate {
    estimate_one_excluding(tree, root, source, &HashSet::new())
}

/// Same as [`estimate_one`], leaving out the subtrees of `excluded`.
#[must_use]
pub fn estimate_one_excluding(
    tree: &Tree,
    root: NodeId,
    source: &dyn LinkSource,
    excluded: &HashSet<NodeId>,
) -> Estimate {
    estimate_selection_excluding(tree, &[root], source, excluded)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// Sum of a whole selection: nested roots never count a file twice, so with an outer and an inner
/// root the total is the outer one.
#[must_use]
pub fn estimate_selection_total(
    tree: &Tree,
    roots: &[NodeId],
    source: &dyn LinkSource,
) -> Estimate {
    estimate_selection(tree, roots, source)
        .into_iter()
        .fold(Estimate::default(), |mut total, e| {
            total.on_disk = total.on_disk.saturating_add(e.on_disk);
            total.logical = total.logical.saturating_add(e.logical);
            total.files = total.files.saturating_add(e.files);
            total.shared_files = total.shared_files.saturating_add(e.shared_files);
            total.shared_on_disk = total.shared_on_disk.saturating_add(e.shared_on_disk);
            total.cloud_files = total.cloud_files.saturating_add(e.cloud_files);
            total.unreadable_files = total.unreadable_files.saturating_add(e.unreadable_files);
            total
        })
}

/// Estimate of a root from the tree alone: the on-disk size of its files, cloud-only ones as 0.
/// No file is opened and hardlinks are not checked (`from_tree_only` is set), so nothing of the
/// system is touched; used for candidates the app only shows.
#[must_use]
pub fn estimate_from_tree(tree: &Tree, root: NodeId) -> Estimate {
    let mut est = Estimate {
        from_tree_only: true,
        ..Estimate::default()
    };
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !tree.contains(id) {
            continue;
        }
        if tree.is_dir(id) {
            stack.extend(tree.children(id));
        } else if tree.flags(id).contains(NodeFlags::CLOUD_ONLY) {
            est.cloud_files += 1;
        } else {
            est.files += 1;
            est.on_disk = est.on_disk.saturating_add(tree.on_disk(id));
            est.logical = est.logical.saturating_add(tree.logical(id));
        }
    }
    est
}
