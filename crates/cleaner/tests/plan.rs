//! T17: stored plan, dry-run, cancellation, Recycle Bin as its own step, operations log and
//! cleanup mutex (REQ-026, REQ-027, REQ-029, REQ-034, REQ-060, REQ-078).
//! Everything lives in a `TempDir` of the synthetic tree; the real Recycle Bin is never
//! emptied (a double stands in) and the fake tool is the only executable that runs.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "fixtures/fake-tool/support.rs"]
mod support;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;

use spacewise_cleaner::command::{
    CommandError, Preview, ResolvedTool, RunExpectation, RunOutcome, ToolVerifier, Verification,
    VerificationStatus,
};
use spacewise_cleaner::decide::{Order, RejectReason, Requested};
use spacewise_cleaner::delete::{CleanOutcome, DeleteOutcome};
use spacewise_cleaner::dry_run::{CommandNotRun, ItemResult};
use spacewise_cleaner::engine::{
    CancelToken, Cleaner, ConfirmError, ConfirmRequest, DriveReading, EmptyBinError, Executor,
    ItemStart, RejectedRequest, SystemExecutor,
};
use spacewise_cleaner::lock::{CleanupLock, TryAcquire};
use spacewise_cleaner::oplog::{OpAction, OpLog, OpRecord};
use spacewise_cleaner::plan::{PlanBuilder, PlanId, PlannedAction, PlannedCommand, PlannedItem};
use spacewise_cleaner::recycle::{RecycleOutcome, Recycler};
use spacewise_cleaner::recycle_bin::{BinInfo, BinRoot, RecycleBin};
use spacewise_cleaner::revalidate::{Context, FileIdentity, SystemVolumes};
use spacewise_rules::candidates::Candidate;
use spacewise_rules::estimate::Estimate;
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::model::{Method, Risk};
use spacewise_rules::policy::{self, Actionability};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_scanner::volumes::{Volume, VolumeClass, VolumeMedia};
use spacewise_testkit::tree::SyntheticTree;
use support::{Machine, runner, s};

// --- helpers ---

fn unique_lock_name(tag: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!(
        r"Local\Spacewise-test-{tag}-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

fn candidate(rule: &str, path: &Path, size: u64, method: Method, permanent: bool) -> Candidate {
    Candidate {
        rule_id: rule.to_owned(),
        node: 1,
        path: path.to_string_lossy().into_owned(),
        risk: Risk::Safe,
        method,
        regenerates: true,
        actionability: Actionability::Executable,
        preselected: true,
        permanent_delete_allowed: permanent,
        estimate: Estimate {
            on_disk: size,
            ..Estimate::default()
        },
        // Decided again by the engine on the handle (REQ-030).
        contents_only: false,
        protected_inside: false,
        protected_entries: Vec::new(),
        excluded_entries: Vec::new(),
        recent_entries: Vec::new(),
        nested_in: None,
    }
}

const ID: FileIdentity = FileIdentity {
    volume_serial: 1,
    file_id: 1,
};

/// Every relative path and length under `root`, without following links.
fn snapshot(root: &Path) -> Vec<(String, u64)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, u64)>) {
        for e in fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let md = fs::symlink_metadata(e.path()).unwrap();
            let rel = e
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.push((rel, if md.is_dir() { 0 } else { md.len() }));
            if md.is_dir() {
                walk(&e.path(), root, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn lines_of(path: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).expect("every line is valid JSON"))
        .collect()
}

/// Double executor: records what it receives and answers with `answer` (default: recycled).
struct Fake<'c> {
    files: RefCell<Vec<(String, Requested, bool)>>,
    commands: Cell<u32>,
    token: Option<&'c CancelToken>,
    cancel_on_call: u32,
    permanent_result: bool,
}

impl<'c> Fake<'c> {
    fn new() -> Self {
        Self {
            files: RefCell::new(Vec::new()),
            commands: Cell::new(0),
            token: None,
            cancel_on_call: 0,
            permanent_result: true,
        }
    }

    fn calls(&self) -> usize {
        self.files.borrow().len() + self.commands.get() as usize
    }
}

impl Executor for Fake<'_> {
    fn clean_file(&self, item: &PlannedItem, order: &Order<'_>) -> CleanOutcome {
        self.files.borrow_mut().push((
            item.path.clone(),
            order.requested,
            order.permanent_confirmed,
        ));
        if let Some(t) = self.token
            && self.files.borrow().len() as u32 == self.cancel_on_call
        {
            t.cancel();
        }
        match order.requested {
            Requested::Recycle => CleanOutcome::Recycled(RecycleOutcome::Recycled {
                bin_path: PathBuf::from(r"C:\$RECYCLE.BIN\S-1-5-21\$R1"),
            }),
            Requested::PermanentDelete if self.permanent_result => {
                CleanOutcome::Deleted(DeleteOutcome::Deleted { entries: 3 })
            }
            Requested::PermanentDelete => {
                CleanOutcome::Rejected(RejectReason::PermanentNotConfirmed)
            }
        }
    }

    fn run_command(
        &self,
        _command: &PlannedCommand,
        _expect: &RunExpectation,
    ) -> Result<RunOutcome, CommandError> {
        self.commands.set(self.commands.get() + 1);
        Ok(RunOutcome {
            exit_code: Some(0),
            timed_out: false,
            stdout: String::new(),
            stderr: String::new(),
            truncated: false,
            sha256: Some("aa".to_owned()),
            untrusted_after: None,
            approved_by_user: false,
        })
    }
}

struct Env {
    tree: SyntheticTree,
    log: OpLog,
    lock: CleanupLock,
}

