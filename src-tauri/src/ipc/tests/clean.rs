//! T20 (cleanup part): the cleanup commands over temporary trees, with the machine, the Recycle
//! Bin, the native dialogs and the save dialog injected (REQ-026, REQ-034, REQ-050, REQ-057,
//! REQ-061, REQ-076, REQ-078). No real drive is cleaned, no dialog is opened and the real
//! Recycle Bin is never touched: the recording executor stands in for it, and the one test that
//! runs the real engine deletes only inside its own temporary tree.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use spacewise_cleaner::command::{
    CommandError, LaunchPlan, Preview, RunExpectation, RunOutcome, VerificationStatus,
};
use spacewise_cleaner::decide::Order;
use spacewise_cleaner::delete::CleanOutcome;
use spacewise_cleaner::engine::{Executor, SystemExecutor};
use spacewise_cleaner::live::LiveUpdate;
use spacewise_cleaner::lock::{CleanupLock, TryAcquire};
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::plan::{PlannedCommand, PlannedItem};
use spacewise_cleaner::recycle::{ContentsReport, RecycleOutcome, Recycler};
use spacewise_cleaner::recycle_bin::{BinInfo, BinRoot, RecycleBin};
use spacewise_cleaner::revalidate::{Context, VolumeProbe};
use spacewise_cleaner::verify::approvals::ApprovalStore;
use spacewise_cleaner::verify::hash::parse_hex;
use spacewise_rules::model::ToolId;
use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase};
use spacewise_rules::protected::{FixedSyncRoots, ProtectedSet};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_scheduler::fake::{FakeScheduler, OTHER_USER_SID, OWN_FOLDER};
use spacewise_scheduler::{Schedule, TaskDefinition, TaskScheduler, Weekday};
use spacewise_testkit::tree::SyntheticTree;

use super::super::clean;
use super::super::cleaned;
use super::super::error::{ErrorCode, IpcError};
use super::super::guard;
use super::super::read;
use super::super::scan::{EventSink, RecommendationsChangedEvent};
use super::{TestPlatform, WAIT, code, recorder, state_over};
use crate::cleanup::CleanupBackend;
use crate::native_confirm::testing::{BUTTON_ONLY, ScriptedDialog, ScriptedSave, YES};
use crate::native_confirm::{DialogAnswer, NativeDialog, SaveDialog};
use crate::state::AppState;

mod elevated;

const SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

use super::super::oplog::get_oplog;

mod contained;
mod files;
mod gain;
mod history;
mod manual;
mod skipped;
mod slots;
mod update;

// ---- doubles ----------------------------------------------------------------------------------

struct FixedVolumes;

impl VolumeProbe for FixedVolumes {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        Some(VolumeClass::Fixed)
    }
}

#[derive(Default)]
struct FakeBin {
    emptied: AtomicU32,
    /// Letters emptied, in order.
    letters: Mutex<Vec<char>>,
    /// Added to the serial of every drive after the dialog: another disk took the letter.
    swapped: AtomicBool,
    asked: AtomicU32,
    /// The shell does not answer.
    broken: AtomicBool,
    /// Something else goes to the bin once its size was asked: the dialog shows the first figure.
    grows: AtomicBool,
    queried: AtomicU32,
    /// Stops the emptying until the test lets it go.
    hook: Mutex<Option<Hook>>,
}

impl RecycleBin for FakeBin {
    fn serial(&self, letter: char) -> Option<u64> {
        let asked = self.asked.fetch_add(1, Ordering::SeqCst);
        let swapped = asked > 0 && self.swapped.load(Ordering::SeqCst);
        Some(u64::from(letter) + u64::from(swapped))
    }

    fn query(&self, _root: &BinRoot) -> io::Result<BinInfo> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(io::Error::other("no answer"));
        }
        if self.emptied.load(Ordering::SeqCst) > 0 {
            return Ok(BinInfo { bytes: 0, items: 0 });
        }
        let again = self.queried.fetch_add(1, Ordering::SeqCst) > 0;
        let more = u64::from(again && self.grows.load(Ordering::SeqCst));
        Ok(BinInfo {
            bytes: 4096 + more * 4096,
            items: 3 + more,
        })
    }

    fn empty(&self, root: &BinRoot) -> Result<(), i32> {
        if let Some(hook) = self.hook.lock().unwrap().take() {
            hook.started.send(()).unwrap();
            let _ = hook.go.lock().unwrap().recv_timeout(WAIT);
        }
        self.emptied.fetch_add(1, Ordering::SeqCst);
        self.letters.lock().unwrap().push(root.letter());
        Ok(())
    }
}

/// Stops the first item of a run until the test lets it go.
struct Hook {
    started: Sender<()>,
    go: Mutex<Receiver<()>>,
}

struct FakeBackend {
    lock: CleanupLock,
    lock_name: String,
    oplog: OpLog,
    approvals: ApprovalStore,
    settings_file: PathBuf,
    bin: FakeBin,
    platform: Arc<TestPlatform>,
    /// Run the real engine (revalidation and delete) instead of the recording executor.
    real_engine: AtomicBool,
    /// Names of the entries a folder keeps, as if a program were using them.
    in_use: Mutex<Vec<&'static str>>,
    panic_in_executor: AtomicBool,
    /// `(rule, requested, permanent_confirmed)` of every file item the executor was given.
    file_calls: Mutex<Vec<(String, String, bool)>>,
    command_calls: AtomicU32,
    /// The tool prints a line, frees space in silence and is stopped by the person.
    stopped_tool: AtomicBool,
    preview: Mutex<Option<Preview>>,
    hook: Mutex<Option<Hook>>,
    /// Manual orders (expert mode, duplicates) that reached the engine: never run here, so the
    /// real Recycle Bin is not touched (the engine has its own sandbox tests).
    manual_calls: AtomicU32,
    /// Exclusions layered on the protected list of the last manual order (REQ-097).
    manual_exclusions: AtomicUsize,
}

pub(super) fn unique_lock_name() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!(
        r"Local\Spacewise-test-{}-{}-cleanup",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    )
}

impl FakeBackend {
    fn new(data: &Path, platform: &Arc<TestPlatform>) -> Arc<Self> {
        let lock_name = unique_lock_name();
        Arc::new(Self {
            lock: CleanupLock::with_name(&lock_name).expect("test mutex"),
            lock_name,
            oplog: OpLog::new(data.join("operations")),
            approvals: ApprovalStore::at(data.join("approved-tools.txt")),
            settings_file: data.join("settings.json"),
            bin: FakeBin::default(),
            platform: Arc::clone(platform),
            real_engine: AtomicBool::new(false),
            in_use: Mutex::new(Vec::new()),
            panic_in_executor: AtomicBool::new(false),
            file_calls: Mutex::new(Vec::new()),
            command_calls: AtomicU32::new(0),
            stopped_tool: AtomicBool::new(false),
            preview: Mutex::new(None),
            hook: Mutex::new(None),
            manual_calls: AtomicU32::new(0),
            manual_exclusions: AtomicUsize::new(0),
        })
    }

    fn file_calls(&self) -> Vec<(String, String, bool)> {
        self.file_calls.lock().unwrap().clone()
    }
}

struct Recording<'a>(&'a FakeBackend);

impl Executor for Recording<'_> {
    fn clean_file(&self, item: &PlannedItem, order: &Order<'_>) -> CleanOutcome {
        self.0.file_calls.lock().unwrap().push((
            item.rule_id.clone(),
            format!("{:?}", order.requested),
            order.permanent_confirmed,
        ));
        if let Some(hook) = self.0.hook.lock().unwrap().take() {
            hook.started.send(()).unwrap();
            let _ = hook.go.lock().unwrap().recv_timeout(WAIT);
        }
        let in_use = self.0.in_use.lock().unwrap().clone();
        if !in_use.is_empty() {
            let folder = std::fs::canonicalize(&item.path).unwrap();
            return CleanOutcome::Recycled(RecycleOutcome::Contents(ContentsReport {
                recycled: vec![PathBuf::from("papelera-doble")],
                sent_paths: std::fs::read_dir(&folder)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .filter(|p| in_use.iter().all(|name| !p.ends_with(name)))
                    .collect(),
                not_recycled: in_use.len() as u64,
                failed_paths: in_use.iter().map(|name| folder.join(name)).collect(),
                ..ContentsReport::default()
            }));
        }
        // A Recycle Bin double: nothing moves.
        CleanOutcome::Recycled(RecycleOutcome::Recycled {
            bin_path: PathBuf::from("papelera-doble"),
        })
    }

    /// The real check, with the exclusions saved in the settings file.
    fn kept_inside(
        &self,
        item: &PlannedItem,
        cancel: &spacewise_cleaner::engine::CancelToken,
    ) -> Option<spacewise_cleaner::kept_inside::KeptInside> {
        use spacewise_rules::exclusions::{ExclusionSet, read_from_settings};
        let env = self.0.platform.map_env();
        let list = read_from_settings(&self.0.settings_file).expect("settings");
        let exclusions =
            ExclusionSet::compile(&list, &env, &UnicodeUpCase, &NoShortNames).expect("exclusions");
        spacewise_cleaner::kept_inside::kept_from_tool(
            &ProtectedSet::build_basic(&env, &FixedSyncRoots::default()),
            &exclusions,
            (&UnicodeUpCase, &NoShortNames),
            &env,
            (&item.rule_id, Path::new(&item.path)),
            &|| cancel.is_cancelled(),
        )
    }

    fn run_command(
        &self,
        _command: &PlannedCommand,
        expect: &RunExpectation<'_>,
    ) -> Result<RunOutcome, CommandError> {
        self.0.command_calls.fetch_add(1, Ordering::SeqCst);
        if self.0.stopped_tool.load(Ordering::SeqCst) {
            let live = expect.live.expect("the app listens to the tool");
            live(&LiveUpdate { lines: &[] });
            live(&LiveUpdate {
                lines: &["Pruning cache".to_owned()],
            });
            expect.cancel.as_ref().expect("cancel token").cancel();
            return Err(CommandError::Cancelled);
        }
        Ok(RunOutcome {
            exit_code: Some(0),
            timed_out: false,
            stdout: String::new(),
            stderr: String::new(),
            truncated: false,
            sha256: None,
            approved_by_user: false,
            untrusted_after: None,
        })
    }
}

