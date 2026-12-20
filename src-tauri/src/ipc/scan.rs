//! The scan hub: runs one scan at a time on its own thread, reports progress as events and keeps
//! the finished tree with its candidates for `get_node` and `get_recommendations`
//! (REQ-005, REQ-057).
//!
//! The UI never sends a path: it names a drive letter, and the root is built here.

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use spacewise_helper::client::HelperError;
use spacewise_rules::candidates::{
    CandidateInputs, CandidateReport, CandidateStage, build_candidates_with_stage,
};
use spacewise_rules::estimate::LinkSource;
use spacewise_rules::exclusions::{self, ExclusionSet};
use spacewise_rules::load::load_embedded;
use spacewise_rules::normalize::{ShortNames, UpCase};
use spacewise_rules::protected::ProtectedSet;
use spacewise_rules::protected::{EnvSource, MapEnv};
use spacewise_rules::resolve::{MarkerSettings, Resolver};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::categorize::Category;
use spacewise_scanner::digest::{self, Digest};
use spacewise_scanner::disk_fault::DiskFault;
use spacewise_scanner::mft::{self, Assembler};
use spacewise_scanner::persist::{self, ScanMeta};
use spacewise_scanner::progress::{Progress, ProgressSink, SystemClock};
use spacewise_scanner::tree::Tree;
use spacewise_scanner::usn::{Changes, JournalCursor};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_scanner::walk::{self, ScanConfig};

use super::error::{IpcError, IpcResult};
use super::zones::{self, ProtectedZoneDto};
use crate::helper_client::ElevatedSession;
use crate::platform::{Platform, RuleEnv, SavedBase};
use crate::settings::Settings;
use crate::state::AppState;

/// Event with the partial result of a running scan (REQ-005: at least once per second).
pub const PROGRESS_EVENT: &str = "scan://progress";
/// Event emitted once when a scan ends, whatever the outcome.
pub const FINISHED_EVENT: &str = "scan://finished";
/// Event emitted once after a completed scan was saved in the background (REQ-082, REQ-086).
pub const SAVED_EVENT: &str = "scan://saved";
/// Event emitted when the recommendations of the tree in memory were computed again because the
/// exclusions changed in Settings (REQ-097): the lists refetch them and remap their ids.
pub const RECOMMENDATIONS_EVENT: &str = "scan://recommendations";

/// One of the largest nodes found so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopDto {
    pub name: String,
    pub allocated_bytes: u64,
    /// Category of the node by the name rules.
    pub category: Category,
}

/// Step of the work that follows the walk, while the screen says «Calculando lo que se puede
/// liberar…».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FinalStep {
    /// Building the tree: sizes, hardlinks and categories of every entry.
    Tree,
    /// Matching the cleanup rules against the tree (`done` of `total` rules).
    Rules,
    /// Looking for protected entries inside what the rules found (`done` of `total` folders).
    Protected,
    /// Measuring what the cleanups really free.
    Sizes,
}

/// Where the work after the walk is. `total` is 0 when the step has no count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FinalizingDto {
    pub step: FinalStep,
    pub done: u64,
    pub total: u64,
}

/// Payload of [`PROGRESS_EVENT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgressEvent {
    pub scan_id: u64,
    pub entries: u64,
    pub directories: u64,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub access_denied: u64,
    /// Allocated bytes of the files found so far per category, in the order of the first eight
    /// segments of the bar (games, apps, system, dev, other, cache, personal, cloud).
    pub categories: [u64; 8],
    pub elapsed_ms: u64,
    pub top: Vec<TopDto>,
    pub done: bool,
    pub cancelled: bool,
    /// Folder being read («Leyendo D:\Juegos\...»), sampled at most once per progress interval.
    /// Omitted in the first and the final events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_path: Option<String>,
    /// After the walk (`done`), the step of the work that remains before the result. Several
    /// events with `done` may come: the counters stay those of the walk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finalizing: Option<FinalizingDto>,
}

impl ProgressEvent {
    fn from_progress(scan_id: u64, p: &Progress) -> Self {
        Self {
            scan_id,
            entries: p.entries,
            directories: p.directories,
            logical_bytes: p.logical_bytes,
            allocated_bytes: p.allocated_bytes,
            access_denied: p.access_denied,
            categories: p.categories,
            elapsed_ms: u64::try_from(p.elapsed.as_millis()).unwrap_or(u64::MAX),
            top: p
                .top
                .iter()
                .map(|t| TopDto {
                    name: t.name.clone(),
                    allocated_bytes: t.allocated_bytes,
                    category: t.category,
                })
                .collect(),
            done: p.done,
            cancelled: p.cancelled,
            current_path: p.current_path.clone(),
            finalizing: None,
        }
    }
}

/// How often the steps after the walk are reported (the first event of each step always goes).
const FINAL_STEP_INTERVAL: Duration = Duration::from_millis(250);

/// Reports the steps after the walk with the counters of the last event of the walk.
struct Finalizing<'a> {
    id: u64,
    sink: &'a dyn EventSink,
    started: std::time::Instant,
    /// Last event sent, and when the last step event was sent.
    last: Mutex<(Option<ProgressEvent>, Option<std::time::Instant>)>,
}

impl<'a> Finalizing<'a> {
    fn new(id: u64, sink: &'a dyn EventSink, started: std::time::Instant) -> Self {
        Self {
            id,
            sink,
            started,
            last: Mutex::new((None, None)),
        }
    }

    fn lock(&self) -> MutexGuard<'_, (Option<ProgressEvent>, Option<std::time::Instant>)> {
        self.last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sends an event of the walk; the final one of a walk that was not cancelled already says
    /// that the tree is being built.
    fn walk(&self, mut event: ProgressEvent) {
        if event.done && !event.cancelled {
            event.finalizing = Some(FinalizingDto {
                step: FinalStep::Tree,
                done: 0,
                total: 0,
            });
        }
        self.sink.progress(&event);
        let mut last = self.lock();
        if event.finalizing.is_some() {
            last.1 = Some(std::time::Instant::now());
        }
        last.0 = Some(event);
    }

