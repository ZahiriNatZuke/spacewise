//! T18 verification: `plan`, `clean` and scheduled runs on a `TempDir` tree with doubles for the
//! executor (the "Papelera doble": nothing is ever moved, deleted or emptied), the notifier and
//! the Task Scheduler. Real drives, the real Recycle Bin and the real Task Scheduler are never
//! touched. Profile paths are always `usuario`.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;

use spacewise_cleaner::child_env::HostEnv;
use spacewise_cleaner::command::{
    CommandError, ResolvedTool, Resolver, RunConfig, RunExpectation, RunOutcome, Runner,
    ToolVerifier, Verification, VerificationStatus,
};
use spacewise_cleaner::decide::{Order, RejectReason};
use spacewise_cleaner::delete::CleanOutcome;
use spacewise_cleaner::engine::{
    CancelToken, Cleaner, ConfirmError, ConfirmRequest, Executor, RejectedRequest, SystemExecutor,
};
use spacewise_cleaner::env::CleanEnv;
use spacewise_cleaner::lock::{CleanupLock, TryAcquire};
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::plan::{PlannedCommand, PlannedItem};
use spacewise_cleaner::recycle::{ContentsReport, RecycleOutcome, Recycler};
use spacewise_cleaner::revalidate::{Context, SystemVolumes};
use spacewise_cleaner::scheduled_store::{
    ApprovedItem, ApprovedSet, Outcome, ScheduledStore, ScheduledTask, TaskMode, TaskResult,
};
use spacewise_cleaner::unattended::History;
use spacewise_rules::detect::RealProbe;
use spacewise_rules::estimate::SystemLinks;
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_testkit::tree::SyntheticTree;

use crate::clean::{CleanFail, run_plan};
use crate::notify::RecordingNotifier;
use crate::plan::{
    Built, LoadError, PlanArgs, RuleEnv, build_items, is_plan_id, load_plan, plans_dir, scan_target,
};
use crate::scheduled::{busy_reason, record_setup_failure, run_task};
use crate::services::Services;

// --- doubles ---------------------------------------------------------------------------------

/// Records every call and never touches the disk. A path that contains one of `refuse` is
/// answered as the protected list would answer it.
#[derive(Default)]
struct FakeExecutor {
    cleaned: RefCell<Vec<String>>,
    commands: RefCell<Vec<String>>,
    refuse: Vec<String>,
    /// Entries of a folder that go when another one, in use, stays.
    only: Vec<PathBuf>,
    /// Exit code and «timed out» of a command; `None`: it ends well.
    command_end: Option<(Option<u32>, bool)>,
    /// Results folder to look into while an item is being cleaned.
    watch: Option<PathBuf>,
    /// What that folder held then: file name and text.
    during: RefCell<Vec<(String, String)>>,
}

impl Executor for FakeExecutor {
    fn clean_file(&self, item: &PlannedItem, _order: &Order<'_>) -> CleanOutcome {
        self.cleaned.borrow_mut().push(item.path.clone());
        if let Some(dir) = &self.watch {
            *self.during.borrow_mut() = result_files(dir);
        }
        if self.refuse.iter().any(|r| item.path.contains(r.as_str())) {
            return CleanOutcome::Rejected(RejectReason::Protected);
        }
        if !self.only.is_empty() {
            return CleanOutcome::Recycled(RecycleOutcome::Contents(ContentsReport {
                recycled: vec![
                    PathBuf::from(r"C:\$Recycle.Bin\S-1-5-21-test\$R0001");
                    self.only.len()
                ],
                sent_paths: self.only.clone(),
                not_recycled: 1,
                first_error: Some(32),
                ..ContentsReport::default()
            }));
        }
        CleanOutcome::Recycled(RecycleOutcome::Recycled {
            bin_path: PathBuf::from(r"C:\$Recycle.Bin\S-1-5-21-test\$R0001"),
        })
    }

    fn run_command(
        &self,
        command: &PlannedCommand,
        _expect: &RunExpectation,
    ) -> Result<RunOutcome, CommandError> {
        self.commands
            .borrow_mut()
            .push(command.command_line.clone());
        let (exit_code, timed_out) = self.command_end.unwrap_or((Some(0), false));
        Ok(RunOutcome {
            exit_code,
            timed_out,
            stdout: String::new(),
            stderr: String::new(),
            truncated: false,
            sha256: command.sha256.clone(),
            untrusted_after: None,
            approved_by_user: false,
        })
    }
}

struct Fixed(VerificationStatus);

impl ToolVerifier for Fixed {
    fn verify(&self, _tool: &ResolvedTool) -> Verification {
        Verification::of(self.0.clone())
    }
}

const KB: usize = 1024;

/// A synthetic profile under a `TempDir`, a separate data folder, and the doubles.
struct Fx {
    tree: SyntheticTree,
    _data_dir: tempfile::TempDir,
    data: CleanEnv,
    rules: RuleEnv,
    lock: CleanupLock,
    lock_name: String,
    log: OpLog,
    exec: FakeExecutor,
    notifier: RecordingNotifier,
}