impl CleanupBackend for FakeBackend {
    fn lock(&self) -> Result<&CleanupLock, String> {
        Ok(&self.lock)
    }

    fn oplog(&self) -> &OpLog {
        &self.oplog
    }

    fn approvals(&self) -> &ApprovalStore {
        &self.approvals
    }

    fn recycle_bin(&self) -> &dyn RecycleBin {
        &self.bin
    }

    fn preview_command(&self, program: &str, _argv: &[String]) -> Result<Preview, CommandError> {
        let mut preview = self.preview.lock().unwrap().clone().expect("preview set");
        if let Preview::Ready(plan) = &mut preview {
            // The plan builder checks the program of the rule: answer for the one asked.
            plan.tool = match program {
                "pnpm" => ToolId::Pnpm,
                "dotnet" => ToolId::Dotnet,
                _ => ToolId::Uv,
            };
        }
        Ok(preview)
    }

    fn with_manual(
        &self,
        protected: &ProtectedSet,
        _body: &mut dyn FnMut(&Context<'_>, &Recycler),
    ) -> Result<(), String> {
        self.manual_calls.fetch_add(1, Ordering::SeqCst);
        self.manual_exclusions
            .store(protected.exclusions().len(), Ordering::SeqCst);
        Err("fake backend: manual orders do not run".to_owned())
    }

    fn with_executor(&self, body: &mut dyn FnMut(&dyn Executor)) -> Result<(), String> {
        assert!(
            !self.panic_in_executor.load(Ordering::SeqCst),
            "executor exploded"
        );
        if self.real_engine.load(Ordering::SeqCst) {
            let env = self.platform.map_env();
            let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
            let ctx = Context {
                protected: &protected,
                upcase: &UnicodeUpCase,
                short: &NoShortNames,
                volumes: &FixedVolumes,
            };
            let recycler = Recycler::start().map_err(|e| e.to_string())?;
            let executor = SystemExecutor {
                ctx: &ctx,
                recycler: &recycler,
                runner: None,
            };
            body(&executor);
        } else {
            body(&Recording(self));
        }
        Ok(())
    }
}

// ---- fixture ----------------------------------------------------------------------------------

struct Cx {
    tree: SyntheticTree,
    data: tempfile::TempDir,
    state: Arc<AppState>,
    backend: Arc<FakeBackend>,
    dialog: Arc<ScriptedDialog>,
    save: Arc<ScriptedSave>,
}

const CRASH: &str = r"Users\usuario\AppData\Local\CrashDumps";
const D3D: &str = r"Users\usuario\AppData\Local\D3DSCache";
const PNPM: &str = r"Users\usuario\AppData\Local\pnpm\store\v11";
const UV: &str = r"Users\usuario\AppData\Local\uv\cache";

fn cx(answers: Vec<DialogAnswer>) -> Cx {
    let tree = SyntheticTree::new().expect("tree");
    let data = tempfile::tempdir().expect("data dir");
    let platform = TestPlatform::new(tree.root());
    let mut state = state_over(data.path(), &platform);
    // The native dialogs follow the language of the app: fixed here, not the system's.
    state.lock_settings().settings.language = spacewise_cleaner::language::Language::Es;
    let backend = FakeBackend::new(data.path(), &platform);
    let dialog = Arc::new(ScriptedDialog::new(answers));
    let save = Arc::new(ScriptedSave::new(None));
    *backend.preview.lock().unwrap() = Some(verified_tool_launch());
    state.backend = Arc::clone(&backend) as Arc<dyn CleanupBackend>;
    state.dialog = Arc::clone(&dialog) as Arc<dyn NativeDialog>;
    state.save = Arc::clone(&save) as Arc<dyn SaveDialog>;
    for (rel, len) in [
        (format!(r"{CRASH}\a.dmp"), 100_000_usize),
        (format!(r"{CRASH}\b.dmp"), 50_000),
        (format!(r"{D3D}\c.bin"), 30_000),
        (format!(r"{PNPM}\blob"), 20_000),
        (format!(r"{UV}\blob"), 10_000),
        (r"Users\usuario\Documents\nota.txt".to_owned(), 2_000),
    ] {
        tree.file(&rel, &vec![7u8; len]).expect("file");
    }
    Cx {
        tree,
        data,
        state: Arc::new(state),
        backend,
        dialog,
        save,
    }
}

fn scan(cx: &Cx, letter: &str) -> u64 {
    let (sink, rx) = recorder();
    let started =
        read::start_scan(&cx.state, Arc::clone(&sink) as Arc<dyn EventSink>, letter).expect("scan");
    sink.wait_done(&rx);
    started.scan_id
}

fn candidate(cx: &Cx, scan_id: u64, rule: &str) -> u32 {
    let page = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    page.items
        .iter()
        .find(|c| c.rule_id == rule)
        .unwrap_or_else(|| panic!("no candidate for {rule}"))
        .id
}

/// Every file and folder of the tree with its size: the "hash of paths and sizes" of REQ-026.
fn snapshot(root: &Path) -> Vec<(String, u64)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, u64)>) {
        for entry in std::fs::read_dir(dir).expect("dir").flatten() {
            let path = entry.path();
            let meta = entry.metadata().expect("meta");
            let rel = path
                .strip_prefix(root)
                .expect("inside")
                .to_string_lossy()
                .into_owned();
            out.push((rel, if meta.is_dir() { 0 } else { meta.len() }));
            if meta.is_dir() {
                walk(&path, root, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// Dates everything under `dir` three days ago: what was created just now is too recent for the
/// rules that keep the newest files (REQ-003 of the 0.8.1 review).
fn make_old(dir: &Path) {
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    for entry in fs::read_dir(dir).expect("dir").flatten() {
        if entry.file_type().expect("type").is_dir() {
            make_old(&entry.path());
        }
    }
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 24 * 3600);
    fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
        .expect("open")
        .set_times(fs::FileTimes::new().set_created(old).set_modified(old))
        .expect("dates");
    for entry in fs::read_dir(dir).expect("dir").flatten() {
        if entry.file_type().expect("type").is_file() {
            fs::OpenOptions::new()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .open(entry.path())
                .expect("open")
                .set_times(fs::FileTimes::new().set_created(old).set_modified(old))
                .expect("dates");
        }
    }
}

fn preview(cx: &Cx, scan_id: u64, rules: &[&str]) -> clean::PreviewDto {
    let ids: Vec<u32> = rules.iter().map(|r| candidate(cx, scan_id, r)).collect();
    clean::build_preview(&cx.state, scan_id, &ids).expect("preview")
}

fn all_ids(p: &clean::PreviewDto) -> Vec<u32> {
    p.items.iter().map(|i| i.id).collect()
}

fn id_of(p: &clean::PreviewDto, rule: &str) -> u32 {
    p.items.iter().find(|i| i.rule_id == rule).expect("item").id
}

/// Runs `body` while another thread holds the cleanup mutex (a stand-in for `spacewise-cli`).
fn while_mutex_is_held<T>(cx: &Cx, body: impl FnOnce() -> T) -> T {
    let name = cx.backend.lock_name.clone();
    let (held_tx, held_rx) = channel();
    let (release_tx, release_rx) = channel::<()>();
    let holder = thread::spawn(move || {
        let lock = CleanupLock::with_name(&name).expect("holder mutex");
        let TryAcquire::Acquired(guard) = lock.try_acquire().expect("try") else {
            panic!("the holder could not take the mutex");
        };
        held_tx.send(()).unwrap();
        let _ = release_rx.recv_timeout(WAIT);
        drop(guard);
    });
    held_rx.recv_timeout(WAIT).expect("held");
    let out = body();
    release_tx.send(()).unwrap();
    holder.join().expect("holder");
    out
}

fn oplog_lines(cx: &Cx) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(cx.backend.oplog.file_path(0)).unwrap_or_default();
    text.lines()
        .map(|l| serde_json::from_str(l).expect("valid JSON line"))
        .collect()
}

fn verified_tool_launch() -> Preview {
    let mut launch = unknown_tool_launch("x");
    if let Preview::Ready(plan) = &mut launch {
        plan.verification = VerificationStatus::Verified;
    }
    launch
}

fn unknown_tool_launch(reason: &str) -> Preview {
    Preview::Ready(LaunchPlan {
        tool: ToolId::Uv,
        exe: PathBuf::from(r"C:\Herramientas\uv.exe"),
        script: None,
        command_line: r#""C:\Herramientas\uv.exe" cache prune"#.to_owned(),
        manual_line: r"& 'C:\Herramientas\uv.exe' cache prune".to_owned(),
        verification: VerificationStatus::Unknown {
            reason: reason.to_owned(),
        },
        sha256: Some(SHA.to_owned()),
        blocked: None,
    })
}

// ---- REQ-026: the preview stores a plan and changes nothing ----------------------------------

#[test]
fn req026_a_preview_lists_path_size_and_action_and_leaves_the_tree_untouched() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let before = snapshot(cx.tree.root());
    let p = preview(&cx, scan_id, &["crashdumps", "pnpm-store-prune"]);
    assert_eq!(p.items.len(), 2);
    let crash = &p.items[0];
    assert!(
        crash.path.ends_with(r"AppData\Local\CrashDumps"),
        "{}",
        crash.path
    );
    assert_eq!(crash.action, "recycle");
    assert!(crash.size_on_disk >= 150_000);
    assert!(
        crash.permanent_allowed,
        "crashdumps is seguro + regenerates"
    );
    assert!(!p.items[1].permanent_allowed, "a revisar rule never is");
    assert_eq!(p.items[1].action, "command");
    assert_eq!(
        p.total_bytes,
        p.items.iter().map(|i| i.size_on_disk).sum::<u64>()
    );
    assert!(!p.plan_id.is_empty());
    // Closing the preview without confirming: nothing changed, nothing was logged or run.
    assert_eq!(snapshot(cx.tree.root()), before);
    assert!(cx.backend.file_calls().is_empty());
    assert!(oplog_lines(&cx).is_empty());
    assert_eq!(cx.state.plans.len(), 1);
}

#[test]
fn req057_build_preview_checks_its_arguments_and_stores_nothing_on_error() {
    let cx = cx(vec![]);
    assert_eq!(
        code(clean::build_preview(&cx.state, 1, &[0])),
        ErrorCode::Rejected
    );
    let scan_id = scan(&cx, "C");
    let crash = candidate(&cx, scan_id, "crashdumps");
    let big: Vec<u32> = vec![crash; 1_000_000];
    let many: Vec<u32> = (0..501).collect();
    for (ids, expected) in [
        (vec![], ErrorCode::InvalidArgument),
        (vec![crash, crash], ErrorCode::InvalidArgument),
        (big, ErrorCode::InvalidArgument),
        (many, ErrorCode::InvalidArgument),
        (vec![4_000_000_000], ErrorCode::NotFound),
        (vec![crash, u32::MAX], ErrorCode::NotFound),
    ] {
        assert_eq!(
            code(clean::build_preview(&cx.state, scan_id, &ids)),
            expected
        );
    }
    assert_eq!(
        code(clean::build_preview(&cx.state, scan_id + 9, &[crash])),
        ErrorCode::Rejected
    );
    assert!(cx.state.plans.is_empty());
    // A removable drive only informs: nothing there is executable.
    let removable = scan(&cx, "R");
    let c = candidate(&cx, removable, "crashdumps");
    assert_eq!(
        code(clean::build_preview(&cx.state, removable, &[c])),
        ErrorCode::Rejected
    );
    assert!(cx.state.plans.is_empty());
}

// ---- REQ-026 / REQ-057: run_cleanup only takes ids of the stored plan -------------------------

#[test]
fn req026_run_cleanup_rejects_foreign_ids_and_leaves_the_tree_intact() {
    let cx = cx(vec![YES]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let before = snapshot(cx.tree.root());
    let foreign = [
        // (plan id, chosen, permanent)
        (p.plan_id.clone(), vec![99], vec![]),
        (p.plan_id.clone(), vec![0, 7], vec![]),
        (p.plan_id.clone(), vec![u32::MAX], vec![]),
        (p.plan_id.clone(), vec![0], vec![1]),
        (
            "0123456789abcdef0123456789abcdef".to_owned(),
            vec![0],
            vec![],
        ),
        (String::new(), vec![0], vec![]),
    ];
    for (plan, chosen, permanent) in foreign {
        let error =
            clean::run_cleanup(&cx.state, &plan, &chosen, &permanent).expect_err("must fail");
        assert_eq!(
            error.code,
            ErrorCode::Rejected,
            "{plan} {chosen:?} {permanent:?}"
        );
    }
    assert_eq!(snapshot(cx.tree.root()), before);
    assert!(
        cx.backend.file_calls().is_empty(),
        "the engine must not run"
    );
    assert_eq!(cx.dialog.count(), 0, "a bad order must not open a dialog");
    assert!(oplog_lines(&cx).is_empty());
    // The plan is still there for a good order.
    assert_eq!(cx.state.plans.len(), 1);
}

#[test]
fn req057_run_cleanup_bounds_strings_and_lists_before_using_them() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps"]);
    let ten_to_the_sixth: Vec<u32> = vec![0; 1_000_000];
    assert_eq!(
        code(clean::run_cleanup(
            &cx.state,
            &"a".repeat(1_000_000),
            &[0],
            &[]
        )),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(clean::run_cleanup(&cx.state, "a\nb", &[0], &[])),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(clean::run_cleanup(
            &cx.state,
            &p.plan_id,
            &ten_to_the_sixth,
            &[]
        )),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(clean::run_cleanup(
            &cx.state,
            &p.plan_id,
            &[0],
            &ten_to_the_sixth
        )),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(clean::run_cleanup(&cx.state, &p.plan_id, &[], &[])),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(clean::dry_run(&cx.state, &"a".repeat(1_000_000))),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(clean::confirm_unknown_tool(
            &cx.state,
            &"a".repeat(1_000_000),
            0
        )),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(get_oplog(&cx.state, None, 0, 0)),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(get_oplog(&cx.state, None, 0, 501)),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(get_oplog(&cx.state, None, 1_000_001, 10)),
        ErrorCode::InvalidArgument
    );
    assert!(cx.backend.file_calls().is_empty());
}

#[test]
fn req026_a_normal_run_sends_everything_to_the_recycle_bin_path_and_logs_each_item() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    assert_eq!(report.items.len(), 2);
    assert!(
        report
            .items
            .iter()
            .all(|i| i.result == "moved_to_recycle_bin")
    );
    assert!(!report.dry_run && !report.cancelled);
    assert_eq!(cx.dialog.count(), 0, "no permanent id, no dialog");
    let calls = cx.backend.file_calls();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|c| c.1 == "Recycle" && !c.2), "{calls:?}");
    // REQ-034: one valid line per item with the fields of the spec.
    let lines = oplog_lines(&cx);
    assert_eq!(lines.len(), 2);
    for line in &lines {
        for field in [
            "time", "rule", "path", "size", "action", "result", "dry_run",
        ] {
            assert!(line.get(field).is_some(), "{field}");
        }
    }
    // The plan was consumed: the same preview cannot run twice.
    assert_eq!(
        code(clean::run_cleanup(&cx.state, &p.plan_id, &[0], &[])),
        ErrorCode::Rejected
    );
    assert!(!cx.state.lock_cleanup_run().is_some());
}

