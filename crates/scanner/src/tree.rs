//! Compact in-memory tree of a scan (REQ-041).
//!
//! Nodes live in one `Vec` and refer to each other with `u32` indices
//! (first child / next sibling); names live in a single `u16` arena, so a
//! node costs [`NODE_BYTES`] bytes plus its name and nothing else (no
//! per-node allocation). Each node holds the *subtree* totals, so the tree can
//! be pruned without walking it.
//!
//! [`Tree::from_scan`] builds it in one pass over the raw entries of the walk
//! and frees them while it goes (the entries are popped from the end, and the
//! buffer is shrunk as it empties), so the peak is the raw list plus the tree
//! at the start, falling as the raw list is consumed.

use crate::categorize::{self, Category};
use crate::cloud;
use crate::entry::{EntryStatus, NO_PARENT, RawEntry};
use crate::hardlinks;
use crate::sizing::{self, SizeFlags};
use crate::walk::ScanResult;

/// Index of a node. The root is [`ROOT`]; for a tree from a scan it equals
/// the index of the entry in [`ScanResult::entries`].
pub type NodeId = u32;

/// The root node.
pub const ROOT: NodeId = 0;

/// Parent of the root (and of a detached node).
pub const NO_NODE: NodeId = u32::MAX;

/// Size of one [`Node`] in bytes.
pub const NODE_BYTES: usize = std::mem::size_of::<Node>();

/// Marks on a node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NodeFlags(u8);

impl NodeFlags {
    /// Directory.
    pub const DIR: Self = Self(1);
    /// Not the owner of its hardlink group: 0 bytes attributed.
    pub const HARDLINK: Self = Self(2);
    /// Cloud file without local copy: 0 local bytes.
    pub const CLOUD_ONLY: Self = Self(4);
    /// Directory that could not be listed («sin acceso» or another error).
    pub const UNREADABLE: Self = Self(8);
    /// Directory listed but deliberately not entered (reparse point...).
    pub const NOT_ENTERED: Self = Self(16);
    /// Directory whose subtree was cut by a limit.
    pub const TRUNCATED: Self = Self(32);
    /// NTFS compressed file.
    pub const COMPRESSED: Self = Self(64);
    /// NTFS sparse file.
    pub const SPARSE: Self = Self(128);

    /// No marks.
    pub const NONE: Self = Self(0);

    /// True when every bit of `other` is set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Union of both.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// One node: 40 bytes. `logical` and `on_disk` are subtree totals (for a file,
/// its own size, 0 when it is a hardlink duplicate or cloud-only).
#[derive(Debug, Clone, Copy)]
pub struct Node {
    parent: NodeId,
    first_child: u32,
    next_sibling: u32,
    name_off: u32,
    logical: u64,
    on_disk: u64,
    name_len: u16,
    flags: NodeFlags,
    category: Category,
}

impl Node {
    const EMPTY: Self = Self {
        parent: NO_NODE,
        first_child: 0,
        next_sibling: 0,
        name_off: 0,
        logical: 0,
        on_disk: 0,
        name_len: 0,
        flags: NodeFlags::NONE,
        category: Category::Other,
    };
}

/// Facts about a node supplied to the [`TreeBuilder`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NodeInfo {
    /// Marks (include [`NodeFlags::DIR`] for directories).
    pub flags: NodeFlags,
    /// Own logical bytes (0 for directories: totals are computed).
    pub logical: u64,
    /// Own bytes on disk (0 for directories).
    pub on_disk: u64,
}

/// The compact tree.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    names: Vec<u16>,
}

/// Builds a tree node by node; a parent must be added before its children.
#[derive(Debug, Default)]
pub struct TreeBuilder {
    nodes: Vec<Node>,
    names: Vec<u16>,
}

fn clamp_name(name: &[u16]) -> &[u16] {
    &name[..name.len().min(usize::from(u16::MAX))]
}

