//! T20 (early part): the commands run for real over temporary trees, with the machine injected
//! (REQ-005, REQ-057, REQ-061, REQ-056, REQ-049, REQ-062). No real drive is scanned and no real
//! profile is read.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use spacewise_rules::detect::Probe;
use spacewise_rules::estimate::SystemLinks;
use spacewise_rules::normalize::NoShortNames;
use spacewise_rules::normalize::{ShortNames, UnicodeUpCase, UpCase, normalize_basic};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_scanner::usn::JournalCursor;
use spacewise_scanner::volumes::{Volume, VolumeClass, VolumeMedia};
use spacewise_scanner::walk::ScanConfig;
use spacewise_testkit::tree::SyntheticTree;

use super::app;
use super::error::{ErrorCode, IpcError};
use super::guard;
use super::read;
use super::scan::{
    EventSink, FinalStep, FinishedEvent, Outcome, ProgressEvent, SavedEvent, ScanRequest,
};
use crate::data_dir::{DataDir, DataMode};
use crate::logging::{RotatingLog, Sanitizer};
use crate::platform::{Platform, RuleEnv, SavedBase};
use crate::settings::{Settings, ValidationContext};
use crate::state::AppState;

mod clean;
mod cloud_map;
mod contract;
mod history;
mod open;
mod reports;
mod saved;
mod scheduled;

const WAIT: Duration = Duration::from_secs(30);

// ---- the injected machine -------------------------------------------------------------------

struct DirsProbe(Vec<String>);

impl Probe for DirsProbe {
    fn dir_exists(&self, path: &str) -> bool {
        normalize_basic(path).is_ok_and(|p| self.0.iter().any(|d| d.as_str() == p.as_str()))
    }

    fn read_text(&self, _path: &str, _max: usize) -> Option<String> {
        None
    }
}

fn probe() -> DirsProbe {
    DirsProbe(
        [r"C:\Users\usuario", r"D:\", r"D:\Projects"]
            .iter()
            .map(|p| normalize_basic(p).expect("path").as_str().to_owned())
            .collect(),
    )
}

/// [`probe`], that also knows `dir` (a folder of the temporary tree).
fn probe_with(dir: Option<&Path>) -> DirsProbe {
    let mut probe = probe();
    if let Some(dir) = dir {
        let path = normalize_basic(&dir.to_string_lossy()).expect("path");
        probe.0.push(path.as_str().to_owned());
    }
    probe
}

/// Opens when the test says so; `rule_env` waits for it, which keeps a scan "running" on demand.
#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    fn set(&self, value: bool) {
        *self.open.lock().unwrap() = value;
        self.changed.notify_all();
    }

    fn wait_open(&self) {
        let guard = self.open.lock().unwrap();
        let _ = self
            .changed
            .wait_timeout_while(guard, WAIT, |open| !*open)
            .unwrap();
    }
}

struct TestPlatform {
    /// Root of the temporary tree that plays `C:\` (and `R:\`).
    root: PathBuf,
    gate: Arc<Gate>,
    panic_on_volumes: AtomicBool,
    /// Times the drives were read.
    volumes_calls: AtomicUsize,
    panic_on_rule_env: AtomicBool,
    rule_env_calls: AtomicUsize,
    /// Saved scan the next elevated scan starts from.
    base: Mutex<Option<SavedBase>>,
    /// Also mounts the tree as the network drive `N:`.
    /// Adds `G:`, the virtual drive of Google Drive.
    cloud: AtomicBool,
    network: AtomicBool,
    /// Folder of the tree the rules also find as a folder (the `{Projects}` of a test).
    known_dir: Mutex<Option<PathBuf>>,
    /// Folder of the tree that is the OneDrive folder (`%OneDrive%`).
    one_drive: Mutex<Option<PathBuf>>,
    /// Answers of `free_bytes`, in order; `None` once they run out.
    free: Mutex<VecDeque<Option<u64>>>,
    /// The drive was pulled out while it was read.
    gone: AtomicBool,
}

impl TestPlatform {
    fn new(root: &Path) -> Arc<Self> {
        let gate = Arc::new(Gate::default());
        gate.set(true);
        Arc::new(Self {
            root: root.to_owned(),
            gate,
            panic_on_volumes: AtomicBool::new(false),
            volumes_calls: AtomicUsize::new(0),
            panic_on_rule_env: AtomicBool::new(false),
            rule_env_calls: AtomicUsize::new(0),
            base: Mutex::new(None),
            network: AtomicBool::new(false),
            cloud: AtomicBool::new(false),
            known_dir: Mutex::new(None),
            one_drive: Mutex::new(None),
            free: Mutex::new(VecDeque::new()),
            gone: AtomicBool::new(false),
        })
    }

    fn env_pairs(&self) -> Vec<(String, String)> {
        let profile = self.root.join("Users").join("usuario");
        let local = profile.join("AppData").join("Local");
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let mut pairs = vec![
            ("USERPROFILE".into(), s(&profile)),
            (
                "APPDATA".into(),
                s(&profile.join("AppData").join("Roaming")),
            ),
            ("LOCALAPPDATA".into(), s(&local)),
            ("TEMP".into(), s(&local.join("Temp"))),
            ("SystemRoot".into(), r"C:\Windows".into()),
            ("SystemDrive".into(), "C:".into()),
            ("ProgramData".into(), s(&self.root.join("ProgramData"))),
            ("ProgramFiles".into(), r"C:\Program Files".into()),
            ("ProgramFiles(x86)".into(), r"C:\Program Files (x86)".into()),
        ];
        if let Some(path) = &*self.one_drive.lock().expect("one drive") {
            pairs.push(("OneDrive".into(), s(path)));
        }
        pairs
    }

    fn map_env(&self) -> MapEnv {
        let pairs = self.env_pairs();
        let refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        MapEnv::new(&refs)
    }
}

impl Platform for TestPlatform {
    fn root_is_gone(&self, _root: &Path) -> bool {
        self.gone.load(Ordering::SeqCst)
    }

