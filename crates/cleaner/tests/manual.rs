//! T6: «Enviar a la Papelera» of expert mode over node ids of a real scan (REQ-089 to
//! REQ-091, REQ-031, REQ-033). Every tree lives in a `TempDir` from `testkit`; the profile is
//! simulated inside it (`USERPROFILE`), so `Downloads` there is user data. The one item that
//! really goes to the Recycle Bin is this test's own, and its entry is removed from the bin.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use spacewise_cleaner::decide::SkipReason;
use spacewise_cleaner::dry_run::ItemResult;
use spacewise_cleaner::engine::CancelToken;
use spacewise_cleaner::lock::CleanupLock;
use spacewise_cleaner::manual::{
    ExpertMode, MAX_ITEMS, ManualItemReport, ManualKind, ManualReport, OrderRejected, ReadyItem,
    identify, resolve_expert_order, run, scan_bytes_at,
};
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::recycle::Recycler;
use spacewise_cleaner::revalidate::{Context, VolumeProbe};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet, Tier};
use spacewise_scanner::cancel::CancelToken as ScanCancel;
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::tree::{NodeId, Tree};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_scanner::walk::{ScanConfig, scan};
use spacewise_testkit::tree::SyntheticTree;

struct Fixed;

impl VolumeProbe for Fixed {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        Some(VolumeClass::Fixed)
    }
}

