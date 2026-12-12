//! Applies the folders that changed since a scan to its tree (REQ-094).
//!
//! The input is what [`crate::usn::changes`] sends: the current listing of every folder with a
//! change *and of every folder above it*, so the changed folders are found by walking down from
//! the root. Inside a folder, entries are matched by name; that is why the tree needs no file
//! ids and any saved tree can be patched. A folder created, renamed or moved since the scan
//! comes marked as fresh: it is never matched, and everything below it is listed too.
//!
//! The nodes are edited in place: new ones go at the end, dead ones are squeezed out, so the
//! tree and its patched copy never coexist (REQ-041).

use std::collections::HashMap;

use super::{NO_NODE, Node, NodeFlags, NodeId, ROOT, Tree, link, node_flags};
use crate::cloud;
use crate::entry::{EntryStatus, RawEntry};
use crate::mft::DirListing;
use crate::reparse::{self, Decision};
use crate::sizing;

/// Why the changes cannot be applied: the volume has to be scanned whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    /// The tree does not know its hardlink groups.
    LinksUnknown,
    /// A hardlink group changed in a way the listings do not explain.
    LinksUnclear,
    /// There is no listing of the root.
    NoRoot,
    /// Too many folders appeared after the journal was read.
    TooManyLate,
    /// No room for more nodes or names.
    Full,
}

/// Folders seen in a listing but with no listing of their own: created while the changes were
/// being read. They stay empty until the next rescan, whose records include them; more than
/// this means something else is wrong.
const MAX_LATE: usize = 1024;

/// What happened to a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// As in the old tree.
    Kept,
    /// Its current state comes from a listing.
    Listed,
    /// Gone, with everything below.
    Dead,
}

struct Patch {
    tree: Tree,
    marks: Vec<Mark>,
    /// `(file id, node)` of the listed files that may share their id with another path.
    ids: Vec<(u64, NodeId)>,
}

impl Tree {
    /// The tree with `listings` applied; `root` is the file id of its root folder.
    ///
    /// # Errors
    /// [`PatchError`]: the caller scans the whole volume instead.
    pub fn patched(self, root: u64, listings: Vec<DirListing>) -> Result<Self, PatchError> {
        if self.linked.is_none() {
            return Err(PatchError::LinksUnknown);
        }
        let mut p = Patch {
            marks: vec![Mark::Kept; self.nodes.len()],
            tree: self,
            ids: Vec::new(),
        };
        p.walk(root, listings)?;
        p.bury();
        let groups = p.regroup()?;
        Ok(p.finish(groups))
    }
}

impl Patch {
    /// Walks down from the root through the listed folders.
    fn walk(&mut self, root: u64, listings: Vec<DirListing>) -> Result<(), PatchError> {
        let mut listings: HashMap<u64, DirListing> =
            listings.into_iter().map(|l| (l.dir, l)).collect();
        if !listings.contains_key(&root) || self.tree.is_empty() {
            return Err(PatchError::NoRoot);
        }
        let old_len = self.tree.nodes.len();
        let mut late = 0usize;
        let mut pending = vec![(ROOT, root)];
        while let Some((node, id)) = pending.pop() {
            // A listing is used once, so a malformed input cannot loop.
            let Some(listing) = listings.remove(&id) else {
                if node as usize >= old_len {
                    late += 1;
                    if late > MAX_LATE {
                        return Err(PatchError::TooManyLate);
                    }
                }
                continue;
            };
            let flags = self.tree.flags(node);
            // What the saved scan could not read stays as it was, so a rescan with admin does
            // not show more than the scan it updates.
            let closed =
                flags.contains(NodeFlags::UNREADABLE) || flags.contains(NodeFlags::TRUNCATED);
            if closed && !listing.fresh {
                continue;
            }
            self.apply(node, &listing, &listings, &mut pending)?;
        }
        Ok(())
    }