    fn volumes(&self) -> Vec<Volume> {
        self.volumes_calls.fetch_add(1, Ordering::SeqCst);
        assert!(
            !self.panic_on_volumes.load(Ordering::SeqCst),
            "volumes exploded"
        );
        let root = self.root.to_string_lossy().into_owned();
        let mut volumes = vec![
            Volume {
                letter: 'C',
                root: root.clone(),
                class: VolumeClass::Fixed,
                total_bytes: 1000,
                free_bytes: 400,
                label: "Windows".to_owned(),
                filesystem: "NTFS".to_owned(),
                media: VolumeMedia::Nvme,
                cloud: None,
            },
            Volume {
                letter: 'R',
                root,
                class: VolumeClass::Removable,
                total_bytes: 500,
                free_bytes: 100,
                label: String::new(),
                filesystem: "NTFS".to_owned(),
                media: VolumeMedia::Removable,
                cloud: None,
            },
            Volume {
                letter: 'X',
                root: self.root.to_string_lossy().into_owned(),
                class: VolumeClass::Removable,
                total_bytes: 500,
                free_bytes: 100,
                label: String::new(),
                filesystem: "exFAT".to_owned(),
                media: VolumeMedia::Removable,
                cloud: None,
            },
        ];
        if self.network.load(Ordering::SeqCst) {
            volumes.push(Volume {
                letter: 'N',
                root: self.root.to_string_lossy().into_owned(),
                class: VolumeClass::Network,
                total_bytes: 500,
                free_bytes: 100,
                label: String::new(),
                filesystem: "NTFS".to_owned(),
                media: VolumeMedia::Network,
                cloud: None,
            });
        }
        if self.cloud.load(Ordering::SeqCst) {
            volumes.push(Volume {
                letter: 'G',
                root: self.root.to_string_lossy().into_owned(),
                class: VolumeClass::Fixed,
                total_bytes: 500,
                free_bytes: 100,
                label: "Google Drive".to_owned(),
                filesystem: "FAT32".to_owned(),
                media: VolumeMedia::Unknown,
                cloud: Some(spacewise_scanner::volumes::CloudDrive::GoogleDrive),
            });
        }
        volumes
    }

    fn scan_config(&self, _letter: char) -> ScanConfig {
        ScanConfig::default()
    }

    fn validation_context(&self) -> ValidationContext {
        let env = self.map_env();
        let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
        ValidationContext::new(Box::new(env), protected, Box::new(probe()))
    }

    /// One serial per letter, so `C:` and `R:` (same folder) are two volumes with two saved scans.
    fn volume_serial(&self, volume: &Volume) -> Option<u64> {
        Some(0x5EED_0000 + u64::from(volume.letter))
    }

    fn free_bytes(&self, _letter: char) -> Option<u64> {
        self.free.lock().unwrap().pop_front().flatten()
    }

    fn journal(&self, _letter: char) -> Option<JournalCursor> {
        Some(JournalCursor {
            journal_id: 7,
            next_usn: 100,
        })
    }

    fn saved_base(&self, _letter: char, _volume_serial: u64) -> Option<SavedBase> {
        self.base.lock().unwrap().take()
    }

    fn rule_env(&self) -> RuleEnv {
        self.rule_env_calls.fetch_add(1, Ordering::SeqCst);
        self.gate.wait_open();
        assert!(
            !self.panic_on_rule_env.load(Ordering::SeqCst),
            "rule_env exploded"
        );
        let env = self.map_env();
        RuleEnv {
            protected: ProtectedSet::build_basic(&env, &FixedSyncRoots::default()),
            env: Box::new(env),
            probe: Box::new(probe_with(self.known_dir.lock().unwrap().as_deref())),
            upcase: || Box::new(UnicodeUpCase) as Box<dyn UpCase + Send + Sync>,
            short_names: || Box::new(NoShortNames) as Box<dyn ShortNames + Send + Sync>,
            links: Box::new(SystemLinks),
        }
    }
}

// ---- events ----------------------------------------------------------------------------------

struct Recorder {
    progress: Mutex<Vec<ProgressEvent>>,
    finished: Mutex<Sender<FinishedEvent>>,
    /// Ids of the finished events, in order, to check that `saved` always comes after them.
    finished_ids: Mutex<Vec<u64>>,
    saved: Mutex<Vec<SavedEvent>>,
    saved_signal: Condvar,
}

impl EventSink for Recorder {
    fn progress(&self, event: &ProgressEvent) {
        self.progress.lock().unwrap().push(event.clone());
    }

    fn finished(&self, event: &FinishedEvent) {
        self.finished_ids.lock().unwrap().push(event.scan_id);
        let _ = self.finished.lock().unwrap().send(event.clone());
    }

    fn saved(&self, event: &SavedEvent) {
        assert!(
            self.finished_ids.lock().unwrap().contains(&event.scan_id),
            "saved before finished"
        );
        self.saved.lock().unwrap().push(event.clone());
        self.saved_signal.notify_all();
    }
}

impl Recorder {
    /// Waits for the saved event of `scan_id` (the files of a completed scan are written after
    /// its finished event).
    fn wait_saved(&self, scan_id: u64) -> SavedEvent {
        let saved = self.saved.lock().unwrap();
        let (saved, timeout) = self
            .saved_signal
            .wait_timeout_while(saved, WAIT, |events| {
                !events.iter().any(|e| e.scan_id == scan_id)
            })
            .unwrap();
        assert!(!timeout.timed_out(), "no saved event for scan {scan_id}");
        saved
            .iter()
            .find(|e| e.scan_id == scan_id)
            .cloned()
            .expect("saved event")
    }

    /// The finished event from `rx` and, for a completed scan, waits until its files are written.
    fn wait_done(&self, rx: &Receiver<FinishedEvent>) -> FinishedEvent {
        let finished = rx.recv_timeout(WAIT).expect("finished event");
        if finished.outcome == Outcome::Completed {
            self.wait_saved(finished.scan_id);
        }
        finished
    }

    /// The saved events received so far.
    fn saved_events(&self) -> Vec<SavedEvent> {
        self.saved.lock().unwrap().clone()
    }
}

fn recorder() -> (Arc<Recorder>, Receiver<FinishedEvent>) {
    let (tx, rx) = channel();
    (
        Arc::new(Recorder {
            progress: Mutex::new(Vec::new()),
            finished: Mutex::new(tx),
            finished_ids: Mutex::new(Vec::new()),
            saved: Mutex::new(Vec::new()),
            saved_signal: Condvar::new(),
        }),
        rx,
    )
}