    /// Reports a step. Sent when the step changes, or at most once per [`FINAL_STEP_INTERVAL`].
    /// `entries` and `files` fill the counters when no walk event came (a rescan from the
    /// journal reads only the changes).
    fn step(&self, step: FinalStep, done: u64, total: u64, entries: u64, files: u64) {
        let mut last = self.lock();
        let same_step = last
            .0
            .as_ref()
            .and_then(|e| e.finalizing)
            .is_some_and(|f| f.step == step);
        if same_step && last.1.is_some_and(|at| at.elapsed() < FINAL_STEP_INTERVAL) {
            return;
        }
        let mut event = last.0.clone().unwrap_or_else(|| ProgressEvent {
            scan_id: self.id,
            entries,
            directories: entries.saturating_sub(files),
            logical_bytes: 0,
            allocated_bytes: 0,
            access_denied: 0,
            categories: [0; 8],
            elapsed_ms: 0,
            top: Vec::new(),
            done: true,
            cancelled: false,
            current_path: None,
            finalizing: None,
        });
        event.done = true;
        event.current_path = None;
        event.elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        event.finalizing = Some(FinalizingDto { step, done, total });
        self.sink.progress(&event);
        *last = (Some(event), Some(std::time::Instant::now()));
    }
}

/// How a scan ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Completed,
    Cancelled,
    Failed,
}

/// Payload of [`FINISHED_EVENT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FinishedEvent {
    pub scan_id: u64,
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Entries of the finished tree (0 unless completed).
    pub entries: u64,
    /// Files among those entries (0 unless completed).
    pub files: u64,
    /// How long the scan took, rules included, in milliseconds.
    pub elapsed_ms: u64,
    /// When the scan ended, in milliseconds since the Unix epoch (the UI shows it in local time).
    pub finished_at_ms: u64,
    /// The disk was read with administrator permissions; `false` when the normal scan stood in.
    pub elevated: bool,
    /// Why a failed scan failed, when it is something the person can act on: `drive_gone` (the
    /// drive stopped answering or was removed while it was read).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

/// Payload of [`SAVED_EVENT`]: sent after [`FINISHED_EVENT`] of a completed scan, once its `.sws`
/// file and its history digest were written (or could not be).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedEvent {
    pub scan_id: u64,
    /// The completed scan could not be saved to disk (REQ-082): `disk_full` or `failed`. The
    /// previous saved scan of the volume is kept; the live result is not affected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_error: Option<&'static str>,
}

impl FinishedEvent {
    fn new(scan_id: u64, outcome: Outcome, message: Option<String>) -> Self {
        let finished_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        Self {
            scan_id,
            outcome,
            message,
            entries: 0,
            files: 0,
            elapsed_ms: 0,
            finished_at_ms,
            elevated: false,
            reason: None,
        }
    }
}

/// Where the events go: Tauri in the app, a recorder in the tests.
pub trait EventSink: Send + Sync {
    fn progress(&self, event: &ProgressEvent);
    fn finished(&self, event: &FinishedEvent);
    fn saved(&self, event: &SavedEvent);
}

/// Where the tree in memory comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanSource {
    /// Scanned in this session: the only kind cleanups may start from (REQ-084).
    Live,
    /// Read from a saved scan (REQ-083): explore only, never clean.
    Saved,
    /// Names and sizes of a cloud virtual drive (REQ-029 of 0.4): a map to look at. It has its
    /// own place in memory, so it is never the scan a cleanup starts from.
    Cloud,
}

/// The tree in memory, live or saved: one is the current one (REQ-080). The map of a cloud drive
/// is kept apart from it.
pub struct Loaded {
    pub scan_id: u64,
    pub source: ScanSource,
    /// Drive letter of the scan, when known.
    pub letter: Option<char>,
    /// Serial of the scanned volume, when known (names its saved scan).
    pub volume_serial: Option<u64>,
    /// When the scan ended, in milliseconds since the Unix epoch.
    pub finished_at_ms: u64,
    /// Read with administrator permissions: doing it again that way would show nothing new.
    pub elevated: bool,
    pub tree: Tree,
    /// Capacity of the scanned volume in bytes (0 when unknown).
    pub capacity: u64,
    /// Protected zones (REQ-030), to mark nodes and candidates (REQ-018).
    pub protected: ProtectedSet,
    /// The candidates, with the user's exclusions as saved now (REQ-097): read them with
    /// [`Loaded::report`]. A new exclusion list is applied to it without scanning again.
    pub report: ScanReport,
    /// Protected folders measured in the tree (the «Protegida» rows of the Summary).
    pub zones: Vec<ProtectedZoneDto>,
    /// Settings the scan ran with: the markers that resolved the rule roots. Its exclusions are
    /// those of the scan; the ones in use now are in `report`.
    pub settings: Settings,
    /// What the user's exclusions are compiled with after the scan (Explorer marks, preview).
    pub exclusion_env: ExclusionEnv,
    /// Position of the USN journal this tree is up to date to: what a saved scan keeps to be
    /// rescanned later (REQ-094). `None` when the volume has no journal.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read when the scan is saved to a .sws file")
    )]
    pub journal: Option<JournalCursor>,
}

impl Loaded {
    /// The candidates with the exclusions in use now.
    #[must_use]
    pub fn report(&self) -> Arc<CandidateReport> {
        Arc::clone(&self.report.lock().report)
    }

    /// The candidates and why the rules could not run (when they could not), read together.
    #[must_use]
    pub fn report_and_note(&self) -> (Arc<CandidateReport>, Option<String>) {
        let current = self.report.lock();
        (Arc::clone(&current.report), current.note.clone())
    }

    /// Applies `patterns` (the user's exclusions as saved now) to the candidates, the same way a
    /// scan does (REQ-097), when they differ from the list in use. The tree is not read again:
    /// the result is the one a new scan with that list would give over this tree. Candidate ids
    /// are positions in the list, so they change: returns, when the list changed, the new id of
    /// each old one (`None` for a candidate that left the list).
    pub fn apply_exclusions(
        &self,
        patterns: &[String],
        links: &dyn LinkSource,
    ) -> Option<Vec<Option<u32>>> {
        let mut current = self.report.lock();
        if current.exclusions == patterns {
            return None;
        }
        let upcase = (self.exclusion_env.upcase)();
        let short = (self.exclusion_env.short_names)();
        let (report, note) = apply_user_exclusions(
            &self.report.base,
            self.report.base_note.as_deref(),
            &self.tree,
            patterns,
            &self.exclusion_env.vars,
            upcase.as_ref(),
            short.as_ref(),
            links,
        );
        let ids = moved_ids(&current.report, &report);
        *current = CurrentReport {
            exclusions: patterns.to_vec(),
            report: Arc::new(report),
            note,
        };
        Some(ids)
    }
}