// ---- REQ-027: dry run ---------------------------------------------------------------------------

#[test]
fn req027_a_dry_run_reports_without_touching_and_keeps_the_plan() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let before = snapshot(cx.tree.root());
    let dry = clean::dry_run(&cx.state, &p.plan_id).expect("dry run");
    assert!(dry.dry_run);
    assert_eq!(dry.items.len(), 2);
    assert!(dry.items.iter().all(|i| i.result == "dry_run"));
    assert_eq!(snapshot(cx.tree.root()), before);
    assert!(cx.backend.file_calls().is_empty());
    assert_eq!(cx.state.plans.len(), 1, "the real run still needs the plan");
    let lines = oplog_lines(&cx);
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| l["dry_run"] == true));
    assert_eq!(
        code(clean::dry_run(
            &cx.state,
            "0123456789abcdef0123456789abcdef"
        )),
        ErrorCode::Rejected
    );
}

// ---- REQ-050: the native second confirmation ------------------------------------------------------

#[test]
fn req050_permanent_delete_with_the_dialog_on_cancel_or_without_the_box_deletes_nothing() {
    for answer in [DialogAnswer::CANCELLED, BUTTON_ONLY] {
        let cx = cx(vec![answer]);
        let scan_id = scan(&cx, "C");
        let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
        let before = snapshot(cx.tree.root());
        let crash = id_of(&p, "crashdumps");
        let error = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[crash])
            .expect_err("must not run");
        assert_eq!(error.code, ErrorCode::Cancelled, "{answer:?}");
        assert_eq!(snapshot(cx.tree.root()), before, "{answer:?}");
        assert!(cx.backend.file_calls().is_empty(), "the engine was reached");
        assert!(oplog_lines(&cx).is_empty());
        assert_eq!(cx.state.plans.len(), 1, "the plan stays for a retry");
        // The dialog opened once, from Rust, with the numbers of the stored plan.
        let shown = cx.dialog.shown.lock().unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].cancel, "Cancelar");
        assert!(shown[0].checkbox.is_some());
        assert!(
            shown[0].content.contains("1 elemento"),
            "{}",
            shown[0].content
        );
        assert!(!cx.state.lock_cleanup_run().is_some());
    }
}

