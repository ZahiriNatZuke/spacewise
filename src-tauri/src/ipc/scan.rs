//! The scan hub: runs one scan at a time on its own thread, reports progress as events and keeps
//! the finished tree with its candidates for `get_node` and `get_recommendations`
//! (REQ-005, REQ-057).
//!
//! The UI never sends a path: it names a drive letter, and the root is built here.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use spacewise_helper::client::HelperError;
use spacewise_rules::candidates::{CandidateInputs, CandidateReport, build_candidates};
use spacewise_rules::load::load_embedded;
use spacewise_rules::pattern::Marker;
use spacewise_rules::protected::ProtectedSet;
use spacewise_rules::resolve::{MarkerSettings, Resolver};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::categorize::Category;
use spacewise_scanner::mft::{self, Assembler};
use spacewise_scanner::progress::{Progress, ProgressSink, SystemClock};
use spacewise_scanner::tree::Tree;
use spacewise_scanner::usn::{Changes, JournalCursor};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_scanner::walk::{self, ScanConfig};

use super::error::{IpcError, IpcResult};
use super::zones::{self, ProtectedZoneDto};
use crate::helper_client::ElevatedSession;
use crate::platform::{Platform, RuleEnv};
use crate::settings::Settings;

/// Event with the partial result of a running scan (REQ-005: at least once per second).
pub const PROGRESS_EVENT: &str = "scan://progress";
/// Event emitted once when a scan ends, whatever the outcome.
pub const FINISHED_EVENT: &str = "scan://finished";

/// One of the largest nodes found so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TopDto {
    pub name: String,
    pub allocated_bytes: u64,
    /// Category of the node by the name rules.
    pub category: Category,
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
        }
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
        }
    }
}

/// Where the events go: Tauri in the app, a recorder in the tests.
pub trait EventSink: Send + Sync {
    fn progress(&self, event: &ProgressEvent);
    fn finished(&self, event: &FinishedEvent);
}

/// A finished scan, kept until the next one starts.
pub struct Loaded {
    pub scan_id: u64,
    pub tree: Tree,
    /// Capacity of the scanned volume in bytes (0 when unknown).
    pub capacity: u64,
    /// Protected zones (REQ-030), to mark nodes and candidates (REQ-018).
    pub protected: ProtectedSet,
    pub report: CandidateReport,
    /// Protected folders measured in the tree (the «Protegida» rows of the Summary).
    pub zones: Vec<ProtectedZoneDto>,
    /// Why the rules could not run, when they could not.
    pub rules_note: Option<String>,
    /// Settings the scan ran with: the markers that resolved the rule roots.
    pub settings: Settings,
    /// Position of the USN journal this tree is up to date to: what a saved scan keeps to be
    /// rescanned later (REQ-094). `None` when the volume has no journal.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read when the scan is saved to a .sws file")
    )]
    pub journal: Option<JournalCursor>,
}

struct Running {
    id: u64,
    cancel: CancelToken,
}

#[derive(Default)]
struct HubState {
    running: Option<Running>,
    loaded: Option<Arc<Loaded>>,
}

#[derive(Default)]
struct HubShared {
    next_id: AtomicU64,
    state: Mutex<HubState>,
}

/// Where the folders come from. The result is the same tree.
pub enum ScanSource {
    /// Walking the folders, without admin.
    Walk,
    /// The helper: the MFT, or the changes since a saved scan (REQ-094).
    Elevated(Box<dyn ElevatedSession>),
}

/// What a scan needs.
pub struct ScanRequest {
    pub root: PathBuf,
    /// Drive whose root is `root`; `None` in the tests that scan a folder.
    pub letter: Option<char>,
    pub source: ScanSource,
    pub volume: VolumeClass,
    /// Capacity of the volume in bytes (REQ-012 threshold); 0 when unknown.
    pub capacity: u64,
    pub config: ScanConfig,
    /// Settings snapshot (marker values for the rules).
    pub settings: Settings,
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
        if state.running.is_some() {
            return Err(IpcError::busy("hay un análisis en curso"));
        }
        let result = body();
        drop(state);
        result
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
            if state.running.is_some() {
                return Err(IpcError::busy("ya hay un análisis en curso"));
            }
            let id = self.0.next_id.fetch_add(1, Ordering::Relaxed) + 1;
            state.running = Some(Running {
                id,
                cancel: cancel.clone(),
            });
            // The previous tree stays loaded until the new scan completes: a cancelled or failed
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
                let (event, loaded) = match result {
                    Ok(done) => done,
                    Err(_) => (
                        FinishedEvent::new(id, Outcome::Failed, Some(IpcError::internal().message)),
                        None,
                    ),
                };
                {
                    let mut state = hub.lock();
                    state.running = None;
                    if let Some(done) = loaded {
                        state.loaded = Some(Arc::new(done));
                    }
                }
                sink.finished(&event);
            });
        if spawned.is_err() {
            self.lock().running = None;
            return Err(IpcError::failed("no se pudo iniciar el análisis"));
        }
        Ok(id)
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

    /// The finished scan that is loaded now, whatever its id.
    ///
    /// # Errors
    /// `NoScan` when nothing has finished.
    pub fn current(&self) -> IpcResult<Arc<Loaded>> {
        self.lock()
            .loaded
            .as_ref()
            .map(Arc::clone)
            .ok_or_else(IpcError::no_scan)
    }

    /// The finished scan `id`.
    ///
    /// # Errors
    /// `NoScan` when nothing has finished, `NotFound` when `id` is an older scan.
    pub fn loaded(&self, id: u64) -> IpcResult<Arc<Loaded>> {
        match &self.lock().loaded {
            None => Err(IpcError::no_scan()),
            Some(l) if l.scan_id == id => Ok(Arc::clone(l)),
            Some(_) => Err(IpcError::not_found("ese análisis ya no está disponible")),
        }
    }
}