/// The id in `new` of each candidate of `old`: the same rule over the same node.
fn moved_ids(old: &CandidateReport, new: &CandidateReport) -> Vec<Option<u32>> {
    let by_key: HashMap<(u32, &str), u32> = new
        .candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some(((c.node, c.rule_id.as_str()), u32::try_from(i).ok()?)))
        .collect();
    old.candidates
        .iter()
        .map(|c| by_key.get(&(c.node, c.rule_id.as_str())).copied())
        .collect()
}

/// Payload of [`RECOMMENDATIONS_EVENT`]: the candidates of the tree in memory were computed again
/// with a new exclusion list (REQ-097), so their ids changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecommendationsChangedEvent {
    pub scan_id: u64,
    /// The new id of each old candidate id (by position), `None` when it left the list.
    pub ids: Vec<Option<u32>>,
}

/// The candidates of a scanned tree: what the rules found and that list after the user's
/// exclusions, which can change while the tree stays in memory.
pub struct ScanReport {
    /// What the rules found, before the user's exclusions.
    base: CandidateReport,
    /// Why the rules could not run, when they could not.
    base_note: Option<String>,
    current: Mutex<CurrentReport>,
}

/// The candidates after one exclusion list.
struct CurrentReport {
    /// The normalized list applied (as saved in the settings).
    exclusions: Vec<String>,
    report: Arc<CandidateReport>,
    /// Why the rules or the exclusions could not be applied, when they could not.
    note: Option<String>,
}

