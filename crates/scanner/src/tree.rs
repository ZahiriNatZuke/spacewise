//! Compact in-memory tree of a scan (REQ-041).
//!
//! Nodes live in one `Vec` and refer to each other with `u32` indices
//! (first child / next sibling); names live in a chunked `u16` arena
//! ([`NameArena`], the very one the walk filled), so a node costs
//! [`NODE_BYTES`] bytes plus its name and nothing else (no per-node
//! allocation). Each node holds the *subtree* totals, so the tree can
//! be pruned without walking it.
//!
//! [`Tree::from_scan`] turns the raw entries of the walk into nodes in place
//! (the `Vec<RawEntry>` allocation is reused as the `Vec<Node>`, see the
//! memory test) and keeps the name arena as it is, so the raw list and the
//! tree never coexist and no name is copied.

use crate::categorize::{self, Category};
use crate::cloud;
use crate::entry::{EntryStatus, NO_PARENT, RawEntry};
use crate::hardlinks;
use crate::names::NameArena;
use crate::sizing::{self, SizeFlags};
use crate::walk::ScanResult;

mod patch;
pub use patch::PatchError;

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

    /// Marks from raw bits (every bit is a defined mark).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }
}

/// One node: 40 bytes. `logical` and `on_disk` are subtree totals (for a file,
/// its own size, 0 when it is a hardlink duplicate or cloud-only).
#[derive(Debug, Clone, Copy)]
pub struct Node {
    pub(crate) parent: NodeId,
    pub(crate) first_child: u32,
    pub(crate) next_sibling: u32,
    pub(crate) name_off: u32,
    pub(crate) logical: u64,
    pub(crate) on_disk: u64,
    pub(crate) name_len: u16,
    pub(crate) flags: NodeFlags,
    pub(crate) category: Category,
}

impl Node {
    pub(crate) const EMPTY: Self = Self {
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

/// Nodes, names, hardlink map and group sizes of a tree, borrowed (`persist`).
pub(crate) type RawParts<'a> = (
    &'a [Node],
    &'a NameArena,
    Option<&'a [(NodeId, u32)]>,
    &'a [u32],
);

/// The compact tree.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    names: NameArena,
    /// Files that share a `FileId` with another path of the scan (owners and duplicates), sorted
    /// by node, with the index of their group. `None` when the tree was not built from a scan
    /// with stable ids: link counts are unknown.
    linked: Option<Vec<(NodeId, u32)>>,
    /// Number of paths of each hardlink group inside the scan.
    group_len: Vec<u32>,
}

/// Builds a tree node by node; a parent must be added before its children.
#[derive(Debug, Default)]
pub struct TreeBuilder {
    nodes: Vec<Node>,
    names: NameArena,
}