fn env() -> Env {
    static N: AtomicU32 = AtomicU32::new(0);
    let tree = SyntheticTree::new().unwrap();
    // The log lives next to the tree, outside the folders the tests compare.
    let log_root = tree.root().parent().unwrap().join(format!(
        "spacewise-oplog-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    Env {
        tree,
        log: OpLog::new(log_root.join("operations")),
        lock: CleanupLock::with_name(&unique_lock_name("c")).unwrap(),
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if let Some(parent) = self.log.dir().parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}

/// A plan with two file items and one command item built from synthetic data.
fn three_item_plan(env: &Env) -> Vec<PlannedItem> {
    env.tree.file("a/.angular/cache/x.bin", b"x").unwrap();
    env.tree.file("b/.angular/cache/y.bin", b"yy").unwrap();
    let root = env.tree.root().to_string_lossy().into_owned();
    let mut b = PlanBuilder::new();
    b.add_file(
        &candidate(
            "angular-cache",
            &env.tree.path("a/.angular/cache"),
            4096,
            Method::Delete,
            true,
        ),
        &root,
        ID,
        false,
    )
    .unwrap();
    b.add_file(
        &candidate(
            "angular-cache",
            &env.tree.path("b/.angular/cache"),
            8192,
            Method::Delete,
            false,
        ),
        &root,
        ID,
        false,
    )
    .unwrap();
    let launch = spacewise_cleaner::command::LaunchPlan {
        tool: spacewise_rules::model::ToolId::Uv,
        exe: PathBuf::from(r"C:\fake\uv.exe"),
        script: None,
        command_line: r#""C:\fake\uv.exe" cache prune"#.to_owned(),
        manual_line: r"& 'C:\fake\uv.exe' cache prune".to_owned(),
        verification: VerificationStatus::Verified,
        sha256: Some("aa".to_owned()),
        blocked: None,
    };
    b.add_command(
        &candidate(
            "uv-cache",
            &PathBuf::from(r"C:\fake\uv-cache"),
            1000,
            Method::Command,
            false,
        ),
        &launch,
    )
    .unwrap();
    b.build()
}

fn request<'a>(plan: &'a PlanId, ids: &'a [u32], permanent: &'a [u32]) -> ConfirmRequest<'a> {
    ConfirmRequest {
        plan_id: plan.as_str(),
        candidate_ids: ids,
        permanent_ids: permanent,
        permanent_confirmed: false,
        dry_run: false,
        unattended: false,
    }
}

// --- REQ-026: stored plan, only ids come back ---

#[test]
fn plan_built_and_discarded_without_confirming_leaves_the_tree_identical() {
    let e = env();
    e.tree.file("proj/.angular/cache/a.bin", b"aaaa").unwrap();
    e.tree.file("proj/.angular/cache/sub/b.bin", b"bb").unwrap();
    let before = snapshot(e.tree.root());

    let root = e.tree.root().to_string_lossy().into_owned();
    let mut b = PlanBuilder::new();
    b.add_file_probing(
        &candidate(
            "angular-cache",
            &e.tree.path("proj/.angular/cache"),
            4096,
            Method::Delete,
            true,
        ),
        &root,
    )
    .unwrap();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(b.build());
    let stored = cleaner.plans.get(&id).unwrap();
    assert_eq!(stored.items.len(), 1);
    assert!(stored.items[0].identity.is_some(), "identity saved");
    cleaner.plans.discard(&id);

    assert_eq!(snapshot(e.tree.root()), before);
    assert_eq!(fake.calls(), 0);
    assert!(!e.log.file_path(0).exists(), "nothing logged");
    assert!(cleaner.plans.get(&id).is_none());
}

#[test]
fn ids_that_are_not_in_the_stored_plan_are_rejected_and_nothing_is_touched() {
    let e = env();
    let items = three_item_plan(&e);
    let before = snapshot(e.tree.root());
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(items);

    let rejected = |req: &ConfirmRequest<'_>| match cleaner.confirm(req, &CancelToken::new()) {
        Err(ConfirmError::Rejected(r)) => r,
        other => panic!("expected Rejected, got {other:?}"),
    };
    assert_eq!(
        rejected(&request(&id, &[0, 99], &[])),
        RejectedRequest::UnknownCandidate(99)
    );
    assert_eq!(
        rejected(&request(&PlanId::from_ui("no-such-plan"), &[0], &[])),
        RejectedRequest::UnknownPlan
    );
    assert_eq!(
        rejected(&request(&id, &[], &[])),
        RejectedRequest::EmptySelection
    );
    // Permanent: not among the chosen, not offered by the seed, a command.
    assert_eq!(
        rejected(&request(&id, &[1], &[0])),
        RejectedRequest::PermanentNotSelected(0)
    );
    assert_eq!(
        rejected(&request(&id, &[1], &[1])),
        RejectedRequest::PermanentNotOffered(1)
    );
    assert_eq!(
        rejected(&request(&id, &[2], &[2])),
        RejectedRequest::PermanentNotOffered(2)
    );
    let mut unattended = request(&id, &[0], &[0]);
    unattended.unattended = true;
    assert_eq!(
        rejected(&unattended),
        RejectedRequest::PermanentInUnattended
    );

    assert_eq!(snapshot(e.tree.root()), before);
    assert_eq!(fake.calls(), 0);
    assert!(!e.log.file_path(0).exists());
    assert!(
        cleaner.plans.get(&id).is_some(),
        "a refused order keeps the plan"
    );
}

