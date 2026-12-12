//! Expert mode and duplicates (REQ-089 to REQ-091, REQ-095, REQ-096): the IPC side of
//! [`spacewise_cleaner::manual`] and [`spacewise_cleaner::dupes`].
//!
//! The UI never sends a path. Expert mode takes node ids of the live scan; duplicates take the
//! id of a search the backend ran and kept, and the indices of its groups and copies. Every
//! order resolves its paths here, shows them in a native confirmation opened by Rust and runs
//! through the revalidation of the engine (REQ-031) into the Recycle Bin only.
//!
//! Expert mode lives only in memory: every start of the app begins with it off (REQ-090).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use spacewise_cleaner::dry_run::ItemResult;
use spacewise_cleaner::dupes::{self, FindConfig, RemovalRejected, Selection};
use spacewise_cleaner::engine::CancelToken;
use spacewise_cleaner::manual::{
    self, ExpertMode, ManualKind, ManualReport, OrderRejected, ReadyItem, RunError,
};
use spacewise_rules::protected::{ProtectedSet, Tier};
use spacewise_scanner::tree::{NodeId, Tree};

use super::clean::{RunSlot, is_busy};
use super::error::{IpcError, IpcResult};
use super::scan::{ExclusionMatcher, Loaded, require_live_scan};
use super::validate;
use crate::native_confirm;
use crate::state::AppState;

/// Event with the progress of a duplicate search.
pub const DUPLICATES_PROGRESS_EVENT: &str = "duplicates://progress";

/// Least time between two progress events.
const PROGRESS_EVERY: Duration = Duration::from_millis(150);

/// What the backend keeps between commands. Never written to disk.
#[derive(Default)]
pub struct ManualState {
    expert: Mutex<ExpertMode>,
    search: Mutex<SearchSlot>,
    next_search: AtomicU64,
}

#[derive(Default)]
struct SearchSlot {
    /// Token of the search that runs now.
    running: Option<CancelToken>,
    /// The last finished search, the only one a removal order can name.
    last: Option<Arc<Search>>,
}

struct Search {
    search_id: u64,
    scan_id: u64,
    report: dupes::Report,
}

impl ManualState {
    fn expert_lock(&self) -> MutexGuard<'_, ExpertMode> {
        self.expert
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn search_lock(&self) -> MutexGuard<'_, SearchSlot> {
        self.search
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Expert mode as it is now.
    #[must_use]
    pub fn expert(&self) -> ExpertMode {
        *self.expert_lock()
    }
}

// ---- DTOs -------------------------------------------------------------------------------------

/// What happened to one item of a manual order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManualItemDto {
    pub node_id: NodeId,
    pub path: String,
    pub size_on_disk: u64,
    /// Stable result token (`recycled`, `skipped:...`, `rejected:...`, ...).
    pub result: String,
    /// Only for `contents_moved_to_recycle_bin`: entries sent to the Recycle Bin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_recycled: Option<u64>,
    /// Only for `contents_moved_to_recycle_bin`: protected entries and cloud files left in place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_kept: Option<u64>,
    /// Only for `contents_moved_to_recycle_bin`: entries the Recycle Bin did not take.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_failed: Option<u64>,
    /// Bytes of the scan left in place on purpose inside the folder (protected, excluded or
    /// cloud entries); 0 when nothing stayed.
    pub kept_bytes: u64,
    /// Bytes of the scan that stayed because the Recycle Bin did not take them; 0 when none.
    pub failed_bytes: u64,
}

/// Report of `expert_recycle` and `recycle_duplicates`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManualReportDto {
    pub items: Vec<ManualItemDto>,
    pub cancelled: bool,
    pub lock_was_abandoned: bool,
    pub log_errors: u32,
    /// Bytes now in the Recycle Bin: not free until the bin is emptied (REQ-029). What stayed
    /// inside a folder of the order is not counted.
    pub moved_to_recycle_bin_bytes: u64,
    /// Bytes left in place on purpose inside the folders of the order (REQ-030, REQ-097).
    pub kept_bytes: u64,
}