impl TreeBuilder {
    /// Empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Empty builder with room for `nodes` nodes (the name arena grows in
    /// chunks, so `_name_units` is only a hint).
    #[must_use]
    pub fn with_capacity(nodes: usize, _name_units: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(nodes),
            names: NameArena::new(),
        }
    }

    /// Adds a node and returns its id, or `None` when there is no room for
    /// more ids or name units. `parent` is `None` for the root (the first
    /// node); an unknown parent leaves the node detached.
    pub fn add(&mut self, parent: Option<NodeId>, name: &[u16], info: NodeInfo) -> Option<NodeId> {
        let id = NodeId::try_from(self.nodes.len())
            .ok()
            .filter(|&i| i != NO_NODE)?;
        let (name_off, name_len) = self.names.push(name)?;
        let mut node = Node::EMPTY;
        node.name_off = name_off;
        node.name_len = name_len;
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
    /// Builds the tree from a finished scan in one pass, reusing the memory
    /// of the raw entries and the name arena. Sizes are those of [`sizing`] (hardlinks
    /// attributed once, cloud-only files 0 bytes).
    ///
    /// The scan must not hold more than `u32::MAX - 1` entries (ids are
    /// `u32`); entries beyond that are dropped.
    #[must_use]
    pub fn from_scan(scan: ScanResult) -> Self {
        let ScanResult {
            mut entries,
            names,
            volume_serial,
            ..
        } = scan;
        entries.truncate(NO_NODE as usize);
        let links = hardlinks::attribute(&entries, &names, volume_serial);
        let group_len: Vec<u32> = links
            .groups
            .iter()
            .map(|g| u32::try_from(g.len()).unwrap_or(u32::MAX))
            .collect();
        let linked = (!links.not_deduplicated).then(|| {
            let mut v: Vec<(NodeId, u32)> = links
                .groups
                .iter()
                .zip(0u32..)
                .flat_map(|(g, n)| g.iter().map(move |&id| (id, n)))
                .collect();
            v.sort_unstable();
            v
        });
        let mut dups = links.duplicates.iter().peekable();
        // The raw blocks are freed as they drain, so the raw list and the
        // nodes are never both fully alive; the nodes are reserved up front
        // (untouched pages cost no memory) so they never move.
        let mut nodes: Vec<Node> = Vec::with_capacity(entries.len());
        nodes.extend(entries.drain_all().enumerate().map(|(i, e)| {
            let mut size = sizing::entry_size(&e);
            let dup = dups.next_if(|&&d| d as usize == i).is_some();
            if dup {
                size.logical = 0;
                size.on_disk = 0;
            }
            let mut node = Node::EMPTY;
            node.name_off = e.name_off;
            node.name_len = e.name_len;
            node.flags = node_flags(&e, size.flags);
            if dup {
                node.flags = node.flags.with(NodeFlags::HARDLINK);
            }
            node.logical = size.logical;
            node.on_disk = size.on_disk;
            if e.parent != NO_PARENT && (e.parent as usize) < i {
                node.parent = e.parent;
            }
            node
        }));
        drop(links);
        // Descending, so each parent's child list ends up in entry order.
        for i in (1..nodes.len()).rev() {
            let p = nodes[i].parent;
            if p != NO_NODE {
                // `i < nodes.len() <= u32::MAX`, so the cast is lossless.
                #[allow(clippy::cast_possible_truncation)]
                link(&mut nodes, i as NodeId, p);
            }
        }
        let mut tree = Self::finish(nodes, names);
        tree.linked = linked;
        tree.group_len = group_len;
        tree
    }

    /// True when the tree knows every hardlink group of its scan (built from a scan with stable
    /// `FileId`s).
    #[must_use]
    pub const fn links_known(&self) -> bool {
        self.linked.is_some()
    }

    /// True when the file shares its `FileId` with another path of the scan. Only meaningful
    /// with [`Tree::links_known`]; without it every file answers `true` (unknown, so assume yes).
    #[must_use]
    pub fn has_scan_links(&self, id: NodeId) -> bool {
        self.scan_link_group(id).is_none_or(|g| g.is_some())
    }

    /// The hardlink group of a file inside the scan as `(group, paths in the scan)`. `None` when
    /// the links are unknown; `Some(None)` for a file with a single path.
    #[must_use]
    pub fn scan_link_group(&self, id: NodeId) -> Option<Option<(u32, u32)>> {
        let linked = self.linked.as_ref()?;
        Some(linked.binary_search_by_key(&id, |&(n, _)| n).ok().map(|i| {
            let group = linked[i].1;
            (
                group,
                self.group_len.get(group as usize).copied().unwrap_or(0),
            )
        }))
    }

    /// Adds subtree totals (children come after parents, so one reverse pass
    /// suffices) and assigns categories top-down.
    fn finish(mut nodes: Vec<Node>, mut names: NameArena) -> Self {
        for i in (1..nodes.len()).rev() {
            let p = nodes[i].parent;
            if p != NO_NODE {
                let (l, d) = (nodes[i].logical, nodes[i].on_disk);
                let parent = &mut nodes[p as usize];
                parent.logical = parent.logical.saturating_add(l);
                parent.on_disk = parent.on_disk.saturating_add(d);
            }
        }
        for i in 0..nodes.len() {
            let name = names.get(nodes[i].name_off, nodes[i].name_len);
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
        Self::dominant_dir_categories(&mut nodes, &names);
        nodes.shrink_to_fit();
        names.shrink_to_fit();
        Self {
            nodes,
            names,
            linked: None,
            group_len: Vec::new(),
        }
    }

    /// A folder that no name rule classifies (`SteamLibrary`, `Users`, a scan root) takes the
    /// category holding most of its bytes, like the live top counter does. Folders a rule
    /// names (`Windows`, `steamapps`, `Temp`...) keep it. Files keep their inherited
    /// category, so the bar totals do not change.
    fn dominant_dir_categories(nodes: &mut [Node], names: &NameArena) {
        let mut dir_idx = vec![u32::MAX; nodes.len()];
        let mut dirs = 0u32;
        for (i, n) in nodes.iter().enumerate() {
            if n.flags.contains(NodeFlags::DIR) {
                dir_idx[i] = dirs;
                dirs += 1;
            }
        }
        let mut tally = vec![[0u64; 8]; dirs as usize];
        for i in (0..nodes.len()).rev() {
            let n = nodes[i];
            let di = dir_idx[i];
            if di != u32::MAX {
                let t = tally[di as usize];
                if n.parent != NO_NODE {
                    let pt = &mut tally[dir_idx[n.parent as usize] as usize];
                    for (a, b) in pt.iter_mut().zip(t) {
                        *a = a.saturating_add(b);
                    }
                }
                let name = names.get(n.name_off, n.name_len);
                // A direct child of the scan root with a fixed label (`Users`) keeps it.
                let label = (n.parent != NO_NODE && nodes[n.parent as usize].parent == NO_NODE)
                    .then(|| categorize::top_level_dir_label(name))
                    .flatten();
                if let Some(c) = label {
                    nodes[i].category = c;
                    continue;
                }
                let ruled = n.parent != NO_NODE && categorize::dir_rule(name).is_some();
                let best = t
                    .iter()
                    .enumerate()
                    .filter(|&(_, &b)| b > 0)
                    .max_by_key(|&(k, &b)| (b, std::cmp::Reverse(k)));
                // The scan root is the drive itself: it keeps its name-rule category.
                if !ruled
                    && n.parent != NO_NODE
                    && let Some((k, _)) = best
                    && let Some(&c) = Category::BAR_ORDER.get(k)
                {
                    nodes[i].category = c;
                }
            } else if n.parent != NO_NODE {
                let pt = &mut tally[dir_idx[n.parent as usize] as usize];
                if let Some(slot) = pt.get_mut(n.category.bar_index()) {
                    *slot = slot.saturating_add(n.on_disk);
                }
            }
        }
    }

    /// The raw parts, for the saved scan (`persist`).
    pub(crate) fn raw_parts(&self) -> RawParts<'_> {
        (
            &self.nodes,
            &self.names,
            self.linked.as_deref(),
            &self.group_len,
        )
    }

    /// A tree from parts that `persist` has already validated: totals and categories are taken as
    /// they are, nothing is recomputed.
    pub(crate) fn from_parts(
        mut nodes: Vec<Node>,
        mut names: NameArena,
        linked: Option<Vec<(NodeId, u32)>>,
        group_len: Vec<u32>,
    ) -> Self {
        nodes.shrink_to_fit();
        names.shrink_to_fit();
        Self {
            nodes,
            names,
            linked,
            group_len,
        }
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
            .map_or(&[][..], |n| self.names.get(n.name_off, n.name_len))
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
        self.nodes.capacity() * NODE_BYTES + self.names.capacity_bytes()
    }

    /// On-disk bytes of files per category, indexed like
    /// [`Category::BAR_ORDER`] (first eight slots). Directories carry no bytes
    /// of their own, so each byte is counted once, in its file's category.
    #[must_use]
    pub fn category_totals(&self) -> [u64; 8] {
        self.category_totals_by(|n| n.on_disk)
    }

    /// Like [`Self::category_totals`], with logical bytes.
    #[must_use]
    pub fn category_totals_logical(&self) -> [u64; 8] {
        self.category_totals_by(|n| n.logical)
    }

    fn category_totals_by(&self, size: impl Fn(&Node) -> u64) -> [u64; 8] {
        let mut t = [0u64; 8];
        for n in &self.nodes {
            if !n.flags.contains(NodeFlags::DIR)
                && let Some(slot) = t.get_mut(n.category.bar_index())
            {
                *slot = slot.saturating_add(size(n));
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
        let me = b.add(Some(users), &w("me"), dir()).unwrap();
        let docs = b.add(Some(me), &w("Documents"), dir()).unwrap();
        let tmp = b.add(Some(me), &w("Temp"), dir()).unwrap();
        let d = b.add(Some(docs), &w("x.bin"), file(1, 100)).unwrap();
        let c = b.add(Some(tmp), &w("y.bin"), file(1, 200)).unwrap();
        let t = b.finish();
        // A profile has no rule: it takes the dominant category of what it holds.
        assert_eq!(t.category(me), Category::Cache);
        // `Users` under the root holds every profile: it reads as personal files whatever weighs
        // most inside.
        assert_eq!(t.category(users), Category::Personal);
        assert_eq!(t.category(docs), Category::Personal);
        assert_eq!(t.category(d), Category::Personal);
        assert_eq!(t.category(c), Category::Cache);
        let totals = t.category_totals();
        assert_eq!(totals[Category::Personal.bar_index()], 100);
        assert_eq!(totals[Category::Cache.bar_index()], 200);
        assert_eq!(totals.iter().sum::<u64>(), 300);
    }

    // On a real C: the apps data of the profiles (`AppData`) usually weighs most, but the live
    // table and the Explorer must not call `C:\Users` «Aplicaciones».
    #[test]
    fn users_under_the_root_is_personal_even_when_appdata_weighs_most() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w(r"C:\"), dir()).unwrap();
        let users = b.add(Some(root), &w("Users"), dir()).unwrap();
        let me = b.add(Some(users), &w("me"), dir()).unwrap();
        let appdata = b.add(Some(me), &w("AppData"), dir()).unwrap();
        b.add(Some(appdata), &w("big.dat"), file(1, 900)).unwrap();
        let docs = b.add(Some(me), &w("Documents"), dir()).unwrap();
        b.add(Some(docs), &w("a.docx"), file(1, 100)).unwrap();
        // Deeper down, a folder named `Users` is like any other.
        let app = b.add(Some(root), &w("Tool"), dir()).unwrap();
        let inner = b.add(Some(app), &w("Users"), dir()).unwrap();
        let pf = b.add(Some(inner), &w("Program Files"), dir()).unwrap();
        b.add(Some(pf), &w("x.dll"), file(1, 50)).unwrap();
        let t = b.finish();
        assert_eq!(t.category(users), Category::Personal);
        assert_eq!(t.category(me), Category::Apps);
        assert_eq!(t.category(appdata), Category::Apps);
        assert_eq!(t.category(inner), Category::Apps);
        // The bar still counts each file in its own category.
        let totals = t.category_totals();
        assert_eq!(totals[Category::Apps.bar_index()], 950);
        assert_eq!(totals[Category::Personal.bar_index()], 100);
    }

    #[test]
    fn unruled_folder_takes_the_dominant_category_of_its_bytes() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w(r"D:\"), dir()).unwrap();
        let lib = b.add(Some(root), &w("SteamLibrary"), dir()).unwrap();
        let steam = b.add(Some(lib), &w("steamapps"), dir()).unwrap();
        let common = b.add(Some(steam), &w("common"), dir()).unwrap();
        let game = b
            .add(Some(common), &w("The Legend Of Zelda"), dir())
            .unwrap();
        b.add(Some(game), &w("data.bin"), file(1, 450)).unwrap();
        b.add(Some(lib), &w("note.dat"), file(1, 10)).unwrap();
        let other = b.add(Some(root), &w("Misc"), dir()).unwrap();
        b.add(Some(other), &w("a.dat"), file(1, 20)).unwrap();
        let empty = b.add(Some(root), &w("Empty"), dir()).unwrap();
        let t = b.finish();
        assert_eq!(t.category(lib), Category::Games);
        assert_eq!(t.category(steam), Category::Games);
        assert_eq!(t.category(game), Category::Games);
        assert_eq!(t.category(root), Category::Other);
        assert_eq!(t.category(other), Category::Other);
        assert_eq!(t.category(empty), Category::Other);
        // The bar counts files by their own category: the loose file stays «Otros».
        let totals = t.category_totals();
        assert_eq!(totals[Category::Games.bar_index()], 450);
        assert_eq!(totals[Category::Other.bar_index()], 30);
    }

    #[test]
    fn ruled_folder_keeps_its_category_whatever_it_holds() {
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w(r"C:\"), dir()).unwrap();
        let win = b.add(Some(root), &w("Windows"), dir()).unwrap();
        let sub = b.add(Some(win), &w("Fonts"), dir()).unwrap();
        b.add(Some(sub), &w("x.bin"), file(1, 5)).unwrap();
        let t = b.finish();
        assert_eq!(t.category(win), Category::System);
        assert_eq!(t.category(sub), Category::System);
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
