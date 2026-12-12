//! Serialization towards the UI (REQ-013, REQ-014, REQ-041).
//!
//! The UI never receives the tree, only these DTOs: the pruned subtree it
//! asked for (at most 40 children per node plus «otros») and the segments of
//! the volume bar. Ids are `u32` node ids, valid until the next scan, so the
//! UI can ask for the subtree of a directory it is looking at.

use serde::Serialize;

use crate::categorize::{Category, VolumeBreakdown};
use crate::prune::{self, Others, PruneConfig, Pruned};
use crate::tree::{NodeFlags, NodeId, ROOT, Tree};

/// Version of the DTO layout; bump on a breaking change.
pub const VIEW_VERSION: u32 = 1;

/// The «otros» entry of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct OthersView {
    /// Items grouped.
    pub count: u64,
    /// Logical bytes.
    pub logical: u64,
    /// Bytes on disk.
    pub on_disk: u64,
}

impl From<Others> for OthersView {
    fn from(o: Others) -> Self {
        Self {
            count: o.count,
            logical: o.logical,
            on_disk: o.on_disk,
        }
    }
}

/// One node of the explorer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NodeView {
    /// Node id.
    pub id: NodeId,
    /// Name (the root carries its full path).
    pub name: String,
    /// `dir` or `file`.
    pub kind: &'static str,
    /// Category (palette key).
    pub category: Category,
    /// Logical bytes of the subtree.
    pub logical: u64,
    /// Bytes on disk of the subtree.
    pub on_disk: u64,
    /// Marks that matter to the UI: `hardlink`, `cloud_only`, `unreadable`,
    /// `not_entered`, `truncated`, `compressed`, `sparse`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<&'static str>,
    /// Detailed children, largest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<NodeView>,
    /// «otros»: what was grouped, not expandable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub others: Option<OthersView>,
    /// Has children that were not sent (ask for this id to expand).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// Protected zone (REQ-018, REQ-030): shown with a lock and no actions. Set by the caller
    /// that owns the protected list; [`explorer`] leaves it `false`.
    pub protected: bool,
    /// Matches one of the user's exclusions (REQ-097): measured, never a candidate. Omitted
    /// when `false`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub excluded: bool,
    /// Tier of the protected zone (REQ-089): `system` or `user_data`. Absent when the node is
    /// not protected. Only a hint for the UI: the backend checks again on every order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<&'static str>,
    /// A protected root of the System tier lies below this node (REQ-091): the UI offers no
    /// expert action on it. Only a hint: the backend walks the subtree on every order.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub contains_system: bool,
}

/// What the owner of the protected list and of the user's exclusions says about one node
/// (REQ-018, REQ-089, REQ-097).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NodeMark {
    /// See [`NodeView::protected`].
    pub protected: bool,
    /// See [`NodeView::excluded`].
    pub excluded: bool,
    /// See [`NodeView::tier`].
    pub tier: Option<&'static str>,
    /// See [`NodeView::contains_system`].
    pub contains_system: bool,
}

/// Bytes of the files of the whole scan per category, in the order of the first eight
/// segments of [`Category::BAR_ORDER`]: what the volume bar shows, file by file, instead of
/// giving each top folder a single colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CategoryBytes {
    pub logical: [u64; 8],
    pub on_disk: [u64; 8],
}

/// The explorer message: a pruned subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExplorerView {
    /// [`VIEW_VERSION`].
    pub version: u32,
    /// The subtree.
    pub root: NodeView,
    /// Only when `root` is the root of the scan: the bytes of the whole scan per category.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_bytes: Option<CategoryBytes>,
}

/// One segment of the volume bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SegmentView {
    /// Category (palette key), also for `unaccounted` and `free`.
    pub id: Category,
    /// Bytes.
    pub bytes: u64,
}

/// The volume bar message: always the ten segments, in bar order, empty ones
/// with 0 bytes (REQ-014).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolumeView {
    /// [`VIEW_VERSION`].
    pub version: u32,
    /// Capacity of the volume.
    pub capacity: u64,
    /// Segments in bar order.
    pub segments: Vec<SegmentView>,
    /// The scan found more than Windows reports as used.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scanned_exceeds_used: bool,
}

fn flag_names(f: NodeFlags) -> Vec<&'static str> {
    [
        (NodeFlags::HARDLINK, "hardlink"),
        (NodeFlags::CLOUD_ONLY, "cloud_only"),
        (NodeFlags::UNREADABLE, "unreadable"),
        (NodeFlags::NOT_ENTERED, "not_entered"),
        (NodeFlags::TRUNCATED, "truncated"),
        (NodeFlags::COMPRESSED, "compressed"),
        (NodeFlags::SPARSE, "sparse"),
    ]
    .into_iter()
    .filter(|&(bit, _)| f.contains(bit))
    .map(|(_, n)| n)
    .collect()
}

fn node_view(tree: &Tree, p: &Pruned, mark: &dyn Fn(NodeId) -> NodeMark) -> NodeView {
    let m = mark(p.id);
    NodeView {
        id: p.id,
        name: tree.name_lossy(p.id),
        kind: if tree.is_dir(p.id) { "dir" } else { "file" },
        category: tree.category(p.id),
        logical: tree.logical(p.id),
        on_disk: tree.on_disk(p.id),
        flags: flag_names(tree.flags(p.id)),
        children: p
            .children
            .iter()
            .map(|c| node_view(tree, c, mark))
            .collect(),
        others: p.others.map(OthersView::from),
        more: p.more,
        protected: m.protected,
        excluded: m.excluded,
        tier: m.tier,
        contains_system: m.contains_system,
    }
}

/// The explorer message for the subtree of `root`, or `None` if it does not
/// exist.
#[must_use]
pub fn explorer(tree: &Tree, root: NodeId, cfg: &PruneConfig) -> Option<ExplorerView> {
    explorer_with(tree, root, cfg, &|_| false)
}

/// Like [`explorer`], marking each node for which `is_protected` is true (REQ-018).
#[must_use]
pub fn explorer_with(
    tree: &Tree,
    root: NodeId,
    cfg: &PruneConfig,
    is_protected: &dyn Fn(NodeId) -> bool,
) -> Option<ExplorerView> {
    explorer_marked(tree, root, cfg, &|id| NodeMark {
        protected: is_protected(id),
        ..NodeMark::default()
    })
}

/// Like [`explorer`], with everything `mark` says about each node (REQ-018, REQ-089).
#[must_use]
pub fn explorer_marked(
    tree: &Tree,
    root: NodeId,
    cfg: &PruneConfig,
    mark: &dyn Fn(NodeId) -> NodeMark,
) -> Option<ExplorerView> {
    let pruned = prune::prune(tree, root, cfg)?;
    let category_bytes = (root == ROOT).then(|| CategoryBytes {
        logical: tree.category_totals_logical(),
        on_disk: tree.category_totals(),
    });
    Some(ExplorerView {
        version: VIEW_VERSION,
        root: node_view(tree, &pruned, mark),
        category_bytes,
    })
}

/// The volume bar message.
#[must_use]
pub fn volume(b: &VolumeBreakdown) -> VolumeView {
    VolumeView {
        version: VIEW_VERSION,
        capacity: b.capacity,
        segments: Category::BAR_ORDER
            .iter()
            .map(|&c| SegmentView {
                id: c,
                bytes: b.get(c),
            })
            .collect(),
        scanned_exceeds_used: b.scanned_exceeds_used,
    }
}