    /// Replaces the children of `node` with the entries of its listing.
    fn apply(
        &mut self,
        node: NodeId,
        listing: &DirListing,
        listings: &HashMap<u64, DirListing>,
        pending: &mut Vec<(NodeId, u64)>,
    ) -> Result<(), PatchError> {
        let matches: Vec<Option<NodeId>> = {
            let mut old: HashMap<&[u16], NodeId> = self
                .tree
                .children(node)
                .map(|c| (self.tree.name(c), c))
                .collect();
            let is_fresh =
                |e: &RawEntry| listings.get(&(e.file_id() as u64)).is_some_and(|l| l.fresh);
            listing
                .entries
                .iter()
                .map(|e| {
                    let found = *old.get(listing.name(e))?;
                    let same =
                        self.tree.is_dir(found) == e.is_dir() && !(e.is_dir() && is_fresh(e));
                    same.then(|| old.remove(listing.name(e))).flatten()
                })
                .collect()
        };
        self.drop_children(node);
        if listing.error != 0 {
            let n = &mut self.tree.nodes[node as usize];
            n.flags = n.flags.with(NodeFlags::UNREADABLE);
        }
        for (e, matched) in listing.entries.iter().zip(matches) {
            let mut e = e.clone();
            let mut enter = false;
            if e.is_dir() {
                match reparse::decide(e.attributes, e.reparse_tag) {
                    Decision::Skip(reason) => e.status = EntryStatus::Skipped(reason),
                    Decision::Enter => enter = true,
                }
            }
            let size = sizing::entry_size(&e);
            let mut flags = node_flags(&e, size.flags);
            let id = match matched {
                Some(id) => {
                    let before = self.tree.flags(id);
                    for keep in [NodeFlags::UNREADABLE, NodeFlags::TRUNCATED] {
                        if before.contains(keep) {
                            flags = flags.with(keep);
                        }
                    }
                    self.marks[id as usize] = Mark::Listed;
                    if e.is_dir() && !enter {
                        self.drop_children(id);
                    }
                    id
                }
                None => self.append(node, listing.name(&e))?,
            };
            let n = &mut self.tree.nodes[id as usize];
            n.flags = flags;
            if !e.is_dir() {
                n.logical = size.logical;
                n.on_disk = size.on_disk;
                let file_id = e.file_id() as u64;
                if file_id != 0 && !cloud::is_cloud_only(e.attributes) {
                    self.ids.push((file_id, id));
                }
            }
            if enter {
                pending.push((id, e.file_id() as u64));
            }
        }
        Ok(())
    }

    fn drop_children(&mut self, node: NodeId) {
        let mut next = self.tree.nodes[node as usize].first_child;
        // 0 is the root, which is nobody's child: it ends the list.
        while next != 0 {
            self.marks[next as usize] = Mark::Dead;
            next = self.tree.nodes[next as usize].next_sibling;
        }
    }

    /// Adds a node. It is not linked into the child list of its parent: the lists are built
    /// again at the end.
    fn append(&mut self, parent: NodeId, name: &[u16]) -> Result<NodeId, PatchError> {
        let id = NodeId::try_from(self.tree.nodes.len())
            .ok()
            .filter(|&i| i != NO_NODE)
            .ok_or(PatchError::Full)?;
        let (name_off, name_len) = self.tree.names.push(name).ok_or(PatchError::Full)?;
        let mut n = Node::EMPTY;
        n.parent = parent;
        n.name_off = name_off;
        n.name_len = name_len;
        self.tree.nodes.push(n);
        self.marks.push(Mark::Listed);
        Ok(id)
    }

    /// Everything below a dead node is dead. A parent always comes before its children.
    fn bury(&mut self) {
        for i in 1..self.tree.nodes.len() {
            let p = self.tree.nodes[i].parent;
            if p != NO_NODE && self.marks[p as usize] == Mark::Dead {
                self.marks[i] = Mark::Dead;
            }
        }
    }