fn unique_lock_name() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!(
        r"Local\Spacewise-test-cli-{}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

impl Fx {
    fn new() -> Self {
        Self::with_executor(FakeExecutor::default())
    }

    fn with_executor(exec: FakeExecutor) -> Self {
        let tree = SyntheticTree::new().unwrap();
        let data_dir = tempfile::tempdir().unwrap();
        let data = CleanEnv::new(data_dir.path().join("Spacewise"));
        let root = tree.root().to_string_lossy().into_owned();
        let user = format!(r"{root}\usuario");
        let local = format!(r"{user}\AppData\Local");
        let vars: Vec<(String, String)> = [
            ("USERPROFILE", user.clone()),
            ("APPDATA", format!(r"{user}\AppData\Roaming")),
            ("LOCALAPPDATA", local.clone()),
            ("TEMP", format!(r"{local}\Temp")),
            ("SystemRoot", r"C:\Windows".to_owned()),
            ("SystemDrive", "C:".to_owned()),
            ("ProgramData", r"C:\ProgramData".to_owned()),
            ("ProgramFiles", r"C:\Program Files".to_owned()),
            ("ProgramFiles(x86)", r"C:\Program Files (x86)".to_owned()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let map = MapEnv::new(&pairs);
        let protected = ProtectedSet::build_basic(&map, &FixedSyncRoots::default());
        let rules = RuleEnv {
            env: Box::new(map),
            protected,
            probe: Box::new(RealProbe),
            upcase: || Box::new(UnicodeUpCase),
            short_names: || Box::new(NoShortNames),
            links: Box::new(SystemLinks),
            exclusions: spacewise_rules::exclusions::ExclusionSet::empty(),
            markers: spacewise_rules::resolve::MarkerSettings::new(),
        };
        let lock_name = unique_lock_name();
        Self {
            log: OpLog::new(data.operations_dir()),
            lock: CleanupLock::with_name(&lock_name).unwrap(),
            lock_name,
            tree,
            _data_dir: data_dir,
            data,
            rules,
            exec,
            notifier: RecordingNotifier::default(),
        }
    }

    fn local(&self) -> String {
        r"usuario\AppData\Local".to_owned()
    }

    /// A file of `bytes` under the profile's `AppData\Local`.
    fn local_file(&self, rel: &str, bytes: usize) -> PathBuf {
        self.tree
            .file(&format!(r"{}\{rel}", self.local()), &vec![7u8; bytes])
            .unwrap()
    }

    fn target(&self) -> String {
        self.tree.root().to_string_lossy().into_owned()
    }

    fn services<'a>(&'a self, runner: Option<&'a Runner<'a>>) -> Services<'a> {
        Services {
            data: &self.data,
            lock: &self.lock,
            log: &self.log,
            executor: &self.exec,
            runner,
            rules: &self.rules,
            notifier: &self.notifier,
            language: spacewise_cleaner::language::Language::Es,
        }
    }

    fn store(&self) -> ScheduledStore {
        ScheduledStore::new(&self.data)
    }

    fn write_tasks(&self, tasks: &[ScheduledTask]) {
        self.store().save_tasks(tasks).unwrap();
    }

    fn task(&self, id: &str, mode: TaskMode, rules: &[&str]) -> ScheduledTask {
        let mut t = ScheduledTask::new(id, rules);
        t.mode = mode;
        t.target = self.target();
        t
    }

    /// What the app does when the user saves a «clean» task: the preview of the task's rules
    /// over the tree as it is now becomes its approved set (stored next to `tasks.json`).
    fn approve(&self, task: &mut ScheduledTask, runner: Option<&Runner<'_>>) {
        let scanned = scan_target(&task.target).unwrap();
        let only = task.rules.iter().cloned().collect();
        let built = build_items(&scanned, &self.rules, runner, Some(&only)).unwrap();
        let set = ApprovedSet {
            task_id: task.id.clone(),
            approval_id: format!("{:x}", 0x5eed_u32 + u32::try_from(task.id.len()).unwrap()),
            items: built
                .items
                .iter()
                .map(|i| ApprovedItem {
                    rule_id: i.rule_id.clone(),
                    path: i.path.clone(),
                    bytes: i.size_on_disk,
                })
                .collect(),
        };
        task.approval = Some(set.approval());
        self.store().save_approved(task, &set).unwrap();
    }

    /// A «clean» task approved for the tree as it is now.
    fn approved_task(&self, id: &str, rules: &[&str]) -> ScheduledTask {
        let mut t = self.task(id, TaskMode::Clean, rules);
        self.approve(&mut t, None);
        t
    }

    fn oplog_lines(&self) -> Vec<serde_json::Value> {
        match fs::read_to_string(self.log.file_path(0)) {
            Ok(text) => text
                .lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    fn history_path(&self) -> PathBuf {
        self.store().history_path()
    }
}

/// Name and text of every file of a results folder.
fn result_files(dir: &Path) -> Vec<(String, String)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.map(|e| {
        let e = e.unwrap();
        (
            e.file_name().to_string_lossy().into_owned(),
            fs::read_to_string(e.path()).unwrap(),
        )
    })
    .collect()
}

fn exists(p: &Path) -> bool {
    p.exists()
}

// --- plan and clean ----------------------------------------------------------------------------

/// REQ-066: `plan` saves the executable `seguro` candidates; `clean <plan_id>` runs them with one
/// log line per item and leaves the tree and the mutex as they were.
#[test]
fn plan_then_clean_runs_the_saved_plan_with_one_log_line_per_item() {
    let fx = Fx::new();
    let dumps = fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    fx.local_file(r"D3DSCache\b.bin", 20 * KB);
    // A folder no rule knows: never part of a plan.
    let other = fx.local_file(r"Unrelated\c.bin", 10 * KB);

    let out = crate::plan::run(
        &PlanArgs {
            target: fx.target(),
        },
        &fx.rules,
        None,
        fx.data.data_root(),
    )
    .unwrap();
    assert!(is_plan_id(&out.plan_id));
    let rules: Vec<&str> = out.items.iter().map(|i| i.rule_id.as_str()).collect();
    assert_eq!(rules, ["crashdumps", "d3d-shader-cache"]);
    assert!(out.items.iter().all(|i| i.action == "recycle"));
    assert!(out.total_freeable_bytes >= 60 * 1024);
    assert!(exists(
        &plans_dir(fx.data.data_root()).join(format!("{}.json", out.plan_id))
    ));
    // `plan` itself changes nothing.
    assert!(exists(&dumps) && exists(&other));
    assert!(fx.exec.cleaned.borrow().is_empty());

    let done = run_plan(&out.plan_id, false, &fx.services(None)).unwrap();
    assert_eq!(done.items.len(), 2);
    assert!(
        done.items
            .iter()
            .all(|i| i.result == "moved_to_recycle_bin")
    );
    assert!(done.moved_to_recycle_bin_bytes >= 60 * 1024);
    assert_eq!(fx.exec.cleaned.borrow().len(), 2);
    let lines = fx.oplog_lines();
    assert_eq!(lines.len(), 2, "one log line per item");
    for line in &lines {
        assert_eq!(line["action"], "recycle");
        assert_eq!(line["result"], "moved_to_recycle_bin");
        assert!(line["path"].as_str().unwrap().contains("AppData"));
    }
    // The plan was consumed; the mutex is free again.
    assert!(!exists(
        &plans_dir(fx.data.data_root()).join(format!("{}.json", out.plan_id))
    ));
    assert!(matches!(
        fx.lock.try_acquire().unwrap(),
        TryAcquire::Acquired(_)
    ));
}

/// REQ-027 through the CLI: a dry run changes and logs nothing as done, and keeps the plan.
#[test]
fn clean_dry_run_touches_nothing_and_keeps_the_plan() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    let out = crate::plan::run(
        &PlanArgs {
            target: fx.target(),
        },
        &fx.rules,
        None,
        fx.data.data_root(),
    )
    .unwrap();
    let dry = run_plan(&out.plan_id, true, &fx.services(None)).unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.items[0].result, "dry_run");
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert!(exists(
        &plans_dir(fx.data.data_root()).join(format!("{}.json", out.plan_id))
    ));
}

/// REQ-066: `clean` takes only a plan id. Paths, patterns and flags are usage errors and nothing
/// is built, scanned or touched.
#[test]
fn clean_with_a_path_is_a_usage_error_and_touches_nothing() {
    let fx = Fx::new();
    let victim = fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    for arg in [
        r"C:\algo",
        victim.to_str().unwrap(),
        r"..\..\x",
        "*",
        "",
        "ABCDEF0123456789ABCDEF0123456789",
        "0123456789abcdef0123456789abcde",
    ] {
        match run_plan(arg, false, &fx.services(None)) {
            Err(CleanFail::Usage(_)) => {}
            other => panic!("`{arg}` should be a usage error, got {other:?}"),
        }
    }
    assert!(exists(&victim));
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert!(fx.oplog_lines().is_empty());
}

/// REQ-066: an unknown (well-formed) id is an error, not a silent success.
#[test]
fn an_unknown_plan_id_is_an_error() {
    let fx = Fx::new();
    let r = run_plan(&"a".repeat(32), false, &fx.services(None));
    assert!(matches!(r, Err(CleanFail::Other(_))), "{r:?}");
}