#[test]
fn a_confirmed_plan_cannot_run_twice() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    cleaner
        .confirm(&request(&id, &[0], &[]), &CancelToken::new())
        .unwrap();
    assert!(matches!(
        cleaner.confirm(&request(&id, &[0], &[]), &CancelToken::new()),
        Err(ConfirmError::Rejected(RejectedRequest::UnknownPlan))
    ));
    assert_eq!(fake.calls(), 1);
}

#[test]
fn only_the_chosen_items_run_and_permanent_needs_the_backend_confirmation() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    let report = cleaner
        .confirm(&request(&id, &[0, 1], &[0]), &CancelToken::new())
        .unwrap();
    let calls = fake.files.borrow().clone();
    assert_eq!(calls.len(), 2, "the command was not chosen");
    // Item 0 asked for permanent delete but the backend did not confirm it; item 1 recycles.
    assert_eq!(calls[0].1, Requested::PermanentDelete);
    assert!(
        !calls[0].2,
        "permanent_confirmed stays false without the native dialog"
    );
    assert_eq!(calls[1].1, Requested::Recycle);
    assert!(!calls[1].2);
    assert_eq!(report.items[0].action, PlannedAction::PermanentDelete);
    assert_eq!(fake.commands.get(), 0);
}

// --- audit 0.8.1, REQ-012: the pnpm metadata cache is a folder, not a tool command ---

#[test]
fn req012_the_pnpm_metadata_cache_plans_as_a_folder_for_the_recycle_bin() {
    let e = env();
    e.tree.file("pnpm-cache/metadata/a.json", b"{}").unwrap();
    let folder = e.tree.path("pnpm-cache");
    let permanent = policy::permanent_delete_allowed("pnpm-metadata-cache", VolumeClass::Fixed);
    let mut cache = candidate(
        "pnpm-metadata-cache",
        &folder,
        4096,
        Method::Delete,
        permanent,
    );
    cache.risk = Risk::Review;

    let mut b = PlanBuilder::new();
    b.add_file_probing(&cache, &e.tree.root().to_string_lossy())
        .unwrap();
    let items = b.build();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].method, Method::Delete);
    assert!(items[0].command.is_none(), "no tool runs for it");
    assert_eq!(items[0].path, folder.to_string_lossy());
    assert_eq!(items[0].default_action(), PlannedAction::Recycle);
    assert!(!items[0].permanent_allowed);

    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(items);
    let refused = cleaner.confirm(&request(&id, &[0], &[0]), &CancelToken::new());
    assert!(
        matches!(
            refused,
            Err(ConfirmError::Rejected(
                RejectedRequest::PermanentNotOffered(0)
            ))
        ),
        "{refused:?}"
    );
    assert_eq!(fake.calls(), 0);

    cleaner
        .confirm(&request(&id, &[0], &[]), &CancelToken::new())
        .unwrap();
    assert_eq!(fake.files.borrow()[0].1, Requested::Recycle);
    assert_eq!((fake.calls(), fake.commands.get()), (1, 0));
}

// --- REQ-027: dry-run ---

#[test]
fn dry_run_changes_nothing_launches_nothing_and_lists_the_same_as_the_real_run() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    let before = snapshot(e.tree.root());

    let mut dry = request(&id, &[0, 1, 2], &[0]);
    dry.dry_run = true;
    let dry_report = cleaner.confirm(&dry, &CancelToken::new()).unwrap();
    assert_eq!(
        snapshot(e.tree.root()),
        before,
        "tree identical after a dry-run"
    );
    assert_eq!(fake.calls(), 0, "no file operation and no command");
    assert!(dry_report.dry_run);
    assert!(
        dry_report
            .items
            .iter()
            .all(|i| i.result == ItemResult::DryRun)
    );
    // REQ-034: the dry-run is logged too, flagged as such.
    let logged = lines_of(&e.log.file_path(0));
    assert_eq!(logged.len(), 3);
    assert!(
        logged
            .iter()
            .all(|l| l["dry_run"] == true && l["result"] == "dry_run")
    );

    // The plan survives the dry-run and the real run lists exactly the same.
    let mut real = request(&id, &[0, 1, 2], &[0]);
    real.permanent_confirmed = true;
    let real_report = cleaner.confirm(&real, &CancelToken::new()).unwrap();
    assert_eq!(dry_report.listing(), real_report.listing());
    assert_eq!(fake.calls(), 3);
    let cmd = &dry_report.items[2];
    assert_eq!(
        cmd.command_line.as_deref(),
        Some(r#""C:\fake\uv.exe" cache prune"#)
    );
}

// --- REQ-029 and REQ-034 ---

#[test]
fn results_tell_moved_to_the_bin_from_freed_and_every_item_gets_one_valid_log_line() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    let mut req = request(&id, &[0, 1, 2], &[0]);
    req.permanent_confirmed = true;
    let report = cleaner.confirm(&req, &CancelToken::new()).unwrap();

    assert!(matches!(report.items[0].result, ItemResult::Freed { .. }));
    assert!(matches!(
        report.items[1].result,
        ItemResult::MovedToRecycleBin { .. }
    ));
    assert!(matches!(
        report.items[2].result,
        ItemResult::CommandRan { .. }
    ));
    assert_eq!(report.freed_bytes(), 4096);
    assert_eq!(report.moved_to_recycle_bin_bytes(), 8192);
    assert_eq!(report.log_errors, 0);

    let logged = lines_of(&e.log.file_path(0));
    assert_eq!(logged.len(), 3);
    for (line, (action, result)) in logged.iter().zip([
        ("permanent_delete", "freed"),
        ("recycle", "moved_to_recycle_bin"),
        ("command", "command_ran"),
    ]) {
        for field in ["time", "rule", "path", "size", "action", "result"] {
            assert!(line.get(field).is_some(), "{field} missing in {line}");
        }
        assert_eq!(line["action"], action);
        assert_eq!(line["result"], result);
        assert!(line["time"].as_str().unwrap().ends_with('Z'));
    }
    // The path of a recycled item is the original one, to restore it from the bin.
    assert_eq!(
        logged[1]["path"].as_str().unwrap(),
        e.tree.path("b/.angular/cache").to_string_lossy()
    );
    assert_eq!(logged[1]["size"], 8192);
    assert_eq!(logged[2]["sha256"], "aa");
    assert_eq!(logged[2]["approved_by_user"], false);
}