impl TreeBuilder {
    /// Empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Empty builder with room for `nodes` nodes and `name_units` UTF-16 units.
    #[must_use]
    pub fn with_capacity(nodes: usize, name_units: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(nodes),
            names: Vec::with_capacity(name_units),
        }
    }

    /// Adds a node and returns its id, or `None` when there is no room for
    /// more ids or name units. `parent` is `None` for the root (the first
    /// node); an unknown parent leaves the node detached.
    pub fn add(&mut self, parent: Option<NodeId>, name: &[u16], info: NodeInfo) -> Option<NodeId> {
        let id = NodeId::try_from(self.nodes.len())
            .ok()
            .filter(|&i| i != NO_NODE)?;
        let name = clamp_name(name);
        let name_off = u32::try_from(self.names.len()).ok()?;
        self.names.extend_from_slice(name);
        let mut node = Node::EMPTY;
        node.name_off = name_off;
        node.name_len = u16::try_from(name.len()).unwrap_or(u16::MAX);
        node.flags = info.flags;
        node.logical = info.logical;
        node.on_disk = info.on_disk;
        self.nodes.push(node);
        if let Some(p) = parent.filter(|&p| p < id) {
            link(&mut self.nodes, id, p);
        }
        Some(id)
    }

    /// Computes totals and categories and returns the tree.
    #[must_use]
    pub fn finish(self) -> Tree {
        Tree::finish(self.nodes, self.names)
    }
}

/// Makes `child` the first child of `parent`.
fn link(nodes: &mut [Node], child: NodeId, parent: NodeId) {
    let first = nodes[parent as usize].first_child;
    nodes[child as usize].next_sibling = first;
    nodes[child as usize].parent = parent;
    nodes[parent as usize].first_child = child;
}

fn node_flags(e: &RawEntry, size_flags: SizeFlags) -> NodeFlags {
    let mut f = NodeFlags::NONE;
    if e.is_dir() {
        f = f.with(NodeFlags::DIR);
    }
    for (sf, nf) in [
        (SizeFlags::HARDLINK, NodeFlags::HARDLINK),
        (SizeFlags::CLOUD_ONLY, NodeFlags::CLOUD_ONLY),
        (SizeFlags::SPARSE, NodeFlags::SPARSE),
        (SizeFlags::COMPRESSED, NodeFlags::COMPRESSED),
    ] {
        if size_flags.contains(sf) {
            f = f.with(nf);
        }
    }
    match e.status {
        EntryStatus::Ok => {}
        EntryStatus::AccessDenied | EntryStatus::Error(_) => f = f.with(NodeFlags::UNREADABLE),
        EntryStatus::Skipped(_) => f = f.with(NodeFlags::NOT_ENTERED),
        EntryStatus::Truncated(_) => f = f.with(NodeFlags::TRUNCATED),
    }
    // A cloud placeholder directory is never entered either.
    if e.is_dir() && cloud::is_cloud_only(e.attributes) {
        f = f.with(NodeFlags::NOT_ENTERED);
    }
    f
}

impl Tree {
    /// Builds the tree from a finished scan in one pass, freeing the raw
    /// entries as they are consumed. Sizes are those of [`sizing`] (hardlinks
    /// attributed once, cloud-only files 0 bytes).
    ///
    /// The scan must not hold more than `u32::MAX - 1` entries (ids are
    /// `u32`); entries beyond that are dropped.
    #[must_use]
    pub fn from_scan(scan: ScanResult) -> Self {
        let ScanResult {
            mut entries,
            volume_serial,
            ..
        } = scan;
        entries.truncate(NO_NODE as usize);
        let links = hardlinks::attribute(&entries, volume_serial);
        let n = entries.len();
        let name_units: usize = entries.iter().map(|e| e.name.len().min(0xFFFF)).sum();
        let mut nodes = vec![Node::EMPTY; n];
        let mut names: Vec<u16> = Vec::with_capacity(name_units);
        let mut dups = links.duplicates.iter().rev().peekable();
        let mut i = n;
        while let Some(e) = entries.pop() {
            i -= 1;
            let mut size = sizing::entry_size(&e);
            let dup = dups.next_if(|&&d| d as usize == i).is_some();
            if dup {
                size.logical = 0;
                size.on_disk = 0;
            }
            let name = clamp_name(&e.name);
            let node = &mut nodes[i];
            node.name_off = u32::try_from(names.len()).unwrap_or(u32::MAX);
            node.name_len = u16::try_from(name.len()).unwrap_or(u16::MAX);
            node.flags = node_flags(&e, size.flags);
            if dup {
                node.flags = node.flags.with(NodeFlags::HARDLINK);
            }
            node.logical = size.logical;
            node.on_disk = size.on_disk;
            names.extend_from_slice(name);
            let parent = e.parent;
            drop(e);
            if parent != NO_PARENT && (parent as usize) < i {
                // `i < n <= u32::MAX`, so the cast is lossless.
                #[allow(clippy::cast_possible_truncation)]
                link(&mut nodes, i as NodeId, parent);
            }
            if entries.capacity() >= 2 * entries.len() + 4096 {
                entries.shrink_to_fit();
            }
        }
        drop(links);
        Self::finish(nodes, names)
    }