/// REQ-066 / REQ-062: a saved plan is untrusted. Unknown rules, `revisar` rules and unknown
/// fields (an injected `argv`) do not get into the engine.
#[test]
fn a_tampered_plan_file_is_dropped_item_by_item_or_rejected() {
    let fx = Fx::new();
    let dir = plans_dir(fx.data.data_root());
    fs::create_dir_all(&dir).unwrap();
    let id = "b".repeat(32);
    let dumps = format!(r"{}\{}\CrashDumps", fx.target(), fx.local());
    let root = spacewise_rules::normalize::normalize_basic(&dumps)
        .unwrap()
        .to_string();
    let item = |rule: &str| {
        serde_json::json!({
            "rule_id": rule, "path": dumps, "rule_root": root, "size_on_disk": 1,
            "volume_serial": 1, "file_id": "10", "is_link": false, "command_sha256": null
        })
    };
    let plan = serde_json::json!({
        "version": 1, "target": "C:",
        "items": [item("no-such-rule"), item("pnpm-store-prune"), item("crashdumps")]
    });
    fs::write(dir.join(format!("{id}.json")), plan.to_string()).unwrap();
    let Built {
        items, warnings, ..
    } = load_plan(fx.data.data_root(), &id, None, &fx.rules).unwrap();
    assert_eq!(items.len(), 1, "{warnings:?}");
    assert_eq!(items[0].rule_id, "crashdumps");
    assert!(!items[0].permanent_allowed);
    assert_eq!(warnings.len(), 2);

    let injected = serde_json::json!({
        "version": 1, "target": "C:",
        "items": [{"rule_id": "crashdumps", "path": "C:\\x", "rule_root": "C:\\x", "size_on_disk": 1,
            "volume_serial": 1, "file_id": "1", "is_link": false, "command_sha256": null,
            "argv": ["--evil"]}]
    });
    let id2 = "c".repeat(32);
    fs::write(dir.join(format!("{id2}.json")), injected.to_string()).unwrap();
    assert!(matches!(
        load_plan(fx.data.data_root(), &id2, None, &fx.rules),
        Err(LoadError::Bad(_))
    ));
    assert!(matches!(
        load_plan(fx.data.data_root(), r"..\..\evil", None, &fx.rules),
        Err(LoadError::NotAnId)
    ));
}

/// REQ-028 / REQ-030 (H9): the root of an item comes from the rules, not from the file. A plan
/// whose root is the parent of the real one, or whose path is outside the rule, drops the item.
#[test]
fn a_stored_root_that_is_not_the_rule_root_drops_the_item() {
    let fx = Fx::new();
    let dir = plans_dir(fx.data.data_root());
    fs::create_dir_all(&dir).unwrap();
    let local = format!(r"{}\{}", fx.target(), fx.local());
    let dumps = format!(r"{local}\CrashDumps");
    let root = spacewise_rules::normalize::normalize_basic(&dumps)
        .unwrap()
        .to_string();
    let item = |path: &str, root: &str| {
        serde_json::json!({
            "rule_id": "crashdumps", "path": path, "rule_root": root, "size_on_disk": 1,
            "volume_serial": 1, "file_id": "10", "is_link": false, "command_sha256": null
        })
    };
    let id = "d".repeat(32);
    let plan = serde_json::json!({
        "version": 1, "target": "C:",
        "items": [
            item(&dumps, &local),
            item(&format!(r"{local}\Elsewhere"), &root),
            item(&dumps, &root),
        ]
    });
    fs::write(dir.join(format!("{id}.json")), plan.to_string()).unwrap();
    let Built {
        items, warnings, ..
    } = load_plan(fx.data.data_root(), &id, None, &fx.rules).unwrap();
    assert_eq!(items.len(), 1, "{warnings:?}");
    assert!(items[0].path.ends_with("CrashDumps"));
    assert_eq!(items[0].rule_root, root);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
}

/// REQ-068: a permanent-delete order from an unattended run is refused by the engine and
/// nothing runs.
#[test]
fn permanent_delete_is_rejected_in_an_unattended_run() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    let scanned = scan_target(&fx.target()).unwrap();
    let built = build_items(&scanned, &fx.rules, None, None).unwrap();
    assert!(
        built.items[0].permanent_allowed,
        "the seed offers it for this rule"
    );
    let cleaner = Cleaner::new(&fx.lock, &fx.log, &fx.exec);
    let id = cleaner.plans.insert(built.items);
    let err = cleaner
        .confirm(
            &ConfirmRequest {
                plan_id: id.as_str(),
                candidate_ids: &[0],
                permanent_ids: &[0],
                permanent_confirmed: true,
                dry_run: false,
                unattended: true,
            },
            &CancelToken::new(),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        ConfirmError::Rejected(RejectedRequest::PermanentInUnattended)
    ));
    assert!(fx.exec.cleaned.borrow().is_empty());
}

// --- scheduled runs ------------------------------------------------------------------------------

/// REQ-068 / REQ-069: a task without a mode only scans and warns. The tree is intact, nothing
/// reaches the executor, the result file exists and the notifier got the summary.
#[test]
fn a_task_without_mode_only_scans_and_warns() {
    let fx = Fx::new();
    let dumps = fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    fs::create_dir_all(fx.store().dir()).unwrap();
    fs::write(
        fx.store().tasks_path(),
        r#"{"tasks":[{"id":"nightly","rules":["crashdumps"]}]}"#,
    )
    .unwrap();
    // Point the task at the synthetic tree through the stored definition.
    let mut t = fx.store().load_task("nightly").unwrap();
    t.target = fx.target();
    fx.write_tasks(&[t]);

    let r = run_task("nightly", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Scanned);
    assert_eq!(r.mode, TaskMode::ScanOnly);
    assert!(r.found_bytes >= 40 * 1024);
    assert!(exists(&dumps));
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert!(!exists(&fx.history_path()), "a scan changes no history");
    let saved = fx.store().latest_result("nightly").unwrap().unwrap();
    assert_eq!(saved, r);
    assert!(saved.log_ref.is_some());
    let got = fx.notifier.received.borrow();
    assert_eq!(got.len(), 1);
    assert!(got[0].1.contains("solo escaneo"), "{}", got[0].1);
}

/// REQ-068 / REQ-071: the UI only requires rules in clean mode, so a scan-only task saved with an
/// empty rule list means every safe rule. It must report the same bytes as the plan, not 0 B.
#[test]
fn a_scan_only_task_with_no_rules_scans_every_safe_rule() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    fs::create_dir_all(fx.store().dir()).unwrap();
    fs::write(
        fx.store().tasks_path(),
        r#"{"tasks":[{"id":"nightly","mode":"scan_only","rules":[]}]}"#,
    )
    .unwrap();
    let mut t = fx.store().load_task("nightly").unwrap();
    t.target = fx.target();
    fx.write_tasks(&[t]);
    let scanned = scan_target(&fx.target()).unwrap();
    let planned: u64 = build_items(&scanned, &fx.rules, None, None)
        .unwrap()
        .items
        .iter()
        .map(|i| i.size_on_disk)
        .sum();
    assert!(planned >= 40 * 1024);

    let r = run_task("nightly", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Scanned);
    assert_eq!(r.found_bytes, planned);
}

/// REQ-068: a `revisar` rule in the definition is refused: nothing runs, the result says why.
#[test]
fn a_task_with_a_review_rule_is_refused_and_nothing_runs() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    fs::create_dir_all(fx.store().dir()).unwrap();
    fs::write(
        fx.store().tasks_path(),
        r#"{"tasks":[{"id":"bad","mode":"clean","rules":["crashdumps","pnpm-store-prune"]}]}"#,
    )
    .unwrap();
    let r = run_task("bad", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Invalid);
    assert!(r.reason.as_deref().unwrap().contains("not `seguro`"));
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert_eq!(fx.notifier.received.borrow().len(), 1);
    assert_eq!(
        fx.store().latest_result("bad").unwrap().unwrap().outcome,
        Outcome::Invalid
    );
}