/// A bin per drive: `D:` is the one of the tests and `E:` is there to stay as it was.
struct BinDouble {
    serial: Cell<u64>,
    held: RefCell<BTreeMap<char, BinInfo>>,
    emptied: Cell<u32>,
    fail: bool,
    /// What cannot be deleted stays in the bin.
    in_use: Option<BinInfo>,
    /// Another disk takes the letter while the bin is read.
    swaps_on_query: Cell<bool>,
}

/// What `D:` holds, as the dialog showed it.
const SHOWN: Option<BinInfo> = Some(BinInfo {
    bytes: 5000,
    items: 7,
});

impl BinDouble {
    fn new() -> Self {
        let held = |bytes, items| BinInfo { bytes, items };
        Self {
            serial: Cell::new(77),
            held: RefCell::new(BTreeMap::from([('D', held(5000, 7)), ('E', held(900, 2))])),
            emptied: Cell::new(0),
            fail: false,
            in_use: None,
            swaps_on_query: Cell::new(false),
        }
    }
}

impl RecycleBin for BinDouble {
    fn serial(&self, _letter: char) -> Option<u64> {
        Some(self.serial.get())
    }

    fn query(&self, root: &BinRoot) -> io::Result<BinInfo> {
        if self.swaps_on_query.get() {
            self.serial.set(78);
        }
        Ok(self.held.borrow()[&root.letter()])
    }

    fn empty(&self, root: &BinRoot) -> Result<(), i32> {
        self.emptied.set(self.emptied.get() + 1);
        if self.fail {
            return Err(-2);
        }
        let left = self.in_use.unwrap_or(BinInfo { bytes: 0, items: 0 });
        self.held.borrow_mut().insert(root.letter(), left);
        Ok(())
    }
}

fn bin_root() -> BinRoot {
    let volume = Volume {
        letter: 'D',
        root: r"D:\".to_owned(),
        class: VolumeClass::Fixed,
        total_bytes: 1,
        free_bytes: 1,
        label: String::new(),
        filesystem: "NTFS".to_owned(),
        media: VolumeMedia::Unknown,
        cloud: None,
    };
    BinRoot::of(&volume, 77).unwrap()
}

#[test]
fn emptying_the_recycle_bin_is_its_own_step_with_its_own_confirmation() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let bin = BinDouble::new();
    // A cleanup does not touch the bin.
    let id = cleaner.plans.insert(three_item_plan(&e));
    cleaner
        .confirm(&request(&id, &[1], &[]), &CancelToken::new())
        .unwrap();
    assert_eq!(bin.emptied.get(), 0);
    // Without confirmation the double is not called.
    let root = bin_root();
    assert!(matches!(
        cleaner.empty_recycle_bin(&bin, &root, None),
        Err(EmptyBinError::NotConfirmed)
    ));
    assert_eq!(bin.emptied.get(), 0);
    let done = cleaner.empty_recycle_bin(&bin, &root, SHOWN).unwrap();
    assert_eq!((done.bytes, done.items), (5000, 7));
    assert_eq!(bin.emptied.get(), 1);
    assert_eq!(
        bin.held.borrow()[&'E'].items,
        2,
        "the bin of another drive is not touched"
    );
    let logged = lines_of(&e.log.file_path(0));
    let last = logged.last().unwrap();
    assert_eq!(last["action"], OpAction::EmptyRecycleBin.token());
    assert_eq!(last["result"], "emptied");
    assert_eq!(last["size"], 5000);
    assert_eq!(last["path"], r"D:\", "the log says which drive");

    // Empty already: nothing to do, and the shell is not asked (it would answer an error).
    let done = cleaner.empty_recycle_bin(&bin, &root, SHOWN).unwrap();
    assert_eq!((done.bytes, done.items, bin.emptied.get()), (0, 0, 1));

    let mut failing = BinDouble::new();
    failing.fail = true;
    assert!(matches!(
        cleaner.empty_recycle_bin(&failing, &root, SHOWN),
        Err(EmptyBinError::Failed(-2))
    ));
    let logged = lines_of(&e.log.file_path(0));
    let last = logged.last().unwrap();
    assert_eq!(
        (&last["result"], &last["size"]),
        (&"failed".into(), &0.into())
    );

    // What is still in the bin is not counted as deleted.
    let mut partial = BinDouble::new();
    partial.in_use = Some(BinInfo {
        bytes: 1000,
        items: 1,
    });
    let done = cleaner.empty_recycle_bin(&partial, &root, SHOWN).unwrap();
    assert_eq!((done.bytes, done.items), (4000, 6));
}