    /// Adds subtree totals (children come after parents, so one reverse pass
    /// suffices) and assigns categories top-down.
    fn finish(mut nodes: Vec<Node>, mut names: Vec<u16>) -> Self {
        for i in (1..nodes.len()).rev() {
            let p = nodes[i].parent;
            if p != NO_NODE {
                let (l, d) = (nodes[i].logical, nodes[i].on_disk);
                let parent = &mut nodes[p as usize];
                parent.logical = parent.logical.saturating_add(l);
                parent.on_disk = parent.on_disk.saturating_add(d);
            }
        }
        let name_of = |n: &Node| -> std::ops::Range<usize> {
            n.name_off as usize..n.name_off as usize + usize::from(n.name_len)
        };
        for i in 0..nodes.len() {
            let range = name_of(&nodes[i]);
            let name = names.get(range).unwrap_or(&[]);
            let is_dir = nodes[i].flags.contains(NodeFlags::DIR);
            let parent_cat = match nodes[i].parent {
                NO_NODE => Category::Other,
                p => nodes[p as usize].category,
            };
            nodes[i].category = if nodes[i].parent == NO_NODE && is_dir {
                categorize::classify_root(name)
            } else if is_dir {
                categorize::classify_dir(parent_cat, name)
            } else {
                categorize::classify_file(parent_cat, name)
            };
        }
        nodes.shrink_to_fit();
        names.shrink_to_fit();
        Self { nodes, names }
    }

    /// Number of nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True when the tree has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    /// True when `id` exists.
    #[must_use]
    pub fn contains(&self, id: NodeId) -> bool {
        self.get(id).is_some()
    }

    /// Name of a node (UTF-16; the root holds its full path).
    #[must_use]
    pub fn name(&self, id: NodeId) -> &[u16] {
        self.get(id)
            .and_then(|n| {
                let s = n.name_off as usize;
                self.names.get(s..s + usize::from(n.name_len))
            })
            .unwrap_or(&[])
    }

    /// Name as text (unpaired surrogates become U+FFFD).
    #[must_use]
    pub fn name_lossy(&self, id: NodeId) -> String {
        String::from_utf16_lossy(self.name(id))
    }

    /// Parent, or `None` for the root and detached nodes.
    #[must_use]
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.get(id).map(|n| n.parent).filter(|&p| p != NO_NODE)
    }

    /// Marks of a node.
    #[must_use]
    pub fn flags(&self, id: NodeId) -> NodeFlags {
        self.get(id).map_or(NodeFlags::NONE, |n| n.flags)
    }

    /// True for directories.
    #[must_use]
    pub fn is_dir(&self, id: NodeId) -> bool {
        self.flags(id).contains(NodeFlags::DIR)
    }

    /// Category of a node.
    #[must_use]
    pub fn category(&self, id: NodeId) -> Category {
        self.get(id).map_or(Category::Other, |n| n.category)
    }

    /// Logical bytes of the subtree.
    #[must_use]
    pub fn logical(&self, id: NodeId) -> u64 {
        self.get(id).map_or(0, |n| n.logical)
    }

    /// Bytes on disk of the subtree.
    #[must_use]
    pub fn on_disk(&self, id: NodeId) -> u64 {
        self.get(id).map_or(0, |n| n.on_disk)
    }

    /// Children of a node, most recently added first.
    #[must_use]
    pub fn children(&self, id: NodeId) -> Children<'_> {
        Children {
            tree: self,
            next: self.get(id).map_or(0, |n| n.first_child),
        }
    }

    /// Path of a node: the root's name followed by the names down to it,
    /// joined with `\`.
    #[must_use]
    pub fn path(&self, id: NodeId) -> String {
        let mut parts = Vec::new();
        let mut cur = Some(id).filter(|&i| self.contains(i));
        while let Some(c) = cur {
            parts.push(self.name_lossy(c));
            cur = self.parent(c);
        }
        parts.reverse();
        let mut out = String::new();
        for (k, p) in parts.iter().enumerate() {
            if k > 0 && !out.ends_with('\\') {
                out.push('\\');
            }
            out.push_str(p);
        }
        out
    }

    /// Bytes held by the node `Vec` and the name arena (capacity, not length).
    #[must_use]
    pub fn memory_bytes(&self) -> usize {
        self.nodes.capacity() * NODE_BYTES + self.names.capacity() * std::mem::size_of::<u16>()
    }

    /// On-disk bytes of files per category, indexed like
    /// [`Category::BAR_ORDER`] (first eight slots). Directories carry no bytes
    /// of their own, so each byte is counted once, in its file's category.
    #[must_use]
    pub fn category_totals(&self) -> [u64; 8] {
        let mut t = [0u64; 8];
        for n in &self.nodes {
            if !n.flags.contains(NodeFlags::DIR)
                && let Some(slot) = t.get_mut(n.category.bar_index())
            {
                *slot = slot.saturating_add(n.on_disk);
            }
        }
        t
    }
}