impl ScanReport {
    /// No candidates at all: nothing of a cloud drive is offered to clean.
    fn none(settings: &Settings) -> Self {
        Self {
            base: CandidateReport::default(),
            base_note: None,
            current: Mutex::new(CurrentReport {
                exclusions: settings.exclusions.clone(),
                report: Arc::new(CandidateReport::default()),
                note: None,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, CurrentReport> {
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Why the rules could not run, with the exclusions applied when the scan ended.
    #[must_use]
    pub fn note(&self) -> Option<String> {
        self.lock().note.clone()
    }
}

/// The environment the user's exclusions are compiled with, kept with a finished scan so that
/// the current settings can be applied without building the whole rule environment again.
pub struct ExclusionEnv {
    vars: MapEnv,
    upcase: fn() -> Box<dyn UpCase + Send + Sync>,
    short_names: fn() -> Box<dyn ShortNames + Send + Sync>,
}

impl ExclusionEnv {
    #[must_use]
    pub fn from_rule_env(rule_env: &RuleEnv) -> Self {
        Self {
            vars: exclusions::snapshot_env(rule_env.env.as_ref()),
            upcase: rule_env.upcase,
            short_names: rule_env.short_names,
        }
    }

    /// The matcher for `patterns`. A list that does not compile (saved settings are always
    /// valid, so this is unexpected) excludes everything: it fails to the side of not cleaning.
    #[must_use]
    pub fn matcher(&self, patterns: &[String]) -> ExclusionMatcher {
        let upcase = (self.upcase)();
        let short = (self.short_names)();
        let set = ExclusionSet::compile(patterns, &self.vars, upcase.as_ref(), short.as_ref())
            .unwrap_or_else(|error| {
                tracing::warn!("exclusiones no válidas: {error}");
                ExclusionSet::compile(
                    &["**".to_owned()],
                    &self.vars,
                    upcase.as_ref(),
                    short.as_ref(),
                )
                .unwrap_or_default()
            });
        ExclusionMatcher { set, upcase, short }
    }
}

/// A compiled exclusion list with the normalizers its paths need.
pub struct ExclusionMatcher {
    set: ExclusionSet,
    upcase: Box<dyn UpCase + Send + Sync>,
    short: Box<dyn ShortNames + Send + Sync>,
}

impl ExclusionMatcher {
    /// Whether `path` (absolute, as the tree builds it) is excluded or lies inside an excluded
    /// folder. A path that cannot be normalized counts as excluded.
    #[must_use]
    pub fn is_excluded(&self, path: &str) -> bool {
        self.set
            .is_excluded_path(path, self.upcase.as_ref(), self.short.as_ref())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// The compiled list, to layer on a protected list with `ProtectedSet::with_exclusions`
    /// so that the revalidation keeps excluded entries too.
    #[must_use]
    pub fn set(&self) -> &ExclusionSet {
        &self.set
    }
}

struct Running {
    id: u64,
    cancel: CancelToken,
}

#[derive(Default)]
struct HubState {
    running: Option<Running>,
    /// A saved scan is being read into memory (`load_saved`).
    loading: bool,
    loaded: Option<Arc<Loaded>>,
    /// Scans of other drives opened before in this session, newest last: going back to one of them
    /// does not read it again (0.4.2). At most [`PARKED_BYTES`] in all.
    parked: Vec<Arc<Loaded>>,
    /// The map of the cloud drive ([`ScanSource::Cloud`]); [`ScanHub::loaded`] reads it by its id.
    cloud: Option<Arc<Loaded>>,
    /// Completed scans whose files are still being written in the background.
    saving: u32,
}

/// Memory the scans of the other drives may hold, so a
/// session with several big drives does not grow without end (REQ-041). One over it is read again.
const PARKED_BYTES: usize = 768 * 1024 * 1024;

impl HubState {
    /// Makes `loaded` the scan in memory; the one it replaces is kept if it is of another drive.
    fn show(&mut self, loaded: Arc<Loaded>) {
        let old = self.loaded.replace(loaded);
        self.park(old);
    }

    /// Keeps `old` at hand, dropping the oldest ones over the budget.
    fn park(&mut self, old: Option<Arc<Loaded>>) {
        self.parked.extend(old.filter(|l| l.letter.is_some()));
        let current = self.loaded.as_ref().and_then(|l| l.letter);
        let mut seen: Vec<Option<char>> = vec![current];
        let mut room = PARKED_BYTES;
        let mut keep = Vec::new();
        for l in self.parked.drain(..).rev() {
            let bytes = l.tree.memory_bytes();
            if !seen.contains(&l.letter) && bytes <= room {
                room -= bytes;
                seen.push(l.letter);
                keep.push(l);
            }
        }
        keep.reverse();
        self.parked = keep;
    }

    /// The scan `id`, shown or set aside: a set-aside one becomes the scan shown, so the window can
    /// go back to a drive while another one loads (0.4.2).
    fn find(&mut self, id: u64) -> Option<Arc<Loaded>> {
        if let Some(l) = self.loaded.as_ref().filter(|l| l.scan_id == id) {
            return Some(Arc::clone(l));
        }
        let at = self.parked.iter().position(|l| l.scan_id == id)?;
        let found = self.parked.remove(at);
        self.show(Arc::clone(&found));
        Some(found)
    }

    fn busy(&self) -> bool {
        self.running.is_some() || self.loading
    }
}

#[derive(Default)]
struct HubShared {
    next_id: AtomicU64,
    state: Mutex<HubState>,
    /// Held while a finished scan writes its files: two saves never write at once.
    saves: Mutex<SaveLedger>,
    /// The user's exclusions as last saved in Settings (REQ-097), once they changed in this
    /// session: a scan that ends, or a saved scan that loads, applies them before it is shown.
    /// Only read and written briefly, never while waiting on another lock.
    exclusions: Mutex<Option<Vec<String>>>,
}

/// What the background saves have written so far.
#[derive(Default)]
pub(super) struct SaveLedger {
    /// `finished_at_ms` of the newest scan saved per volume serial: an older scan whose save comes
    /// late never overwrites a newer file.
    last_saved: HashMap<u64, u64>,
}

/// What a completed scan still has to write once it has been reported as finished.
pub(super) struct PendingSave {
    /// Folder of the saved scans and the header of the file; `None` when the scan is not saved
    /// (no drive letter, serial or folder).
    file: Option<(PathBuf, ScanMeta)>,
    history: Option<HistoryTarget>,
    capacity: u64,
    finished_at_ms: u64,
}

/// How the folders are read. The result is the same tree.
pub enum ScanMethod {
    /// Walking the folders, without admin.
    Walk,
    /// The walk of a cloud virtual drive: names and sizes from the folder lists, nothing else. It
    /// gives a [`ScanSource::Cloud`].
    Cloud,
    /// The helper: the MFT, or the changes since a saved scan (REQ-094).
    Elevated(Box<dyn ElevatedSession>),
}

/// What a scan needs.
pub struct ScanRequest {
    pub root: PathBuf,
    /// Drive letter of `root`: the scan is saved only when it is known (REQ-082); `None` in the
    /// tests that scan a folder.
    pub letter: Option<char>,
    pub method: ScanMethod,
    pub volume: VolumeClass,
    /// Capacity of the volume in bytes (REQ-012 threshold); 0 when unknown.
    pub capacity: u64,
    /// Free bytes of the volume when the scan started (stored with the saved scan).
    pub free_bytes: u64,
    /// Serial of the volume from the platform; when `None`, the one the scan read is used.
    pub volume_serial: Option<u64>,
    /// Folder of the saved scans; `None` keeps the scan in memory only.
    pub scans_dir: Option<PathBuf>,
    pub config: ScanConfig,
    /// Settings snapshot (marker values for the rules).
    pub settings: Settings,
    /// Where a completed scan appends its digest (REQ-086); `None` keeps no history.
    pub history: Option<HistoryTarget>,
}

/// The history file of the scanned volume and the space in use when the scan started.
pub struct HistoryTarget {
    pub file: PathBuf,
    pub used: u64,
}

/// Owner of the running scan and of the last finished one.
#[derive(Clone, Default)]
pub struct ScanHub(Arc<HubShared>);

impl ScanHub {
    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether a scan is running.
    #[cfg(test)]
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.lock().running.is_some()
    }

    /// Runs `body` only if no scan is running, and keeps new scans from starting until it ends
    /// (`start` waits on the same lock): the check and the work are one step, with no gap in
    /// which a scan could begin (REQ-049). `body` must not call back into the hub.
    ///
    /// # Errors
    /// `Busy` when a scan is running; otherwise whatever `body` returns.
    pub fn while_idle<T>(&self, body: impl FnOnce() -> IpcResult<T>) -> IpcResult<T> {
        let state = self.lock();
        if state.busy() {
            return Err(IpcError::busy("hay un análisis en curso"));
        }
        let result = body();
        drop(state);
        result
    }

    /// Like [`Self::while_idle`], and also `Busy` while a finished scan is still writing its files
    /// in the background: for the commands that delete those files, so a late save never brings
    /// one back.
    ///
    /// # Errors
    /// `Busy` when a scan runs or a save is pending; otherwise whatever `body` returns.
    pub fn while_idle_and_saved<T>(&self, body: impl FnOnce() -> IpcResult<T>) -> IpcResult<T> {
        let state = self.lock();
        if state.busy() {
            return Err(IpcError::busy("hay un análisis en curso"));
        }
        if state.saving > 0 {
            return Err(IpcError::busy("se está guardando el último análisis"));
        }
        let result = body();
        drop(state);
        result
    }

    /// Whether a finished scan is still writing its files.
    #[cfg(test)]
    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.lock().saving > 0
    }

    /// Holds every background save until the guard is dropped.
    #[cfg(test)]
    pub(super) fn hold_saves(&self) -> MutexGuard<'_, SaveLedger> {
        self.0
            .saves
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Records `patterns` as the user's exclusions saved now (REQ-097). Call it while the
    /// settings are still locked, so two saves record their lists in the order they saved them.
    pub fn set_exclusions(&self, patterns: Vec<String>) {
        *self
            .0
            .exclusions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(patterns);
    }

    fn latest_exclusions(&self) -> Option<Vec<String>> {
        self.0
            .exclusions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Applies the exclusions recorded with [`Self::set_exclusions`] to `loaded`, when they differ
    /// from those it shows (REQ-097). The rule environment is built only then. Returns the new
    /// ids when its candidates changed.
    pub fn apply_latest_exclusions(
        &self,
        loaded: &Loaded,
        platform: &dyn Platform,
    ) -> Option<RecommendationsChangedEvent> {
        let patterns = self.latest_exclusions()?;
        if loaded.report.lock().exclusions == patterns {
            return None;
        }
        let rule_env = platform.rule_env();
        // Another save may have come meanwhile: the newest list is the one applied.
        let patterns = self.latest_exclusions().unwrap_or(patterns);
        let ids = loaded.apply_exclusions(&patterns, rule_env.links.as_ref())?;
        tracing::info!(
            candidates = ids.len(),
            "recomendaciones recalculadas con las exclusiones nuevas"
        );
        Some(RecommendationsChangedEvent {
            scan_id: loaded.scan_id,
            ids,
        })
    }

    /// Applies the exclusions saved now to the trees in memory, live or saved (REQ-097). A scan
    /// that is running or a saved scan that is loading applies them itself when it ends. Returns
    /// the new ids of each tree whose candidates changed: the window may hold ids of any of them.
    pub fn apply_exclusions_to_loaded(
        &self,
        platform: &dyn Platform,
    ) -> Vec<RecommendationsChangedEvent> {
        self.all_in_memory()
            .iter()
            .filter_map(|l| self.apply_latest_exclusions(l, platform))
            .collect()
    }

    /// Starts a scan on its own thread and returns its id.
    ///
    /// # Errors
    /// `Busy` when another scan is running; `Failed` when the thread cannot start.
    pub fn start(
        &self,
        platform: Arc<dyn Platform>,
        sink: Arc<dyn EventSink>,
        request: ScanRequest,
    ) -> IpcResult<u64> {
        let cancel = CancelToken::new();
        let id = {
            let mut state = self.lock();
            if state.busy() {
                return Err(IpcError::busy("ya hay un análisis en curso"));
            }
            let id = self.0.next_id.fetch_add(1, Ordering::Relaxed) + 1;
            state.running = Some(Running {
                id,
                cancel: cancel.clone(),
            });
            // The previous trees stay loaded until the new scan completes: a cancelled or failed
            // scan never discards the last finished result.
            id
        };
        let hub = self.clone();
        let spawned = std::thread::Builder::new()
            .name("scan".to_owned())
            .spawn(move || {
                let result = panic::catch_unwind(AssertUnwindSafe(|| {
                    run_scan(id, &cancel, platform.as_ref(), sink.as_ref(), request)
                }));
                let (event, done) = match result {
                    Ok(done) => done,
                    Err(_) => (
                        FinishedEvent::new(id, Outcome::Failed, Some(IpcError::internal().message)),
                        None,
                    ),
                };
                let done = done.map(|(loaded, pending)| (Arc::new(loaded), pending));
                {
                    let mut state = hub.lock();
                    state.running = None;
                    if let Some((loaded, _)) = &done {
                        if loaded.source == ScanSource::Cloud {
                            state.cloud = Some(Arc::clone(loaded));
                        } else {
                            state.show(Arc::clone(loaded));
                            state.saving += 1;
                        }
                    }
                }
                // The map of a cloud drive has no candidates to filter and is never written.
                let done = done.filter(|(loaded, _)| loaded.source != ScanSource::Cloud);
                // REQ-097: exclusions saved while the scan ran count before the result is shown.
                // A save that comes from here on applies them to this tree itself.
                if let Some((loaded, _)) = &done {
                    let applied = panic::catch_unwind(AssertUnwindSafe(|| {
                        hub.apply_latest_exclusions(loaded, platform.as_ref())
                    }));
                    if applied.is_err() {
                        tracing::error!("no se pudieron aplicar las exclusiones nuevas");
                    }
                }
                // The scan is over for the user as soon as the tree and the report are ready; its
                // files are written afterwards, still on this thread (only a completed scan gets
                // here: a cancelled or failed one never touches them, REQ-082).
                sink.finished(&event);
                if let Some((loaded, pending)) = done {
                    let save_error = hub.save(pending, &loaded.tree);
                    drop(loaded);
                    {
                        let mut state = hub.lock();
                        state.saving = state.saving.saturating_sub(1);
                    }
                    sink.saved(&SavedEvent {
                        scan_id: id,
                        save_error,
                    });
                }
            });
        if spawned.is_err() {
            self.lock().running = None;
            return Err(IpcError::failed("no se pudo iniciar el análisis"));
        }
        Ok(id)
    }

    /// Writes the files of a completed scan: its `.sws` (REQ-082) and its history digest
    /// (REQ-086). Saves run one at a time, and a scan older than the last one saved for its volume
    /// keeps the newer file. A panic is logged and reported as `failed`; it never poisons the hub.
    fn save(&self, pending: PendingSave, tree: &Tree) -> Option<&'static str> {
        let mut ledger = self
            .0
            .saves
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut save_error = None;
            if let Some((dir, meta)) = &pending.file {
                let serial = meta.volume_serial;
                let newer_saved = ledger
                    .last_saved
                    .get(&serial)
                    .is_some_and(|&last| last > meta.finished_at_ms);
                if newer_saved {
                    tracing::info!("ya se guardó un análisis más reciente de este disco");
                } else {
                    save_error = save_scan(dir, meta, tree);
                    if save_error.is_none() {
                        ledger.last_saved.insert(serial, meta.finished_at_ms);
                    }
                }
            }
            if let Some(history) = &pending.history {
                record_history(history, tree, pending.capacity, pending.finished_at_ms);
            }
            save_error
        }));
        result.unwrap_or_else(|_| {
            tracing::error!("el guardado del análisis falló de forma inesperada");
            Some("failed")
        })
    }

    /// Asks the running scan `id` to stop.
    ///
    /// # Errors
    /// `NotFound` when `id` is not the running scan.
    pub fn cancel(&self, id: u64) -> IpcResult<()> {
        match &self.lock().running {
            Some(running) if running.id == id => {
                running.cancel.cancel();
                Ok(())
            }
            _ => Err(IpcError::not_found(
                "no hay un análisis en curso con ese id",
            )),
        }
    }

    /// The finished scan `id`, live, saved or the map of the cloud drive. Only to read it.
    ///
    /// # Errors
    /// `NoScan` when nothing has finished, `NotFound` when `id` is an older scan.
    pub fn loaded(&self, id: u64) -> IpcResult<Arc<Loaded>> {
        let mut state = self.lock();
        if let Some(map) = state.cloud.as_ref().filter(|l| l.scan_id == id) {
            return Ok(Arc::clone(map));
        }
        match state.find(id) {
            Some(l) => Ok(l),
            None if state.loaded.is_none() => Err(IpcError::no_scan()),
            None => Err(IpcError::not_found("ese análisis ya no está disponible")),
        }
    }

    /// The current scan, live or saved, if there is one.
    #[cfg(test)]
    #[must_use]
    pub fn in_memory(&self) -> Option<Arc<Loaded>> {
        self.lock().loaded.clone()
    }

    /// The scans in memory of every drive, the current one first. Only to read them.
    #[must_use]
    pub fn all_in_memory(&self) -> Vec<Arc<Loaded>> {
        let state = self.lock();
        state.loaded.iter().chain(&state.parked).cloned().collect()
    }

    /// The scan `id`, only if it is the live scan of this session: the guard of every cleanup
    /// and every future action (REQ-084). One set aside counts too and becomes the current
    /// one (0.4.2): it is still the last live scan of its drive. A saved scan, an older scan or no scan at all is
    /// `Rejected`: its data may have changed on disk since, so it must be scanned again.
    ///
    /// # Errors
    /// `Rejected` unless `id` is a live scan in memory.
    pub fn require_live(&self, id: u64) -> IpcResult<Arc<Loaded>> {
        match self.lock().find(id) {
            Some(l) if l.source == ScanSource::Live => Ok(l),
            _ => Err(not_live()),
        }
    }

    /// The scan in memory, only if it is live (for actions that name no scan id).
    ///
    /// # Errors
    /// `Rejected` when the tree in memory is a saved scan or there is none.
    pub fn current_live(&self) -> IpcResult<Arc<Loaded>> {
        match &self.lock().loaded {
            Some(l) if l.source == ScanSource::Live => Ok(Arc::clone(l)),
            _ => Err(not_live()),
        }
    }

    /// Replaces the tree in memory by the one `read` returns (a saved scan, REQ-083). The tree
    /// in memory is set aside within a memory budget (0.4.2); while it reads no scan can start.
    /// When `reuse` accepts a tree already in memory, of this drive or set aside, that one is
    /// returned and nothing is read: a live scan stays live.
    ///
    /// # Errors
    /// `Busy` while a scan runs or another load is in progress; whatever `read` returns (then no
    /// scan is the current one).
    pub fn load_saved(
        &self,
        reuse: impl Fn(&Loaded) -> bool,
        read: impl FnOnce(u64) -> IpcResult<Loaded>,
    ) -> IpcResult<Arc<Loaded>> {
        let id = {
            let mut state = self.lock();
            if state.busy() {
                return Err(IpcError::busy("hay un análisis en curso"));
            }
            if let Some(l) = state.loaded.as_ref().filter(|l| reuse(l)) {
                return Ok(Arc::clone(l));
            }
            if let Some(at) = state.parked.iter().position(|l| reuse(l)) {
                let found = state.parked.remove(at);
                state.show(Arc::clone(&found));
                return Ok(found);
            }
            let old = state.loaded.take();
            state.park(old);
            state.loading = true;
            self.0.next_id.fetch_add(1, Ordering::Relaxed) + 1
        };
        let result = panic::catch_unwind(AssertUnwindSafe(|| read(id)))
            .unwrap_or_else(|_| Err(IpcError::internal()));
        let mut state = self.lock();
        state.loading = false;
        let loaded = Arc::new(result?);
        state.show(Arc::clone(&loaded));
        Ok(loaded)
    }

    /// Forgets the scans set aside, as after closing the app: the next load reads the file.
    #[cfg(test)]
    pub fn drop_parked(&self) {
        self.lock().parked.clear();
    }

    /// Drops every tree in memory that is a saved scan (its files were deleted).
    pub fn forget_saved(&self) {
        let mut state = self.lock();
        state.parked.retain(|l| l.source != ScanSource::Saved);
        if state
            .loaded
            .as_ref()
            .is_some_and(|l| l.source == ScanSource::Saved)
        {
            state.loaded = None;
        }
    }
}

fn not_live() -> IpcError {
    IpcError::rejected(
        "estos datos no son de un análisis hecho en esta sesión y pueden haber cambiado: \
         vuelve a analizar para limpiar",
    )
}

/// The guard other commands call before acting on a scan (REQ-084): the live scan `scan_id`
/// of this session, or `Rejected`.
///
/// # Errors
/// `Rejected` unless `scan_id` is the live scan in memory.
pub fn require_live_scan(state: &AppState, scan_id: u64) -> IpcResult<Arc<Loaded>> {
    state.hub.require_live(scan_id)
}

fn run_scan(
    id: u64,
    cancel: &CancelToken,
    platform: &dyn Platform,
    sink: &dyn EventSink,
    request: ScanRequest,
) -> (FinishedEvent, Option<(Loaded, PendingSave)>) {
    let started = std::time::Instant::now();
    let elapsed_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let ended = |outcome: Outcome, message: Option<String>| {
        let mut event = FinishedEvent::new(id, outcome, message);
        event.elapsed_ms = elapsed_ms();
        event
    };
    let failed = |message: String| ended(Outcome::Failed, Some(message));
    // Files listed, from the final progress event (entries minus folders).
    let files = AtomicU64::new(0);
    let finalizing = Finalizing::new(id, sink, started);
    let progress = |p: &Progress| {
        if p.done {
            files.store(p.entries.saturating_sub(p.directories), Ordering::Relaxed);
        }
        finalizing.walk(ProgressEvent::from_progress(id, p));
    };
    // Before reading anything: what changes from here on is for the next rescan.
    let cloud = matches!(request.method, ScanMethod::Cloud);
    let mut journal = request
        .letter
        .filter(|_| !cloud)
        .and_then(|l| platform.journal(l));
    // False again if the helper cannot read this drive and the normal scan stands in.
    let mut elevated = matches!(request.method, ScanMethod::Elevated(_));
    let walked = || {
        walk::scan(
            &request.root,
            &request.config,
            cancel,
            &progress,
            &SystemClock::new(),
        )
        .map(|scan| (!scan.cancelled).then(|| (scan.volume_serial, Tree::from_scan(scan))))
        .map_err(|e| e.to_string())
    };
    let read = match request.method {
        ScanMethod::Walk | ScanMethod::Cloud => walked(),
        ScanMethod::Elevated(mut session) => {
            let letter = request.letter.unwrap_or('C');
            let scans_dir = request.scans_dir.as_deref();
            let known_serial = request.volume_serial;
            // A double in the tests, otherwise the saved scan of this volume in the data folder.
            let mut saved_base = |serial: u64| {
                platform.saved_base(letter, serial).or_else(|| {
                    saved_base_on_disk(scans_dir?, letter, known_serial.unwrap_or(serial))
                })
            };
            let result = scan_elevated(
                session.as_mut(),
                letter,
                &request.root,
                &mut saved_base,
                cancel,
                &progress,
                request.config.progress_interval,
            );
            // The helper leaves now, not after the rules.
            drop(session);
            match result {
                Ok(done) => {
                    if let Some(next) = done.journal {
                        journal = Some(next);
                    }
                    if done.rescan {
                        files.store(count_files(&done.tree), Ordering::Relaxed);
                    }
                    Ok(Some((Some(done.volume_serial), done.tree)))
                }
                Err(HelperError::Cancelled) => Ok(None),
                // The helper works but this drive cannot be read that way (it is not NTFS, or its
                // index is damaged): the normal scan does not depend on it.
                Err(error @ HelperError::Failed(_)) => {
                    tracing::warn!(%error, "la MFT no se pudo leer: análisis normal");
                    elevated = false;
                    walked()
                }
                Err(error) => {
                    tracing::warn!(%error, "el análisis con permisos de administrador falló");
                    Err(
                        "el ayudante con permisos de administrador no pudo leer el disco"
                            .to_owned(),
                    )
                }
            }
        }
    };
    let (read_serial, tree) = match read {
        Ok(Some(read)) => read,
        Ok(None) => return (ended(Outcome::Cancelled, None), None),
        Err(message) => return (failed(message), None),
    };
    // A drive pulled out (or a share that dropped) while it was read does not stop the walk: every
    // folder after that fails on its own and the tree ends short. It is not a completed scan: it
    // must not be shown as the drive, saved over the good one nor used to clean.
    if !cloud && platform.root_is_gone(&request.root) {
        let mut event = failed("el disco dejó de estar disponible durante el análisis".to_owned());
        event.reason = Some(DiskFault::DriveGone.as_str());
        return (event, None);
    }
    let volume_serial = request.volume_serial.or(read_serial);
    // One environment per scan: the `ProtectedSet` is built (and its cloud-root warnings logged)
    // once and shared by the report and by `Loaded`.
    // Building the tree takes no cancel: a cancel that came meanwhile stops here.
    if cancel.is_cancelled() {
        return (ended(Outcome::Cancelled, None), None);
    }
    let rule_env = platform.rule_env();
    let is_cancelled = || cancel.is_cancelled();
    let (entries, listed_files) = (tree.len() as u64, files.load(Ordering::Relaxed));
    let stage = |stage: CandidateStage| {
        let (step, done, total) = match stage {
            CandidateStage::Matching { done, total } => (FinalStep::Rules, done, total),
            CandidateStage::Checking { done, total } => (FinalStep::Protected, done, total),
            CandidateStage::Measuring => (FinalStep::Sizes, 0, 0),
        };
        finalizing.step(step, done as u64, total as u64, entries, listed_files);
    };
    let report = if cloud {
        ScanReport::none(&request.settings)
    } else {
        build_report(
            &rule_env,
            &tree,
            request.volume,
            &request.settings,
            &is_cancelled,
            &stage,
        )
    };
    // The phases after the walk poll the token too: a cancel answers in about a second.
    if cancel.is_cancelled() {
        return (ended(Outcome::Cancelled, None), None);
    }
    let mut event = ended(Outcome::Completed, report.note());
    event.entries = tree.len() as u64;
    event.files = files.load(Ordering::Relaxed);
    event.elevated = elevated;
    // Only a completed scan reaches this point: a cancelled or failed one never touches the
    // saved file (REQ-082). The file is written after the finished event, by the scan thread.
    let file = if let (Some(serial), Some(letter), Some(dir)) =
        (volume_serial, request.letter, request.scans_dir)
    {
        // Only a tree read through the helper has every folder (a walked one misses those the user
        // cannot read), so only that one keeps the journal position a rescan starts from.
        let saved_journal = journal.filter(|_| elevated);
        let meta = ScanMeta {
            volume_serial: serial,
            letter,
            volume_class: request.volume,
            usn_journal_id: saved_journal.map(|j| j.journal_id),
            last_usn: saved_journal.map(|j| j.next_usn),
            elevated,
            finished_at_ms: event.finished_at_ms,
            elapsed_ms: event.elapsed_ms,
            capacity: request.capacity,
            free_bytes: request.free_bytes,
        };
        Some((dir, meta))
    } else {
        None
    };
    let pending = PendingSave {
        file,
        history: request.history,
        capacity: request.capacity,
        finished_at_ms: event.finished_at_ms,
    };
    let zones = if cloud {
        Vec::new()
    } else {
        zones::measure(&tree, &rule_env.protected)
    };
    let exclusion_env = ExclusionEnv::from_rule_env(&rule_env);
    let loaded = Loaded {
        exclusion_env,
        scan_id: id,
        source: if cloud {
            ScanSource::Cloud
        } else {
            ScanSource::Live
        },
        letter: request.letter,
        volume_serial,
        finished_at_ms: event.finished_at_ms,
        elevated,
        tree,
        capacity: request.capacity,
        protected: rule_env.protected,
        report,
        zones,
        settings: request.settings,
        journal,
    };
    (event, Some((loaded, pending)))
}

/// Saves a completed scan; on failure the previous file stays and the reason goes to the log
/// and, as a code, to the UI.
fn save_scan(dir: &Path, meta: &ScanMeta, tree: &Tree) -> Option<&'static str> {
    let path = dir.join(persist::file_name(meta.volume_serial));
    let started = std::time::Instant::now();
    match persist::save(&path, meta, tree) {
        Ok(bytes) => {
            tracing::info!(
                bytes,
                ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                "análisis guardado"
            );
            None
        }
        Err(error) => {
            tracing::warn!(%error, "no se pudo guardar el escaneo; se conserva el anterior");
            Some(if error.is_disk_full() {
                "disk_full"
            } else {
                "failed"
            })
        }
    }
}