#[test]
fn a_bin_is_not_emptied_when_the_letter_passed_to_another_disk() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let bin = BinDouble::new();
    bin.serial.set(78);
    assert!(matches!(
        cleaner.empty_recycle_bin(&bin, &bin_root(), SHOWN),
        Err(EmptyBinError::DriveChanged)
    ));
    // It passes while the bin is being read.
    bin.serial.set(77);
    bin.swaps_on_query.set(true);
    assert!(matches!(
        cleaner.empty_recycle_bin(&bin, &bin_root(), SHOWN),
        Err(EmptyBinError::DriveChanged)
    ));
    assert_eq!(bin.emptied.get(), 0);
    assert!(!e.log.file_path(0).exists(), "nothing done, nothing logged");
}

#[test]
fn a_bin_that_grew_since_the_user_was_asked_is_not_emptied() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let bin = BinDouble::new();
    for (bytes, items) in [(5000, 6), (4999, 7)] {
        let shown = Some(BinInfo { bytes, items });
        assert!(matches!(
            cleaner.empty_recycle_bin(&bin, &bin_root(), shown),
            Err(EmptyBinError::Grew)
        ));
    }
    assert_eq!(bin.emptied.get(), 0);
    assert!(!e.log.file_path(0).exists(), "nothing done, nothing logged");
    // Less than shown is fine: something was restored meanwhile.
    let shown = Some(BinInfo {
        bytes: 6000,
        items: 8,
    });
    let done = cleaner.empty_recycle_bin(&bin, &bin_root(), shown).unwrap();
    assert_eq!((done.bytes, done.items), (5000, 7));
}

#[test]
fn a_plan_built_before_the_store_was_cleared_is_not_stored() {
    let e = env();
    let store = spacewise_cleaner::plan::PlanStore::new();
    let before = store.generation();
    store.clear();
    assert!(
        store
            .insert_if_current(before, three_item_plan(&e))
            .is_none()
    );
    assert!(store.is_empty());
    let now = store.generation();
    let id = store.insert_if_current(now, three_item_plan(&e)).unwrap();
    assert!(store.get(&id).is_some());
}

#[test]
fn an_observer_hears_each_item_before_it_starts_and_none_that_does_not() {
    let e = env();
    let token = CancelToken::new();
    let mut fake = Fake::new();
    fake.token = Some(&token);
    fake.cancel_on_call = 2;
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let mut items = three_item_plan(&e);
    let extra = items[1].clone();
    items.push(PlannedItem { id: 3, ..extra });
    items.swap(2, 3);
    items[2].id = 2;
    items[3].id = 3;
    let id = cleaner.plans.insert(items);
    let heard = RefCell::new(Vec::new());
    let observer = |start: &ItemStart<'_>| {
        // It is told before the item runs.
        let ran = fake.files.borrow().len();
        heard
            .borrow_mut()
            .push((start.done, start.total, start.item.id, ran));
    };
    cleaner
        .confirm_observed(
            &request(&id, &[0, 1, 3], &[]),
            &token,
            Some(&observer),
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(*heard.borrow(), [(0, 3, 0, 0), (1, 3, 1, 1)]);
}

/// 0.4.1: each step says what the drive won while it ran, and the observer of the next one
/// hears the finished step, so the screen can list it while the rest runs.
#[test]
fn each_item_gets_what_the_drive_won_while_it_ran_and_the_next_one_hears_it() {
    let e = env();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    // Free space read before and after each item: +40, +0, then a drive that shrank (other
    // programs wrote): never a negative figure.
    let reads = RefCell::new(vec![100_u64, 140, 140, 140, 140, 120].into_iter());
    let meter = |_: &str| {
        reads
            .borrow_mut()
            .next()
            // The bin is read with it: here it moves twice as much as the free space.
            .map(|free| DriveReading {
                free,
                bin: Some(free * 2),
            })
    };
    let previous = RefCell::new(Vec::new());
    let observer = |start: &ItemStart<'_>| {
        previous
            .borrow_mut()
            .push(start.previous.map(|p| (p.candidate_id, p.disk_freed)));
    };
    let report = cleaner
        .confirm_observed(
            &request(&id, &[0, 1, 2], &[]),
            &CancelToken::new(),
            Some(&observer),
            None,
            Some(&meter),
            None,
        )
        .unwrap();
    let won: Vec<Option<u64>> = report.items.iter().map(|i| i.disk_freed).collect();
    assert_eq!(won, [Some(40), Some(0), Some(0)]);
    let grew: Vec<Option<u64>> = report.items.iter().map(|i| i.bin_grew).collect();
    assert_eq!(grew, [Some(80), Some(0), Some(0)]);
    assert_eq!(
        *previous.borrow(),
        [None, Some((0, Some(40))), Some((1, Some(0)))]
    );
}

// --- cancellation ---

#[test]
fn cancelling_in_the_middle_finishes_the_current_item_and_the_log_shows_what_was_done() {
    let e = env();
    let token = CancelToken::new();
    let mut fake = Fake::new();
    fake.token = Some(&token);
    fake.cancel_on_call = 2;
    let cleaner = Cleaner::new(&e.lock, &e.log, &fake);
    let mut items = three_item_plan(&e);
    // Three file items so the third has not started when the second one asks to stop.
    let extra = items[1].clone();
    items.push(PlannedItem { id: 3, ..extra });
    items.swap(2, 3);
    items[2].id = 2;
    items[3].id = 3;
    let id = cleaner.plans.insert(items);
    let report = cleaner
        .confirm(&request(&id, &[0, 1, 2, 3], &[]), &token)
        .unwrap();

    assert!(report.cancelled);
    assert_eq!(
        fake.files.borrow().len(),
        2,
        "the second item finished, the rest did not start"
    );
    assert!(matches!(
        report.items[0].result,
        ItemResult::MovedToRecycleBin { .. }
    ));
    assert!(matches!(
        report.items[1].result,
        ItemResult::MovedToRecycleBin { .. }
    ));
    assert_eq!(report.items[2].result, ItemResult::NotStarted);
    assert_eq!(report.items[3].result, ItemResult::NotStarted);
    let logged = lines_of(&e.log.file_path(0));
    assert_eq!(logged.len(), 3, "two items and the cancellation note");
    assert_eq!(logged[2]["result"], "cancelled");
    assert_eq!(logged[2]["detail"], "not_started=2");
}