/// Iterator over the children of a node.
#[derive(Debug, Clone)]
pub struct Children<'a> {
    tree: &'a Tree,
    next: u32,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        if self.next == 0 {
            return None;
        }
        let id = self.next;
        self.next = self.tree.get(id).map_or(0, |n| n.next_sibling);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn dir() -> NodeInfo {
        NodeInfo {
            flags: NodeFlags::DIR,
            ..NodeInfo::default()
        }
    }

    fn file(logical: u64, on_disk: u64) -> NodeInfo {
        NodeInfo {
            flags: NodeFlags::NONE,
            logical,
            on_disk,
        }
    }

    #[test]
    fn node_is_40_bytes() {
        assert_eq!(NODE_BYTES, 40);
    }

    #[test]
    fn totals_roll_up_and_paths_resolve() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w(r"C:\"), dir()).unwrap();
        let a = b.add(Some(root), &w("a"), dir()).unwrap();
        let f1 = b.add(Some(a), &w("f1.bin"), file(10, 4096)).unwrap();
        b.add(Some(a), &w("f2.bin"), file(20, 8192)).unwrap();
        b.add(Some(root), &w("f3.bin"), file(5, 4096)).unwrap();
        let t = b.finish();
        assert_eq!(t.len(), 5);
        assert_eq!((t.logical(root), t.on_disk(root)), (35, 16384));
        assert_eq!((t.logical(a), t.on_disk(a)), (30, 12288));
        assert_eq!(t.path(f1), r"C:\a\f1.bin");
        assert_eq!(t.children(root).count(), 2);
        assert_eq!(t.parent(f1), Some(a));
        assert_eq!(t.parent(root), None);
    }

    #[test]
    fn categories_follow_directories_and_split_by_subfolder() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w(r"C:\"), dir()).unwrap();
        let users = b.add(Some(root), &w("Users"), dir()).unwrap();
        let docs = b.add(Some(users), &w("Documents"), dir()).unwrap();
        let tmp = b.add(Some(users), &w("Temp"), dir()).unwrap();
        let d = b.add(Some(docs), &w("x.bin"), file(1, 100)).unwrap();
        let c = b.add(Some(tmp), &w("y.bin"), file(1, 200)).unwrap();
        let t = b.finish();
        assert_eq!(t.category(users), Category::Other);
        assert_eq!(t.category(d), Category::Personal);
        assert_eq!(t.category(c), Category::Cache);
        let totals = t.category_totals();
        assert_eq!(totals[Category::Personal.bar_index()], 100);
        assert_eq!(totals[Category::Cache.bar_index()], 200);
        assert_eq!(totals.iter().sum::<u64>(), 300);
    }

    #[test]
    fn unknown_parent_leaves_the_node_detached() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w("r"), dir()).unwrap();
        let orphan = b.add(Some(99), &w("o"), file(1, 1)).unwrap();
        let t = b.finish();
        assert_eq!(t.parent(orphan), None);
        assert_eq!(t.on_disk(root), 0);
        assert_eq!(t.children(root).count(), 0);
    }

    #[test]
    fn unpaired_surrogate_names_survive_lossily() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &[0xD800, u16::from(b'a')], dir()).unwrap();
        let t = b.finish();
        assert_eq!(t.name(root), &[0xD800, u16::from(b'a')]);
        assert_eq!(t.name_lossy(root), "\u{FFFD}a");
    }

    #[test]
    fn missing_ids_are_harmless() {
        let t = TreeBuilder::new().finish();
        assert!(t.is_empty());
        assert_eq!(t.on_disk(7), 0);
        assert_eq!(t.name(7), &[] as &[u16]);
        assert_eq!(t.children(7).count(), 0);
        assert_eq!(t.path(7), "");
    }
}
