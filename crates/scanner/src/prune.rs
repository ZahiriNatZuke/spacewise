//! Pruning of the tree for the UI (REQ-012, REQ-013).
//!
//! A child smaller than `max(0.5 % of its parent, min(1 % of the volume capacity,
//! 2 % of its parent), 64 MiB)` is not detailed:
//! it is added to an «otros» entry of the parent that carries how many items
//! it groups and their total size. A node never lists more than 40 children
//! (the largest); the rest also go to «otros». The pruned view is expanded
//! down to a configurable depth (at least three levels below the root, per
//! `design/APPROVED`); a directory at the limit is marked `more` so the UI
//! can ask for its subtree.

use crate::tree::{NodeId, Tree};

/// MiB in bytes.
const MIB: u64 = 1024 * 1024;

/// The volume term never asks more than this share of the opened folder, in parts per
/// million (2 %). Without the cap, on a big disk the term (1 % of the volume) is larger
/// than whole folders and a 5.9 GiB folder would list nothing: «small» is measured
/// against what is open, not against the disk.
const DISK_TERM_CAP_PPM: u64 = 20_000;

/// Pruning limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PruneConfig {
    /// Fraction of the parent below which a child is grouped, in parts per
    /// million (REQ-012: 5000 = 0.5 %).
    pub min_fraction_ppm: u64,
    /// Fraction of the volume capacity below which a child is grouped, in parts
    /// per million (REQ-012: 10000 = 1 %).
    pub min_disk_fraction_ppm: u64,
    /// Capacity of the scanned volume in bytes; 0 when unknown (that term then
    /// does not apply).
    pub disk_capacity: u64,
    /// Absolute floor in bytes on disk (REQ-012: 64 MiB).
    pub min_bytes: u64,
    /// Most children listed per node (REQ-013: 40).
    pub max_children: usize,
    /// Levels expanded below the requested root (3 or more).
    pub max_depth: u32,
}

impl Default for PruneConfig {
    fn default() -> Self {
        Self {
            min_fraction_ppm: 5_000,
            min_disk_fraction_ppm: 10_000,
            disk_capacity: 0,
            min_bytes: 64 * MIB,
            max_children: 40,
            max_depth: 4,
        }
    }
}

impl PruneConfig {
    /// The default limits for a volume of `capacity` bytes (REQ-012).
    #[must_use]
    pub fn for_capacity(capacity: u64) -> Self {
        Self {
            disk_capacity: capacity,
            ..Self::default()
        }
    }

    /// Smallest size on disk that is still detailed under a parent of
    /// `parent_on_disk` bytes.
    #[must_use]
    pub fn threshold(&self, parent_on_disk: u64) -> u64 {
        let frac = u64::try_from(
            u128::from(parent_on_disk) * u128::from(self.min_fraction_ppm) / 1_000_000,
        )
        .unwrap_or(u64::MAX);
        let disk = u64::try_from(
            u128::from(self.disk_capacity) * u128::from(self.min_disk_fraction_ppm) / 1_000_000,
        )
        .unwrap_or(u64::MAX);
        let cap =
            u64::try_from(u128::from(parent_on_disk) * u128::from(DISK_TERM_CAP_PPM) / 1_000_000)
                .unwrap_or(u64::MAX);
        frac.max(disk.min(cap)).max(self.min_bytes)
    }
}

/// The «otros» entry: what a parent grouped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Others {
    /// Direct children grouped.
    pub count: u64,
    /// Their logical bytes.
    pub logical: u64,
    /// Their bytes on disk.
    pub on_disk: u64,
}

/// A node of the pruned view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pruned {
    /// Node in the [`Tree`].
    pub id: NodeId,
    /// Detailed children, largest first.
    pub children: Vec<Pruned>,
    /// What was grouped, if anything.
    pub others: Option<Others>,
    /// The node has children that were not expanded because of the depth.
    pub more: bool,
}