fn s(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

/// The full compiled list with the simulated profile inside the `TempDir`.
fn protected(profile: &Path) -> ProtectedSet {
    ProtectedSet::build(
        &MapEnv::new(&[("SystemRoot", r"C:\Windows"), ("USERPROFILE", &s(profile))]),
        &FixedSyncRoots::default(),
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
    )
}

fn scan_tree(root: &Path) -> Tree {
    let result = scan(
        root,
        &ScanConfig::default(),
        &ScanCancel::new(),
        &NoProgress,
        &SystemClock::new(),
    )
    .unwrap();
    Tree::from_scan(result)
}

/// Node whose path ends with `rel` (relative to the scan root, `\`-separated).
fn node(tree: &Tree, rel: &str) -> NodeId {
    let want = format!(r"\{rel}").to_lowercase();
    (0..tree.len())
        .map(|i| NodeId::try_from(i).unwrap())
        .find(|&id| tree.path(id).to_lowercase().ends_with(&want))
        .unwrap_or_else(|| panic!("no node {rel}"))
}

fn lock() -> CleanupLock {
    static N: AtomicU32 = AtomicU32::new(0);
    CleanupLock::with_name(&format!(
        r"Local\Spacewise-test-manual-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
    .unwrap()
}

fn ready(items: Vec<spacewise_cleaner::manual::ManualItem>) -> Vec<ReadyItem> {
    items
        .into_iter()
        .map(|item| ReadyItem {
            identity: identify(&item).unwrap(),
            item,
            content: None,
            keep: Vec::new(),
        })
        .collect()
}

/// Runs an expert order with the System-only context, as the app does.
fn run_expert(
    profile: &Path,
    log_dir: &Path,
    (items, tree): (&[ReadyItem], &Tree),
) -> spacewise_cleaner::manual::ManualReport {
    let set = protected(profile).system_tier_only();
    let ctx = Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &Fixed,
    };
    let recycler = Recycler::start().unwrap();
    let log = OpLog::new(log_dir);
    run(
        &lock(),
        &log,
        &ctx,
        &recycler,
        (items, tree),
        ManualKind::Expert,
        &CancelToken::new(),
    )
    .unwrap()
}

/// Removes this test's own entry from the Recycle Bin (`$R...` and its `$I...` twin).
fn forget_bin_entry(bin_path: &Path) {
    if bin_path.is_dir() {
        fs::remove_dir_all(bin_path).unwrap();
    } else {
        fs::remove_file(bin_path).unwrap();
    }
    let name = bin_path.file_name().unwrap().to_string_lossy();
    if let Some(rest) = name.strip_prefix("$R") {
        let info: PathBuf = bin_path.with_file_name(format!("$I{rest}"));
        if info.exists() {
            fs::remove_file(info).unwrap();
        }
    }
}

// REQ-091: with expert mode on, a folder of `Downloads` (user data) goes to the Recycle Bin and
// the log marks it as expert mode.
#[test]
fn a_downloads_folder_goes_to_the_recycle_bin_with_expert_mode_on() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let unique = format!("installers-{}", std::process::id());
    t.file(
        &format!(r"profile\Downloads\{unique}\setup.exe"),
        &vec![7u8; 4096],
    )
    .unwrap();
    let full = protected(&profile);
    let tree = scan_tree(t.root());
    let id = node(&tree, &format!(r"profile\Downloads\{unique}"));
    assert_eq!(full.tier_of(&tree.path(id)), Some(Tier::UserData));

    let items = resolve_expert_order(&tree, &[id], &full, ExpertMode::On).unwrap();
    let items = ready(items);
    let logs = t.dir("logs").unwrap();
    let report = run_expert(&profile, &logs, (&items, &tree));

    let ItemResult::MovedToRecycleBin { bin_path } = &report.items[0].result else {
        panic!("expected the Recycle Bin, got {:?}", report.items[0].result);
    };
    assert!(!t.path(&format!(r"profile\Downloads\{unique}")).exists());
    assert!(bin_path.join("setup.exe").exists());
    let log = fs::read_to_string(logs.join("operations.jsonl")).unwrap();
    assert!(log.contains(r#""mode":"expert""#), "{log}");
    assert!(log.contains(r#""rule":"expert-mode""#), "{log}");
    forget_bin_entry(bin_path);
}

// REQ-090, REQ-091: with expert mode off the same order is refused and nothing is touched.
#[test]
fn the_same_order_is_refused_with_expert_mode_off() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let file = t
        .file(r"profile\Downloads\installers\setup.exe", b"setup")
        .unwrap();
    let tree = scan_tree(t.root());
    let id = node(&tree, r"profile\Downloads\installers");
    assert_eq!(
        resolve_expert_order(&tree, &[id], &protected(&profile), ExpertMode::Off),
        Err(OrderRejected::ExpertModeOff)
    );
    assert_eq!(fs::read(file).unwrap(), b"setup");
}

// REQ-089, REQ-091: a node that holds `.ssh` somewhere below is refused, and so is the system
// entry itself and anything that holds a system tree root.
#[test]
fn a_node_with_a_system_descendant_is_refused() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let key = t
        .file(r"profile\Downloads\backup\deep\.ssh\id_ed25519", b"key")
        .unwrap();
    t.file(r"profile\.ssh\config", b"cfg").unwrap();
    let tree = scan_tree(t.root());
    let full = protected(&profile);
    let backup = node(&tree, r"profile\Downloads\backup");
    assert_eq!(
        resolve_expert_order(&tree, &[backup], &full, ExpertMode::On),
        Err(OrderRejected::ContainsSystem(backup))
    );
    let ssh = node(&tree, r"profile\Downloads\backup\deep\.ssh");
    assert_eq!(
        resolve_expert_order(&tree, &[ssh], &full, ExpertMode::On),
        Err(OrderRejected::SystemTier(ssh))
    );
    let whole_profile = node(&tree, "profile");
    assert_eq!(
        resolve_expert_order(&tree, &[whole_profile], &full, ExpertMode::On),
        Err(OrderRejected::ContainsSystem(whole_profile))
    );
    assert_eq!(fs::read(key).unwrap(), b"key");
}

// REQ-031, F4-11: a folder replaced by a junction between the scan and the order is not sent,
// and nothing behind the junction is touched.
#[test]
fn a_folder_swapped_for_a_junction_is_refused() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    t.file(r"profile\Downloads\old\a.bin", b"old").unwrap();
    let precious = t.file(r"elsewhere\precious.txt", b"precious").unwrap();
    let tree = scan_tree(t.root());
    let full = protected(&profile);
    let id = node(&tree, r"profile\Downloads\old");
    let items = resolve_expert_order(&tree, &[id], &full, ExpertMode::On).unwrap();

    // After the scan, `old` becomes a junction to `elsewhere`.
    fs::rename(t.path(r"profile\Downloads\old"), t.path("moved")).unwrap();
    t.junction(r"profile\Downloads\old", &t.path("elsewhere"))
        .unwrap();
    let items = ready(items);
    let logs = t.dir("logs").unwrap();
    let report = run_expert(&profile, &logs, (&items, &tree));
    assert!(
        matches!(
            report.items[0].result,
            ItemResult::Skipped(SkipReason::ReparseItem | SkipReason::IdentityChanged)
        ),
        "{:?}",
        report.items[0].result
    );
    assert_eq!(fs::read(&precious).unwrap(), b"precious");
    fs::remove_dir(t.path(r"profile\Downloads\old")).unwrap();
}

// REQ-031: a folder on the way replaced by a junction after the confirmation (identity read)
// stops the item.
#[test]
fn a_folder_on_the_way_swapped_after_the_confirmation_is_refused() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    t.file(r"profile\Downloads\kit\setup.exe", b"setup")
        .unwrap();
    let precious = t.file(r"elsewhere\setup.exe", b"precious").unwrap();
    let tree = scan_tree(t.root());
    let full = protected(&profile);
    let id = node(&tree, r"profile\Downloads\kit\setup.exe");
    let items = ready(resolve_expert_order(&tree, &[id], &full, ExpertMode::On).unwrap());

    fs::rename(t.path(r"profile\Downloads\kit"), t.path("kit-moved")).unwrap();
    t.junction(r"profile\Downloads\kit", &t.path("elsewhere"))
        .unwrap();
    let logs = t.dir("logs").unwrap();
    let report = run_expert(&profile, &logs, (&items, &tree));
    assert!(
        matches!(report.items[0].result, ItemResult::Skipped(_)),
        "{:?}",
        report.items[0].result
    );
    assert_eq!(fs::read(&precious).unwrap(), b"precious");
    fs::remove_dir(t.path(r"profile\Downloads\kit")).unwrap();
}

// REQ-091, F4-12: at most 50 items per order; repeated, nested and root nodes are refused.
#[test]
fn order_size_and_shape_are_checked() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    for i in 0..=MAX_ITEMS {
        t.file(&format!(r"profile\Downloads\many\f{i}.bin"), b"x")
            .unwrap();
    }
    let tree = scan_tree(t.root());
    let full = protected(&profile);
    let ids: Vec<NodeId> = (0..=MAX_ITEMS)
        .map(|i| node(&tree, &format!(r"profile\Downloads\many\f{i}.bin")))
        .collect();
    assert_eq!(
        resolve_expert_order(&tree, &ids, &full, ExpertMode::On),
        Err(OrderRejected::TooMany(MAX_ITEMS + 1))
    );
    assert!(resolve_expert_order(&tree, &ids[..MAX_ITEMS], &full, ExpertMode::On).is_ok());
    assert_eq!(
        resolve_expert_order(&tree, &[], &full, ExpertMode::On),
        Err(OrderRejected::Empty)
    );
    assert_eq!(
        resolve_expert_order(&tree, &[ids[0], ids[0]], &full, ExpertMode::On),
        Err(OrderRejected::Repeated(ids[0]))
    );
    let many = node(&tree, r"profile\Downloads\many");
    assert_eq!(
        resolve_expert_order(&tree, &[many, ids[0]], &full, ExpertMode::On),
        Err(OrderRejected::Nested(ids[0]))
    );
    assert_eq!(
        resolve_expert_order(&tree, &[0], &full, ExpertMode::On),
        Err(OrderRejected::ScanRoot(0))
    );
    let unknown = u32::try_from(tree.len()).unwrap();
    assert_eq!(
        resolve_expert_order(&tree, &[unknown], &full, ExpertMode::On),
        Err(OrderRejected::UnknownNode(unknown))
    );
}