/// Payload of [`DUPLICATES_PROGRESS_EVENT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DuplicatesProgressEvent {
    pub scan_id: u64,
    /// `sizes`, `partial` or `full`.
    pub phase: &'static str,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// One copy of a duplicate group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateCopyDto {
    pub node_id: NodeId,
    pub path: String,
    pub on_disk: u64,
    /// Last write, milliseconds since 1970-01-01 UTC.
    pub modified_ms: u64,
    /// `user_data` when the copy is protected personal data (needs expert mode, REQ-096).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<&'static str>,
}

/// Files with the same size and content, oldest copy first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateGroupDto {
    /// Size of each copy.
    pub size: u64,
    /// Bytes freed by keeping one copy.
    pub recoverable: u64,
    pub copies: Vec<DuplicateCopyDto>,
}

/// Files left out of a search, by reason (REQ-095).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DuplicatesSkippedDto {
    pub cloud: u64,
    pub system: u64,
    pub hardlinks: u64,
    pub reparse: u64,
    pub excluded: u64,
    pub unreadable: u64,
}

/// Answer of `find_duplicates`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicatesDto {
    /// Names this search in `recycle_duplicates`.
    pub search_id: u64,
    pub scan_id: u64,
    /// The size threshold used, in bytes.
    pub min_size: u64,
    /// Largest recoverable space first.
    pub groups: Vec<DuplicateGroupDto>,
    /// Groups found beyond the limit of the list.
    pub groups_dropped: u64,
    pub recoverable: u64,
    pub skipped: DuplicatesSkippedDto,
    pub cancelled: bool,
}

/// The copies of one group to send to the Recycle Bin: indices of the answer of
/// `find_duplicates`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuplicateSelection {
    pub group: u32,
    pub copies: Vec<u32>,
}

/// Where the progress of a search goes (the window, or a test double).
pub trait DuplicatesSink: Send + Sync {
    fn progress(&self, event: &DuplicatesProgressEvent);
}

// ---- helpers ----------------------------------------------------------------------------------

/// The user's exclusions as saved now (REQ-097), compiled with the environment of the scan.
fn current_exclusions(state: &AppState, loaded: &Loaded) -> ExclusionMatcher {
    let patterns = state.lock_settings().settings.exclusions.clone();
    loaded.exclusion_env.matcher(&patterns)
}

/// REQ-097: an excluded path is never an item of an expert or duplicates order. Checked before
/// the dialog; the revalidation also gets the exclusions, so an excluded entry inside a folder of
/// the order stays where it is.
fn refuse_excluded<'a>(
    excluded: &ExclusionMatcher,
    paths: impl IntoIterator<Item = &'a str>,
) -> IpcResult<()> {
    if excluded.is_empty() {
        return Ok(());
    }
    match paths.into_iter().find(|p| excluded.is_excluded(p)) {
        Some(path) => Err(IpcError::rejected(format!(
            "«{path}» está en una ruta excluida en Ajustes; no se toca"
        ))),
        None => Ok(()),
    }
}

fn tier_token(tier: Option<Tier>) -> Option<&'static str> {
    tier.map(Tier::token)
}

/// 100-ns intervals since 1601 to milliseconds since 1970.
fn filetime_to_unix_ms(filetime: u64) -> u64 {
    const UNIX_EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;
    filetime.saturating_sub(UNIX_EPOCH_AS_FILETIME) / 10_000
}