// ---- fixtures --------------------------------------------------------------------------------

struct Fixture {
    tree: SyntheticTree,
    data: tempfile::TempDir,
    platform: Arc<TestPlatform>,
    state: AppState,
}

fn state_over(data: &Path, platform: &Arc<TestPlatform>) -> AppState {
    let dir = DataDir::at_root(data.to_owned(), DataMode::Installed);
    dir.ensure().expect("data dir");
    let mut state = AppState::with_data_dir(dir, None, Arc::clone(platform) as Arc<dyn Platform>);
    // Never the real Task Scheduler: `delete_local_data` removes the user's tasks.
    state.scheduler = Arc::new(spacewise_scheduler::fake::FakeScheduler::new());
    // Nor the user's real cleanup mutex: tests run side by side, and the app may be open.
    state.backend = Arc::new(crate::cleanup::SystemBackend::with_lock_name(
        data,
        &clean::unique_lock_name(),
    ));
    state
}

fn fixture() -> Fixture {
    let tree = SyntheticTree::new().expect("tree");
    let data = tempfile::tempdir().expect("data dir");
    let platform = TestPlatform::new(tree.root());
    let state = state_over(data.path(), &platform);
    Fixture {
        tree,
        data,
        platform,
        state,
    }
}

const CRASH: &str = r"Users\usuario\AppData\Local\CrashDumps";

fn populate(tree: &SyntheticTree) -> u64 {
    let mut total = 0;
    for (rel, len) in [
        (format!(r"{CRASH}\a.dmp"), 100_000_usize),
        (format!(r"{CRASH}\b.dmp"), 50_000),
        (r"Users\usuario\Documents\nota.txt".to_owned(), 2_000),
        (r"otros\x.bin".to_owned(), 1_000),
    ] {
        tree.file(&rel, &vec![7u8; len]).expect("file");
        total += len as u64;
    }
    total
}

fn scan_and_wait(f: &Fixture, letter: &str) -> (u64, FinishedEvent, Arc<Recorder>) {
    let (sink, rx) = recorder();
    let started =
        read::start_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, letter).expect("start");
    // A completed scan writes its files after the finished event: the tests read them after.
    let finished = sink.wait_done(&rx);
    assert_eq!(finished.scan_id, started.scan_id);
    (started.scan_id, finished, sink)
}

fn code<T: std::fmt::Debug>(result: Result<T, IpcError>) -> ErrorCode {
    result.expect_err("must fail").code
}

// ---- REQ-005: scan, progress, explorer ------------------------------------------------------

#[test]
fn req005_scan_reports_progress_and_the_explorer_reads_the_result() {
    let f = fixture();
    let total = populate(&f.tree);
    let (scan_id, finished, sink) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    assert!(finished.entries >= 8);
    let progress = sink.progress.lock().unwrap();
    assert!(!progress.is_empty(), "the scan emitted no progress");
    assert!(progress.iter().all(|p| p.scan_id == scan_id));
    assert!(progress.last().expect("last").done);
    drop(progress);

    let root = read::get_node(&f.state, scan_id, 0, None).expect("root");
    assert_eq!(root.root.logical, total);
    assert_eq!(root.root.kind, "dir");
    // Every file here is far below the 64 MiB floor: they are grouped, not listed.
    assert!(root.root.others.is_some());
    assert!(!root.root.protected);
    for depth in [3, 8] {
        assert!(read::get_node(&f.state, scan_id, 0, Some(depth)).is_ok());
    }
    assert!(!f.state.hub.is_running());
}

// Audit 0.8.1, REQ-024: the list of small items is asked for with the arguments of the screen
// (`getNode(scan, node, 1, true)`); the depth means nothing there.
#[test]
fn the_list_of_small_items_opens_with_the_depth_the_screen_sends() {
    let f = fixture();
    populate(&f.tree);
    let (scan_id, ..) = scan_and_wait(&f, "c");
    let list = |depth, small| read::get_node_view(&f.state, scan_id, 0, depth, small);
    assert_eq!(list(Some(1), true), list(None, true));
    assert!(list(None, true).is_ok());
    assert_eq!(code(list(Some(1), false)), ErrorCode::InvalidArgument);
}

// Audit 0.8.1, REQ-025: a Tauri command that is not `async` runs on the thread of the window, and
// reading the drives waits for a network one that does not answer.
#[test]
fn the_commands_that_read_the_drives_are_async() {
    let source = include_str!("commands.rs");
    for name in [
        "list_drives",
        "start_scan",
        "start_cloud_scan",
        "list_saved_scans",
    ] {
        let at = [format!("pub fn {name}("), format!("pub fn {name}<")]
            .iter()
            .find_map(|start| source.find(start.as_str()))
            .expect(name);
        let attribute = source[..at]
            .lines()
            .rfind(|line| line.starts_with("#[tauri::command"));
        assert_eq!(attribute, Some("#[tauri::command(async)]"), "{name}");
    }
}

// After the walk the screen says which step is running instead of standing still: the tree,
// then the rules, the protected entries inside what they found and the sizes, in that order, with
// the counters of the walk.
#[test]
fn after_the_walk_the_progress_names_each_step() {
    let f = fixture();
    populate(&f.tree);
    let (_, finished, sink) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    let progress = sink.progress.lock().unwrap();
    let first_done = progress.iter().position(|p| p.done).expect("a final event");
    let walk_end = &progress[first_done];
    assert_eq!(
        walk_end.finalizing.map(|f| f.step),
        Some(FinalStep::Tree),
        "the end of the walk already says the tree is being built"
    );
    assert!(
        progress[..first_done]
            .iter()
            .all(|p| p.finalizing.is_none())
    );
    let after = &progress[first_done..];
    assert!(after.iter().all(|p| p.done && p.finalizing.is_some()));
    assert!(after.iter().all(|p| p.entries == walk_end.entries));
    let steps: Vec<FinalStep> = after
        .iter()
        .filter_map(|p| p.finalizing.map(|f| f.step))
        .collect();
    let mut order = steps.clone();
    order.dedup();
    assert_eq!(
        order,
        [
            FinalStep::Tree,
            FinalStep::Rules,
            FinalStep::Protected,
            FinalStep::Sizes
        ]
    );
    let rules = after
        .iter()
        .find_map(|p| p.finalizing.filter(|f| f.step == FinalStep::Rules))
        .expect("rules step");
    assert!(rules.total > 0 && rules.done < rules.total);
}