/// A folder with a file in use goes in part: the task and a saved plan count what went, not
/// zero and not the whole folder.
#[test]
fn a_folder_cleaned_in_part_counts_what_went() {
    let mut fx = Fx::new();
    let gone = fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    fx.local_file(r"CrashDumps\busy.dmp", 20 * KB);
    fx.exec.only = vec![gone];
    fx.write_tasks(&[fx.approved_task("daily", &["crashdumps"])]);

    let r = run_task("daily", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Cleaned, "{r:?}");
    let sent = r.moved_to_recycle_bin_bytes;
    assert!((40 * 1024..60 * 1024).contains(&sent), "{sent}");
    let history = fs::read_to_string(fx.history_path()).unwrap();
    assert!(history.contains(&sent.to_string()), "{history}");

    let out = crate::plan::run(
        &PlanArgs {
            target: fx.target(),
        },
        &fx.rules,
        None,
        fx.data.data_root(),
    )
    .unwrap();
    let done = run_plan(&out.plan_id, false, &fx.services(None)).unwrap();
    assert_eq!(done.moved_to_recycle_bin_bytes, sent);
}

/// REQ-068 / REQ-069: a clean run moves the chosen rules, logs each item, writes `history.json`
/// and the result, and notifies. Rules the task does not list are left alone.
#[test]
fn a_clean_task_runs_only_its_rules_and_records_history_result_and_toast() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    fx.local_file(r"D3DSCache\b.bin", 20 * KB);
    fx.write_tasks(&[fx.approved_task("daily", &["crashdumps"])]);

    let r = run_task("daily", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Cleaned, "{r:?}");
    assert_eq!(r.items_done, 1);
    assert!(r.moved_to_recycle_bin_bytes >= 40 * 1024);
    assert_eq!(fx.exec.cleaned.borrow().len(), 1);
    assert!(fx.exec.cleaned.borrow()[0].contains("CrashDumps"));
    let lines = fx.oplog_lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["rule"], "crashdumps");
    let (history, warn) = {
        let guard = match fx.lock.try_acquire().unwrap() {
            TryAcquire::Acquired(g) => g,
            TryAcquire::Busy => panic!("mutex must be free after the run"),
        };
        History::load(&fx.history_path(), &guard)
    };
    assert!(warn.is_none());
    assert_eq!(history.rules["crashdumps"].len(), 1);
    assert!(!history.rules.contains_key("d3d-shader-cache"));
    let body = &fx.notifier.received.borrow()[0].1;
    assert!(body.contains("Papelera"), "{body}");
}

/// REQ-068: with a history of small runs, a rule that now moves much more is braked with a
/// warning while another rule is cleaned (sizes scaled down: the thresholds are settings).
#[test]
fn the_brake_skips_the_rule_that_grew_and_cleans_the_other() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 200 * KB);
    fx.local_file(r"D3DSCache\b.bin", 20 * KB);
    let mut task = fx.approved_task("brake", &["crashdumps", "d3d-shader-cache"]);
    task.brake.min_bytes = 50 * 1024;
    fx.write_tasks(&[task]);
    let mut h = History::default();
    for _ in 0..5 {
        h.record("crashdumps", 10 * 1024);
        h.record("d3d-shader-cache", 20 * 1024);
    }
    fs::write(fx.history_path(), serde_json::to_vec(&h).unwrap()).unwrap();

    let r = run_task("brake", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Cleaned, "{r:?}");
    assert_eq!(r.braked.len(), 1);
    assert_eq!(r.braked[0].rule_id, "crashdumps");
    assert_eq!(r.braked[0].reference_bytes, 10 * 1024);
    assert!(r.warnings.iter().any(|w| w.contains("frenada")));
    assert_eq!(fx.exec.cleaned.borrow().len(), 1);
    assert!(fx.exec.cleaned.borrow()[0].contains("D3DSCache"));
    // The braked rule is in the log as a note.
    assert!(
        fx.oplog_lines()
            .iter()
            .any(|l| l["rule"] == "crashdumps" && l["result"] == "unattended_skip")
    );
    let body = &fx.notifier.received.borrow()[0].1;
    assert!(body.contains("frenada"), "{body}");
}

/// REQ-068: over 3x the median but under the absolute minimum: it is cleaned.
#[test]
fn over_three_times_the_median_but_under_the_minimum_is_cleaned() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 200 * KB);
    fx.write_tasks(&[fx.approved_task("t", &["crashdumps"])]);
    let mut h = History::default();
    h.record("crashdumps", 10 * 1024);
    fs::write(fx.history_path(), serde_json::to_vec(&h).unwrap()).unwrap();
    let r = run_task("t", &fx.services(None));
    assert!(r.braked.is_empty());
    assert_eq!(r.items_done, 1);
}

/// REQ-068: the first run compares with the preview saved at creation; a disabled brake skips
/// nothing by size.
#[test]
fn the_first_run_uses_the_preview_and_a_disabled_brake_skips_nothing() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 200 * KB);
    let mut t = fx.approved_task("first", &["crashdumps"]);
    t.brake.min_bytes = 0;
    t.preview_bytes.insert("crashdumps".to_owned(), 10 * 1024);
    fx.write_tasks(&[t.clone()]);
    let r = run_task("first", &fx.services(None));
    assert_eq!(r.braked.len(), 1);
    assert_eq!(r.braked[0].reference_bytes, 10 * 1024);
    assert!(fx.exec.cleaned.borrow().is_empty());

    t.brake.enabled = false;
    fx.write_tasks(&[t]);
    let r = run_task("first", &fx.services(None));
    assert!(r.braked.is_empty());
    assert_eq!(r.items_done, 1);
}

/// REQ-068: a path the protected list refuses is skipped, logged, and the run goes on.
#[test]
fn a_protected_item_is_skipped_and_logged() {
    let fx = Fx::with_executor(FakeExecutor {
        refuse: vec!["CrashDumps".to_owned()],
        ..FakeExecutor::default()
    });
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    fx.local_file(r"D3DSCache\b.bin", 8 * KB);
    fx.write_tasks(&[fx.approved_task("p", &["crashdumps", "d3d-shader-cache"])]);
    let r = run_task("p", &fx.services(None));
    assert_eq!(r.items_total, 2);
    assert_eq!(r.items_done, 1);
    assert_eq!(r.items_skipped, 1);
    let lines = fx.oplog_lines();
    assert!(
        lines
            .iter()
            .any(|l| l["rule"] == "crashdumps" && l["result"] == "rejected")
    );
    assert_eq!(lines.len(), 2);
}