#[test]
fn req050_a_revisar_candidate_in_permanent_ids_is_rejected_before_any_dialog() {
    let cx = cx(vec![YES]);
    let scan_id = scan(&cx, "C");
    // `pnpm-store-prune` is a `revisar` rule: the seed never offers a permanent delete for it.
    let p = preview(&cx, scan_id, &["crashdumps", "pnpm-store-prune"]);
    let before = snapshot(cx.tree.root());
    let revisar = id_of(&p, "pnpm-store-prune");
    let error =
        clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[revisar]).expect_err("rejected");
    assert_eq!(error.code, ErrorCode::Rejected);
    assert_eq!(snapshot(cx.tree.root()), before);
    assert!(cx.backend.file_calls().is_empty());
    assert_eq!(cx.dialog.count(), 0);
}

#[test]
fn req050_after_the_native_dialog_only_the_permanent_ids_go_to_permanent_delete() {
    let cx = cx(vec![YES]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let crash = id_of(&p, "crashdumps");
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[crash]).expect("run");
    assert_eq!(report.items.len(), 2);
    let calls = cx.backend.file_calls();
    let by_rule = |rule: &str| calls.iter().find(|c| c.0 == rule).cloned().expect("call");
    assert_eq!(
        by_rule("crashdumps"),
        ("crashdumps".into(), "PermanentDelete".into(), true)
    );
    assert_eq!(
        by_rule("d3d-shader-cache"),
        ("d3d-shader-cache".into(), "Recycle".into(), false)
    );
    assert_eq!(cx.dialog.count(), 1);
}

#[test]
fn req050_the_real_engine_deletes_for_good_only_what_was_confirmed() {
    let cx = cx(vec![YES]);
    cx.backend.real_engine.store(true, Ordering::SeqCst);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let crash = id_of(&p, "crashdumps");
    let d3d = id_of(&p, "d3d-shader-cache");
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &[crash], &[crash]).expect("real run");
    assert_eq!(report.items.len(), 1, "{report:?}");
    assert_eq!(report.items[0].result, "freed", "{report:?}");
    assert!(report.freed_bytes >= 150_000);
    // REQ-028/REQ-030 (T19 H2): `crashdumps` has no wildcard, so its candidate is the rule root:
    // the contents go, the folder itself stays.
    let crash_dir = cx.tree.path(CRASH);
    assert!(crash_dir.is_dir(), "the rule root stays");
    assert_eq!(
        std::fs::read_dir(&crash_dir).expect("read root").count(),
        0,
        "the confirmed contents are gone"
    );
    assert!(
        cx.tree.path(&format!(r"{D3D}\c.bin")).exists(),
        "the other item stays"
    );
    assert!(cx.tree.path(r"Users\usuario\Documents\nota.txt").exists());
    assert_eq!(oplog_lines(&cx).len(), 1);
    // A second order for the same plan is gone with it.
    assert_eq!(
        code(clean::run_cleanup(&cx.state, &p.plan_id, &[d3d], &[])),
        ErrorCode::Rejected
    );
}

// ---- REQ-078: one cleanup at a time ---------------------------------------------------------------

#[test]
fn req078_run_cleanup_with_the_mutex_held_is_busy_and_touches_nothing() {
    let cx = cx(vec![YES]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let crash = id_of(&p, "crashdumps");
    let before = snapshot(cx.tree.root());
    while_mutex_is_held(&cx, || {
        assert_eq!(clean::get_cleanup_busy(&cx.state), Ok(true));
        assert_eq!(
            code(clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[])),
            ErrorCode::Busy
        );
        // With a permanent id the dialog is not even shown.
        assert_eq!(
            code(clean::run_cleanup(
                &cx.state,
                &p.plan_id,
                &all_ids(&p),
                &[crash]
            )),
            ErrorCode::Busy
        );
        assert_eq!(code(clean::dry_run(&cx.state, &p.plan_id)), ErrorCode::Busy);
        assert_eq!(
            code(clean::empty_recycle_bin(&cx.state, "C")),
            ErrorCode::Busy
        );
        assert_eq!(code(get_oplog(&cx.state, None, 0, 10)), ErrorCode::Busy);
    });
    assert_eq!(snapshot(cx.tree.root()), before);
    assert!(cx.backend.file_calls().is_empty());
    assert_eq!(cx.dialog.count(), 0);
    assert_eq!(cx.backend.bin.emptied.load(Ordering::SeqCst), 0);
    assert!(oplog_lines(&cx).is_empty());
    // Busy keeps the plan, and once the mutex is free the same order runs.
    assert_eq!(clean::get_cleanup_busy(&cx.state), Ok(false));
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run after release");
}

// Security review T23 A2: deleting local data takes the cleanup mutex.
#[test]
fn deleting_local_data_with_the_mutex_held_is_busy_and_deletes_nothing() {
    use crate::ipc::app;
    let cx = cx(vec![]);
    let marker = cx.data.path().join("operations").join("marker.txt");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, b"x").unwrap();
    while_mutex_is_held(&cx, || {
        assert_eq!(code(app::delete_local_data(&cx.state)), ErrorCode::Busy);
    });
    assert!(marker.exists());
    app::delete_local_data(&cx.state).expect("free mutex deletes");
    assert!(!marker.exists());
}

#[test]
fn cancel_cleanup_stops_the_items_that_have_not_started() {
    let cx = cx(vec![]);
    assert_eq!(code(clean::cancel_cleanup(&cx.state)), ErrorCode::NotFound);
    let scan_id = scan(&cx, "C");
    let p = preview(
        &cx,
        scan_id,
        &["crashdumps", "d3d-shader-cache", "pnpm-store-prune"],
    );
    let (started_tx, started_rx) = channel();
    let (go_tx, go_rx) = channel();
    *cx.backend.hook.lock().unwrap() = Some(Hook {
        started: started_tx,
        go: Mutex::new(go_rx),
    });
    let runner = {
        let state = Arc::clone(&cx.state);
        let (plan, ids) = (p.plan_id.clone(), all_ids(&p));
        thread::spawn(move || clean::run_cleanup(&state, &plan, &ids, &[]))
    };
    started_rx
        .recv_timeout(WAIT)
        .expect("the first item started");
    // Another command, in the middle of the run, sees it is busy.
    assert_eq!(clean::get_cleanup_busy(&cx.state), Ok(true));
    assert_eq!(
        code(clean::run_cleanup(&cx.state, &p.plan_id, &[0], &[])),
        ErrorCode::Busy
    );
    clean::cancel_cleanup(&cx.state).expect("cancel");
    go_tx.send(()).unwrap();
    let report = runner.join().expect("thread").expect("report");
    assert!(report.cancelled);
    let results: Vec<&str> = report.items.iter().map(|i| i.result.as_str()).collect();
    assert_eq!(
        results,
        ["moved_to_recycle_bin", "not_started", "not_started"]
    );
    assert_eq!(cx.backend.file_calls().len(), 1);
    assert_eq!(clean::get_cleanup_busy(&cx.state), Ok(false));
}

// ---- closing the window while something runs (audit 0.8.1, REQ-019) ---------------------------------