// The `ProtectedSet` (and the cloud-root warnings it logs when built) exists once per scan.
#[test]
fn a_scan_builds_the_rule_environment_once() {
    let f = fixture();
    populate(&f.tree);
    let (_, finished, _) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(f.platform.rule_env_calls.load(Ordering::SeqCst), 1);
    let (_, finished, _) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(f.platform.rule_env_calls.load(Ordering::SeqCst), 2);
}

#[test]
fn req005_cancel_stops_the_scan_and_discards_the_partial_tree() {
    let f = fixture();
    populate(&f.tree);
    let (sink, rx) = recorder();
    // Hold the scan open after the walk so the cancel call finds it running.
    f.platform.gate.set(false);
    let started = read::start_scan(&f.state, sink, "C").expect("start");
    assert!(read::cancel_scan(&f.state, started.scan_id).is_ok());
    f.platform.gate.set(true);
    let finished = rx.recv_timeout(WAIT).expect("finished");
    assert!(matches!(
        finished.outcome,
        Outcome::Cancelled | Outcome::Completed
    ));
    if finished.outcome == Outcome::Cancelled {
        assert_eq!(
            code(read::get_node(&f.state, started.scan_id, 0, None)),
            ErrorCode::NoScan
        );
    }
    assert!(!f.state.hub.is_running());
    // Nothing is running now: cancelling is a typed error.
    assert_eq!(
        code(read::cancel_scan(&f.state, started.scan_id)),
        ErrorCode::NotFound
    );
}

#[test]
fn a_cancelled_scan_keeps_the_last_finished_result() {
    let f = fixture();
    populate(&f.tree);
    let (first, finished, _) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    let (sink, rx) = recorder();
    f.platform.gate.set(false);
    let second = read::start_scan(&f.state, sink, "C").expect("start");
    // While the second scan runs, the first result is still readable.
    assert!(read::get_node(&f.state, first, 0, None).is_ok());
    assert!(read::cancel_scan(&f.state, second.scan_id).is_ok());
    f.platform.gate.set(true);
    let done = rx.recv_timeout(WAIT).expect("finished");
    // The cancel lands while `rule_env` holds the scan at the gate, so the scan always ends
    // cancelled: the check after the rules sees the token.
    assert_eq!(done.outcome, Outcome::Cancelled);
    assert!(read::get_node(&f.state, first, 0, None).is_ok());
}

#[test]
fn a_failed_scan_keeps_the_last_finished_result() {
    let f = fixture();
    populate(&f.tree);
    let (first, finished, _) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    let (sink, rx) = recorder();
    // The scan thread panics in `rule_env`; the hub turns that into a `Failed` event.
    f.platform.panic_on_rule_env.store(true, Ordering::SeqCst);
    let second = read::start_scan(&f.state, sink, "C").expect("start");
    let done = rx.recv_timeout(WAIT).expect("finished");
    assert_eq!(done.scan_id, second.scan_id);
    assert_eq!(done.outcome, Outcome::Failed);
    assert!(!f.state.hub.is_running());
    assert!(read::get_node(&f.state, first, 0, None).is_ok());
}

// A drive pulled out while it is read leaves a short tree: the scan ends as failed with its
// reason, the result that was there stays, and nothing of it can be read as a scan.
#[test]
fn a_drive_that_goes_away_while_it_is_read_is_a_failed_scan_with_its_reason() {
    let f = fixture();
    populate(&f.tree);
    let (first, finished, _) = scan_and_wait(&f, "c");
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(finished.reason, None);

    f.platform.gone.store(true, Ordering::SeqCst);
    let (sink, rx) = recorder();
    let second = read::start_scan(&f.state, sink, "C").expect("start");
    let done = rx.recv_timeout(WAIT).expect("finished");
    assert_eq!(done.scan_id, second.scan_id);
    assert_eq!(done.outcome, Outcome::Failed);
    assert_eq!(done.reason, Some("drive_gone"));
    assert_eq!((done.entries, done.files), (0, 0));
    assert!(!f.state.hub.is_running());
    // The good result of before is still the one that is read.
    assert!(read::get_node(&f.state, first, 0, None).is_ok());
    assert!(read::get_node(&f.state, second.scan_id, 0, None).is_err());
}

#[test]
fn a_second_scan_while_one_runs_is_busy_and_so_is_deleting_local_data() {
    let f = fixture();
    populate(&f.tree);
    f.platform.gate.set(false);
    let (sink, rx) = recorder();
    let started =
        read::start_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, "C").expect("start");
    // The walk has finished or will: `rule_env` holds the scan until the gate opens.
    assert_eq!(
        code(read::start_scan(
            &f.state,
            Arc::clone(&sink) as Arc<dyn EventSink>,
            "C"
        )),
        ErrorCode::Busy
    );
    assert_eq!(code(app::delete_local_data(&f.state)), ErrorCode::Busy);
    f.platform.gate.set(true);
    assert_eq!(
        rx.recv_timeout(WAIT).expect("finished").outcome,
        Outcome::Completed
    );
    assert!(read::get_node(&f.state, started.scan_id, 0, None).is_ok());
}

// ---- recommendations ------------------------------------------------------------------------