/// REQ-078: with the cleanup mutex held by another thread, the run is skipped with the reason,
/// saved and notified, and touches neither the tree, the log nor `history.json`.
#[test]
fn a_busy_mutex_skips_the_run_without_touching_anything() {
    let fx = Fx::new();
    let dumps = fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    fx.write_tasks(&[fx.approved_task("busy", &["crashdumps"])]);
    fs::write(fx.history_path(), b"{\"rules\":{}}").unwrap();
    let history_before = fs::read(fx.history_path()).unwrap();

    let (held_tx, held_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let name = fx.lock_name.clone();
    let holder = thread::spawn(move || {
        let other = CleanupLock::with_name(&name).unwrap();
        let TryAcquire::Acquired(guard) = other.try_acquire().unwrap() else {
            panic!("the holder must get the mutex");
        };
        held_tx.send(()).unwrap();
        release_rx.recv().unwrap();
        drop(guard);
    });
    held_rx.recv().unwrap();

    let r = run_task("busy", &fx.services(None));
    release_tx.send(()).unwrap();
    holder.join().unwrap();

    assert_eq!(r.outcome, Outcome::Skipped);
    assert_eq!(
        r.reason.as_deref(),
        Some(busy_reason(spacewise_cleaner::language::Language::Es).as_str())
    );
    assert!(exists(&dumps));
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert!(fx.oplog_lines().is_empty());
    assert_eq!(fs::read(fx.history_path()).unwrap(), history_before);
    let saved = fx.store().latest_result("busy").unwrap().unwrap();
    assert_eq!(saved.outcome, Outcome::Skipped);
    assert_eq!(fx.notifier.received.borrow().len(), 1);
    assert!(
        fx.notifier.received.borrow()[0]
            .1
            .contains("otra limpieza en curso")
    );
}

// --- scope and approval of scheduled cleanups (PC test 2026-12-12) ------------------------------

/// An Angular project with `cache_bytes` in `.angular\cache`, under `folder` (relative to the
/// tree root). Returns the cache file.
fn angular_project(fx: &Fx, folder: &str, cache_bytes: usize) -> PathBuf {
    fx.tree
        .file(&format!(r"{folder}\angular.json"), b"{}")
        .unwrap();
    fx.tree
        .file(
            &format!(r"{folder}\.angular\cache\build.bin"),
            &vec![7u8; cache_bytes],
        )
        .unwrap()
}

fn chosen_projects(fx: &Fx, rel: &str) -> spacewise_rules::resolve::MarkerSettings {
    let folder = fx.tree.root().join(rel).to_string_lossy().into_owned();
    spacewise_rules::resolve::MarkerSettings::from_names([("Projects", folder.as_str())])
}

/// The bug: Settings point `{Projects}` at `Elegida`, but the scheduled run resolved it to the
/// detected `Projects` folder and planned the caches of the user's real projects. With the
/// markers of the settings, the scheduled run plans and cleans only the chosen folder.
#[test]
fn a_scheduled_run_uses_the_projects_folder_chosen_in_settings() {
    let mut fx = Fx::new();
    let chosen = angular_project(&fx, r"usuario\Elegida\app", 6 * KB);
    let real = angular_project(&fx, r"usuario\Projects\real", 60 * KB);

    // Without the settings the detected `Projects` folder wins: that is what the old CLI did.
    let scanned = scan_target(&fx.target()).unwrap();
    let only = ["angular-cache".to_owned()].into_iter().collect();
    let detected = build_items(&scanned, &fx.rules, None, Some(&only)).unwrap();
    assert!(
        detected.items.iter().all(|i| i.path.contains("Projects")),
        "{:?}",
        detected.items
    );
    assert_eq!(detected.items.len(), 1);

    fx.rules.markers = chosen_projects(&fx, r"usuario\Elegida");
    let planned = build_items(&scanned, &fx.rules, None, Some(&only)).unwrap();
    assert_eq!(planned.items.len(), 1, "{:?}", planned.items);
    assert!(planned.items[0].path.contains("Elegida"));

    fx.write_tasks(&[fx.approved_task("scope", &["angular-cache"])]);
    let r = run_task("scope", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Cleaned, "{r:?}");
    assert_eq!(r.items_done, 1);
    let cleaned = fx.exec.cleaned.borrow();
    assert_eq!(cleaned.len(), 1);
    assert!(cleaned[0].contains("Elegida"), "{cleaned:?}");
    assert!(
        exists(&chosen) && exists(&real),
        "the executor double moves nothing"
    );
}

/// Defence in depth: even if the run's scope diverged again (here the markers are dropped after
/// approving, so `{Projects}` falls back to the detected folder), nothing outside the approved
/// set is cleaned: it is reported per rule and logged, and the approved item still runs.
#[test]
fn a_scheduled_run_never_cleans_what_was_not_approved() {
    let mut fx = Fx::new();
    angular_project(&fx, r"usuario\Elegida\app", 6 * KB);
    angular_project(&fx, r"usuario\Elegida\otro", 4 * KB);
    angular_project(&fx, r"usuario\Projects\real", 60 * KB);
    fx.rules.markers = chosen_projects(&fx, r"usuario\Elegida");
    let mut task = fx.task("approved", TaskMode::Clean, &["angular-cache"]);
    fx.approve(&mut task, None);
    fx.write_tasks(&[task]);
    // A new project in the chosen folder after the approval: not seen, not cleaned.
    angular_project(&fx, r"usuario\Elegida\nuevo", 5 * KB);

    let r = run_task("approved", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Cleaned, "{r:?}");
    assert_eq!(r.items_done, 2);
    assert_eq!(r.items_skipped, 1);
    assert!(
        fx.exec
            .cleaned
            .borrow()
            .iter()
            .all(|p| !p.contains("nuevo"))
    );

    fx.rules.markers = spacewise_rules::resolve::MarkerSettings::new();
    let r = run_task("approved", &fx.services(None));
    let cleaned = fx.exec.cleaned.borrow();
    assert!(
        cleaned.iter().all(|p| p.contains("Elegida")),
        "only approved paths reach the executor: {cleaned:?}"
    );
    assert!(cleaned.iter().all(|p| !p.contains(r"\Projects\")));
    assert_eq!(r.items_done, 0, "{r:?}");
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("fuera de lo que aprobaste")),
        "{:?}",
        r.warnings
    );
    assert!(
        fx.oplog_lines()
            .iter()
            .any(|l| l["rule"] == "angular-cache" && l["result"] == "unattended_skip")
    );
}

/// A «clean» task saved by an earlier version has no approved set: it scans nothing, cleans
/// nothing, and the result and the toast say to save it again.
#[test]
fn a_clean_task_of_an_earlier_version_cleans_nothing_until_saved_again() {
    let fx = Fx::new();
    let dumps = fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    fs::create_dir_all(fx.store().dir()).unwrap();
    fs::write(
        fx.store().tasks_path(),
        r#"{"tasks":[{"id":"old","mode":"clean","rules":["crashdumps"],"preview_bytes":{"crashdumps":40960}}]}"#,
    )
    .unwrap();
    let mut t = fx.store().load_task("old").unwrap();
    t.target = fx.target();
    fx.write_tasks(&[t]);

    let r = run_task("old", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Skipped, "{r:?}");
    assert!(r.reason.as_deref().unwrap().contains("versión anterior"));
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert!(exists(&dumps));
    let body = &fx.notifier.received.borrow()[0].1;
    assert!(body.contains("guárdala de nuevo"), "{body}");
    assert_eq!(
        fx.store().latest_result("old").unwrap().unwrap().outcome,
        Outcome::Skipped
    );
}

/// An approved set that does not agree with the task (edited, or of another save) is refused:
/// the run fails and touches nothing.
#[test]
fn an_approved_set_that_does_not_match_the_task_is_refused() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 40 * KB);
    let mut t = fx.approved_task("tampered", &["crashdumps"]);
    if let Some(a) = t.approval.as_mut() {
        a.bytes += 1;
    }
    fx.write_tasks(&[t]);
    let r = run_task("tampered", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Failed, "{r:?}");
    assert!(r.reason.unwrap().contains("does not match"));
    assert!(fx.exec.cleaned.borrow().is_empty());
}

/// The approval brake: approved 8 KB of crash dumps, then 300 MiB appear in the same folder. The
/// run would move more than the approved total plus max(10 %, 256 MiB): it stops as a whole,
/// nothing reaches the executor, and the result names the rule with planned and approved bytes.
#[test]
fn a_run_over_the_approved_estimate_moves_nothing() {
    let fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    let task = fx.approved_task("grew", &["crashdumps"]);
    let approved = task.approval.as_ref().unwrap().bytes;
    fx.write_tasks(&[task]);
    let big = fx.local_file(r"CrashDumps\big.dmp", KB);
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(&big).unwrap();
        let block = vec![1u8; 1024 * KB];
        for _ in 0..300 {
            file.write_all(&block).unwrap();
        }
        file.sync_all().unwrap();
    }

    let r = run_task("grew", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Skipped, "{r:?}");
    assert!(r.reason.as_deref().unwrap().starts_with("frenada"), "{r:?}");
    assert!(fx.exec.cleaned.borrow().is_empty());
    assert_eq!(r.items_done, 0);
    let braked = r.braked.iter().find(|b| b.rule_id == "crashdumps").unwrap();
    assert_eq!(braked.reference_bytes, approved);
    assert!(braked.planned_bytes > approved + 256 * 1024 * 1024);
    assert!(
        !exists(&fx.history_path()),
        "a braked run records no history"
    );
}