fn order_error(error: OrderRejected) -> IpcError {
    let message = match error {
        OrderRejected::ExpertModeOff => "el modo experto está apagado".to_owned(),
        OrderRejected::Empty => "no se eligió ningún elemento".to_owned(),
        OrderRejected::TooMany(n) => {
            format!("{n} elementos; como mucho {} por orden", manual::MAX_ITEMS)
        }
        OrderRejected::Repeated(id) => format!("el nodo {id} está repetido"),
        OrderRejected::UnknownNode(id) => format!("el nodo {id} no está en este análisis"),
        OrderRejected::ScanRoot(id) => format!("el nodo {id} es la unidad entera"),
        OrderRejected::Nested(id) => format!("el nodo {id} está dentro de otro elegido"),
        OrderRejected::SystemTier(id) => format!("el nodo {id} es una zona protegida del sistema"),
        OrderRejected::ContainsSystem(id) => {
            format!("el nodo {id} contiene una zona protegida del sistema")
        }
        OrderRejected::Cloud(id) => format!("el nodo {id} es un archivo de nube"),
        OrderRejected::Incomplete(id) => {
            format!("el nodo {id} tiene carpetas que no se pudieron leer")
        }
        OrderRejected::UserDataNeedsExpert(id) => {
            format!("el nodo {id} son datos personales: necesita el modo experto")
        }
    };
    IpcError::rejected(message)
}

fn removal_error(error: RemovalRejected) -> IpcError {
    let message = match error {
        RemovalRejected::Empty => "no se eligió ninguna copia".to_owned(),
        RemovalRejected::TooMany(n) => {
            format!("{n} copias; como mucho {} por orden", manual::MAX_ITEMS)
        }
        RemovalRejected::UnknownGroup(g) => format!("el grupo {g} no está en la búsqueda"),
        RemovalRejected::RepeatedGroup(g) => format!("el grupo {g} está repetido"),
        RemovalRejected::UnknownCopy(g, c) => format!("la copia {c} no está en el grupo {g}"),
        RemovalRejected::RepeatedCopy(g, c) => {
            format!("la copia {c} del grupo {g} está repetida")
        }
        RemovalRejected::NoCopyLeft(g) => {
            format!("en el grupo {g} debe quedar al menos una copia")
        }
        RemovalRejected::NeedsExpert(g, c) => {
            format!("la copia {c} del grupo {g} son datos personales: necesita el modo experto")
        }
        RemovalRejected::System(g, c) => {
            format!("la copia {c} del grupo {g} es una zona protegida del sistema")
        }
    };
    IpcError::rejected(message)
}

pub(crate) fn report_dto(report: &ManualReport) -> ManualReportDto {
    let items = report
        .items
        .iter()
        .map(|i| {
            let contents = match i.result {
                ItemResult::ContentsMovedToRecycleBin {
                    recycled,
                    kept,
                    failed,
                    ..
                } => Some((recycled, kept, failed)),
                _ => None,
            };
            ManualItemDto {
                node_id: i.node,
                path: i.path.clone(),
                size_on_disk: i.size_on_disk,
                result: i.result.token(),
                contents_recycled: contents.map(|c| c.0),
                contents_kept: contents.map(|c| c.1),
                contents_failed: contents.map(|c| c.2),
                kept_bytes: i.kept_bytes,
                failed_bytes: i.failed_bytes,
            }
        })
        .collect();
    ManualReportDto {
        items,
        cancelled: report.cancelled,
        lock_was_abandoned: report.lock_was_abandoned,
        log_errors: report.log_errors,
        moved_to_recycle_bin_bytes: report.moved_to_recycle_bin_bytes(),
        kept_bytes: report.kept_bytes(),
    }
}