/// Appends the digest of a completed scan to the volume's history (REQ-086). A failure only costs
/// the history point, never the scan.
fn record_history(target: &HistoryTarget, tree: &Tree, capacity: u64, finished_at_ms: u64) {
    let digest = Digest::from_tree(tree, finished_at_ms, capacity, target.used);
    match digest::append(&target.file, digest) {
        Ok(false) => {}
        Ok(true) => tracing::warn!("historial de análisis no válido; se empezó uno nuevo"),
        Err(error) => tracing::warn!("no se pudo guardar el historial de análisis: {error}"),
    }
}

/// A tree read through the helper.
struct ElevatedScan {
    tree: Tree,
    /// Serial of the volume, as the root folder reports it.
    volume_serial: u64,
    /// Position reached by a rescan.
    journal: Option<JournalCursor>,
    /// Only the changes were read.
    rescan: bool,
}

/// Reads the drive through the helper: the changes since a saved scan when there is one and the
/// journal still covers it, otherwise the whole MFT.
fn scan_elevated(
    session: &mut dyn ElevatedSession,
    letter: char,
    root: &Path,
    saved_base: &mut dyn FnMut(u64) -> Option<SavedBase>,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
    interval: Duration,
) -> Result<ElevatedScan, HelperError> {
    let (serial, root_id) = mft::folder_identity(root)?;
    if let Some(base) = saved_base(serial) {
        let mut listings = Vec::new();
        let end = match session.read_usn(letter, base.journal, cancel, &mut |l| listings.push(l)) {
            Err(error @ HelperError::Failed(_)) => {
                tracing::warn!(%error, "el diario no se pudo leer: análisis completo");
                None
            }
            end => Some(end?),
        };
        match end {
            None => {}
            Some(Changes::Done(next)) => match base.tree.patched(root_id, listings) {
                Ok(tree) => {
                    return Ok(ElevatedScan {
                        tree,
                        volume_serial: serial,
                        journal: Some(next),
                        rescan: true,
                    });
                }
                Err(reason) => tracing::info!(?reason, "los cambios no encajan: análisis completo"),
            },
            Some(Changes::Gap(reason)) => {
                tracing::info!(?reason, "el diario no sirve: análisis completo");
            }
            Some(Changes::Stopped) => return Err(HelperError::Cancelled),
        }
    }
    let clock = SystemClock::new();
    let mut assembler = Assembler::new(
        &root.to_string_lossy(),
        serial,
        root_id,
        progress,
        &clock,
        interval,
    );
    let result = session.scan_mft(letter, cancel, &mut |l| assembler.add(l));
    let scan = assembler.finish(result.is_err());
    result?;
    Ok(ElevatedScan {
        tree: Tree::from_scan(scan),
        volume_serial: serial,
        journal: None,
        rescan: false,
    })
}