/// Prunes the subtree of `root`. Returns `None` when `root` does not exist.
#[must_use]
pub fn prune(tree: &Tree, root: NodeId, cfg: &PruneConfig) -> Option<Pruned> {
    tree.contains(root).then(|| prune_node(tree, root, cfg, 0))
}

fn prune_node(tree: &Tree, id: NodeId, cfg: &PruneConfig, depth: u32) -> Pruned {
    let mut out = Pruned {
        id,
        children: Vec::new(),
        others: None,
        more: false,
    };
    if depth >= cfg.max_depth {
        out.more = tree.children(id).next().is_some();
        return out;
    }
    let threshold = cfg.threshold(tree.on_disk(id));
    let mut big: Vec<NodeId> = Vec::new();
    let mut others = Others::default();
    for c in tree.children(id) {
        if tree.on_disk(c) >= threshold {
            big.push(c);
        } else {
            others.count += 1;
            others.logical = others.logical.saturating_add(tree.logical(c));
            others.on_disk = others.on_disk.saturating_add(tree.on_disk(c));
        }
    }
    // Largest first; ties by id so the output is deterministic.
    big.sort_unstable_by(|&a, &b| {
        tree.on_disk(b)
            .cmp(&tree.on_disk(a))
            .then_with(|| a.cmp(&b))
    });
    for &c in big.get(cfg.max_children..).unwrap_or(&[]) {
        others.count += 1;
        others.logical = others.logical.saturating_add(tree.logical(c));
        others.on_disk = others.on_disk.saturating_add(tree.on_disk(c));
    }
    big.truncate(cfg.max_children);
    out.children = big
        .into_iter()
        .map(|c| prune_node(tree, c, cfg, depth + 1))
        .collect();
    out.others = (others.count > 0).then_some(others);
    out
}

/// Most items [`prune_small`] lists.
pub const SMALL_LIST_MAX: usize = 200;