/// Runs a confirmed order under the cleanup mutex, with `ctx_set` as the protected list the
/// revalidation enforces. Marks the run as this process's cleanup, so `cancel_cleanup` stops it
/// and no other cleanup starts meanwhile. `tree` is the scan the order came from: it sizes
/// what stayed inside each folder, so only what went is reported as sent.
fn run_order(
    state: &AppState,
    ctx_set: &ProtectedSet,
    items: &[ReadyItem],
    kind: ManualKind,
    tree: &Tree,
) -> IpcResult<ManualReportDto> {
    let cancel = CancelToken::new();
    let _slot = RunSlot::take(state, &cancel)?;
    let lock = state.backend.lock().map_err(IpcError::failed)?;
    let mut out = None;
    state
        .backend
        .with_manual(ctx_set, &mut |ctx, recycler| {
            let mut run = manual::run(
                lock,
                state.backend.oplog(),
                ctx,
                recycler,
                items,
                kind,
                &cancel,
            );
            if let Ok(report) = &mut run {
                report.measure(ctx, tree);
            }
            out = Some(run);
        })
        .map_err(IpcError::failed)?;
    match out.ok_or_else(IpcError::internal)? {
        Ok(report) => Ok(report_dto(&report)),
        Err(RunError::Busy) => Err(IpcError::busy("hay otra limpieza en curso")),
        Err(RunError::Lock(error)) => Err(IpcError::failed(error.to_string())),
    }
}

/// Fails with `Busy` when a cleanup runs here or in another process: the dialog is not shown
/// when its answer would be wasted.
fn ensure_idle(state: &AppState) -> IpcResult<()> {
    if is_busy(state)? {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    Ok(())
}

// ---- expert mode ------------------------------------------------------------------------------

/// `get_expert_mode`: whether expert mode is on (REQ-090).
#[must_use]
pub fn get_expert_mode(state: &AppState) -> bool {
    state.manual.expert().is_on()
}

/// `set_expert_mode(on)`: turning it on needs the native confirmation (REQ-090); turning it off
/// never asks. Returns the mode as it is afterwards.
///
/// # Errors
/// `Cancelled` when the confirmation was not accepted: the mode stays off.
pub fn set_expert_mode(state: &AppState, on: bool) -> IpcResult<bool> {
    if !on {
        *state.manual.expert_lock() = ExpertMode::Off;
        return Ok(false);
    }
    if state.manual.expert().is_on() {
        return Ok(true);
    }
    let language = state.lock_settings().settings.language;
    if !native_confirm::confirm_expert_mode(state.dialog.as_ref(), language) {
        return Err(IpcError::cancelled(
            "no se confirmó el modo experto; sigue apagado",
        ));
    }
    *state.manual.expert_lock() = ExpertMode::On;
    tracing::info!("modo experto encendido");
    Ok(true)
}

/// `expert_recycle(scan_id, node_ids)`: sends 1 to 50 nodes of the live scan to the Recycle Bin
/// (REQ-091). The paths come from the tree; the identity of each item is read before the native
/// confirmation and checked again, with the System tier, right before acting.
///
/// # Errors
/// `InvalidArgument` (more than 50 ids), `Rejected` (not the live scan of this session: a saved, older or missing one, REQ-084), `Rejected`
/// (expert mode off, a node not allowed, an item that changed since the scan), `Busy`,
/// `Cancelled` (the dialog), `Failed`.
pub fn expert_recycle(
    state: &AppState,
    scan_id: u64,
    node_ids: &[u32],
) -> IpcResult<ManualReportDto> {
    let ids = validate::id_list("node_ids", node_ids, manual::MAX_ITEMS)?;
    let mode = state.manual.expert();
    if !mode.is_on() {
        return Err(order_error(OrderRejected::ExpertModeOff));
    }
    let loaded = require_live_scan(state, scan_id)?;
    if state.lock_cleanup_run().is_some() {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    let excluded = current_exclusions(state, &loaded);
    let protected = state.platform.rule_env().protected;
    let items =
        manual::resolve_expert_order(&loaded.tree, ids, &protected, mode).map_err(order_error)?;
    refuse_excluded(&excluded, items.iter().map(|i| i.path.as_str()))?;
    let mut ready = Vec::with_capacity(items.len());
    for item in items {
        let identity = manual::identify(&item).map_err(|_| {
            IpcError::rejected(format!(
                "«{}» ya no está como en el análisis; vuelve a analizar",
                item.path
            ))
        })?;
        ready.push(ReadyItem {
            item,
            identity,
            content: None,
            keep: Vec::new(),
        });
    }
    ensure_idle(state)?;
    let paths: Vec<String> = ready.iter().map(|r| r.item.path.clone()).collect();
    let bytes = ready.iter().map(|r| r.item.size_on_disk).sum();
    let language = state.lock_settings().settings.language;
    if !native_confirm::confirm_expert_recycle(state.dialog.as_ref(), language, &paths, bytes) {
        return Err(IpcError::cancelled(
            "se canceló la confirmación; no se tocó nada",
        ));
    }
    // Turned off while the dialog was open: the order no longer holds.
    if !state.manual.expert().is_on() {
        return Err(order_error(OrderRejected::ExpertModeOff));
    }
    let ctx_set = protected
        .system_tier_only()
        .with_exclusions(excluded.set().clone());
    run_order(state, &ctx_set, &ready, ManualKind::Expert, &loaded.tree)
}

// ---- duplicates -------------------------------------------------------------------------------

/// Marks a search as running until dropped.
struct SearchRun<'a> {
    state: &'a AppState,
}

impl<'a> SearchRun<'a> {
    fn take(state: &'a AppState, token: &CancelToken) -> IpcResult<Self> {
        let mut slot = state.manual.search_lock();
        if slot.running.is_some() {
            return Err(IpcError::busy("ya hay una búsqueda de duplicados en curso"));
        }
        slot.running = Some(token.clone());
        Ok(Self { state })
    }
}

impl Drop for SearchRun<'_> {
    fn drop(&mut self) {
        self.state.manual.search_lock().running = None;
    }
}