fn run_scan(
    id: u64,
    cancel: &CancelToken,
    platform: &dyn Platform,
    sink: &dyn EventSink,
    request: ScanRequest,
) -> (FinishedEvent, Option<Loaded>) {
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
    let progress = |p: &Progress| {
        if p.done {
            files.store(p.entries.saturating_sub(p.directories), Ordering::Relaxed);
        }
        sink.progress(&ProgressEvent::from_progress(id, p));
    };
    // Before reading anything: what changes from here on is for the next rescan.
    let mut journal = request.letter.and_then(|l| platform.journal(l));
    let walked = || {
        walk::scan(
            &request.root,
            &request.config,
            cancel,
            &progress,
            &SystemClock::new(),
        )
        .map(|scan| (!scan.cancelled).then(|| Tree::from_scan(scan)))
        .map_err(|e| e.to_string())
    };
    let tree = match request.source {
        ScanSource::Walk => walked(),
        ScanSource::Elevated(mut session) => {
            let result = scan_elevated(
                session.as_mut(),
                request.letter.unwrap_or('C'),
                &request.root,
                platform,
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
                    Ok(Some(done.tree))
                }
                Err(HelperError::Cancelled) => Ok(None),
                // The helper works but this drive cannot be read that way (it is not NTFS, or its
                // index is damaged): the normal scan does not depend on it.
                Err(error @ HelperError::Failed(_)) => {
                    tracing::warn!(%error, "la MFT no se pudo leer: análisis normal");
                    walked()
                }
                Err(error) => {
                    tracing::warn!(%error, "el análisis con permisos de administrador falló");
                    Err(
                        "el ayudante con permisos de administrador no pudo leer la unidad"
                            .to_owned(),
                    )
                }
            }
        }
    };
    let tree = match tree {
        Ok(Some(tree)) => tree,
        Ok(None) => return (ended(Outcome::Cancelled, None), None),
        Err(message) => return (failed(message), None),
    };
    // One environment per scan: the `ProtectedSet` is built (and its cloud-root warnings logged)
    // once and shared by the report and by `Loaded`.
    let rule_env = platform.rule_env();
    let is_cancelled = || cancel.is_cancelled();
    let (report, rules_note) = build_report(
        &rule_env,
        &tree,
        request.volume,
        &request.settings,
        &is_cancelled,
    );
    // The phases after the walk poll the token too: a cancel answers in about a second.
    if cancel.is_cancelled() {
        return (ended(Outcome::Cancelled, None), None);
    }
    let mut event = ended(Outcome::Completed, rules_note.clone());
    event.entries = tree.len() as u64;
    event.files = files.load(Ordering::Relaxed);
    let zones = zones::measure(&tree, &rule_env.protected);
    let loaded = Loaded {
        scan_id: id,
        tree,
        capacity: request.capacity,
        protected: rule_env.protected,
        report,
        zones,
        rules_note,
        settings: request.settings,
        journal,
    };
    (event, Some(loaded))
}

/// A tree read through the helper.
struct ElevatedScan {
    tree: Tree,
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
    platform: &dyn Platform,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
    interval: Duration,
) -> Result<ElevatedScan, HelperError> {
    let (serial, root_id) = mft::folder_identity(root)?;
    if let Some(base) = platform.saved_base(letter, serial) {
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
        journal: None,
        rescan: false,
    })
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
    let mut markers = MarkerSettings::new();
    for (name, value) in &settings.markers {
        if let Some(marker) = Marker::from_name(name) {
            markers.set(marker, value);
        }
    }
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

fn build_report(
    rule_env: &RuleEnv,
    tree: &Tree,
    volume: VolumeClass,
    settings: &Settings,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> (CandidateReport, Option<String>) {
    let rules = match load_embedded() {
        Ok(rules) => rules,
        Err(error) => {
            return (
                CandidateReport::default(),
                Some(format!("no se pudieron cargar las reglas: {}", error.0)),
            );
        }
    };
    let report = with_rule_env(rule_env, settings, |resolver, rule_env| {
        let upcase = (rule_env.upcase)();
        build_candidates(&CandidateInputs {
            rules: &rules,
            resolver,
            protected: &rule_env.protected,
            tree,
            volume,
            upcase: upcase.as_ref(),
            links: rule_env.links.as_ref(),
            cancelled,
        })
    });
    (report, None)
}