// --- command rules -----------------------------------------------------------------------------

/// Plans and runs the `uv-cache` command rule with a tool whose verdict is `status`.
/// Returns `(commands launched, warnings)`.
fn run_uv_task(status: VerificationStatus) -> (Vec<String>, Vec<String>, TaskResult) {
    let fx = Fx::new();
    fx.local_file(r"uv\cache\pkg.bin", 30 * KB);
    // A fake `uv.exe` on a private PATH; it is never launched (the executor double answers).
    let bin = fx.tree.dir("bin").unwrap();
    // Any bytes will do: the verifier and the executor are doubles. Copying the test binary under
    // another name looked like self-replication to the antivirus, which then blocked the CLI.
    fs::write(bin.join("uv.exe"), b"MZ placeholder").unwrap();
    let host = HostEnv::from_vars([("PATH", bin.as_os_str())]);
    let verifier = Fixed(status);
    let runner = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &verifier,
        RunConfig::default(),
    );
    let mut task = fx.task("cmd", TaskMode::Clean, &["uv-cache"]);
    fx.approve(&mut task, Some(&runner));
    fx.write_tasks(&[task]);
    let result = run_task("cmd", &fx.services(Some(&runner)));
    let commands = fx.exec.commands.borrow().clone();
    (commands, result.warnings.clone(), result)
}

/// REQ-068 / REQ-076: a command whose tool is «versión desconocida» is skipped with a warning.
#[test]
fn a_command_with_an_unknown_version_tool_is_skipped_with_a_warning() {
    let (commands, warnings, result) = run_uv_task(VerificationStatus::Unknown {
        reason: "no version".to_owned(),
    });
    assert!(commands.is_empty());
    assert!(
        warnings.iter().any(|w| w.contains("no está verificada")),
        "{warnings:?}"
    );
    assert_eq!(result.outcome, Outcome::Cleaned);
    assert_eq!(result.items_done, 0);
}

/// REQ-068: with a verified tool (double of the verifier) the command runs.
#[test]
fn a_command_with_a_verified_tool_runs() {
    let (commands, _warnings, result) = run_uv_task(VerificationStatus::Verified);
    assert_eq!(commands.len(), 1, "{result:?}");
    assert!(commands[0].contains("uv.exe"));
    assert_eq!(result.items_done, 1);
}

/// A tool that disappears after the task was saved (pip, npm...) skips only its rule: the rest of
/// the scheduled run goes on.
#[test]
fn a_missing_tool_skips_its_rule_and_the_run_goes_on() {
    let fx = Fx::new();
    fx.local_file(r"uv\cache\pkg.bin", 30 * KB);
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    let bin = fx.tree.dir("bin").unwrap();
    fs::write(bin.join("uv.exe"), b"MZ placeholder").unwrap();
    let host = HostEnv::from_vars([("PATH", bin.as_os_str())]);
    let verifier = Fixed(VerificationStatus::Verified);
    let runner = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &verifier,
        RunConfig::default(),
    );
    let mut task = fx.task("both", TaskMode::Clean, &["uv-cache", "crashdumps"]);
    fx.approve(&mut task, Some(&runner));
    fx.write_tasks(&[task]);
    // The tool is uninstalled before the run.
    fs::remove_file(bin.join("uv.exe")).unwrap();
    let result = run_task("both", &fx.services(Some(&runner)));
    assert_eq!(result.outcome, Outcome::Cleaned, "{result:?}");
    assert!(fx.exec.commands.borrow().is_empty());
    assert_eq!(fx.exec.cleaned.borrow().len(), 1, "{result:?}");
    assert_eq!(result.items_done, 1);
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("uv-cache") && w.contains("tool not available")),
        "{:?}",
        result.warnings
    );
}

// --- unattended run with the real executor (T19 round 3) ---------------------------------------

/// The real [`SystemExecutor`], recording where each entry landed in the Recycle Bin so the
/// test can remove its own entries afterwards.
struct RealRecording<'a> {
    inner: SystemExecutor<'a>,
    in_bin: RefCell<Vec<PathBuf>>,
}

impl Executor for RealRecording<'_> {
    fn clean_file(&self, item: &PlannedItem, order: &Order<'_>) -> CleanOutcome {
        let outcome = self.inner.clean_file(item, order);
        match &outcome {
            CleanOutcome::Recycled(RecycleOutcome::Recycled { bin_path }) => {
                self.in_bin.borrow_mut().push(bin_path.clone());
            }
            CleanOutcome::Recycled(RecycleOutcome::Contents(report)) => {
                self.in_bin.borrow_mut().extend(report.recycled.clone());
            }
            _ => {}
        }
        outcome
    }

    fn run_command(
        &self,
        command: &PlannedCommand,
        expect: &RunExpectation,
    ) -> Result<RunOutcome, CommandError> {
        self.inner.run_command(command, expect)
    }
}

