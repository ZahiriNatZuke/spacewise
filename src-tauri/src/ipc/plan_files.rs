//! The files of an item of a stored plan (REQ-008 of 0.4): what each one adds to the figure the
//! user confirms, and why when it adds nothing.
//!
//! The list comes from the same walk as the figure ([`estimate_plan`]) over the scan in memory,
//! so both add up. The window names a plan and an item, never a path. Nothing on disk is listed
//! again and no content is opened.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use spacewise_cleaner::plan::{MAX_STORED_PLANS, PlanId};
use spacewise_rules::candidates::Candidate;
use spacewise_rules::estimate::{
    Estimate, FileNote, LinkSource, PlanRoot, SystemLinks, estimate_plan,
};
use spacewise_scanner::tree::{NodeId, Tree};

use super::clean::{plan_id_arg, stored_plan};
use super::error::{IpcError, IpcResult};
use super::scan::Loaded;
use super::validate;
use crate::state::AppState;

/// Longest text of the search box.
pub const MAX_QUERY_CHARS: usize = 200;

/// Where the items of a stored plan come from in the tree of its scan.
pub struct PlanSource {
    scan_id: u64,
    roots: Vec<PlanRoot>,
    left_out: HashSet<NodeId>,
    /// Per item: the entries inside that stay, and why.
    kept: Vec<Vec<(NodeId, Why)>>,
}

impl PlanSource {
    /// The items of a plan, in order, with their figures.
    pub fn new(
        scan_id: u64,
        tree: &Tree,
        links: &dyn LinkSource,
        (roots, left_out): (Vec<PlanRoot>, HashSet<NodeId>),
        items: &[&Candidate],
    ) -> (Self, Vec<Estimate>) {
        let sizes = estimate_plan(tree, &roots, links, &left_out, &mut |_| {});
        let kept = items
            .iter()
            .map(|c| {
                // An entry kept for several reasons is listed once, with the first of them.
                let mut seen: HashSet<NodeId> = HashSet::new();
                let mut all: Vec<(NodeId, Why)> = [
                    (&c.protected_entries, Why::Protected),
                    (&c.excluded_entries, Why::Excluded),
                    (&c.recent_entries, Why::Recent),
                ]
                .into_iter()
                .flat_map(|(nodes, why)| nodes.iter().map(move |node| (*node, why)))
                .filter(|(node, _)| seen.insert(*node))
                .collect();
                all.sort_unstable_by_key(|(node, _)| *node);
                all
            })
            .collect();
        let source = Self {
            scan_id,
            roots,
            left_out,
            kept,
        };
        (source, sizes)
    }
}

/// Why a row adds nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Protected,
    Excluded,
    Recent,
    Cloud,
    Unreadable,
    Shared,
    SameFile,
}

impl Why {
    const fn token(self) -> &'static str {
        match self {
            Self::Protected => "protected",
            Self::Excluded => "excluded",
            Self::Recent => "recent",
            Self::Cloud => "cloud",
            Self::Unreadable => "unreadable",
            Self::Shared => "shared",
            Self::SameFile => "same_file",
        }
    }
}

struct Row {
    node: NodeId,
    /// Index in [`Listing::folders`].
    folder: u32,
    bytes: u64,
    /// `None` when its bytes are in the figure.
    why: Option<Why>,
}

/// The rows of one item, by folder and, inside each, the largest first.
struct Listing {
    key: (PlanId, u32),
    /// Folders relative to the item; `""` is the item itself.
    folders: Vec<String>,
    rows: Vec<Row>,
    bytes: u64,
    unreadable: u64,
}