fn duplicates_dto(search: &Search, min_size: u64) -> DuplicatesDto {
    let report = &search.report;
    let groups = report
        .groups
        .iter()
        .map(|g| DuplicateGroupDto {
            size: g.size,
            recoverable: g.recoverable(),
            copies: g
                .copies
                .iter()
                .map(|c| DuplicateCopyDto {
                    node_id: c.node,
                    path: c.path.clone(),
                    on_disk: c.on_disk,
                    modified_ms: filetime_to_unix_ms(c.modified),
                    tier: tier_token(c.tier),
                })
                .collect(),
        })
        .collect();
    let s = report.skipped;
    DuplicatesDto {
        search_id: search.search_id,
        scan_id: search.scan_id,
        min_size,
        groups,
        groups_dropped: report.groups_dropped,
        recoverable: report.recoverable(),
        skipped: DuplicatesSkippedDto {
            cloud: s.cloud,
            system: s.system,
            hardlinks: s.hardlinks,
            reparse: s.reparse,
            excluded: s.excluded,
            unreadable: s.unreadable,
        },
        cancelled: report.cancelled,
    }
}

/// `find_duplicates(scan_id, min_size)`: searches the live scan (REQ-095). Blocks until it ends
/// or is cancelled; the progress goes to `sink`. A cancelled search answers what it had found
/// (only whole groups, each hashed in full).
///
/// # Errors
/// `InvalidArgument` (`min_size` outside 64 KiB..1 GiB), `Rejected` (not the live scan of this
/// session, REQ-084), `Busy` (another search runs).
pub fn find_duplicates(
    state: &AppState,
    sink: &dyn DuplicatesSink,
    scan_id: u64,
    min_size: u64,
) -> IpcResult<DuplicatesDto> {
    if !(dupes::MIN_MIN_SIZE..=dupes::MAX_MIN_SIZE).contains(&min_size) {
        return Err(IpcError::invalid(format!(
            "«min_size» debe estar entre {} y {}",
            dupes::MIN_MIN_SIZE,
            dupes::MAX_MIN_SIZE
        )));
    }
    let loaded = require_live_scan(state, scan_id)?;
    let cancel = CancelToken::new();
    let _run = SearchRun::take(state, &cancel)?;
    let protected = state.platform.rule_env().protected;
    let mut last = None::<Instant>;
    let mut progress = |p: &dupes::Progress| {
        let now = Instant::now();
        if last.is_some_and(|t| now.duration_since(t) < PROGRESS_EVERY) {
            return;
        }
        last = Some(now);
        sink.progress(&DuplicatesProgressEvent {
            scan_id,
            phase: p.phase.token(),
            files_done: p.files_done,
            files_total: p.files_total,
            bytes_done: p.bytes_done,
            bytes_total: p.bytes_total,
        });
    };
    // REQ-097: files under an exclusion saved now are never compared nor offered.
    let excluded = current_exclusions(state, &loaded);
    let is_excluded = |path: &str| !excluded.is_empty() && excluded.is_excluded(path);
    let report = dupes::find(
        &loaded.tree,
        &protected,
        FindConfig { min_size },
        &is_excluded,
        &cancel,
        &mut progress,
    );
    let search = Arc::new(Search {
        search_id: state.manual.next_search.fetch_add(1, Ordering::Relaxed) + 1,
        scan_id,
        report,
    });
    state.manual.search_lock().last = Some(Arc::clone(&search));
    Ok(duplicates_dto(&search, min_size))
}