#[test]
fn recommendations_come_from_the_rules_with_ids_and_pages() {
    let f = fixture();
    populate(&f.tree);
    let (scan_id, _, _) = scan_and_wait(&f, "C");
    let page = read::get_recommendations(&f.state, scan_id, 0, 50).expect("page");
    let crash = page
        .items
        .iter()
        .find(|c| c.rule_id == "crashdumps")
        .expect("crashdumps candidate");
    assert!(
        crash.path.ends_with(r"AppData\Local\CrashDumps"),
        "{}",
        crash.path
    );
    assert_eq!(crash.actionability.kind, "executable");
    // Names come from the rule definition; nothing in this tree is protected (REQ-018).
    assert!(crash.name_es.as_deref().is_some_and(|n| !n.is_empty()));
    assert!(crash.name_en.as_deref().is_some_and(|n| !n.is_empty()));
    assert!(!crash.protected);
    assert!(crash.guide_text.is_none() && crash.official_action.is_none());
    // Short description from the rule, and the category of the folder in the tree (S3, S4).
    assert!(crash.desc_es.as_deref().is_some_and(|d| !d.is_empty()));
    assert!(crash.desc_en.as_deref().is_some_and(|d| !d.is_empty()));
    assert_eq!(
        crash.category,
        spacewise_scanner::categorize::Category::Cache
    );
    // The protected folder of the tree is measured, with a friendly name (S5).
    assert_eq!(page.protected_zones.len(), 1);
    assert_eq!(
        page.protected_zones[0].name_es.as_deref(),
        Some("Documentos")
    );
    assert!(page.protected_zones[0].on_disk > 0);
    assert!(crash.freeable_bytes >= 150_000);
    assert!(crash.logical_bytes == 150_000);
    assert_eq!(
        crash.id as usize,
        page.items
            .iter()
            .position(|c| c.rule_id == "crashdumps")
            .unwrap()
    );
    assert!(page.total >= 1 && page.total_freeable_bytes >= crash.freeable_bytes);
    // Paging: one item per page, then past the end.
    let one = read::get_recommendations(&f.state, scan_id, 0, 1).expect("one");
    assert_eq!(one.items.len(), 1);
    let past = read::get_recommendations(&f.state, scan_id, page.total, 10).expect("past");
    assert!(past.items.is_empty());

    // The same tree behind a removable drive: informative only. The scan of C: is set aside, not
    // gone: the window can still read it (0.4.2).
    let (second, _, _) = scan_and_wait(&f, "R");
    assert_ne!(second, scan_id);
    assert!(read::get_recommendations(&f.state, scan_id, 0, 10).is_ok());
    assert_eq!(
        code(read::get_recommendations(&f.state, second + 1, 0, 10)),
        ErrorCode::NotFound
    );
    let removable = read::get_recommendations(&f.state, second, 0, 50).expect("removable");
    let crash = removable
        .items
        .iter()
        .find(|c| c.rule_id == "crashdumps")
        .expect("candidate");
    assert_eq!(crash.actionability.kind, "informative");
    assert_eq!(crash.actionability.reason, Some("removable_volume"));
}

/// A USB stick or external disk in exFAT or FAT32 is analysed like C: (the same rules and
/// figures), but nothing on it can be cleaned: every candidate is informative
/// (`removable_volume`), none starts selected and none allows a permanent delete.
#[test]
fn removable_drive_in_exfat_is_analysed_but_never_cleaned() {
    let f = fixture();
    populate(&f.tree);
    let (scan_id, finished, _) = scan_and_wait(&f, "X");
    assert_eq!(finished.outcome, Outcome::Completed);
    let page = read::get_recommendations(&f.state, scan_id, 0, 50).expect("recommendations");
    assert!(
        page.items.iter().any(|c| c.rule_id == "crashdumps"),
        "the same rules as on a fixed drive"
    );
    for c in &page.items {
        assert_eq!(c.actionability.kind, "informative", "{}", c.rule_id);
        assert_eq!(c.actionability.reason, Some("removable_volume"));
        assert!(
            !c.preselected && !c.permanent_delete_allowed,
            "{}",
            c.rule_id
        );
    }
}

// ---- REQ-057: arguments out of bounds -> typed error, no effects ------------------------------

#[test]
fn req057_start_scan_rejects_bad_drives_without_starting_anything() {
    let f = fixture();
    let (sink, _rx) = recorder();
    let big = "C".repeat(1_000_000);
    for bad in [
        "",
        "CC",
        "1",
        "C:",
        "C:\\",
        "é",
        "\u{202e}",
        "\0",
        "..",
        big.as_str(),
    ] {
        assert_eq!(
            code(read::start_scan(
                &f.state,
                Arc::clone(&sink) as Arc<dyn EventSink>,
                bad
            )),
            ErrorCode::InvalidArgument,
            "{:?}",
            bad.chars().take(5).collect::<String>()
        );
    }
    // A well-formed letter of a drive that is not mounted.
    assert_eq!(
        code(read::start_scan(&f.state, sink, "Z")),
        ErrorCode::NotFound
    );
    assert!(!f.state.hub.is_running());
    assert_eq!(code(read::cancel_scan(&f.state, 1)), ErrorCode::NotFound);
}

#[test]
fn req057_node_and_page_arguments_are_checked() {
    let f = fixture();
    populate(&f.tree);
    // Bounds are checked before anything else, even with no scan.
    for depth in [0, 2, 9, u32::MAX] {
        assert_eq!(
            code(read::get_node(&f.state, 1, 0, Some(depth))),
            ErrorCode::InvalidArgument
        );
    }
    for (offset, limit) in [
        (0, 0),
        (0, 501),
        (0, u32::MAX),
        (1_000_001, 10),
        (u32::MAX, 10),
    ] {
        assert_eq!(
            code(read::get_recommendations(&f.state, 1, offset, limit)),
            ErrorCode::InvalidArgument,
            "{offset} {limit}"
        );
    }
    // No scan yet.
    assert_eq!(
        code(read::get_node(&f.state, 1, 0, None)),
        ErrorCode::NoScan
    );
    assert_eq!(
        code(read::get_recommendations(&f.state, 1, 0, 10)),
        ErrorCode::NoScan
    );
    let (scan_id, _, _) = scan_and_wait(&f, "C");
    // Unknown node ids and scan ids.
    for node in [4_000_000_000_u32, u32::MAX, 10_000_000] {
        assert_eq!(
            code(read::get_node(&f.state, scan_id, node, None)),
            ErrorCode::NotFound
        );
    }
    assert_eq!(
        code(read::get_node(&f.state, scan_id + 99, 0, None)),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(read::get_recommendations(&f.state, u64::MAX, 0, 10)),
        ErrorCode::NotFound
    );
}