impl Listing {
    fn build(key: (PlanId, u32), tree: &Tree, source: &PlanSource, links: &dyn LinkSource) -> Self {
        let item = key.1 as usize;
        let mut rows: Vec<Row> = Vec::new();
        let mut by_parent: HashMap<NodeId, u32> = HashMap::new();
        let mut parents: Vec<NodeId> = Vec::new();
        let mut add = |node: NodeId, bytes: u64, why: Option<Why>| {
            let parent = tree.parent(node).unwrap_or(node);
            let folder = *by_parent.entry(parent).or_insert_with(|| {
                parents.push(parent);
                u32::try_from(parents.len() - 1).unwrap_or(u32::MAX)
            });
            rows.push(Row {
                node,
                folder,
                bytes,
                why,
            });
        };
        let (mut bytes, mut unreadable) = (0u64, 0u64);
        let _ = estimate_plan(tree, &source.roots, links, &source.left_out, &mut |file| {
            if file.root != item {
                return;
            }
            bytes = bytes.saturating_add(file.bytes);
            let why = match file.note {
                FileNote::Counted => None,
                FileNote::Cloud => Some(Why::Cloud),
                FileNote::Unreadable => {
                    unreadable += 1;
                    Some(Why::Unreadable)
                }
                FileNote::Shared => Some(Why::Shared),
                FileNote::SameFile => Some(Why::SameFile),
            };
            add(file.node, file.bytes, why);
        });
        for &(node, why) in source.kept.get(item).into_iter().flatten() {
            add(node, 0, Some(why));
        }

        let root = source.roots.get(item).map(|r| tree.path(r.node));
        let root = root.as_deref().unwrap_or_default().trim_end_matches('\\');
        let folders: Vec<String> = parents
            .iter()
            .map(|parent| {
                tree.path(*parent)
                    .strip_prefix(root)
                    .unwrap_or_default()
                    .trim_start_matches('\\')
                    .to_owned()
            })
            .collect();
        let keys: Vec<String> = folders.iter().map(|f| f.to_lowercase()).collect();
        let mut order: Vec<u32> = (0u32..).take(folders.len()).collect();
        order.sort_by(|a, b| keys[*a as usize].cmp(&keys[*b as usize]));
        let mut rank = vec![0u32; order.len()];
        for (position, folder) in (0u32..).zip(&order) {
            rank[*folder as usize] = position;
        }
        rows.sort_by_key(|r| (rank[r.folder as usize], Reverse(r.bytes), r.node));
        Self {
            key,
            folders,
            rows,
            bytes,
            unreadable,
        }
    }
}

/// What the window may ask about: the source of each stored plan and the last list built (a few
/// megabytes, so only one is kept).
#[derive(Default)]
pub struct PlanFiles {
    sources: Mutex<Vec<(PlanId, Arc<PlanSource>)>>,
    last: Mutex<Option<Listing>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PlanFiles {
    /// Remembers where the items of `plan` come from, for as many plans as the store keeps.
    pub fn remember(&self, plan: PlanId, source: PlanSource) {
        let mut sources = lock(&self.sources);
        if sources.len() >= MAX_STORED_PLANS {
            sources.remove(0);
        }
        sources.push((plan, Arc::new(source)));
    }

    /// The scan `plan` came from, if it is still the live one, and where each item is in it.
    pub(super) fn origin(
        &self,
        state: &AppState,
        plan: &PlanId,
    ) -> Option<(Arc<Loaded>, impl Fn(u32) -> Option<NodeId> + use<>)> {
        let source = lock(&self.sources)
            .iter()
            .find(|(id, _)| id == plan)
            .map(|(_, source)| Arc::clone(source))?;
        let loaded = super::scan::require_live_scan(state, source.scan_id).ok()?;
        Some((loaded, move |item: u32| {
            source.roots.get(item as usize).map(|root| root.node)
        }))
    }
}

/// One row of `get_plan_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanFileDto {
    /// Folder inside the item, `""` for the item itself.
    pub folder: String,
    pub name: String,
    /// A whole folder that stays (protected, excluded or recent), not a file.
    pub dir: bool,
    /// Bytes it adds to the figure of the item.
    pub bytes: u64,
    /// Why it adds nothing: `protected`, `excluded`, `recent`, `cloud`, `unreadable`, `shared`
    /// (another name of the file stays outside) or `same_file` (another name already has its bytes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<&'static str>,
}

/// Answer of `get_plan_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanFilesPage {
    /// When the scan the list comes from ended, in milliseconds since the Unix epoch.
    pub scanned_at_ms: u64,
    /// Rows of the item, and the bytes they add up to.
    pub total: u64,
    pub bytes: u64,
    /// Files that could not be read: nothing is promised for them.
    pub unreadable: u64,
    /// Rows that match the search (all of them without one), and their bytes.
    pub matched: u64,
    pub matched_bytes: u64,
    pub offset: u32,
    pub items: Vec<PlanFileDto>,
}