/// `cancel_duplicates`: the running search stops after the file it is reading.
///
/// # Errors
/// `NotFound` when no search runs.
pub fn cancel_duplicates(state: &AppState) -> IpcResult<()> {
    match state.manual.search_lock().running.as_ref() {
        Some(token) => {
            token.cancel();
            Ok(())
        }
        None => Err(IpcError::not_found(
            "no hay una búsqueda de duplicados en curso",
        )),
    }
}

/// `recycle_duplicates(scan_id, search_id, selections)`: sends the chosen copies to the Recycle
/// Bin (REQ-096). At least one copy of each group stays; `user_data` copies need expert mode.
/// Each copy is skipped, and logged, when its identity, size or date changed or no copy that
/// stays is still there.
///
/// # Errors
/// `InvalidArgument` (too many entries), `Rejected` (not the live scan of this session, REQ-084,
/// or the order breaks a rule), `NotFound` (not the last search), `Busy`, `Cancelled` (the
/// dialog), `Failed`.
pub fn recycle_duplicates(
    state: &AppState,
    scan_id: u64,
    search_id: u64,
    selections: &[DuplicateSelection],
) -> IpcResult<ManualReportDto> {
    if selections.len() > manual::MAX_ITEMS {
        return Err(IpcError::invalid(format!(
            "«selections» supera los {} elementos",
            manual::MAX_ITEMS
        )));
    }
    for s in selections {
        validate::id_list("copies", &s.copies, manual::MAX_ITEMS)?;
    }
    let loaded = require_live_scan(state, scan_id)?;
    let search = {
        let slot = state.manual.search_lock();
        if slot.running.is_some() {
            return Err(IpcError::busy("hay una búsqueda de duplicados en curso"));
        }
        match &slot.last {
            Some(s) if s.search_id == search_id && s.scan_id == scan_id => Arc::clone(s),
            _ => {
                return Err(IpcError::not_found(
                    "esa búsqueda de duplicados ya no está disponible",
                ));
            }
        }
    };
    if state.lock_cleanup_run().is_some() {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    let mode = state.manual.expert();
    let protected = state.platform.rule_env().protected;
    let chosen: Vec<Selection> = selections
        .iter()
        .map(|s| (s.group, s.copies.clone()))
        .collect();
    let ready =
        dupes::prepare_removal(&search.report, &chosen, &protected, mode).map_err(removal_error)?;
    // An exclusion saved after the search also counts (REQ-097).
    let excluded = current_exclusions(state, &loaded);
    refuse_excluded(&excluded, ready.iter().map(|r| r.item.path.as_str()))?;
    ensure_idle(state)?;
    let paths: Vec<String> = ready.iter().map(|r| r.item.path.clone()).collect();
    let bytes = ready.iter().map(|r| r.item.size_on_disk).sum();
    let groups = chosen.iter().filter(|(_, c)| !c.is_empty()).count();
    let language = state.lock_settings().settings.language;
    if !native_confirm::confirm_duplicates_recycle(
        state.dialog.as_ref(),
        language,
        &paths,
        bytes,
        groups,
    ) {
        return Err(IpcError::cancelled(
            "se canceló la confirmación; no se tocó nada",
        ));
    }
    // Expert mode turned off while the dialog was open: the order is checked again without it.
    let now = state.manual.expert();
    if mode.is_on() && !now.is_on() {
        dupes::prepare_removal(&search.report, &chosen, &protected, now).map_err(removal_error)?;
    }
    // Logged as expert only when the mode held for the whole order.
    let expert = mode.is_on() && now.is_on();
    // Without expert mode the revalidation enforces both tiers; with it, the System tier.
    let ctx_set = if expert {
        protected.system_tier_only()
    } else {
        protected
    }
    .with_exclusions(excluded.set().clone());
    run_order(
        state,
        &ctx_set,
        &ready,
        ManualKind::Duplicates { expert },
        &loaded.tree,
    )
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use spacewise_cleaner::decide::SkipReason;
    use spacewise_cleaner::manual::ManualItemReport;

    #[test]
    fn filetimes_become_unix_milliseconds() {
        assert_eq!(filetime_to_unix_ms(116_444_736_000_000_000), 0);
        assert_eq!(filetime_to_unix_ms(116_444_736_000_000_000 + 15_000), 1);
        assert_eq!(filetime_to_unix_ms(0), 0);
    }

    // REQ-090: a new state starts with expert mode off.
    #[test]
    fn expert_mode_starts_off() {
        assert!(!ManualState::default().expert().is_on());
    }

    fn item(node: NodeId, size: u64, result: ItemResult, kept: u64) -> ManualItemReport {
        ManualItemReport {
            node,
            path: format!(r"C:\Users\user\Downloads\n{node}"),
            size_on_disk: size,
            result,
            kept_bytes: kept,
            failed_bytes: 0,
        }
    }

    // REQ-029, REQ-097: the token the engine sends for an item sent whole, and only what went
    // counted as sent: an excluded subfolder that stayed inside a folder is reported apart.
    #[test]
    fn req097_the_report_counts_only_what_went_and_says_what_stayed() {
        let report = ManualReport {
            items: vec![
                item(
                    1,
                    1000,
                    ItemResult::MovedToRecycleBin {
                        bin_path: std::path::PathBuf::from(r"C:\$Recycle.Bin\S-1\$R1"),
                    },
                    0,
                ),
                item(
                    2,
                    5000,
                    ItemResult::ContentsMovedToRecycleBin {
                        recycled: 2,
                        kept: 1,
                        failed: 0,
                        kept_paths: vec![std::path::PathBuf::from(
                            r"\\?\C:\Users\user\Downloads\n2\keep",
                        )],
                        failed_paths: Vec::new(),
                    },
                    3000,
                ),
                item(3, 700, ItemResult::Skipped(SkipReason::InUse), 0),
            ],
            cancelled: false,
            lock_was_abandoned: false,
            log_errors: 0,
        };
        let dto = report_dto(&report);
        assert_eq!(dto.items[0].result, "moved_to_recycle_bin");
        assert_eq!(dto.items[1].result, "contents_moved_to_recycle_bin");
        assert_eq!(dto.items[1].kept_bytes, 3000);
        assert_eq!(dto.items[1].contents_kept, Some(1));
        assert_eq!(dto.moved_to_recycle_bin_bytes, 1000 + 2000);
        assert_eq!(dto.kept_bytes, 3000);
        assert_eq!(dto.items[2].kept_bytes, 0);
    }
}