    /// Hardlink groups after the changes, owner first. Every path of a file whose links changed
    /// is in a listed folder (the journal reader takes care of it), so a group with a path
    /// outside them is as it was, and the others are rebuilt from the ids of the listings.
    fn regroup(&mut self) -> Result<Vec<Vec<NodeId>>, PatchError> {
        let linked = self.tree.linked.take().unwrap_or_default();
        let mut old: Vec<Vec<NodeId>> = vec![Vec::new(); self.tree.group_len.len()];
        let mut owner_size = vec![(0u64, 0u64); old.len()];
        let mut group_of: HashMap<NodeId, u32> = HashMap::new();
        for (node, g) in linked {
            let Some(members) = old.get_mut(g as usize) else {
                return Err(PatchError::LinksUnclear);
            };
            members.push(node);
            match self.marks[node as usize] {
                Mark::Listed => {
                    group_of.insert(node, g);
                }
                Mark::Kept => {
                    let n = &self.tree.nodes[node as usize];
                    if !n.flags.contains(NodeFlags::HARDLINK) {
                        owner_size[g as usize] = (n.logical, n.on_disk);
                    }
                }
                Mark::Dead => {}
            }
        }
        // `Some` = a group kept from the old tree; its members may grow below.
        let mut kept: Vec<Option<Vec<NodeId>>> = Vec::with_capacity(old.len());
        for members in old {
            let count = |m: Mark| {
                members
                    .iter()
                    .filter(|&&n| self.marks[n as usize] == m)
                    .count()
            };
            if count(Mark::Kept) == 0 {
                kept.push(None);
            } else if count(Mark::Dead) > 0 {
                return Err(PatchError::LinksUnclear);
            } else {
                kept.push(Some(members));
            }
        }

        let mut ids = std::mem::take(&mut self.ids);
        ids.sort_unstable();
        let mut groups: Vec<Vec<NodeId>> = Vec::new();
        for same in ids.chunk_by(|a, b| a.0 == b.0) {
            let home = same.iter().find_map(|(_, n)| {
                let g = *group_of.get(n)?;
                kept.get(g as usize)?.as_ref().map(|_| g)
            });
            if let Some(members) = home.and_then(|g| kept.get_mut(g as usize)?.as_mut()) {
                for &(_, n) in same {
                    if !members.contains(&n) {
                        members.push(n);
                    }
                }
            } else if same.len() > 1 {
                groups.push(same.iter().map(|&(_, n)| n).collect());
            }
        }
        for (members, size) in kept.into_iter().zip(owner_size) {
            let Some(members) = members else { continue };
            if members
                .iter()
                .any(|&n| self.marks[n as usize] == Mark::Listed)
            {
                // The owner may change: it has to carry the size of the group.
                for &n in &members {
                    if self.marks[n as usize] == Mark::Kept {
                        let n = &mut self.tree.nodes[n as usize];
                        if n.flags.contains(NodeFlags::HARDLINK) {
                            (n.logical, n.on_disk) = size;
                        }
                    }
                }
            }
            groups.push(members);
        }
        Ok(groups)
    }

    /// Attributes each group to one path, squeezes the dead nodes out and recomputes totals,
    /// categories and child lists.
    fn finish(self, groups: Vec<Vec<NodeId>>) -> Tree {
        let Self {
            mut tree, marks, ..
        } = self;
        for members in &groups {
            let owner = owner(&tree, members);
            for &n in members {
                let node = &mut tree.nodes[n as usize];
                let bits = node.flags.0 & !NodeFlags::HARDLINK.0;
                node.flags = NodeFlags(bits);
                if n != owner {
                    node.flags = node.flags.with(NodeFlags::HARDLINK);
                    node.logical = 0;
                    node.on_disk = 0;
                }
            }
        }

        let mut remap = vec![NO_NODE; tree.nodes.len()];
        let mut next: NodeId = 0;
        for i in 0..tree.nodes.len() {
            if marks[i] == Mark::Dead {
                continue;
            }
            let mut n = tree.nodes[i];
            n.parent = remap.get(n.parent as usize).copied().unwrap_or(NO_NODE);
            n.first_child = 0;
            n.next_sibling = 0;
            if n.flags.contains(NodeFlags::DIR) {
                // It held the total of its subtree.
                n.logical = 0;
                n.on_disk = 0;
            }
            tree.nodes[next as usize] = n;
            remap[i] = next;
            next += 1;
        }
        drop(marks);
        tree.nodes.truncate(next as usize);

        let mut linked: Vec<(NodeId, u32)> = groups
            .iter()
            .zip(0u32..)
            .flat_map(|(members, g)| members.iter().map(move |&n| (n, g)))
            .map(|(n, g)| (remap[n as usize], g))
            .collect();
        linked.sort_unstable();
        drop(remap);
        for i in (1..next).rev() {
            let p = tree.nodes[i as usize].parent;
            if p != NO_NODE {
                link(&mut tree.nodes, i, p);
            }
        }
        let mut out = Tree::finish(tree.nodes, tree.names);
        out.linked = Some(linked);
        out.group_len = groups
            .iter()
            .map(|g| u32::try_from(g.len()).unwrap_or(u32::MAX))
            .collect();
        out
    }
}

/// The path that keeps the bytes: the first one in ordinal order, as in [`crate::hardlinks`].
fn owner(tree: &Tree, members: &[NodeId]) -> NodeId {
    let components = |id: NodeId| {
        let mut v = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur {
            v.push(tree.name(c));
            cur = tree.parent(c);
        }
        v.reverse();
        v
    };
    members
        .iter()
        .copied()
        .min_by_key(|&m| (components(m), m))
        .unwrap_or(NO_NODE)
}