/// REQ-030 end to end, as `spacewise-cli clean <plan>` and the scheduled task run it: `plan`
/// saves the plan, `clean` loads it again, and the real executor sends the rule root's entries
/// to the Recycle Bin. A `.git` folder and a `.env` file inside stay, the root stays, and only
/// the entries this test created go to the Recycle Bin (and are removed from it afterwards).
#[test]
fn the_unattended_run_keeps_protected_entries_inside_a_candidate() {
    let fx = Fx::new();
    let a = fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    let log = fx.local_file(r"CrashDumps\proyecto\build.log", KB);
    let head = fx.local_file(r"CrashDumps\proyecto\.git\HEAD", 20);
    let env = fx.local_file(r"CrashDumps\.env", 16);
    let out = crate::plan::run(
        &PlanArgs {
            target: fx.target(),
        },
        &fx.rules,
        None,
        fx.data.data_root(),
    )
    .unwrap();
    assert!(out.items.iter().any(|i| i.rule_id == "crashdumps"));

    let ctx = Context {
        protected: &fx.rules.protected,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &SystemVolumes,
    };
    let recycler = Recycler::start().unwrap();
    let exec = RealRecording {
        inner: SystemExecutor {
            ctx: &ctx,
            recycler: &recycler,
            runner: None,
        },
        in_bin: RefCell::new(Vec::new()),
    };
    let svc = Services {
        executor: &exec,
        ..fx.services(None)
    };
    let done = run_plan(&out.plan_id, false, &svc);

    // Remove this test's own Recycle Bin entries ($R and its $I twin) before asserting.
    for bin_path in exec.in_bin.borrow().iter() {
        let text = bin_path.to_string_lossy().to_ascii_uppercase();
        assert!(text.contains(r"\$RECYCLE.BIN\"), "{}", bin_path.display());
        let name = bin_path.file_name().unwrap().to_string_lossy().into_owned();
        let rest = name.strip_prefix("$R").unwrap().to_owned();
        if bin_path.is_dir() {
            fs::remove_dir_all(bin_path).unwrap();
        } else {
            fs::remove_file(bin_path).unwrap();
        }
        let info = bin_path.with_file_name(format!("$I{rest}"));
        if info.exists() {
            fs::remove_file(&info).unwrap();
        }
    }
    let done = done.unwrap();

    assert!(
        done.items
            .iter()
            .all(|i| i.result == "contents_moved_to_recycle_bin"),
        "{done:?}"
    );
    assert!(!exists(&a), "the loose entries went");
    assert!(!exists(&log));
    assert!(exists(&head), "`.git` stays");
    assert_eq!(fs::read(&head).unwrap().len(), 20);
    assert!(exists(&env), "`.env` stays");
    assert!(exists(a.parent().unwrap()), "the rule root stays");
}

// --- tools with something left out inside (audit 0.8.1) -------------------------------------------

/// Runs `f` with a runner that finds a fake, verified `dotnet.exe` on a private PATH.
fn with_dotnet<R>(fx: &Fx, f: impl FnOnce(&Runner<'_>) -> R) -> R {
    let bin = fx.tree.dir("bin").unwrap();
    fs::write(bin.join("dotnet.exe"), b"MZ placeholder").unwrap();
    let host = HostEnv::from_vars([("PATH", bin.as_os_str())]);
    let verifier = Fixed(VerificationStatus::Verified);
    let runner = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &verifier,
        RunConfig::default(),
    );
    f(&runner)
}

fn exclude(fx: &Fx, rel: &str) -> spacewise_rules::exclusions::ExclusionSet {
    let path = fx.tree.root().join(rel).to_string_lossy().into_owned();
    spacewise_rules::exclusions::ExclusionSet::compile(
        &[path],
        &MapEnv::new(&[]),
        &UnicodeUpCase,
        &NoShortNames,
    )
    .unwrap()
}

/// What `plan`, `clean <plan_id>` and a scheduled task do with `nuget-cache` once `change` puts
/// something that must stay inside the folder, after the plan and the approval were saved.
/// `said_by_scan`: a new scan still offers the folder and says why it is left out.
fn assert_tool_left_out(change: impl FnOnce(&mut Fx), reason: &str, said_by_scan: bool) {
    let mut fx = Fx::new();
    fx.tree
        .file(r"usuario\.nuget\packages\otro\a.bin", &vec![7u8; 30 * KB])
        .unwrap();
    fx.tree
        .file(r"usuario\.nuget\packages\mipaquete\b.bin", &vec![7u8; KB])
        .unwrap();
    let plan_id = with_dotnet(&fx, |runner| {
        let mut task = fx.task("nuget", TaskMode::Clean, &["nuget-cache"]);
        fx.approve(&mut task, Some(runner));
        fx.write_tasks(&[task]);
        let out = crate::plan::run(
            &PlanArgs {
                target: fx.target(),
            },
            &fx.rules,
            Some(runner),
            fx.data.data_root(),
        )
        .unwrap();
        assert!(
            out.items.iter().any(|i| i.rule_id == "nuget-cache"),
            "{:?}",
            out.warnings
        );
        out.plan_id
    });
    change(&mut fx);
    let left_out =
        |w: &String| w.contains("nuget-cache") && w.contains(&format!("left out ({reason})"));
    with_dotnet(&fx, |runner| {
        let scanned = scan_target(&fx.target()).unwrap();
        let built = build_items(&scanned, &fx.rules, Some(runner), None).unwrap();
        assert!(
            built.items.iter().all(|i| i.rule_id != "nuget-cache"),
            "{:?}",
            built.items
        );
        assert_eq!(
            built.warnings.iter().any(left_out),
            said_by_scan,
            "{:?}",
            built.warnings
        );

        let saved = load_plan(fx.data.data_root(), &plan_id, Some(runner), &fx.rules).unwrap();
        assert!(saved.items.is_empty(), "{:?}", saved.items);
        assert!(saved.warnings.iter().any(left_out), "{:?}", saved.warnings);
        let done = run_plan(&plan_id, false, &fx.services(Some(runner)));
        assert!(matches!(done, Err(CleanFail::Other(_))), "{done:?}");

        let result = run_task("nuget", &fx.services(Some(runner)));
        assert_eq!(
            result.warnings.iter().any(left_out),
            said_by_scan,
            "{:?}",
            result.warnings
        );
        assert_eq!(result.items_done, 0, "{result:?}");
    });
    assert!(
        fx.exec.commands.borrow().is_empty(),
        "the tool must not run: {:?}",
        fx.exec.commands.borrow()
    );
}

/// REQ-001: a tool cannot spare what the user excluded inside its folder, so it does not run.
#[test]
fn a_tool_with_an_exclusion_inside_is_left_out() {
    assert_tool_left_out(
        |fx| fx.rules.exclusions = exclude(fx, r"usuario\.nuget\packages\mipaquete"),
        "excluded_inside",
        true,
    );
}

/// REQ-001: the same when a folder inside turns into a protected place (here, a cloud folder). A
/// new scan does not even offer a folder that holds one.
#[test]
fn a_tool_with_a_protected_entry_inside_is_left_out() {
    assert_tool_left_out(
        |fx| {
            let cloud = fx.tree.root().join(r"usuario\.nuget\packages\mipaquete");
            fx.rules.protected.protect(&cloud.to_string_lossy());
        },
        "protected_inside",
        false,
    );
}

/// REQ-001: a `.git`, a `secrets` or a `.env` of a package is the content of the cache: the tool
/// enters the plan and runs, from a saved plan and from a scheduled task.
#[test]
fn a_tool_is_not_left_out_for_the_names_its_packages_bring() {
    let fx = Fx::new();
    for (rel, len) in [
        (r"otro\a.bin", 30 * KB),
        (r"otro\.git\HEAD", KB),
        (r"otro\secrets\k.js", KB),
        (r"otro\.env.local", KB),
    ] {
        fx.tree
            .file(&format!(r"usuario\.nuget\packages\{rel}"), &vec![7u8; len])
            .unwrap();
    }
    with_dotnet(&fx, |runner| {
        let scanned = scan_target(&fx.target()).unwrap();
        let built = build_items(&scanned, &fx.rules, Some(runner), None).unwrap();
        assert!(
            built.items.iter().any(|i| i.rule_id == "nuget-cache"),
            "{:?}",
            built.warnings
        );
        let mut task = fx.task("nuget", TaskMode::Clean, &["nuget-cache"]);
        fx.approve(&mut task, Some(runner));
        fx.write_tasks(&[task]);
        let out = crate::plan::run(
            &PlanArgs {
                target: fx.target(),
            },
            &fx.rules,
            Some(runner),
            fx.data.data_root(),
        )
        .unwrap();
        run_plan(&out.plan_id, false, &fx.services(Some(runner))).unwrap();
        assert_eq!(fx.exec.commands.borrow().len(), 1);
        let result = run_task("nuget", &fx.services(Some(runner)));
        assert_eq!(result.items_done, 1, "{result:?}");
    });
    assert_eq!(fx.exec.commands.borrow().len(), 2);
}

/// The saved plan of `nuget-cache`, once `change` touches the disk, the rules or the plan itself.
fn load_changed_plan(change: impl FnOnce(&mut Fx, &mut serde_json::Value)) -> (Built, Fx) {
    let mut fx = Fx::new();
    fx.tree
        .file(r"usuario\.nuget\packages\otro\a.bin", &vec![7u8; 30 * KB])
        .unwrap();
    let plan_id = with_dotnet(&fx, |runner| {
        let args = PlanArgs {
            target: fx.target(),
        };
        let out = crate::plan::run(&args, &fx.rules, Some(runner), fx.data.data_root()).unwrap();
        out.plan_id
    });
    let file = plans_dir(fx.data.data_root()).join(format!("{plan_id}.json"));
    let mut plan: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    change(&mut fx, &mut plan);
    fs::write(&file, plan.to_string()).unwrap();
    let built = with_dotnet(&fx, |runner| {
        load_plan(fx.data.data_root(), &plan_id, Some(runner), &fx.rules).unwrap()
    });
    (built, fx)
}

/// Security review: the folder of the tool was swapped for a link after the plan was saved, so the
/// tool would empty another one.
#[test]
fn a_saved_plan_whose_tool_folder_is_now_a_link_is_dropped() {
    let (built, _) = load_changed_plan(|_, _| {});
    assert_eq!(built.items.len(), 1, "{:?}", built.warnings);
    let (built, _fx) = load_changed_plan(|fx, _| {
        let packages = fx.tree.root().join(r"usuario\.nuget\packages");
        let other = fx.tree.root().join("other");
        fs::rename(&packages, &other).unwrap();
        fx.rules.exclusions = exclude(fx, r"other\otro");
        let done = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&packages)
            .arg(&other)
            .output()
            .unwrap();
        assert!(done.status.success());
    });
    assert!(built.items.is_empty(), "{:?}", built.items);
    assert!(
        built.warnings[0].contains("could not be checked"),
        "{:?}",
        built.warnings
    );
}

/// Security review: the path of a tool item is not trusted either. An empty folder would pass every
/// check, and the tool would empty its real cache.
#[test]
fn a_saved_plan_whose_tool_folder_is_not_of_its_rule_is_dropped() {
    let (built, _fx) = load_changed_plan(|fx, plan| {
        let empty = fx.tree.dir("empty").unwrap();
        plan["items"][0]["path"] = empty.to_string_lossy().into_owned().into();
    });
    assert!(built.items.is_empty(), "{:?}", built.items);
    assert!(
        built.warnings[0].contains("not under a root of rule"),
        "{:?}",
        built.warnings
    );
}

/// Security review: `dotnet nuget locals all --clear` empties more folders than the one of the
/// rule. What the user excluded in any of them holds the tool back.
#[test]
fn a_tool_is_left_out_for_an_exclusion_in_another_folder_it_empties() {
    let other = r"usuario\AppData\Local\NuGet\v3-cache\feed";
    let (built, fx) = load_changed_plan(|fx, _| {
        fx.tree.file(&format!(r"{other}\a.dat"), b"x").unwrap();
    });
    assert_eq!(built.items.len(), 1, "{:?}", built.warnings);
    drop(fx);

    let (built, fx) = load_changed_plan(|fx, _| {
        fx.tree.file(&format!(r"{other}\a.dat"), b"x").unwrap();
        fx.rules.exclusions = exclude(fx, other);
    });
    let says = |w: &[String]| w.iter().any(|w| w.contains("left out (excluded_inside)"));
    assert!(built.items.is_empty(), "{:?}", built.items);
    assert!(says(&built.warnings), "{:?}", built.warnings);
    with_dotnet(&fx, |runner| {
        let scanned = scan_target(&fx.target()).unwrap();
        let built = build_items(&scanned, &fx.rules, Some(runner), None).unwrap();
        assert!(built.items.iter().all(|i| i.rule_id != "nuget-cache"));
        assert!(says(&built.warnings), "{:?}", built.warnings);
    });
}

/// REQ-020: a tool that ends with an error or is stopped is skipped, with a warning that names
/// the rule.
#[test]
fn a_tool_that_fails_in_a_task_counts_as_skipped() {
    for end in [(Some(1), false), (Some(0), true), (None, false)] {
        let fx = Fx::with_executor(FakeExecutor {
            command_end: Some(end),
            ..FakeExecutor::default()
        });
        fx.tree
            .file(r"usuario\.nuget\packages\otro\a.bin", &vec![7u8; 30 * KB])
            .unwrap();
        let result = with_dotnet(&fx, |runner| {
            let mut task = fx.task("fails", TaskMode::Clean, &["nuget-cache"]);
            fx.approve(&mut task, Some(runner));
            fx.write_tasks(&[task]);
            run_task("fails", &fx.services(Some(runner)))
        });
        assert_eq!(fx.exec.commands.borrow().len(), 1, "{result:?}");
        assert_eq!(result.items_done, 0, "{end:?}: {result:?}");
        assert_eq!(result.items_skipped, 1, "{end:?}: {result:?}");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("nuget-cache") && w.contains("error")),
            "{end:?}: {:?}",
            result.warnings
        );
    }
}