/// A cleanup of two items stopped in the first one, asked to close with `answer`: whether the
/// window closes, whether it waited for the item, and the report.
fn close_while_cleaning(
    answer: DialogAnswer,
) -> (Arc<ScriptedDialog>, bool, clean::CleanReportDto) {
    let cx = cx(vec![answer]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    let (started_tx, started_rx) = channel();
    let (go_tx, go_rx) = channel();
    *cx.backend.hook.lock().unwrap() = Some(Hook {
        started: started_tx,
        go: Mutex::new(go_rx),
    });
    let state = Arc::clone(&cx.state);
    let (plan, ids) = (p.plan_id.clone(), all_ids(&p));
    let runner = thread::spawn(move || clean::run_cleanup(&state, &plan, &ids, &[]));
    started_rx.recv_timeout(WAIT).expect("started");
    let state = Arc::clone(&cx.state);
    let (closes_tx, closes_rx) = channel();
    let asker = thread::spawn(move || {
        let closes = crate::window::ask_to_stop(&state, crate::state::RunKind::Cleanup);
        closes_tx.send(closes).unwrap();
    });
    if answer.primary {
        // The item in progress has not ended: the window is still there.
        let early = closes_rx.recv_timeout(std::time::Duration::from_millis(300));
        assert!(early.is_err(), "it closed in the middle of an item");
        go_tx.send(()).unwrap();
    }
    let closes = closes_rx.recv_timeout(WAIT).expect("answer");
    if !answer.primary {
        go_tx.send(()).unwrap();
    } else {
        assert!(cx.state.lock_cleanup_run().is_none());
    }
    asker.join().unwrap();
    let report = runner.join().expect("thread").expect("report");
    (Arc::clone(&cx.dialog), closes, report)
}

#[test]
fn stopping_to_close_waits_for_the_item_in_progress_and_starts_no_other() {
    let (dialog, closes, report) = close_while_cleaning(YES);
    assert!(closes && report.cancelled);
    let results: Vec<&str> = report.items.iter().map(|i| i.result.as_str()).collect();
    assert_eq!(results, ["moved_to_recycle_bin", "not_started"]);
    let shown = dialog.shown.lock().unwrap();
    assert_eq!(shown[0].instruction, "Hay una limpieza en curso");
    assert_eq!(shown[0].primary, "Parar y cerrar");
    assert_eq!(shown[0].cancel, "Seguir limpiando");
}

#[test]
fn going_on_with_the_cleanup_keeps_the_window_and_cancels_nothing() {
    let (_, closes, report) = close_while_cleaning(DialogAnswer::CANCELLED);
    assert!(!closes && !report.cancelled);
    assert!(
        report
            .items
            .iter()
            .all(|i| i.result == "moved_to_recycle_bin")
    );
}

#[test]
fn closing_during_an_admin_rule_says_it_ends_alone_and_does_not_wait_for_it() {
    use crate::state::RunKind;
    let cx = cx(vec![YES]);
    let cancel = spacewise_cleaner::engine::CancelToken::new();
    let _slot = clean::RunSlot::take_as(&cx.state, RunKind::Elevated, &cancel).expect("slot");
    assert!(crate::window::ask_to_stop(&cx.state, RunKind::Elevated));
    assert!(cancel.is_cancelled());
    let shown = cx.dialog.shown.lock().unwrap();
    assert!(shown[0].content.contains("terminará sola"));
}

// ---- REQ-076: unknown tools ----------------------------------------------------------------------

fn command_cx(answers: Vec<DialogAnswer>, reason: &str) -> (Cx, clean::PreviewDto) {
    let cx = cx(answers);
    *cx.backend.preview.lock().unwrap() = Some(unknown_tool_launch(reason));
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "uv-cache"]);
    (cx, p)
}

#[test]
fn req076_the_preview_shows_the_verification_state_of_a_command() {
    let (_cx, p) = command_cx(vec![], "versión fuera de la tabla");
    let uv = p
        .items
        .iter()
        .find(|i| i.rule_id == "uv-cache")
        .expect("uv");
    assert_eq!(uv.action, "command");
    let command = uv.command.as_ref().expect("command");
    assert_eq!(command.verification, "unknown");
    assert_eq!(command.reason.as_deref(), Some("versión fuera de la tabla"));
    assert_eq!(command.sha256.as_deref(), Some(SHA));
    assert!(command.command_line.contains("cache prune"));
}

fn tool_missing(cx: &Cx) {
    *cx.backend.preview.lock().unwrap() = Some(Preview::Guide(
        spacewise_cleaner::command::GuideReason("uv no está instalado".to_owned()),
    ));
}

#[test]
fn req076_a_tool_that_is_not_installed_never_enters_a_plan() {
    let cx = cx(vec![]);
    tool_missing(&cx);
    let scan_id = scan(&cx, "C");
    let uv = candidate(&cx, scan_id, "uv-cache");
    // The review still opens to say why, but with nothing in it and no stored plan.
    let p = clean::build_preview(&cx.state, scan_id, &[uv]).expect("preview");
    assert!(p.items.is_empty());
    assert_eq!(p.total_bytes, 0);
    assert_eq!(p.plan_id, "");
    assert_eq!(p.skipped.len(), 1);
    assert_eq!(p.skipped[0].candidate_id, uv);
    assert_eq!(p.skipped[0].reason, "tool_not_found");
    assert!(cx.state.plans.is_empty());
    assert_eq!(
        code(clean::dry_run(&cx.state, &p.plan_id)),
        ErrorCode::Rejected
    );
}

#[test]
fn a_missing_tool_skips_its_rule_and_the_preview_keeps_the_others() {
    // Bug of 0.1 to 0.3: `pip` not found made the whole review fail and it never opened.
    let cx = cx(vec![]);
    tool_missing(&cx);
    let scan_id = scan(&cx, "C");
    let crash = candidate(&cx, scan_id, "crashdumps");
    let uv = candidate(&cx, scan_id, "uv-cache");
    let d3d = candidate(&cx, scan_id, "d3d-shader-cache");
    let p = clean::build_preview(&cx.state, scan_id, &[crash, uv, d3d]).expect("preview");
    let rules: Vec<&str> = p.items.iter().map(|i| i.rule_id.as_str()).collect();
    assert_eq!(rules, ["crashdumps", "d3d-shader-cache"]);
    // Each item keeps the candidate it came from, even after the skipped one.
    assert_eq!(p.items[0].candidate_id, crash);
    assert_eq!(p.items[1].candidate_id, d3d);
    assert_eq!(
        p.total_bytes,
        p.items.iter().map(|i| i.size_on_disk).sum::<u64>()
    );
    assert_eq!(p.skipped.len(), 1);
    let skipped = &p.skipped[0];
    assert_eq!(skipped.candidate_id, uv);
    assert_eq!(skipped.rule_id, "uv-cache");
    assert_eq!(skipped.reason, "tool_not_found");
    assert_eq!(skipped.tool, "uv");
    let json = serde_json::to_value(&p).expect("json");
    assert_eq!(json["skipped"][0]["tool"], "uv");

    // The plan holds only the others: the dry run and the run go through without the tool.
    let dry = clean::dry_run(&cx.state, &p.plan_id).expect("dry run");
    assert_eq!(dry.items.len(), 2);
    assert!(dry.items.iter().all(|i| i.rule_id != "uv-cache"));
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    assert_eq!(report.items.len(), 2);
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn a_preview_with_every_tool_found_lists_nothing_as_skipped() {
    let (_cx, p) = command_cx(vec![], "x");
    assert!(p.skipped.is_empty());
    let json = serde_json::to_value(&p).expect("json");
    assert!(json.get("skipped").is_none());
}

#[test]
fn req076_confirm_unknown_tool_with_foreign_ids_is_rejected_and_saves_nothing() {
    let (cx, p) = command_cx(vec![BUTTON_ONLY], "versión fuera de la tabla");
    let crash = id_of(&p, "crashdumps");
    let uv = id_of(&p, "uv-cache");
    for (plan, tool) in [
        (p.plan_id.as_str(), 99_u32),
        (p.plan_id.as_str(), u32::MAX),
        // A file item is not a tool.
        (p.plan_id.as_str(), crash),
        ("0123456789abcdef0123456789abcdef", uv),
        ("", uv),
    ] {
        assert_eq!(
            code(clean::confirm_unknown_tool(&cx.state, plan, tool)),
            ErrorCode::Rejected,
            "{plan} {tool}"
        );
    }
    assert_eq!(cx.dialog.count(), 0, "a bad id must not open a dialog");
    assert!(!cx.backend.approvals.path().exists());
}

#[test]
fn req076_confirm_unknown_tool_with_valid_ids_saves_the_approval_bound_to_the_plan_hash() {
    let (cx, p) = command_cx(vec![BUTTON_ONLY], "versión fuera de la tabla");
    let uv = id_of(&p, "uv-cache");
    clean::confirm_unknown_tool(&cx.state, &p.plan_id, uv).expect("approved");
    let digest = parse_hex(SHA).expect("digest");
    assert!(cx.backend.approvals.is_approved(&digest));
    let other = parse_hex(&"ab".repeat(32)).expect("other digest");
    assert!(!cx.backend.approvals.is_approved(&other), "only that hash");
    // The dialog showed the path, the hash and the reason taken from the plan.
    let shown = cx.dialog.shown.lock().unwrap();
    assert_eq!(shown.len(), 1);
    for part in [r"C:\Herramientas\uv.exe", SHA, "versión fuera de la tabla"] {
        assert!(shown[0].content.contains(part), "{part}");
    }
    assert_eq!(shown[0].cancel, "Cancelar");
}

#[test]
fn req076_confirm_unknown_tool_with_the_dialog_on_cancel_saves_nothing() {
    let (cx, p) = command_cx(vec![DialogAnswer::CANCELLED], "versión fuera de la tabla");
    let uv = id_of(&p, "uv-cache");
    assert_eq!(
        code(clean::confirm_unknown_tool(&cx.state, &p.plan_id, uv)),
        ErrorCode::Cancelled
    );
    assert!(
        !cx.backend
            .approvals
            .is_approved(&parse_hex(SHA).expect("digest"))
    );
    assert!(!cx.backend.approvals.path().exists());
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn req076_a_verified_tool_does_not_ask_for_an_approval() {
    let cx = cx(vec![BUTTON_ONLY]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["uv-cache"]);
    assert_eq!(
        code(clean::confirm_unknown_tool(&cx.state, &p.plan_id, 0)),
        ErrorCode::Rejected
    );
    assert_eq!(cx.dialog.count(), 0);
}

// ---- Recycle Bin (REQ-029) ------------------------------------------------------------------------

#[test]
fn req029_emptying_the_recycle_bin_has_its_own_confirmation() {
    let cx = cx(vec![DialogAnswer::CANCELLED, BUTTON_ONLY]);
    assert_eq!(
        code(clean::empty_recycle_bin(&cx.state, "C")),
        ErrorCode::Cancelled
    );
    assert_eq!(cx.backend.bin.emptied.load(Ordering::SeqCst), 0);
    let done = clean::empty_recycle_bin(&cx.state, "C").expect("emptied");
    assert_eq!((done.bytes, done.items), (4096, 3));
    assert_eq!(cx.backend.bin.emptied.load(Ordering::SeqCst), 1);
    let lines = oplog_lines(&cx);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["action"], "empty_recycle_bin");
    let shown = cx.dialog.shown.lock().unwrap();
    assert!(
        shown[1].content.contains("3 elemento"),
        "{}",
        shown[1].content
    );
}

// ---- REQ-034: the log ----------------------------------------------------------------------------------

#[test]
fn req034_export_oplog_writes_where_the_save_dialog_says_and_cancel_writes_nothing() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");

    // Cancel: the dialog was shown, nothing was written anywhere.
    let out_dir = tempfile::tempdir().expect("out");
    let target = out_dir.path().join("elegido.jsonl");
    let none = clean::export_oplog(&cx.state).expect("cancelled");
    assert!(!none.exported && none.lines == 0);
    assert_eq!(*cx.save.calls.lock().unwrap(), 1);
    assert!(
        std::fs::read_dir(out_dir.path())
            .expect("dir")
            .next()
            .is_none()
    );

    // The path comes from the dialog double, not from the command.
    *cx.save.target.lock().unwrap() = Some(target.clone());
    let done = clean::export_oplog(&cx.state).expect("exported");
    assert!(done.exported);
    assert_eq!(done.lines, 2);
    let text = std::fs::read_to_string(&target).expect("file");
    assert_eq!(text.lines().count(), 2);
    for line in text.lines() {
        serde_json::from_str::<serde_json::Value>(line).expect("valid line");
    }
}