/// The saved scan of a volume as the base of a rescan (REQ-094): only one written after an elevated
/// scan, which keeps its journal position, of the same drive letter (the paths in the tree start
/// with it). Anything else, or a file that does not load, means a full scan.
fn saved_base_on_disk(dir: &Path, letter: char, serial: u64) -> Option<SavedBase> {
    let path = dir.join(persist::file_name(serial));
    if !path.is_file() {
        return None;
    }
    let usable = |meta: &ScanMeta| {
        let journal = JournalCursor {
            journal_id: meta.usn_journal_id?,
            next_usn: meta.last_usn?,
        };
        (meta.volume_serial == serial && meta.letter.eq_ignore_ascii_case(&letter))
            .then_some(journal)
    };
    // The header alone says whether the tree is worth reading.
    match persist::read_header(&path) {
        Ok(header) if usable(&header.meta).is_some() => {}
        Ok(_) => return None,
        Err(error) => {
            tracing::info!(%error, "el análisis guardado no sirve de base: análisis completo");
            return None;
        }
    }
    match persist::load(&path) {
        Ok((header, tree)) => usable(&header.meta).map(|journal| SavedBase { tree, journal }),
        Err(error) => {
            tracing::info!(%error, "el análisis guardado no sirve de base: análisis completo");
            None
        }
    }
}

