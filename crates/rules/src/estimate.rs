//! Real freeable space of a selection (REQ-021).
//!
//! A file with several hardlinks only frees space when **all** its links are inside the
//! selection; otherwise it counts 0 and the estimate says so. The link count is read by
//! opening only the candidate files (`ffi::links`), never the cloud-only ones (REQ-010). A file
//! with several links is attributed, deterministically, to the first path in ordinal order.

use std::collections::HashMap;

use spacewise_scanner::tree::{NodeFlags, NodeId, Tree};

use crate::ffi::links::{self, LinkInfo};

/// Where the link count of a file comes from. Production uses [`SystemLinks`].
pub trait LinkSource {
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
}

impl Estimate {
    /// The candidate holds files that free less than they weigh (the UI must say so).
    #[must_use]
    pub fn has_shared(&self) -> bool {
        self.shared_files > 0
    }
}

struct FileItem {
    root: usize,
    path: String,
    on_disk: u64,
    logical: u64,
}

fn ordinal_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Estimates every root of a selection at once; the result has one entry per root, in order.
/// The hardlinks of a file count as inside the selection when all of them lie below some root
/// of `roots`. A file below two nested roots belongs to the first one.
#[must_use]
pub fn estimate_selection(tree: &Tree, roots: &[NodeId], source: &dyn LinkSource) -> Vec<Estimate> {
    let mut out = vec![Estimate::default(); roots.len()];
    let mut seen: std::collections::HashSet<NodeId> = std::collections::HashSet::new();
    let mut linked: HashMap<(u32, u64), (u32, Vec<FileItem>)> = HashMap::new();

    for (index, &root) in roots.iter().enumerate() {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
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
                continue;
            }
            let path = tree.path(id);
            let Some(info) = source.link_info(&path) else {
                est.unreadable_files += 1;
                continue;
            };
            let item = FileItem {
                root: index,
                path,
                on_disk: tree.on_disk(id),
                logical: tree.logical(id),
            };
            if info.links <= 1 {
                est.files += 1;
                est.on_disk = est.on_disk.saturating_add(item.on_disk);
                est.logical = est.logical.saturating_add(item.logical);
            } else {
                linked
                    .entry((info.volume_serial, info.file_index))
                    .or_insert_with(|| (info.links, Vec::new()))
                    .1
                    .push(item);
            }
        }
    }

    for (_, (links, mut members)) in linked {
        members.sort_by(|a, b| ordinal_cmp(&a.path, &b.path));
        // The tree keeps the size on one link only; the others hold 0.
        let on_disk = members.iter().map(|m| m.on_disk).max().unwrap_or(0);
        let logical = members.iter().map(|m| m.logical).max().unwrap_or(0);
        let Some(first) = members.first() else {
            continue;
        };
        let est = &mut out[first.root];
        if usize::try_from(links).is_ok_and(|l| l == members.len()) {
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
    estimate_selection(tree, &[root], source)
        .into_iter()
        .next()
        .unwrap_or_default()
}