// --- REQ-078: mutex ---

#[test]
fn with_the_mutex_held_by_another_thread_confirm_is_busy_and_touches_nothing() {
    let e = env();
    let fake = Fake::new();
    let name = unique_lock_name("held");
    let lock = CleanupLock::with_name(&name).unwrap();
    let cleaner = Cleaner::new(&lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    let before = snapshot(e.tree.root());

    let (held_tx, held_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let holder = {
        let name = name.clone();
        thread::spawn(move || {
            let other = CleanupLock::with_name(&name).unwrap();
            let TryAcquire::Acquired(guard) = other.try_acquire().unwrap() else {
                panic!("the holder must get the mutex first");
            };
            held_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            drop(guard);
        })
    };
    held_rx.recv().unwrap();

    let mut req = request(&id, &[0, 1, 2], &[]);
    assert!(matches!(
        cleaner.confirm(&req, &CancelToken::new()),
        Err(ConfirmError::Busy)
    ));
    req.dry_run = true;
    assert!(matches!(
        cleaner.confirm(&req, &CancelToken::new()),
        Err(ConfirmError::Busy)
    ));
    assert!(matches!(
        cleaner.empty_recycle_bin(&BinDouble::new(), &bin_root(), SHOWN),
        Err(EmptyBinError::Busy)
    ));
    assert_eq!(snapshot(e.tree.root()), before);
    assert_eq!(fake.calls(), 0);
    assert!(
        !e.log.file_path(0).exists(),
        "the log is not touched either"
    );
    assert!(
        cleaner.plans.get(&id).is_some(),
        "the plan stays for a retry"
    );

    release_tx.send(()).unwrap();
    holder.join().unwrap();
    req.dry_run = false;
    assert!(cleaner.confirm(&req, &CancelToken::new()).is_ok());
}

#[test]
fn an_abandoned_mutex_is_taken_and_the_run_logs_it() {
    let e = env();
    let name = unique_lock_name("abandoned");
    let n = name.clone();
    thread::spawn(move || {
        let lock = CleanupLock::with_name(&n).unwrap();
        let TryAcquire::Acquired(guard) = lock.try_acquire().unwrap() else {
            panic!("free mutex");
        };
        // The thread dies owning the mutex: Windows marks it abandoned.
        std::mem::forget(guard);
        std::mem::forget(lock);
    })
    .join()
    .unwrap();

    let lock = CleanupLock::with_name(&name).unwrap();
    let fake = Fake::new();
    let cleaner = Cleaner::new(&lock, &e.log, &fake);
    let id = cleaner.plans.insert(three_item_plan(&e));
    let report = cleaner
        .confirm(&request(&id, &[1], &[]), &CancelToken::new())
        .unwrap();
    assert!(report.lock_was_abandoned);
    let logged = lines_of(&e.log.file_path(0));
    assert_eq!(logged[0]["result"], "mutex_abandoned");
    assert_eq!(logged.len(), 2);
    // A second run finds it clean.
    let id = cleaner.plans.insert(three_item_plan(&e));
    assert!(
        !cleaner
            .confirm(&request(&id, &[1], &[]), &CancelToken::new())
            .unwrap()
            .lock_was_abandoned
    );
}

#[test]
fn the_cleanup_mutex_name_carries_the_user_sid() {
    let name = spacewise_cleaner::lock::mutex_name("S-1-5-21-1");
    assert_eq!(name, r"Local\Spacewise-S-1-5-21-1-cleanup");
    // The real one opens for the current user.
    assert!(CleanupLock::for_current_user().is_ok());
}

// --- REQ-060: rotation ---

fn guard_record(n: usize) -> OpRecord {
    OpRecord {
        rule_id: "angular-cache".to_owned(),
        path: format!(r"C:\Users\usuario\Projects\p{n}\.angular\cache"),
        size: n as u64,
        action: OpAction::Recycle,
        result: "moved_to_recycle_bin".to_owned(),
        dry_run: false,
        detail: None,
        sha256: None,
        approved_by_user: false,
        expert: false,
    }
}

fn log_files(log: &OpLog) -> Vec<PathBuf> {
    fs::read_dir(log.dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect()
}

#[test]
fn the_log_rotates_at_the_limit_and_never_keeps_more_than_five_files() {
    let e = env();
    let log = e.log.clone().with_max_file_bytes(1024);
    let TryAcquire::Acquired(guard) = e.lock.try_acquire().unwrap() else {
        panic!("free mutex");
    };
    for n in 0..200 {
        log.append(&guard, &guard_record(n)).unwrap();
        assert!(log_files(&log).len() <= 5);
    }
    let files = log_files(&log);
    assert_eq!(files.len(), 5, "operations.jsonl plus four rotated");
    for f in &files {
        assert!(
            fs::metadata(f).unwrap().len() <= 1024 + 400,
            "a file stays near the limit"
        );
        for _ in lines_of(f) {}
    }
    assert!(!log.file_path(5).exists());
    // The newest line is in the current file.
    let current = lines_of(&log.file_path(0));
    assert_eq!(current.last().unwrap()["size"], 199);
}

#[test]
fn two_writers_that_take_turns_with_the_mutex_leave_every_line_valid() {
    let e = env();
    let name = unique_lock_name("turns");
    let log = e.log.clone().with_max_file_bytes(6 * 1024);
    let writers: Vec<_> = (0..2usize)
        .map(|w| {
            let name = name.clone();
            let log = log.clone();
            thread::spawn(move || {
                let lock = CleanupLock::with_name(&name).unwrap();
                for n in 0..60usize {
                    let guard = loop {
                        match lock.try_acquire().unwrap() {
                            TryAcquire::Acquired(g) => break g,
                            TryAcquire::Busy => thread::yield_now(),
                        }
                    };
                    log.append(&guard, &guard_record(w * 1000 + n)).unwrap();
                }
            })
        })
        .collect();
    for w in writers {
        w.join().unwrap();
    }
    let files = log_files(&log);
    assert!(files.len() <= 5);
    assert!(files.len() > 1, "the test did rotate");
    let total: usize = files.iter().map(|f| lines_of(f).len()).sum();
    assert_eq!(total, 120, "no line lost or cut");
}

// --- REQ-076 and the command path, with the real runner and the fake tool ---

/// A verifier whose hash can change between preview and launch.
struct HashVerifier {
    sha: RefCell<String>,
    approved: bool,
}

impl ToolVerifier for HashVerifier {
    fn verify(&self, _tool: &ResolvedTool) -> Verification {
        let mut v = Verification::of(VerificationStatus::Verified);
        v.sha256 = Some(self.sha.borrow().clone());
        v.approved_by_user = self.approved;
        v
    }
}

fn protected() -> ProtectedSet {
    ProtectedSet::build(
        &MapEnv::new(&[
            ("SystemRoot", r"C:\Windows"),
            ("USERPROFILE", r"C:\Users\usuario"),
            ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
        ]),
        &FixedSyncRoots::default(),
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
    )
}

fn command_plan(machine: &Machine, verifier: &HashVerifier) -> (Vec<PlannedItem>, bool) {
    support::install(&machine.bin, "uv.exe");
    let host = machine.host(&[&machine.bin]);
    let r = runner(&host, verifier);
    let Preview::Ready(launch) = r.preview("uv", &s(&["cache", "prune"])).unwrap() else {
        panic!("uv is installed");
    };
    let mut b = PlanBuilder::new();
    b.add_command(
        &candidate(
            "uv-cache",
            &machine.local_app_data(),
            10,
            Method::Command,
            false,
        ),
        &launch,
    )
    .unwrap();
    (b.build(), true)
}

#[test]
fn a_command_whose_hash_changed_since_the_preview_is_not_launched() {
    let machine = Machine::new();
    let e = env();
    let verifier = HashVerifier {
        sha: RefCell::new("aaaa".to_owned()),
        approved: false,
    };
    let (items, _) = command_plan(&machine, &verifier);
    assert_eq!(
        items[0].command.as_ref().unwrap().sha256.as_deref(),
        Some("aaaa")
    );

    let host = machine.host(&[&machine.bin]);
    let r = runner(&host, &verifier);
    // Something protected appeared in its folder after the preview: the tool does not launch
    // (REQ-001 of the 0.8.1 review).
    let folder = tempfile::tempdir().unwrap();
    let cloud = folder.path().join("cloud");
    fs::create_dir(&cloud).unwrap();
    let mut set = protected();
    set.protect(&cloud.to_string_lossy());
    let ctx = Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &SystemVolumes,
    };
    let recycler = Recycler::start().unwrap();
    let exec = SystemExecutor {
        ctx: &ctx,
        recycler: &recycler,
        runner: Some(&r),
    };
    let cleaner = Cleaner::new(&e.lock, &e.log, &exec);

    let mut held = items.clone();
    held[0].path = folder.path().to_string_lossy().into_owned();
    let id = cleaner.plans.insert(held);
    let report = cleaner
        .confirm(&request(&id, &[0], &[]), &CancelToken::new())
        .unwrap();
    assert_eq!(
        report.items[0].result.token(),
        "command_not_run:protected_inside"
    );
    fs::remove_file(e.log.file_path(0)).unwrap();

    // The tool is replaced after the preview: another hash, so it does not launch.
    let id = cleaner.plans.insert(items.clone());
    *verifier.sha.borrow_mut() = "bbbb".to_owned();
    let report = cleaner
        .confirm(&request(&id, &[0], &[]), &CancelToken::new())
        .unwrap();
    match &report.items[0].result {
        ItemResult::CommandNotRun { reason, .. } => assert_eq!(*reason, CommandNotRun::HashChanged),
        other => panic!("expected CommandNotRun, got {other:?}"),
    }
    let logged = lines_of(&e.log.file_path(0));
    assert_eq!(logged[0]["result"], "command_not_run:hash_changed");

    // With the same hash it launches, and the log carries the hash.
    *verifier.sha.borrow_mut() = "aaaa".to_owned();
    let id = cleaner.plans.insert(items);
    let report = cleaner
        .confirm(&request(&id, &[0], &[]), &CancelToken::new())
        .unwrap();
    match &report.items[0].result {
        ItemResult::CommandRan {
            exit_code, sha256, ..
        } => {
            assert_eq!(*exit_code, Some(0));
            assert_eq!(sha256.as_deref(), Some("aaaa"));
        }
        other => panic!("expected CommandRan, got {other:?}"),
    }
    assert_eq!(
        lines_of(&e.log.file_path(0)).last().unwrap()["sha256"],
        "aaaa"
    );
}

#[test]
fn a_manual_approval_never_counts_in_an_unattended_run() {
    let machine = Machine::new();
    let e = env();
    let verifier = HashVerifier {
        sha: RefCell::new("aaaa".to_owned()),
        approved: true,
    };
    let (items, _) = command_plan(&machine, &verifier);
    let host = machine.host(&[&machine.bin]);
    let r = runner(&host, &verifier);
    let set = protected();
    let ctx = Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &SystemVolumes,
    };
    let recycler = Recycler::start().unwrap();
    let exec = SystemExecutor {
        ctx: &ctx,
        recycler: &recycler,
        runner: Some(&r),
    };
    let cleaner = Cleaner::new(&e.lock, &e.log, &exec);

    let id = cleaner.plans.insert(items.clone());
    let mut req = request(&id, &[0], &[]);
    req.unattended = true;
    let report = cleaner.confirm(&req, &CancelToken::new()).unwrap();
    match &report.items[0].result {
        ItemResult::CommandNotRun { reason, .. } => {
            assert_eq!(*reason, CommandNotRun::ManualApprovalNotAllowed);
        }
        other => panic!("expected CommandNotRun, got {other:?}"),
    }
    // Attended, the same approved hash runs and the log says it was approved by the user.
    let id = cleaner.plans.insert(items);
    let report = cleaner
        .confirm(&request(&id, &[0], &[]), &CancelToken::new())
        .unwrap();
    assert!(matches!(
        report.items[0].result,
        ItemResult::CommandRan {
            approved_by_user: true,
            ..
        }
    ));
    assert_eq!(
        lines_of(&e.log.file_path(0)).last().unwrap()["approved_by_user"],
        true
    );
}

// --- the real file path end to end, permanent delete only (no Recycle Bin involved) ---

#[test]
fn permanent_delete_through_the_engine_needs_the_confirmation_and_deletes_on_the_checked_handle() {
    let e = env();
    e.tree.file("proj/.angular/cache/a.bin", b"aaaa").unwrap();
    e.tree.file("proj/.angular/cache/sub/b.bin", b"bb").unwrap();
    let root = e.tree.root().to_string_lossy().into_owned();
    let mut b = PlanBuilder::new();
    b.add_file_probing(
        &candidate(
            "angular-cache",
            &e.tree.path("proj/.angular/cache"),
            4096,
            Method::Delete,
            true,
        ),
        &root,
    )
    .unwrap();
    let set = protected();
    let ctx = Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &SystemVolumes,
    };
    let recycler = Recycler::start().unwrap();
    let exec = SystemExecutor {
        ctx: &ctx,
        recycler: &recycler,
        runner: None,
    };
    let cleaner = Cleaner::new(&e.lock, &e.log, &exec);
    let items = b.build();

    // Without the native confirmation: rejected by the decision, tree intact.
    let before = snapshot(e.tree.root());
    let id = cleaner.plans.insert(items.clone());
    let report = cleaner
        .confirm(&request(&id, &[0], &[0]), &CancelToken::new())
        .unwrap();
    assert_eq!(
        report.items[0].result,
        ItemResult::Rejected(RejectReason::PermanentNotConfirmed)
    );
    assert_eq!(snapshot(e.tree.root()), before);

    // With it: freed, and the folder is gone.
    let id = cleaner.plans.insert(items);
    let mut req = request(&id, &[0], &[0]);
    req.permanent_confirmed = true;
    let report = cleaner.confirm(&req, &CancelToken::new()).unwrap();
    assert!(
        matches!(report.items[0].result, ItemResult::Freed { entries, .. } if entries >= 4),
        "{:?}",
        report.items[0].result
    );
    assert!(!e.tree.path("proj/.angular/cache").exists());
    assert_eq!(report.freed_bytes(), 4096);
    let logged = lines_of(&e.log.file_path(0));
    assert_eq!(logged.last().unwrap()["action"], "permanent_delete");
    assert_eq!(logged.last().unwrap()["result"], "freed");
}