#[test]
fn req034_export_oplog_refuses_the_log_folder_and_respects_the_mutex() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps"]);
    clean::run_cleanup(&cx.state, &p.plan_id, &[0], &[]).expect("run");
    let log_before = std::fs::read_to_string(cx.backend.oplog.file_path(0)).expect("log");
    // The user picks the log file itself: it must not be truncated.
    *cx.save.target.lock().unwrap() = Some(cx.backend.oplog.file_path(0));
    assert_eq!(
        code(clean::export_oplog(&cx.state)),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        std::fs::read_to_string(cx.backend.oplog.file_path(0)).expect("log"),
        log_before
    );
    // Mutex held: nothing is created at the destination.
    let out = cx.data.path().join("salida.jsonl");
    *cx.save.target.lock().unwrap() = Some(out.clone());
    while_mutex_is_held(&cx, || {
        assert_eq!(code(clean::export_oplog(&cx.state)), ErrorCode::Busy);
    });
    assert!(!out.exists());
}

// ---- REQ-061: a panic in a cleanup command ---------------------------------------------------------------

#[test]
fn req061_a_panic_while_cleaning_is_an_error_and_the_app_goes_on() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    cx.backend.panic_in_executor.store(true, Ordering::SeqCst);
    let before = snapshot(cx.tree.root());
    let result: Result<_, IpcError> =
        guard::run(|| clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]));
    assert_eq!(result.expect_err("panic").code, ErrorCode::Internal);
    assert_eq!(snapshot(cx.tree.root()), before);
    // The run slot and the mutex were released while unwinding, and the plan is still there.
    cx.backend.panic_in_executor.store(false, Ordering::SeqCst);
    assert_eq!(clean::get_cleanup_busy(&cx.state), Ok(false));
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("the app keeps working");
}

// ---- review: no command takes a path, a hash or a flag -------------------------------------------------------

#[test]
fn req026_no_cleanup_command_has_a_path_hash_or_rule_argument() {
    const COMMANDS_RS: &str = include_str!("../commands.rs");
    let expected: [(&str, &[&str]); 13] = [
        ("build_preview", &["scan_id", "candidate_ids"]),
        (
            "get_plan_files",
            &["plan_id", "item_id", "query", "offset", "limit"],
        ),
        ("dry_run", &["plan_id"]),
        (
            "run_cleanup",
            &["plan_id", "candidate_ids", "permanent_ids"],
        ),
        ("cancel_cleanup", &[]),
        ("confirm_unknown_tool", &["plan_id", "tool_id"]),
        ("list_approved_tools", &[]),
        ("revoke_approved_tool", &["approval_id"]),
        ("get_recycle_bin", &["letter"]),
        ("empty_recycle_bin", &["letter"]),
        ("get_oplog", &["letter", "offset", "limit"]),
        ("export_oplog", &[]),
        ("get_cleanup_busy", &[]),
    ];
    for (name, args) in expected {
        let after = COMMANDS_RS
            .split(&format!("pub fn {name}"))
            .nth(1)
            .unwrap_or_else(|| panic!("{name} not found"));
        let signature = after.split(") ->").next().expect("signature");
        let signature = signature.replace("State<'_, AppState>", "STATE");
        let params: Vec<&str> = signature
            .split('(')
            .nth(1)
            .expect("params")
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty() && !p.starts_with("state:") && !p.starts_with("app:"))
            .map(|p| p.split(':').next().expect("name").trim())
            .collect();
        assert_eq!(params, args, "{name}");
        for param in &params {
            for forbidden in [
                "path",
                "hash",
                "sha",
                "rule",
                "pattern",
                "command",
                "flag",
                "confirmed",
                "dest",
            ] {
                assert!(!param.contains(forbidden), "{name}({param})");
            }
        }
    }
}

fn task(id: &str) -> TaskDefinition {
    TaskDefinition::new(
        id,
        Path::new(r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe"),
        Schedule::Weekly {
            days: vec![Weekday::Friday],
            hour: 8,
            minute: 0,
        },
    )
    .unwrap()
}

fn state_mut(cx: &mut Cx) -> &mut AppState {
    Arc::get_mut(&mut cx.state).expect("state not shared yet")
}

/// A `Cx` whose Task Scheduler is the in-memory double (never the real one).
fn with_fake_tasks() -> (Cx, Arc<FakeScheduler>) {
    let mut cx = cx(vec![]);
    let fake = Arc::new(FakeScheduler::new());
    state_mut(&mut cx).scheduler = Arc::clone(&fake) as Arc<dyn TaskScheduler + Send + Sync>;
    (cx, fake)
}

// ---- "Borrar datos locales" also removes the current user's tasks (decision of 2026-12-02) -----

/// A scheduler whose folder cannot be opened: listing it fails as a whole.
struct Untrusted;

impl TaskScheduler for Untrusted {
    fn upsert(&self, _: &TaskDefinition) -> spacewise_scheduler::Result<()> {
        unreachable!("not used")
    }
    fn get(&self, _: &str) -> spacewise_scheduler::Result<Option<TaskDefinition>> {
        unreachable!("not used")
    }
    fn list(&self) -> spacewise_scheduler::Result<Vec<spacewise_scheduler::TaskEntry>> {
        Err(spacewise_scheduler::SchedulerError::UntrustedFolder {
            folder: r"Spacewise\S-1".to_owned(),
            owner: "S-1-5-21-9".to_owned(),
        })
    }
    fn delete(&self, _: &str) -> spacewise_scheduler::Result<bool> {
        unreachable!("not used")
    }
    fn remove_all(&self) -> spacewise_scheduler::Result<spacewise_scheduler::RemoveReport> {
        unreachable!("not used")
    }
}

#[test]
fn delete_local_data_removes_the_users_tasks_and_never_another_users() {
    let (mut cx, fake) = with_fake_tasks();
    state_mut(&mut cx).cli_path = Some(task("x").command);
    fake.plant(OWN_FOLDER, &task("one"));
    fake.plant(OWN_FOLDER, &task("two"));
    let other = r"Spacewise\S-1-5-21-1000-2000-3000-1002";
    fake.plant_as(other, &task("theirs"), OTHER_USER_SID);

    let report = crate::ipc::app::delete_local_data(&cx.state).expect("delete");
    assert_eq!(report.tasks_removed, 2, "{report:?}");
    assert_eq!(report.tasks_failed_count, 0, "{report:?}");
    assert!(!fake.has_folder(OWN_FOLDER));
    assert_eq!(fake.names(other), vec!["theirs".to_owned()]);
}

// REQ-018 of the 0.8.1 review: the tasks of another copy of the same user stay, whether its CLI
// exists or not; the ones of tasks.json go even when they point elsewhere.
#[test]
fn delete_local_data_leaves_the_tasks_of_another_copy() {
    use spacewise_cleaner::env::CleanEnv;
    use spacewise_cleaner::scheduled_store::{ScheduledStore, ScheduledTask};
    let elsewhere = |id: &str| {
        TaskDefinition::new(
            id,
            Path::new(r"D:\Tools\Spacewise\spacewise-cli.exe"),
            Schedule::Daily { hour: 8, minute: 0 },
        )
        .unwrap()
    };
    let (mut cx, fake) = with_fake_tasks();
    state_mut(&mut cx).cli_path = Some(task("x").command);
    ScheduledStore::new(&CleanEnv::new(cx.state.data_dir.root()))
        .save_tasks(&[ScheduledTask::new("moved", &["crashdumps"])])
        .unwrap();
    fake.plant(OWN_FOLDER, &task("one"));
    fake.plant(OWN_FOLDER, &elsewhere("moved"));
    fake.plant(OWN_FOLDER, &elsewhere("theirs"));

    let report = crate::ipc::app::delete_local_data(&cx.state).expect("delete");
    assert_eq!(report.tasks_removed, 2, "{report:?}");
    assert_eq!(report.tasks_failed_count, 0, "{report:?}");
    assert_eq!(fake.names(OWN_FOLDER), vec!["theirs".to_owned()]);
}

#[test]
fn delete_local_data_goes_on_and_reports_when_a_task_cannot_be_removed() {
    let (mut cx, fake) = with_fake_tasks();
    state_mut(&mut cx).cli_path = Some(task("x").command);
    fake.plant(OWN_FOLDER, &task("one"));
    fake.plant(OWN_FOLDER, &task("stuck"));
    fake.fail_on("stuck");

    let report = crate::ipc::app::delete_local_data(&cx.state).expect("data deletion goes on");
    assert_eq!(report.tasks_removed, 1, "{report:?}");
    assert!(report.tasks_failed_count >= 1, "{report:?}");
    assert!(
        report.tasks_failed.iter().any(|m| m.starts_with("stuck")),
        "{report:?}"
    );
    assert_eq!(report.failed_count, 0, "the data folder was still emptied");
}

#[test]
fn delete_local_data_reports_a_scheduler_folder_that_cannot_be_opened() {
    let mut cx = cx(vec![]);
    state_mut(&mut cx).scheduler = Arc::new(Untrusted);
    let report = crate::ipc::app::delete_local_data(&cx.state).expect("data deletion goes on");
    assert_eq!(report.tasks_removed, 0);
    assert_eq!(report.tasks_failed_count, 1, "{report:?}");
    assert!(report.tasks_failed[0].contains("not used"), "{report:?}");
}

// ---- REQ-097: an exclusion saved after the scan takes the path out of the preview -------------

#[test]
fn req097_an_excluded_candidate_disappears_from_the_preview() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let crash = candidate(&cx, scan_id, "crashdumps");
    let d3d = candidate(&cx, scan_id, "d3d-shader-cache");
    let crash_path = cx.tree.root().join(CRASH).to_string_lossy().into_owned();
    cx.state.lock_settings().settings.exclusions = vec![crash_path.to_lowercase()];

    let p = clean::build_preview(&cx.state, scan_id, &[crash, d3d]).expect("preview");
    assert!(!p.items.is_empty());
    assert!(p.items.iter().all(|i| i.rule_id != "crashdumps"), "{p:?}");
    assert!(p.items.iter().all(|i| i.candidate_id == d3d), "{p:?}");
    assert_eq!(
        code(clean::build_preview(&cx.state, scan_id, &[crash])),
        ErrorCode::Rejected
    );

    // A wildcard over the whole profile takes both out.
    cx.state.lock_settings().settings.exclusions = vec![r"%USERPROFILE%\**".to_owned()];
    assert_eq!(
        code(clean::build_preview(&cx.state, scan_id, &[crash, d3d])),
        ErrorCode::Rejected
    );
}