fn count_files(tree: &Tree) -> u64 {
    (0..u32::try_from(tree.len()).unwrap_or(u32::MAX))
        .filter(|&id| !tree.is_dir(id))
        .count() as u64
}

/// Runs `body` with a rule resolver over the platform's environment and the given settings
/// (REQ-057: markers come from the settings snapshot, never from the UI).
pub fn with_rule_resolver<T>(
    platform: &dyn Platform,
    settings: &Settings,
    body: impl FnOnce(&Resolver<'_>, &RuleEnv) -> T,
) -> T {
    with_rule_env(&platform.rule_env(), settings, body)
}

/// Like [`with_rule_resolver`] over an environment that is already built.
pub fn with_rule_env<T>(
    rule_env: &RuleEnv,
    settings: &Settings,
    body: impl FnOnce(&Resolver<'_>, &RuleEnv) -> T,
) -> T {
    // The same builder the CLI uses for a scheduled run (`MarkerSettings::read_from_settings`),
    // so both resolve `{Projects}` to the folder chosen in Settings.
    let markers = MarkerSettings::from_names(
        settings
            .markers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    );
    let resolver = Resolver::with_normalizers(
        rule_env.env.as_ref(),
        &rule_env.protected,
        rule_env.probe.as_ref(),
        &markers,
        (rule_env.upcase)(),
        (rule_env.short_names)(),
    );
    body(&resolver, rule_env)
}

/// The candidates of `tree` with the exclusions of `settings` (REQ-097). What the rules found
/// before the exclusions is kept, so that another list can be applied later
/// ([`Loaded::apply_exclusions`]) with the same result as a new scan.
pub(super) fn build_report(
    rule_env: &RuleEnv,
    tree: &Tree,
    volume: VolumeClass,
    settings: &Settings,
    cancelled: &(dyn Fn() -> bool + Sync),
    stage: &dyn Fn(CandidateStage),
) -> ScanReport {
    let (base, base_note) = match load_embedded() {
        Ok(rules) => {
            let base = with_rule_env(rule_env, settings, |resolver, rule_env| {
                let upcase = (rule_env.upcase)();
                build_candidates_with_stage(
                    &CandidateInputs {
                        rules: &rules,
                        resolver,
                        protected: &rule_env.protected,
                        tree,
                        volume,
                        upcase: upcase.as_ref(),
                        links: rule_env.links.as_ref(),
                        cancelled,
                    },
                    stage,
                )
            });
            (base, None)
        }
        Err(error) => (
            CandidateReport::default(),
            Some(format!("no se pudieron cargar las reglas: {}", error.0)),
        ),
    };
    let upcase = (rule_env.upcase)();
    let short = (rule_env.short_names)();
    let (report, note) = apply_user_exclusions(
        &base,
        base_note.as_deref(),
        tree,
        &settings.exclusions,
        rule_env.env.as_ref(),
        upcase.as_ref(),
        short.as_ref(),
        rule_env.links.as_ref(),
    );
    ScanReport {
        base,
        base_note,
        current: Mutex::new(CurrentReport {
            exclusions: settings.exclusions.clone(),
            report: Arc::new(report),
            note,
        }),
    }
}

/// REQ-097: excluded paths are measured but never candidates, and what a candidate holds under an
/// exclusion leaves its estimate. A list that does not compile (the settings were validated, so
/// this is unexpected) gives no candidates at all. The one path both a scan and a change of the
/// list in Settings go through.
#[expect(clippy::too_many_arguments, reason = "the parts of a rule environment")]
fn apply_user_exclusions(
    base: &CandidateReport,
    base_note: Option<&str>,
    tree: &Tree,
    patterns: &[String],
    env: &dyn EnvSource,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
    links: &dyn LinkSource,
) -> (CandidateReport, Option<String>) {
    if let Some(note) = base_note {
        return (CandidateReport::default(), Some(note.to_owned()));
    }
    match ExclusionSet::compile(patterns, env, upcase, short) {
        Ok(excluded) => (
            exclusions::apply_to_report(base.clone(), tree, &excluded, upcase, short, links),
            None,
        ),
        Err(error) => (
            CandidateReport::default(),
            Some(format!("no se pudieron aplicar las exclusiones: {error}")),
        ),
    }
}