/// What `prune` would group under `root`: the children below the threshold and those past the
/// cap, largest first, up to `limit`; the rest go to `others`. They come as leaves (a folder
/// is marked `more`), so the UI can list them and open each one. Returns `None` when `root`
/// does not exist.
#[must_use]
pub fn prune_small(tree: &Tree, root: NodeId, cfg: &PruneConfig, limit: usize) -> Option<Pruned> {
    if !tree.contains(root) {
        return None;
    }
    let threshold = cfg.threshold(tree.on_disk(root));
    let mut all: Vec<NodeId> = tree.children(root).collect();
    all.sort_unstable_by(|&a, &b| {
        tree.on_disk(b)
            .cmp(&tree.on_disk(a))
            .then_with(|| a.cmp(&b))
    });
    // The detailed ones are the first `max_children` that reach the threshold.
    let detailed = all
        .iter()
        .take(cfg.max_children)
        .take_while(|&&c| tree.on_disk(c) >= threshold)
        .count();
    let grouped = all.get(detailed..).unwrap_or(&[]);
    let leaf = PruneConfig {
        max_depth: 1,
        ..*cfg
    };
    let mut others = Others::default();
    for &c in grouped.get(limit..).unwrap_or(&[]) {
        others.count += 1;
        others.logical = others.logical.saturating_add(tree.logical(c));
        others.on_disk = others.on_disk.saturating_add(tree.on_disk(c));
    }
    Some(Pruned {
        id: root,
        children: grouped
            .iter()
            .take(limit)
            .map(|&c| prune_node(tree, c, &leaf, 1))
            .collect(),
        others: (others.count > 0).then_some(others),
        more: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{NodeFlags, NodeInfo, TreeBuilder};

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn dir() -> NodeInfo {
        NodeInfo {
            flags: NodeFlags::DIR,
            ..NodeInfo::default()
        }
    }

    fn file(bytes: u64) -> NodeInfo {
        NodeInfo {
            flags: NodeFlags::NONE,
            logical: bytes,
            on_disk: bytes,
        }
    }

    #[test]
    fn threshold_is_the_larger_of_fraction_and_floor() {
        let c = PruneConfig::default();
        assert_eq!(c.threshold(1024 * MIB), 64 * MIB);
        assert_eq!(c.threshold(100 * 1024 * MIB), 100 * 1024 * MIB / 200);
        assert_eq!(c.threshold(0), 64 * MIB);
    }

    #[test]
    fn threshold_is_relative_to_the_disk_capacity() {
        // 100 GiB disk: 1 % is about 1 GiB, but a 10 GiB folder asks at most 2 % of itself.
        let big = PruneConfig::for_capacity(100 * 1024 * MIB);
        assert_eq!(big.threshold(10 * 1024 * MIB), 10 * 1024 * MIB / 50);
        // A folder as large as the disk gets the full volume term.
        assert_eq!(big.threshold(100 * 1024 * MIB), 100 * 1024 * MIB / 100);
        // 2 GiB disk: 1 % is about 20 MiB, so the floor rules.
        let small = PruneConfig::for_capacity(2 * 1024 * MIB);
        assert_eq!(small.threshold(10 * 1024 * MIB), 64 * MIB);
    }

    #[test]
    fn the_small_list_has_what_the_prune_groups_and_nothing_else() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w("r"), dir()).unwrap();
        let big = b.add(Some(root), &w("big"), file(500 * MIB)).unwrap();
        for n in 0..5 {
            b.add(Some(root), &w(&format!("s{n}")), file(MIB)).unwrap();
        }
        let t = b.finish();
        let cfg = PruneConfig::default();
        let pruned = prune(&t, root, &cfg).unwrap();
        assert_eq!(pruned.children.len(), 1);
        assert_eq!(pruned.children[0].id, big);
        let small = prune_small(&t, root, &cfg, 3).unwrap();
        assert_eq!(small.children.len(), 3);
        assert!(small.children.iter().all(|c| c.id != big));
        let rest = small.others.unwrap();
        assert_eq!(rest.count, 2);
        assert_eq!(rest.on_disk, 2 * MIB);
        assert_eq!(pruned.others.unwrap().count, 5);
        assert!(prune_small(&t, 999, &cfg, 3).is_none());
    }

    #[test]
    fn missing_root_gives_none() {
        let t = TreeBuilder::new().finish();
        assert!(prune(&t, 0, &PruneConfig::default()).is_none());
    }

    #[test]
    fn a_child_exactly_at_the_threshold_is_detailed() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w("r"), dir()).unwrap();
        let at = b.add(Some(root), &w("at"), file(64 * MIB)).unwrap();
        b.add(Some(root), &w("below"), file(64 * MIB - 1)).unwrap();
        let t = b.finish();
        let p = prune(&t, root, &PruneConfig::default()).unwrap();
        assert_eq!(p.children.len(), 1);
        assert_eq!(p.children[0].id, at);
        assert_eq!(p.others.unwrap().count, 1);
    }

    #[test]
    fn deep_branches_stop_at_max_depth_and_say_more() {
        let mut b = TreeBuilder::new();
        let mut parent = b.add(None, &w("r"), dir()).unwrap();
        for d in 0..6 {
            parent = b.add(Some(parent), &w(&format!("d{d}")), dir()).unwrap();
        }
        b.add(Some(parent), &w("big"), file(GIB)).unwrap();
        let t = b.finish();
        let cfg = PruneConfig {
            max_depth: 3,
            ..PruneConfig::default()
        };
        let p = prune(&t, 0, &cfg).unwrap();
        let l1 = &p.children[0];
        let l2 = &l1.children[0];
        let l3 = &l2.children[0];
        assert!(l3.children.is_empty());
        assert!(l3.more);
        assert!(!l2.more);
    }

    const GIB: u64 = 1024 * MIB;
}