// REQ-033: a cloud file is never an item of expert mode.
#[test]
fn a_cloud_file_is_refused() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    t.cloud_placeholder(r"profile\Downloads\cloud.docx", b"cloud")
        .unwrap();
    let tree = scan_tree(t.root());
    let id = node(&tree, r"profile\Downloads\cloud.docx");
    assert_eq!(
        resolve_expert_order(&tree, &[id], &protected(&profile), ExpertMode::On),
        Err(OrderRejected::Cloud(id))
    );
}

// REQ-030, REQ-097: a folder sent entry by entry with an excluded subfolder inside reports as
// sent only what went; the subfolder that stayed is sized from the scan, from the path the walk
// saw (`\\?\`-prefixed final path, long names) matched against the tree's.
#[test]
fn what_stayed_inside_a_folder_is_not_counted_as_sent() {
    let t = SyntheticTree::new().unwrap();
    t.file(r"profile\Downloads\mixed\a.bin", &vec![1u8; 64 * 1024])
        .unwrap();
    t.file(
        r"profile\Downloads\mixed\keep\b.bin",
        &vec![2u8; 128 * 1024],
    )
    .unwrap();
    t.file(
        r"profile\Downloads\mixed\keep\deep\c.bin",
        &vec![3u8; 32 * 1024],
    )
    .unwrap();
    let tree = scan_tree(t.root());
    let mixed = node(&tree, r"profile\Downloads\mixed");
    let keep = node(&tree, r"profile\Downloads\mixed\keep");
    let deep = node(&tree, r"profile\Downloads\mixed\keep\deep\c.bin");
    let total = tree.on_disk(mixed);
    let kept = tree.on_disk(keep);
    assert!(kept > 0 && kept < total);

    let set = protected(&t.path("profile"));
    let ctx = Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &Fixed,
    };
    // The walk names entries by the final path of their folder's handle.
    let final_keep = fs::canonicalize(t.path(r"profile\Downloads\mixed\keep")).unwrap();
    let final_c = fs::canonicalize(t.path(r"profile\Downloads\mixed\keep\deep\c.bin")).unwrap();
    assert_eq!(
        scan_bytes_at(
            (ctx.upcase, ctx.short),
            &tree,
            mixed,
            std::slice::from_ref(&final_keep)
        ),
        kept
    );
    assert_eq!(
        scan_bytes_at((ctx.upcase, ctx.short), &tree, mixed, &[final_c]),
        tree.on_disk(deep)
    );
    // Not below the item, or not in the scan: nothing.
    let outside = fs::canonicalize(t.root()).unwrap();
    assert_eq!(
        scan_bytes_at((ctx.upcase, ctx.short), &tree, mixed, &[outside]),
        0
    );
    assert_eq!(
        scan_bytes_at(
            (ctx.upcase, ctx.short),
            &tree,
            mixed,
            &[final_keep.join("new.bin")]
        ),
        0
    );

    let mut report = ManualReport {
        items: vec![ManualItemReport {
            node: mixed,
            path: tree.path(mixed),
            size_on_disk: total,
            result: ItemResult::ContentsMovedToRecycleBin {
                recycled: 1,
                kept: 1,
                failed: 0,
                sent_paths: Vec::new(),
                kept_paths: vec![final_keep],
                failed_paths: Vec::new(),
            },
            kept_bytes: 0,
            failed_bytes: 0,
        }],
        cancelled: false,
        lock_was_abandoned: false,
        log_errors: 0,
    };
    report.measure(&ctx, &tree);
    assert_eq!(report.items[0].kept_bytes, kept);
    assert_eq!(report.kept_bytes(), kept);
    assert_eq!(report.moved_to_recycle_bin_bytes(), total - kept);
}