// ---- REQ-030 with REQ-097: the list, the preview and the report agree on what can go ----------

#[test]
fn req097_excluded_and_protected_entries_inside_a_candidate_count_once_everywhere() {
    let cx = cx(vec![]);
    // On top of `a.dmp` and `b.dmp` (150 000 bytes that can go): an excluded folder holding a
    // protected `.env`, and a protected `.git` holding an excluded folder.
    for (rel, len) in [
        (format!(r"{CRASH}\notes\n.txt"), 20_000_usize),
        (format!(r"{CRASH}\keep\big.bin"), 300_000),
        (format!(r"{CRASH}\keep\.env"), 50_000),
        (format!(r"{CRASH}\proj\.git\pack.bin"), 400_000),
        (format!(r"{CRASH}\proj\.git\objects\o.bin"), 100_000),
    ] {
        cx.tree.file(&rel, &vec![7u8; len]).expect("file");
    }
    let crash_root = cx.tree.root().join(CRASH).to_string_lossy().to_lowercase();
    cx.state.lock_settings().settings.exclusions = vec![
        format!(r"{crash_root}\keep"),
        format!(r"{crash_root}\proj\.git\objects"),
    ];
    let scan_id = scan(&cx, "C");
    let page = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    let listed = page
        .items
        .iter()
        .find(|c| c.rule_id == "crashdumps")
        .expect("crashdumps candidate");
    // Only `a.dmp`, `b.dmp` and `notes\n.txt` can go.
    assert_eq!(listed.logical_bytes, 170_000, "{listed:?}");
    assert_eq!(listed.files, 3, "{listed:?}");
    // On disk each file takes whole clusters; nowhere near the 850 000 bytes left in place.
    assert!(listed.freeable_bytes >= 170_000, "{listed:?}");
    assert!(listed.freeable_bytes < 170_000 + 3 * 65_536, "{listed:?}");

    let p = preview(&cx, scan_id, &["crashdumps"]);
    assert_eq!(p.items.len(), 1);
    assert_eq!(p.items[0].size_on_disk, listed.freeable_bytes, "{p:?}");
    assert_eq!(p.total_bytes, listed.freeable_bytes);
    let dry = clean::dry_run(&cx.state, &p.plan_id).expect("dry run");
    assert_eq!(dry.items.len(), 1);
    assert_eq!(dry.items[0].size_on_disk, listed.freeable_bytes, "{dry:?}");
}

// ---- REQ-097: an exclusion saved after the scan recomputes the estimates without a new scan ---

/// Saves `exclusions` through the command and returns the events it sent.
fn save_exclusions(cx: &Cx, exclusions: Vec<String>) -> Vec<RecommendationsChangedEvent> {
    let mut settings = crate::ipc::app::get_settings(&cx.state).settings;
    settings.exclusions = exclusions;
    let events = Mutex::new(Vec::new());
    crate::ipc::app::set_settings_notify(&cx.state, &settings, &|event| {
        events.lock().unwrap().push(event.clone());
    })
    .expect("save");
    events.into_inner().unwrap()
}

/// The page with the node ids blanked: two scans of the same tree may number nodes differently.
fn comparable(page: &read::RecommendationsPage) -> (u64, Vec<read::CandidateDto>) {
    let items = page
        .items
        .iter()
        .cloned()
        .map(|mut c| {
            c.node_id = 0;
            c
        })
        .collect();
    (page.total_freeable_bytes, items)
}

fn crashdumps(page: &read::RecommendationsPage) -> &read::CandidateDto {
    page.items
        .iter()
        .find(|c| c.rule_id == "crashdumps")
        .expect("crashdumps candidate")
}

#[test]
fn req097_an_exclusion_saved_after_the_scan_recomputes_the_estimates_like_a_new_scan() {
    let cx = cx(vec![]);
    // On top of `a.dmp` and `b.dmp` (150 000 bytes): a folder the user will exclude.
    for (rel, len) in [
        (format!(r"{CRASH}\keep\big.bin"), 300_000_usize),
        (format!(r"{CRASH}\keep\more.bin"), 40_000),
    ] {
        cx.tree.file(&rel, &vec![7u8; len]).expect("file");
    }
    let scan_id = scan(&cx, "C");
    let before = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    assert_eq!(crashdumps(&before).logical_bytes, 490_000);
    assert_eq!(crashdumps(&before).files, 4);
    let old = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    assert_eq!(
        old.items[0].size_on_disk,
        crashdumps(&before).freeable_bytes
    );

    let keep = format!(
        r"{}\keep",
        cx.tree.root().join(CRASH).to_string_lossy().to_lowercase()
    );
    let events = save_exclusions(&cx, vec![keep.clone()]);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].scan_id, scan_id);

    // The list follows the exclusion right away, on the same scan.
    let after = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    let crash = crashdumps(&after);
    assert_eq!(crash.logical_bytes, 150_000, "{crash:?}");
    assert_eq!(crash.files, 2, "{crash:?}");
    assert!(after.total_freeable_bytes < before.total_freeable_bytes);
    // The event maps every old id to the id of the same candidate now.
    assert_eq!(events[0].ids.len(), before.items.len());
    for (old_id, new_id) in events[0].ids.iter().enumerate() {
        let new_id = new_id.expect("every candidate stays") as usize;
        assert_eq!(after.items[new_id].rule_id, before.items[old_id].rule_id);
        assert_eq!(after.items[new_id].path, before.items[old_id].path);
    }

    // A preview built before can neither run, nor be dry-run, nor approved for a task.
    assert_eq!(
        code(clean::dry_run(&cx.state, &old.plan_id)),
        ErrorCode::Rejected
    );
    assert_eq!(
        code(clean::run_cleanup(
            &cx.state,
            &old.plan_id,
            &all_ids(&old),
            &[]
        )),
        ErrorCode::Rejected
    );
    assert!(cx.backend.file_calls.lock().unwrap().is_empty());
    assert!(
        cx.state
            .plans
            .get(&spacewise_cleaner::plan::PlanId::from_ui(&old.plan_id))
            .is_none()
    );
    // A new preview shows the new figure.
    let p = preview(&cx, scan_id, &["crashdumps"]);
    assert_eq!(p.items[0].size_on_disk, crash.freeable_bytes, "{p:?}");

    // Saving the same list again changes nothing and keeps the preview.
    assert!(save_exclusions(&cx, vec![keep.clone()]).is_empty());
    assert!(clean::dry_run(&cx.state, &p.plan_id).is_ok());

    // Exactly what a new scan with that exclusion gives.
    let fresh_id = scan(&cx, "C");
    let fresh = read::get_recommendations(&cx.state, fresh_id, 0, 500).expect("page");
    assert_eq!(comparable(&after), comparable(&fresh));

    // Removing the exclusion brings the estimate back, also on a scan made with it.
    let events = save_exclusions(&cx, Vec::new());
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].scan_id, fresh_id);
    let back = read::get_recommendations(&cx.state, fresh_id, 0, 500).expect("page");
    assert_eq!(comparable(&back), comparable(&before));
    assert_eq!(crashdumps(&back).logical_bytes, 490_000);
}