/// REQ-025 of 0.4: the lines written under one guard are one cleanup; another guard, another one.
#[test]
fn req025_every_line_carries_the_id_of_its_run() {
    let e = env();
    for _ in 0..2 {
        let TryAcquire::Acquired(guard) = e.lock.try_acquire().unwrap() else {
            panic!("free mutex");
        };
        for n in 0..2 {
            e.log.append(&guard, &guard_record(n)).unwrap();
        }
    }
    let ids: Vec<String> = lines_of(&e.log.file_path(0))
        .iter()
        .map(|l| l["run_id"].as_str().expect("run_id").to_owned())
        .collect();
    assert_eq!(ids.len(), 4);
    assert!(ids[0] == ids[1] && ids[2] == ids[3] && ids[1] != ids[2]);
}

/// An item past 260 characters enters the preview like any other.
#[test]
fn an_item_with_a_long_path_enters_the_plan() {
    let t = SyntheticTree::new().unwrap();
    let file = t.long_path_file(300).unwrap();
    let path = PathBuf::from(file.to_string_lossy().trim_start_matches(r"\\?\"));
    assert!(path.as_os_str().len() > 260);
    let mut b = PlanBuilder::new();
    let id = b.add_file_probing(
        &candidate("user-temp", &path, 10, Method::Recycle, true),
        &t.root().to_string_lossy(),
    );
    assert_eq!(id, Ok(0));
    let items = b.build();
    assert!(!items[0].is_link);
    assert!(items[0].identity.is_some());
}