#[test]
fn req057_settings_arguments_are_checked_and_nothing_is_written() {
    let f = fixture();
    let file = f.state.data_dir.settings_file();
    let with = |pairs: Vec<(String, String)>| Settings {
        version: 1,
        markers: pairs.into_iter().collect::<BTreeMap<_, _>>(),
        updates_enabled: true,
        language: spacewise_cleaner::language::Language::Es,
        theme: crate::settings::Theme::System,
        exclusions: Vec::new(),
        ..Settings::default()
    };
    let one = |k: &str, v: &str| with(vec![(k.to_owned(), v.to_owned())]);
    let many: Vec<(String, String)> = (0..100_000)
        .map(|i| (format!("m{i}"), "x".to_owned()))
        .collect();
    let cases = [
        with(many),
        one("Projects", &"D".repeat(1_000_000)),
        one(&"P".repeat(1_000_000), "D:\\Projects"),
        one("Inventado", r"D:\Projects"),
        one("Projects", "D:\\Pro\njects"),
        one("Projects", r"C:\Windows"),
        one("Projects", r"..\..\Windows"),
    ];
    for bad in &cases {
        assert_eq!(
            code(app::set_settings(&f.state, bad)),
            ErrorCode::InvalidArgument
        );
    }
    assert!(!file.exists(), "a rejected setting reached the disk");
    assert!(app::get_settings(&f.state).settings.markers.is_empty());
}

// The welcome is for a first install: a data folder with a saved scan or a history point belongs
// to someone who already used the app, even if they never saved a setting.
#[test]
fn the_welcome_is_only_for_a_data_folder_never_used() {
    let f = fixture();
    assert!(!app::get_settings(&f.state).settings.welcome_seen);
    assert!(!f.state.data_dir.settings_file().exists());

    let history = f.state.data_dir.history_dir();
    std::fs::create_dir_all(&history).expect("history folder");
    std::fs::write(history.join("0000000000000001.swh"), b"x").expect("history point");
    let again = state_over(f.data.path(), &f.platform);
    assert!(app::get_settings(&again).settings.welcome_seen);

    // Once closed it stays closed, and a screen holding older settings cannot bring it back.
    let fresh = fixture();
    let mut seen = app::get_settings(&fresh.state).settings;
    seen.welcome_seen = true;
    app::set_settings_from_ui(&fresh.state, &seen, &|_| {}).expect("close the welcome");
    let mut stale = seen.clone();
    stale.welcome_seen = false;
    let saved = app::set_settings_from_ui(&fresh.state, &stale, &|_| {}).expect("stale save");
    assert!(saved.settings.welcome_seen);
    let restarted = state_over(fresh.data.path(), &fresh.platform);
    assert!(app::get_settings(&restarted).settings.welcome_seen);
}

// The page cannot bring a marker folder: it keeps the stored one or removes it (audit finding).
#[test]
fn the_page_cannot_add_or_change_a_marker_folder() {
    let f = fixture();
    let with = |folder: Option<&str>| Settings {
        markers: folder
            .map(|v| ("Projects".to_owned(), v.to_owned()))
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
        ..Settings::default()
    };
    let from_ui = |settings: &Settings| app::set_settings_from_ui(&f.state, settings, &|_| {});
    let stored = || app::get_settings(&f.state).settings.markers;

    // Nothing stored: a folder sent by the page is refused and nothing is written.
    assert_eq!(
        code(from_ui(&with(Some(r"D:\Projects")))),
        ErrorCode::InvalidArgument
    );
    assert!(stored().is_empty());
    assert!(!f.state.data_dir.settings_file().exists());

    // The picker's path stores it; the page may send the same value back with other changes.
    app::set_settings(&f.state, &with(Some(r"D:\Projects"))).expect("picker path");
    let mut same = with(Some(r"D:\Projects"));
    same.updates_enabled = !same.updates_enabled;
    let saved = from_ui(&same).expect("same folder");
    assert_eq!(saved.settings.updates_enabled, same.updates_enabled);

    // Another folder for the same marker is refused and the stored one stays.
    assert_eq!(
        code(from_ui(&with(Some(r"D:\Other")))),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        stored().get("Projects").map(String::as_str),
        Some(r"D:\Projects")
    );

    // Removing it is allowed.
    from_ui(&with(None)).expect("remove");
    assert!(stored().is_empty());
}

// ---- settings (REQ-062) -----------------------------------------------------------------------

// Audit 0.8.1, REQ-023: with the disk of «Proyectos» unplugged the app starts with every other
// setting, and the settings screen can still change them.
#[test]
fn a_marker_on_an_absent_disk_keeps_every_other_setting() {
    let f = fixture();
    std::fs::write(
        f.state.data_dir.settings_file(),
        br#"{"version":7,"markers":{"Projects":"E:\\Projects"},"updates_enabled":false,"exclusions":["D:\\keep"]}"#,
    )
    .expect("settings");
    let restarted = state_over(f.data.path(), &f.platform);
    let dto = app::get_settings(&restarted);
    assert_eq!(dto.rejected, None);
    assert!(!dto.settings.updates_enabled);
    assert_eq!(dto.settings.exclusions, [r"D:\keep"]);
    let changed = Settings {
        theme: crate::settings::Theme::Dark,
        ..dto.settings
    };
    let saved = app::set_settings_from_ui(&restarted, &changed, &|_| {}).expect("save");
    assert_eq!(saved.settings, changed);
}

#[test]
fn settings_round_trip_and_survive_a_restart() {
    let f = fixture();
    let wanted = Settings {
        version: 7,
        markers: BTreeMap::from([("Projects".to_owned(), r"D:\Projects".to_owned())]),
        updates_enabled: true,
        language: spacewise_cleaner::language::Language::Es,
        theme: crate::settings::Theme::System,
        exclusions: Vec::new(),
        ..Settings::default()
    };
    let saved = app::set_settings(&f.state, &wanted).expect("save");
    assert_eq!(saved.settings.version, crate::settings::CURRENT_VERSION);
    assert_eq!(app::get_settings(&f.state).settings.markers, wanted.markers);
    let restarted = state_over(f.data.path(), &f.platform);
    let dto = app::get_settings(&restarted);
    assert_eq!(dto.settings.markers, wanted.markers);
    assert!(dto.rejected.is_none() && !dto.read_only);
}