#[test]
fn req097_an_exclusion_over_a_whole_candidate_takes_it_out_and_remaps_the_others() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let before = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    let crash_id = crashdumps(&before).id as usize;
    let crash_path = cx.tree.root().join(CRASH).to_string_lossy().to_lowercase();

    let events = save_exclusions(&cx, vec![crash_path]);
    assert_eq!(events.len(), 1, "{events:?}");
    let after = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    assert!(after.items.iter().all(|c| c.rule_id != "crashdumps"));
    assert_eq!(after.items.len() + 1, before.items.len());
    assert_eq!(events[0].ids[crash_id], None);
    for (old_id, new_id) in events[0].ids.iter().enumerate() {
        if old_id == crash_id {
            continue;
        }
        let new_id = new_id.expect("the others stay") as usize;
        assert_eq!(after.items[new_id].rule_id, before.items[old_id].rule_id);
    }
}

// ---- 0.3.1: blocked tools in the preview, and what was cleaned since a scan -------------------

#[test]
fn a_blocked_tool_is_shown_in_the_preview_with_its_reason() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let host = spacewise_cleaner::child_env::HostEnv::from_vars([(
        "LOCALAPPDATA",
        cx.data.path().as_os_str().to_owned(),
    )]);
    fs::write(cx.data.path().join(".yarnrc.yml"), "yarnPath: x.cjs").unwrap();
    let blocked = spacewise_cleaner::child_env::preview_block(ToolId::Yarn, &host);
    assert!(blocked.is_some());
    let mut launch = verified_tool_launch();
    if let Preview::Ready(plan) = &mut launch {
        plan.blocked = blocked;
    }
    *cx.backend.preview.lock().unwrap() = Some(launch);
    let p = preview(&cx, scan_id, &["crashdumps", "pnpm-store-prune"]);
    assert!(p.items[0].command.is_none());
    let command = p.items[1].command.as_ref().unwrap();
    assert_eq!(command.verification, "blocked");
    assert_eq!(command.reasons[0].code, "config_file");
    assert!(command.reasons[0].params["path"].ends_with(".yarnrc.yml"));
    // It would not run, so the simulation does not say it would.
    let dry = clean::dry_run(&cx.state, &p.plan_id).unwrap();
    assert_eq!(dry.items.len(), 1);
    assert_eq!(dry.items[0].rule_id, "crashdumps");
}

/// Writes log lines as the engine does, with the time given.
fn log_lines(cx: &Cx, lines: &[serde_json::Value]) {
    let path = cx.backend.oplog().file_path(0);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(path, text).unwrap();
}

#[test]
fn what_was_cleaned_since_a_scan_comes_from_the_log_for_live_and_saved_scans() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let page = read::get_recommendations(&cx.state, scan_id, 0, 500).unwrap();
    let path = |rule: &str| {
        let c = page.items.iter().find(|c| c.rule_id == rule).unwrap();
        (c.id, c.path.clone(), c.freeable_bytes)
    };
    let (crash, crash_path, crash_size) = path("crashdumps");
    let (_, pnpm_path, _) = path("pnpm-store-prune");
    let finished = cx.state.hub.loaded(scan_id).unwrap().finished_at_ms / 1000;
    let after = spacewise_cleaner::oplog::format_utc(finished + 5);
    let before = spacewise_cleaner::oplog::format_utc(finished - 60);
    let line = |time: &str, rule: &str, path: &str, result: &str, dry_run: bool| {
        serde_json::json!({
            "time": time, "rule": rule, "path": path, "size": 100,
            "action": "permanent_delete", "result": result, "dry_run": dry_run,
        })
    };

    // No log: nothing is hidden.
    let none = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert!(none.ids.is_empty() && none.bytes == 0);

    // Older than the scan, simulated, blocked or failed: not cleaned.
    log_lines(
        &cx,
        &[
            line(&before, "crashdumps", &crash_path, "freed", false),
            line(&after, "crashdumps", &crash_path, "freed", true),
            line(&after, "crashdumps", &crash_path, "skipped", false),
            line(
                &after,
                "pnpm-store-prune",
                &pnpm_path,
                "command_not_run:blocked",
                false,
            ),
            line(
                &after,
                "pnpm-store-prune",
                &pnpm_path,
                "command_ran:error",
                false,
            ),
            line(&after, "crashdumps", r"Z:\otro", "freed", false),
        ],
    );
    let none = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert!(none.ids.is_empty() && none.bytes == 0, "{none:?}");

    // Cleaned twice counts once, whatever the case of the path.
    log_lines(
        &cx,
        &[
            line(&after, "crashdumps", &crash_path, "freed", false),
            line(
                &after,
                "crashdumps",
                &crash_path.to_uppercase(),
                "freed",
                false,
            ),
        ],
    );
    let live = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert_eq!((live.ids.as_slice(), live.bytes), ([crash].as_slice(), 100));
    assert_eq!(live.freed_by_category.iter().sum::<u64>(), crash_size);

    // Partial results: hidden only when most of it went, and never taken off the bar.
    for (result, detail, hidden, bytes) in [
        ("freed", "entries=0 kept=2", false, 0),
        ("partially_freed", "deleted=9 failed=1", true, 0),
        ("partially_freed", "deleted=1 failed=9", false, 0),
        (
            "contents_moved_to_recycle_bin",
            "recycled=3 kept=1 failed=0",
            true,
            100,
        ),
        (
            "contents_moved_to_recycle_bin",
            "recycled=0 kept=0 failed=4",
            false,
            0,
        ),
        // With the bytes that went, they decide: here 100 of a lot more.
        (
            "contents_moved_to_recycle_bin",
            "recycled=3 kept=0 failed=1 sent=100",
            false,
            100,
        ),
        (
            "contents_moved_to_recycle_bin",
            "recycled=1 kept=0 failed=0 sent=100",
            true,
            100,
        ),
        // 0.3.0 logged a tool that failed like one that worked.
        (
            "command_ran",
            "x | exit_code=Some(1) timed_out=false",
            false,
            0,
        ),
        ("command_ran", "x | exit_code=None timed_out=true", false, 0),
        (
            "command_ran",
            "x | exit_code=Some(0) timed_out=false",
            true,
            0,
        ),
    ] {
        let mut l = line(&after, "crashdumps", &crash_path, result, false);
        l["detail"] = detail.into();
        log_lines(&cx, &[l]);
        let got = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
        assert_eq!(got.ids.contains(&crash), hidden, "{result} {detail}");
        assert_eq!(got.bytes, bytes, "{result} {detail}");
        let freed: u64 = got.freed_by_category.iter().sum();
        assert_eq!(freed, 0, "{result} {detail}");
    }

    // The elevated helper logs the first path of the rule it ran, and what it freed. It only
    // stands for the folders that need the administrator: what is in the profile stays offered.
    log_lines(
        &cx,
        &[line(&after, "crashdumps", r"C:\otra", "done", false)],
    );
    let got = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert_eq!((got.ids, got.bytes), (Vec::new(), 100));

    // Sent to the Recycle Bin from Explore: the folder itself, or one that holds it.
    let parent = crash_path.rsplit_once('\\').unwrap().0.to_owned();
    for path in [crash_path.as_str(), parent.as_str()] {
        log_lines(
            &cx,
            &[
                line(&after, "expert-mode", path, "moved_to_recycle_bin", false),
                line(&after, "crashdumps", &crash_path, "partially_freed", false),
            ],
        );
        let got = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
        assert!(got.ids.contains(&crash), "{path}");
        assert_eq!(got.bytes, 100);
    }
    // A neighbour whose name starts the same holds nothing of it.
    let near = format!("{parent}-2");
    log_lines(
        &cx,
        &[line(
            &after,
            "expert-mode",
            &near,
            "moved_to_recycle_bin",
            false,
        )],
    );
    let got = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert!(got.ids.is_empty());
}