/// REQ-022: the run leaves a `started` result from the beginning and the final one replaces it
/// in the same file.
#[test]
fn a_run_writes_started_first_and_overwrites_that_file_at_the_end() {
    let mut fx = Fx::new();
    fx.local_file(r"CrashDumps\a.dmp", 8 * KB);
    fx.write_tasks(&[fx.approved_task("daily", &["crashdumps"])]);
    let dir = fx.store().results_dir();
    fx.exec.watch = Some(dir.clone());

    let r = run_task("daily", &fx.services(None));
    assert_eq!(r.outcome, Outcome::Cleaned, "{r:?}");

    let during = fx.exec.during.borrow();
    assert_eq!(during.len(), 1, "{during:?}");
    let started: TaskResult = serde_json::from_str(&during[0].1).unwrap();
    assert_eq!(started.outcome, Outcome::Started);
    assert_eq!(started.started_utc, r.started_utc);
    assert_eq!(started.mode, TaskMode::Clean);

    let after = result_files(&dir);
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(after[0].0, during[0].0, "the same file");
    assert_eq!(serde_json::from_str::<TaskResult>(&after[0].1).unwrap(), r);
}

/// REQ-054: tasks are edited in Cleanup, so no notice of a task sends to Settings.
#[test]
fn no_task_text_sends_to_settings() {
    for (catalog, settings, cleanup) in [
        (
            include_str!("../../cleaner/src/texts/es.json"),
            "Ajustes",
            "Limpieza → Programar…",
        ),
        (
            include_str!("../../cleaner/src/texts/en.json"),
            "Settings",
            "Cleanup → Schedule…",
        ),
        (
            include_str!("../../cleaner/src/texts/pt.json"),
            "Configurações",
            "Limpeza → Agendar…",
        ),
        (
            include_str!("../../cleaner/src/texts/fr.json"),
            "Paramètres",
            "Nettoyage → Planifier…",
        ),
        (
            include_str!("../../cleaner/src/texts/it.json"),
            "Impostazioni",
            "Pulizia → Pianifica…",
        ),
    ] {
        let texts: std::collections::BTreeMap<String, String> =
            serde_json::from_str(catalog).unwrap();
        for (key, text) in texts.iter().filter(|(k, _)| k.starts_with("task.")) {
            assert!(!text.contains(settings), "{key}: {text}");
        }
        for key in ["task.needs_approval", "task.brake", "task.unreadable"] {
            assert!(texts[key].contains(cleanup), "{key}: {}", texts[key]);
        }
    }
}

/// REQ-021: settings that cannot be read stop the run before the engine, and still leave a
/// `Failed` result with the reason and a notice.
#[test]
fn a_run_that_cannot_be_set_up_leaves_a_failed_result() {
    let fx = Fx::new();
    fx.write_tasks(&[fx.task("daily", TaskMode::Clean, &["crashdumps"])]);
    let settings = fx.data.data_root().join("settings.json");
    fs::write(&settings, b"{ not json").unwrap();
    let error = RuleEnv::system(&settings).err().expect("unreadable");

    let r = record_setup_failure(
        &fx.store(),
        "daily",
        &error,
        spacewise_cleaner::language::Language::Es,
        &fx.notifier,
    );

    assert_eq!(r.outcome, Outcome::Failed);
    assert_eq!(r.mode, TaskMode::Clean);
    assert!(r.reason.as_deref().unwrap().contains(&error), "{r:?}");
    assert_eq!(fx.store().latest_result("daily").unwrap(), Some(r));
    assert_eq!(fx.notifier.received.borrow().len(), 1);
}