#[test]
fn a_newer_settings_file_is_read_only_and_never_rewritten() {
    let tree = SyntheticTree::new().expect("tree");
    let data = tempfile::tempdir().expect("data");
    let platform = TestPlatform::new(tree.root());
    let file = data.path().join("settings.json");
    let original = r#"{"version": 99, "markers": {}}"#;
    std::fs::write(&file, original).expect("write");
    let state = state_over(data.path(), &platform);
    let dto = app::get_settings(&state);
    assert!(dto.read_only);
    assert!(dto.rejected.is_some());
    assert_eq!(
        code(app::set_settings(&state, &Settings::default())),
        ErrorCode::ReadOnly
    );
    assert_eq!(std::fs::read_to_string(&file).expect("read"), original);
}

#[test]
fn a_broken_settings_file_starts_with_defaults_and_says_why() {
    let tree = SyntheticTree::new().expect("tree");
    let data = tempfile::tempdir().expect("data");
    let platform = TestPlatform::new(tree.root());
    std::fs::write(data.path().join("settings.json"), "{ esto no es json").expect("write");
    let state = state_over(data.path(), &platform);
    let dto = app::get_settings(&state);
    assert_eq!(dto.settings, Settings::default());
    assert!(dto.rejected.is_some());
}

// ---- REQ-049: delete local data ---------------------------------------------------------------

// T23 C3: the scan check and the deletion are one step; a scan cannot start in between.
#[test]
fn req049_a_scan_cannot_start_while_local_data_is_being_deleted() {
    let f = fixture();
    let hub = f.state.hub.clone();
    let platform = Arc::clone(&f.state.platform);
    let request = ScanRequest {
        method: super::scan::ScanMethod::Walk,
        root: f.tree.root().to_owned(),
        letter: None,
        volume: VolumeClass::Fixed,
        capacity: 0,
        free_bytes: 0,
        volume_serial: None,
        scans_dir: None,
        config: platform.scan_config('c'),
        settings: Settings::default(),
        history: None,
    };
    let (done_tx, done_rx) = channel();
    let (sink, _events) = recorder();
    let guarded = f.state.hub.while_idle(|| {
        std::thread::spawn(move || {
            let started = hub.start(platform, sink as Arc<dyn EventSink>, request);
            let _ = done_tx.send(started.is_ok());
        });
        // The scan start waits on the hub lock for as long as the deletion lasts.
        let early = done_rx.recv_timeout(Duration::from_millis(300));
        assert!(early.is_err(), "the scan started during the deletion");
        Ok(())
    });
    assert!(guarded.is_ok());
    assert_eq!(done_rx.recv_timeout(WAIT), Ok(true));
}

#[test]
fn req049_delete_local_data_closes_the_log_and_empties_the_folder() {
    let tree = SyntheticTree::new().expect("tree");
    let data = tempfile::tempdir().expect("data");
    let platform = TestPlatform::new(tree.root());
    let dir = DataDir::at_root(data.path().to_owned(), DataMode::Installed);
    dir.ensure().expect("ensure");
    let log = Arc::new(
        RotatingLog::open(&dir.logs_dir(), 1024, 3, Sanitizer::new(Vec::new())).expect("log"),
    );
    log.write_bytes(b"linea de prueba\n").expect("write");
    let state = AppState::with_data_dir(
        dir,
        Some(Arc::clone(&log)),
        Arc::clone(&platform) as Arc<dyn Platform>,
    );
    app::set_settings(
        &state,
        &Settings {
            version: 1,
            markers: BTreeMap::from([("Projects".to_owned(), r"D:\Projects".to_owned())]),
            updates_enabled: true,
            language: spacewise_cleaner::language::Language::Es,
            theme: crate::settings::Theme::System,
            exclusions: Vec::new(),
            ..Settings::default()
        },
    )
    .expect("save");

    let report = app::delete_local_data(&state).expect("delete");
    assert!(report.removed_files >= 2, "{report:?}");
    assert_eq!(report.failed_count, 0, "{report:?}");
    assert!(!data.path().join("settings.json").exists());
    assert!(!data.path().join("logs").join("spacewise.log").exists());
    // The folder is usable again, the settings are back to the defaults and the closed log does
    // not come back to life.
    assert!(data.path().is_dir());
    assert_eq!(app::get_settings(&state).settings, Settings::default());
    log.write_bytes(b"despues\n")
        .expect("closed write is a no-op");
    assert!(!data.path().join("logs").join("spacewise.log").exists());
}

// ---- REQ-061: the panic fence ----------------------------------------------------------------

#[test]
fn req061_a_panicking_command_returns_an_error_and_the_app_keeps_working() {
    let f = fixture();
    f.platform.panic_on_volumes.store(true, Ordering::SeqCst);
    let failed = guard::run(|| Ok(read::list_drives(&f.state)));
    assert_eq!(failed.expect_err("panic").code, ErrorCode::Internal);
    // A panic inside the fence of a start also leaves no scan "running".
    let (sink, _rx) = recorder();
    let failed = guard::run(|| read::start_scan(&f.state, sink, "C"));
    assert_eq!(failed.expect_err("panic").code, ErrorCode::Internal);
    assert!(!f.state.hub.is_running());
    f.platform.panic_on_volumes.store(false, Ordering::SeqCst);
    let drives = guard::run(|| Ok(read::list_drives(&f.state))).expect("works again");
    assert_eq!(drives.len(), 3);
    assert_eq!(drives[0].letter, "C");
    assert_eq!(drives[0].class, "fixed");
    assert_eq!(drives[1].class, "removable");
}

// ---- wiring: capabilities, manifest, CSP (REQ-056, REQ-057) -------------------------------------

const BUILD_RS: &str = include_str!("../../build.rs");
const MAIN_RS: &str = include_str!("../main.rs");
const CAPABILITY: &str = include_str!("../../capabilities/main.json");
const CONF: &str = include_str!("../../tauri.conf.json");
const CARGO_TOML: &str = include_str!("../../Cargo.toml");