/// `get_plan_files(plan_id, item_id, query, offset, limit)`: a page of the files of an item.
/// `query` is literal text, looked for in the path inside the item without regard to case.
///
/// # Errors
/// `InvalidArgument` (bounds), `Rejected` (unknown plan or item, an item a tool cleans, or the
/// scan of the plan is no longer the live one).
pub fn get_plan_files(
    state: &AppState,
    plan_id: &str,
    item_id: u32,
    query: &str,
    offset: u32,
    limit: u32,
) -> IpcResult<PlanFilesPage> {
    let limit = validate::in_range("limit", limit, 1, validate::MAX_PAGE_LIMIT)? as usize;
    let start = validate::in_range("offset", offset, 0, validate::MAX_PAGE_OFFSET)? as usize;
    let query = validate::text("query", query, MAX_QUERY_CHARS)?.to_lowercase();
    let id = plan_id_arg(plan_id)?;
    let plan = stored_plan(state, &id)?;
    let item = plan
        .items
        .get(item_id as usize)
        .ok_or_else(|| IpcError::rejected("ese elemento no está en el plan"))?;
    if item.command.is_some() {
        return Err(IpcError::rejected(
            "lo que limpia una herramienta no tiene lista: ella decide qué sobra",
        ));
    }
    let source = lock(&state.plan_files.sources)
        .iter()
        .find(|(plan, _)| *plan == id)
        .map(|(_, source)| Arc::clone(source))
        .ok_or_else(|| IpcError::rejected("ese plan no tiene lista de archivos"))?;
    let loaded = super::scan::require_live_scan(state, source.scan_id)?;
    let tree = &loaded.tree;

    let mut last = lock(&state.plan_files.last);
    let key = (id, item_id);
    if last.as_ref().is_none_or(|l| l.key != key) {
        *last = Some(Listing::build(key, tree, &source, &SystemLinks));
    }
    let listing = last.as_ref().ok_or_else(IpcError::internal)?;

    let dto = |row: &Row| PlanFileDto {
        folder: listing.folders[row.folder as usize].clone(),
        name: tree.name_lossy(row.node),
        dir: tree.is_dir(row.node),
        bytes: row.bytes,
        why: row.why.map(Why::token),
    };
    let (mut matched, mut matched_bytes) = (0usize, 0u64);
    let mut items = Vec::new();
    if query.is_empty() {
        (matched, matched_bytes) = (listing.rows.len(), listing.bytes);
        items.extend(listing.rows.iter().skip(start).take(limit).map(dto));
    } else {
        let mut path = String::new();
        for row in &listing.rows {
            path.clear();
            path.push_str(&listing.folders[row.folder as usize]);
            path.push('\\');
            path.push_str(&tree.name_lossy(row.node));
            if !path.to_lowercase().contains(&query) {
                continue;
            }
            if matched >= start && items.len() < limit {
                items.push(dto(row));
            }
            matched += 1;
            matched_bytes = matched_bytes.saturating_add(row.bytes);
        }
    }
    Ok(PlanFilesPage {
        scanned_at_ms: loaded.finished_at_ms,
        total: listing.rows.len() as u64,
        bytes: listing.bytes,
        unreadable: listing.unreadable,
        matched: matched as u64,
        matched_bytes,
        offset,
        items,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::time::{Duration, Instant};

    use spacewise_rules::ffi::links::LinkInfo;
    use spacewise_scanner::tree::{NodeFlags, NodeInfo, ROOT, TreeBuilder};

    use super::*;

    /// Audit 0.8.1, REQ-003: what stays for being recent is listed with its own reason, and an
    /// entry kept for several reasons is listed once.
    #[test]
    fn an_entry_kept_for_being_recent_says_so() {
        use spacewise_rules::model::{Method, Risk};
        use spacewise_rules::policy::Actionability;

        let name = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let mut builder = TreeBuilder::new();
        let dir = NodeInfo {
            flags: NodeFlags::DIR,
            ..NodeInfo::default()
        };
        builder.add(None, &name("C:\\"), dir).unwrap();
        let mut add = |text: &str| {
            let info = NodeInfo {
                on_disk: 10,
                ..NodeInfo::default()
            };
            builder.add(Some(ROOT), &name(text), info).unwrap()
        };
        let nodes: Vec<NodeId> = ["old", "new", "kept", "both"].map(&mut add).into();
        let tree = builder.finish();
        let candidate = Candidate {
            rule_id: "user-temp".to_owned(),
            node: ROOT,
            path: "C:\\".to_owned(),
            risk: Risk::Safe,
            method: Method::Recycle,
            regenerates: true,
            actionability: Actionability::Executable,
            preselected: false,
            permanent_delete_allowed: false,
            estimate: Estimate::default(),
            contents_only: true,
            protected_inside: false,
            protected_entries: Vec::new(),
            excluded_entries: vec![nodes[2], nodes[3]],
            recent_entries: vec![nodes[1], nodes[3]],
            nested_in: None,
        };
        let root = PlanRoot {
            node: ROOT,
            tool: false,
        };
        let left_out: HashSet<NodeId> = nodes[1..].iter().copied().collect();
        let inputs = (vec![root], left_out);
        let (source, _) = PlanSource::new(1, &tree, &OneLink, inputs, &[&candidate]);
        let listing = Listing::build((PlanId::from_ui("p"), 0), &tree, &source, &OneLink);
        let mut rows: Vec<(String, Option<&str>)> = listing
            .rows
            .iter()
            .map(|r| (tree.name_lossy(r.node), r.why.map(Why::token)))
            .collect();
        rows.sort();
        let row = |name: &str, why| (name.to_owned(), why);
        assert_eq!(
            rows,
            [
                row("both", Some("excluded")),
                row("kept", Some("excluded")),
                row("new", Some("recent")),
                row("old", None)
            ]
        );
    }

    struct OneLink;

    impl LinkSource for OneLink {
        fn link_info(&self, path: &str) -> Option<LinkInfo> {
            Some(LinkInfo {
                volume_serial: 1,
                file_index: path.len() as u64,
                links: 1,
            })
        }
    }

    /// REQ-008, non-functional: the list of 200,000 files is ready in less than a second in the
    /// build that is published. Without optimizing, and on the slower CI machine, the limit only
    /// catches a list that stopped growing in proportion to the files.
    #[test]
    fn req008_the_list_of_200_000_files_takes_less_than_a_second() {
        let name = |text: String| text.encode_utf16().collect::<Vec<u16>>();
        let dir = NodeInfo {
            flags: NodeFlags::DIR,
            ..NodeInfo::default()
        };
        let mut builder = TreeBuilder::new();
        builder.add(None, &name("C:\\".to_owned()), dir).unwrap();
        for d in 0..2_000 {
            let folder = builder
                .add(Some(ROOT), &name(format!("carpeta-{d:04}")), dir)
                .unwrap();
            for f in 0..100 {
                let info = NodeInfo {
                    on_disk: 1 + f,
                    ..NodeInfo::default()
                };
                builder
                    .add(Some(folder), &name(format!("archivo-{f:03}.bin")), info)
                    .unwrap();
            }
        }
        let tree = builder.finish();
        let source = PlanSource {
            scan_id: 1,
            roots: vec![PlanRoot {
                node: ROOT,
                tool: false,
            }],
            left_out: HashSet::new(),
            kept: vec![Vec::new()],
        };
        let limit = Duration::from_secs(if cfg!(debug_assertions) { 5 } else { 1 });
        // The best of three keeps a busy machine from failing.
        let best = (0..3)
            .map(|_| {
                let started = Instant::now();
                let key = (PlanId::from_ui("p"), 0);
                let listing = Listing::build(key, &tree, &source, &OneLink);
                let elapsed = started.elapsed();
                assert_eq!(listing.rows.len(), 200_000);
                assert_eq!(listing.bytes, 2_000 * 5_050);
                let first = &listing.rows[0];
                assert_eq!(listing.folders[first.folder as usize], "carpeta-0000");
                assert_eq!(first.bytes, 100, "the largest first");
                elapsed
            })
            .min()
            .unwrap();
        println!("200,000 files in {best:?}");
        assert!(best < limit, "{best:?}");
    }
}