#[test]
fn req057_the_command_list_is_the_same_everywhere() {
    use super::commands::COMMAND_NAMES;
    let mut expected: Vec<String> = COMMAND_NAMES.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();

    let quoted = |text: &str| -> Vec<String> {
        let mut names: Vec<String> = text
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        names.sort();
        names
    };
    let build = BUILD_RS
        .split("const COMMANDS")
        .nth(1)
        .and_then(|t| t.split("];").next())
        .expect("COMMANDS in build.rs");
    assert_eq!(quoted(build), expected, "build.rs");

    let mut handler: Vec<String> = MAIN_RS
        .split("generate_handler![")
        .nth(1)
        .and_then(|t| t.split(']').next())
        .expect("handler")
        .split(',')
        .filter_map(|s| {
            let s = s.trim();
            s.strip_prefix("ipc::commands::")
                .or_else(|| s.strip_prefix("scheduled_ipc::"))
                .or_else(|| s.strip_prefix("updater_ipc::"))
        })
        .map(str::to_owned)
        .collect();
    handler.sort();
    assert_eq!(handler, expected, "generate_handler!");

    let capability: serde_json::Value = serde_json::from_str(CAPABILITY).expect("json");
    let mut allowed: Vec<String> = capability["permissions"]
        .as_array()
        .expect("permissions")
        .iter()
        .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
        .map(|p| p.replace('-', "_"))
        .collect();
    allowed.sort();
    assert_eq!(allowed, expected, "capability");
}

#[test]
fn req057_the_capability_is_minimal_and_only_for_the_main_window() {
    let capability: serde_json::Value = serde_json::from_str(CAPABILITY).expect("json");
    assert_eq!(capability["windows"], serde_json::json!(["main"]));
    assert!(capability.get("webviews").is_none() && capability.get("remote").is_none());
    for perm in capability["permissions"].as_array().expect("permissions") {
        let perm = perm.as_str().expect("string");
        let own = perm.starts_with("allow-");
        let event = matches!(
            perm,
            "core:event:allow-listen" | "core:event:allow-unlisten" | "core:event:allow-emit"
        );
        // Own title bar (decorations: false): only the window actions it uses.
        let window = matches!(
            perm,
            "core:window:allow-minimize"
                | "core:window:allow-toggle-maximize"
                | "core:window:allow-close"
                | "core:window:allow-start-dragging"
                | "core:window:allow-is-maximized"
                | "core:window:allow-internal-toggle-maximize"
        );
        assert!(own || event || window, "unexpected permission {perm}");
    }
    // No forbidden plugin in the manifest.
    for plugin in ["plugin-fs", "plugin-shell", "plugin-http", "plugin-opener"] {
        assert!(!CARGO_TOML.contains(plugin), "{plugin}");
    }
}

#[test]
fn req056_the_csp_is_strict_and_the_window_is_built_in_code() {
    let conf: serde_json::Value = serde_json::from_str(CONF).expect("json");
    let csp = conf["app"]["security"]["csp"].as_str().expect("csp");
    let directive = |name: &str| -> String {
        csp.split(';')
            .map(str::trim)
            .find(|d| d.split(' ').next() == Some(name))
            .unwrap_or_default()
            .to_owned()
    };
    assert!(!csp.contains("unsafe-eval"));
    assert!(!directive("script-src").contains("unsafe-inline"));
    assert_eq!(directive("script-src"), "script-src 'self'");
    assert_eq!(
        directive("connect-src"),
        "connect-src ipc: http://ipc.localhost"
    );
    for remote in ["http://", "https://", "ws://", "wss://", "*"] {
        let outside_connect = csp.replace("http://ipc.localhost", "");
        assert!(!outside_connect.contains(remote), "{remote}");
    }
    assert_eq!(directive("object-src"), "object-src 'none'");
    assert_eq!(directive("frame-src"), "frame-src 'none'");
    assert_eq!(directive("base-uri"), "base-uri 'none'");
    let window = &conf["app"]["windows"][0];
    assert_eq!(window["label"], "main");
    assert_eq!(window["create"], false, "the window is created in code");
    // The dev CSP only adds the dev server to connect-src.
    let dev = conf["app"]["security"]["devCsp"].as_str().expect("devCsp");
    assert!(!dev.contains("unsafe-eval"));
    assert!(dev.contains("script-src 'self';"));
}

#[test]
fn drives_carry_label_file_system_and_media() {
    let f = fixture();
    let drives = read::list_drives(&f.state);
    let c = drives.iter().find(|d| d.letter == "C").expect("C");
    assert_eq!(
        (c.label.as_str(), c.filesystem.as_str(), c.media),
        ("Windows", "NTFS", "nvme")
    );
    let r = drives.iter().find(|d| d.letter == "R").expect("R");
    assert!(r.label.is_empty());
    assert_eq!(r.media, "removable");
}

/// REQ-087, REQ-098, REQ-099: the Google Drive virtual drive is listed but not scannable, a
/// network drive is scannable whatever its file system, a removable drive says whether its
/// Recycle Bin is active and is scannable whatever its format (it is only read), and a fixed
/// FAT32 drive stays unscannable.
#[test]
fn req087_req098_req099_drive_classes_reach_the_ui() {
    use spacewise_scanner::volumes::CloudDrive;
    let volume = |letter: char, class, fs: &str, label: &str, cloud| Volume {
        letter,
        root: format!("{letter}:\\"),
        class,
        total_bytes: 10,
        free_bytes: 5,
        label: label.to_owned(),
        filesystem: fs.to_owned(),
        media: VolumeMedia::Unknown,
        cloud,
    };
    let google = read::DriveDto::from(&volume(
        'G',
        VolumeClass::Fixed,
        "FAT32",
        "Google Drive",
        Some(CloudDrive::GoogleDrive),
    ));
    assert_eq!(google.cloud, Some("google_drive"));
    assert!(!google.scannable);
    let network = read::DriveDto::from(&volume('Z', VolumeClass::Network, "", "", None));
    assert_eq!((network.class, network.scannable), ("network", true));
    let smb_fat = read::DriveDto::from(&volume('Y', VolumeClass::Network, "FAT32", "", None));
    assert!(smb_fat.scannable);
    let usb = read::DriveDto::from(&volume(
        'E',
        VolumeClass::RemovableWithBin,
        "NTFS",
        "",
        None,
    ));
    assert_eq!(
        (usb.class, usb.recycle_bin, usb.scannable),
        ("removable", true, true)
    );
    let stick = read::DriveDto::from(&volume('F', VolumeClass::Removable, "exFAT", "", None));
    assert_eq!((stick.recycle_bin, stick.scannable), (false, true));
    let fat = read::DriveDto::from(&volume('D', VolumeClass::Fixed, "FAT32", "", None));
    assert!(!fat.scannable);
}
