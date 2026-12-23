//! The Tauri commands: thin wrappers that run the logic inside the panic fence (REQ-061).
//! No command takes a path, a hash or a rule flag from the UI (REQ-057). The cleanup commands
//! take the id of a stored plan and ids of its candidates; the ones that can block (dialogs,
//! cleaning) run on the async pool, not on the main thread.

use std::sync::Arc;

use spacewise_scanner::tree::NodeId;
use spacewise_scanner::view::ExplorerView;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use super::about::{self, AboutDto};
use super::app::{self, DeleteLocalDataDto, PickedFolderDto, SettingsDto};
use super::clean::{
    self, ApprovedToolDto, CLEANUP_OUTPUT_EVENT, CLEANUP_PROGRESS_EVENT, CleanReportDto,
    EmptiedBinDto, ExportDto, PreviewDto, RecycleBinDto,
};
use super::cleaned::{self, CleanedSinceDto};
use super::cloud::{self, CloudStorageDto, FreeUpDto, FreeUpReportDto};
use super::crash;
use super::elevated::{self, ElevatedReportDto};
use super::error::IpcResult;
use super::guard;
use super::history::{self, ScanHistoryDto};
use super::manual::{
    self, DUPLICATES_PROGRESS_EVENT, DuplicateSelection, DuplicatesDto, DuplicatesProgressEvent,
    DuplicatesSink, ManualReportDto,
};
use super::open;
use super::oplog::{self, OplogPage};
use super::plan_files::{self, PlanFilesPage};
use super::read::{self, DriveDto, RecommendationsPage, ScanStarted};
use super::saved::{self, LoadedScanDto, SavedScanDto, SavedScansSizeDto};
use super::scan::{
    EventSink, FINISHED_EVENT, FinishedEvent, PROGRESS_EVENT, ProgressEvent, RECOMMENDATIONS_EVENT,
    RecommendationsChangedEvent, SAVED_EVENT, SavedEvent,
};
use crate::appearance::AppearanceDto;
use crate::reports::model::UiKind;
use crate::reports::service::{Answer, CrashReportsDto, Plan};
use crate::settings::CrashReports;
use crate::settings::Settings;
use crate::shell_open::Link;
use crate::state::AppState;

/// Sends the scan events to the window.
struct TauriSink<R: Runtime>(AppHandle<R>);

impl<R: Runtime> EventSink for TauriSink<R> {
    fn progress(&self, event: &ProgressEvent) {
        if let Err(error) = self.0.emit(PROGRESS_EVENT, event) {
            tracing::warn!(%error, "no se pudo emitir el progreso");
        }
    }

    fn finished(&self, event: &FinishedEvent) {
        if let Err(error) = self.0.emit(FINISHED_EVENT, event) {
            tracing::warn!(%error, "no se pudo emitir el fin del análisis");
        }
    }

    fn saved(&self, event: &SavedEvent) {
        if let Err(error) = self.0.emit(SAVED_EVENT, event) {
            tracing::warn!(%error, "no se pudo emitir el guardado del análisis");
        }
    }
}

/// Reads every drive, and a network one may take long to answer: async pool.
#[tauri::command(async)]
pub fn list_drives(state: State<'_, AppState>) -> IpcResult<Vec<DriveDto>> {
    guard::run(|| Ok(read::list_drives(&state)))
}

/// Looks the drive up among all of them before starting: async pool.
#[tauri::command(async)]
pub fn start_scan<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    letter: String,
) -> IpcResult<ScanStarted> {
    guard::run(|| read::start_scan(&state, Arc::new(TauriSink(app)), &letter))
}

/// Map of a cloud virtual drive: names and sizes only (async pool, like `start_scan`).
#[tauri::command(async)]
pub fn start_cloud_scan<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    letter: String,
) -> IpcResult<ScanStarted> {
    guard::run(|| read::start_cloud_scan(&state, Arc::new(TauriSink(app)), &letter))
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>, scan_id: u64) -> IpcResult<()> {
    guard::run(|| read::cancel_scan(&state, scan_id))
}

#[tauri::command]
pub fn get_node(
    state: State<'_, AppState>,
    scan_id: u64,
    node_id: NodeId,
    depth: Option<u32>,
    small: Option<bool>,
) -> IpcResult<ExplorerView> {
    guard::run(|| read::get_node_view(&state, scan_id, node_id, depth, small.unwrap_or(false)))
}

#[tauri::command]
pub fn get_recommendations(
    state: State<'_, AppState>,
    scan_id: u64,
    offset: u32,
    limit: u32,
) -> IpcResult<RecommendationsPage> {
    guard::run(|| read::get_recommendations(&state, scan_id, offset, limit))
}

/// What was cleaned after the scan in memory ended (walks the cleaned folders: async pool).
#[tauri::command(async)]
pub fn get_cleaned_since(state: State<'_, AppState>, scan_id: u64) -> IpcResult<CleanedSinceDto> {
    guard::run(|| cleaned::get_cleaned_since(&state, scan_id))
}

/// Reads the drives and the operations log: async pool.
#[tauri::command(async)]
pub fn list_saved_scans(state: State<'_, AppState>) -> IpcResult<Vec<SavedScanDto>> {
    guard::run(|| Ok(saved::list_saved_scans(&state)))
}

/// Reads a saved scan into memory (seconds on a large drive: async pool).
#[tauri::command(async)]
pub fn load_saved_scan(state: State<'_, AppState>, letter: String) -> IpcResult<LoadedScanDto> {
    guard::run(|| saved::load_saved_scan(&state, &letter))
}

#[tauri::command]
pub fn get_saved_scans_size(state: State<'_, AppState>) -> IpcResult<SavedScansSizeDto> {
    guard::run(|| Ok(saved::get_saved_scans_size(&state)))
}

#[tauri::command(async)]
pub fn delete_saved_scans(state: State<'_, AppState>) -> IpcResult<SavedScansSizeDto> {
    guard::run(|| saved::delete_saved_scans(&state))
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> IpcResult<SettingsDto> {
    guard::run(|| Ok(app::get_settings(&state)))
}

/// Opens the native folder picker for a marker and saves the folder (blocks: async pool).
#[tauri::command(async)]
pub fn pick_marker_folder(
    state: State<'_, AppState>,
    marker: String,
) -> IpcResult<PickedFolderDto> {
    guard::run(|| app::pick_marker_folder(&state, &marker))
}

/// Saves the settings; a change of the exclusions recomputes the recommendations of the tree in
/// memory (REQ-097), which can take a moment on a large drive: async pool.
#[tauri::command(async)]
pub fn set_settings<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    settings: Settings,
) -> IpcResult<SettingsDto> {
    let saved = guard::run(|| {
        app::set_settings_from_ui(&state, &settings, &|event| {
            emit_recommendations(&app, event);
        })
    });
    if saved.is_ok() {
        crate::appearance::refresh(&app, false);
    }
    saved
}

/// Async pool: the appearance goes back to solid, which touches the window.
#[tauri::command(async)]
pub fn delete_local_data<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> IpcResult<DeleteLocalDataDto> {
    let deleted = guard::run(|| {
        app::delete_local_data_notify(&state, &|event| emit_recommendations(&app, event))
    });
    if deleted.is_ok() {
        crate::appearance::refresh(&app, false);
        crate::window::forget_placement(&app);
        let dto = state.reports.dto(&state);
        emit_pending(&app, &dto);
    }
    deleted
}

/// [`RECOMMENDATIONS_EVENT`]: the candidates in memory were computed again (REQ-097).
fn emit_recommendations<R: Runtime>(app: &AppHandle<R>, event: &RecommendationsChangedEvent) {
    if let Err(error) = app.emit(RECOMMENDATIONS_EVENT, event) {
        tracing::warn!(%error, "no se pudo avisar de las recomendaciones nuevas");
    }
}

#[tauri::command]
pub fn get_appearance(state: State<'_, AppState>) -> IpcResult<AppearanceDto> {
    guard::run(|| Ok(about::get_appearance(&state)))
}

#[tauri::command]
pub fn get_about(state: State<'_, AppState>) -> IpcResult<AboutDto> {
    guard::run(|| Ok(about::get_about(&state)))
}

/// Opens one link of a closed list (async pool, like the other shell calls).
#[tauri::command(async)]
pub fn open_link(state: State<'_, AppState>, link: Link) -> IpcResult<()> {
    guard::run(|| about::open_link(&state, link))
}

#[tauri::command]
pub fn get_crash_reports(state: State<'_, AppState>) -> IpcResult<CrashReportsDto> {
    guard::run(|| Ok(crash::get_crash_reports(&state)))
}

/// Answers the notice and sends what was approved on its own thread.
#[tauri::command(async)]
pub fn answer_crash_reports<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    answer: Answer,
    ids: Vec<String>,
) -> IpcResult<CrashReportsDto> {
    guard::run(|| {
        let (plan, dto) = crash::answer_crash_reports(&state, answer, &ids);
        run_plan(&app, plan);
        emit_pending(&app, &dto);
        Ok(dto)
    })
}

#[tauri::command(async)]
pub fn set_crash_permission<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    permission: CrashReports,
) -> IpcResult<CrashReportsDto> {
    guard::run(|| {
        let dto = crash::set_crash_permission(&state, permission);
        emit_pending(&app, &dto);
        Ok(dto)
    })
}

#[tauri::command(async)]
pub fn record_ui_crash<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    kind: UiKind,
) -> IpcResult<()> {
    guard::run(|| {
        crash::record_ui_crash(&state, kind)?;
        tell_new_reports(&app);
        Ok(())
    })
}

/// [`crash::CRASH_EVENT`]: the pending list changed.
pub fn emit_pending<R: Runtime>(app: &AppHandle<R>, dto: &CrashReportsDto) {
    if let Err(error) = app.emit(crash::CRASH_EVENT, dto) {
        tracing::warn!(%error, "no se pudo avisar de los informes pendientes");
    }
}

/// How often a report written by the panic hook is looked for.
const CRASH_WATCH: std::time::Duration = std::time::Duration::from_secs(1);

/// Tells the interface about the reports written since the last look and, with «always», sends
/// them. Returns whether there was anything new.
pub fn tell_new_reports<R: Runtime>(app: &AppHandle<R>) -> bool {
    let state = app.state::<AppState>();
    let Some(plan) = state.reports.take_new(&state) else {
        return false;
    };
    emit_pending(app, &state.reports.dto(&state));
    run_plan(app, plan);
    true
}

/// The engine can fail and the app stay alive: the hook leaves a mark and this thread shows the
/// notice (REQ-013). Without a service there is nothing to watch.
pub fn spawn_crash_watcher<R: Runtime>(app: AppHandle<R>) {
    if !app.state::<AppState>().reports.recorder.available() {
        return;
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(CRASH_WATCH);
            tell_new_reports(&app);
        }
    });
}

/// Runs a sending plan on its own thread: the request never blocks a command.
pub fn run_plan<R: Runtime>(app: &AppHandle<R>, plan: Plan) {
    if plan.is_empty() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        state.reports.run(&state, &plan);
        let dto = state.reports.dto(&state);
        emit_pending(&app, &dto);
    });
}

/// Walks the chosen folders of the tree in memory for the exact figures: async pool.
#[tauri::command(async)]
pub fn build_preview(
    state: State<'_, AppState>,
    scan_id: u64,
    candidate_ids: Vec<u32>,
) -> IpcResult<PreviewDto> {
    guard::run(|| clean::build_preview(&state, scan_id, &candidate_ids))
}

/// The files of an item of the plan (walks the tree in memory: async pool).
#[tauri::command(async)]
pub fn get_plan_files(
    state: State<'_, AppState>,
    plan_id: String,
    item_id: u32,
    query: String,
    offset: u32,
    limit: u32,
) -> IpcResult<PlanFilesPage> {
    guard::run(|| plan_files::get_plan_files(&state, &plan_id, item_id, &query, offset, limit))
}

#[tauri::command(async)]
pub fn dry_run(state: State<'_, AppState>, plan_id: String) -> IpcResult<CleanReportDto> {
    guard::run(|| clean::dry_run(&state, &plan_id))
}

#[tauri::command(async)]
pub fn run_cleanup<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    plan_id: String,
    candidate_ids: Vec<u32>,
    permanent_ids: Vec<u32>,
) -> IpcResult<CleanReportDto> {
    guard::run(|| {
        clean::run_cleanup_notify(
            &state,
            &plan_id,
            &candidate_ids,
            &permanent_ids,
            &|event| {
                if let Err(error) = app.emit(CLEANUP_PROGRESS_EVENT, event) {
                    tracing::warn!(%error, "no se pudo emitir el progreso de la limpieza");
                }
            },
            // Without it the cleanup goes on; only the live view misses a step.
            &|event| {
                let _ = app.emit(CLEANUP_OUTPUT_EVENT, event);
            },
        )
    })
}

#[tauri::command]
pub fn cancel_cleanup(state: State<'_, AppState>) -> IpcResult<()> {
    guard::run(|| clean::cancel_cleanup(&state))
}

#[tauri::command(async)]
pub fn confirm_unknown_tool(
    state: State<'_, AppState>,
    plan_id: String,
    tool_id: u32,
) -> IpcResult<()> {
    guard::run(|| clean::confirm_unknown_tool(&state, &plan_id, tool_id))
}

#[tauri::command(async)]
pub fn list_approved_tools(state: State<'_, AppState>) -> IpcResult<Vec<ApprovedToolDto>> {
    guard::run(|| clean::list_approved_tools(&state))
}

#[tauri::command(async)]
pub fn revoke_approved_tool(state: State<'_, AppState>, approval_id: String) -> IpcResult<()> {
    guard::run(|| clean::revoke_approved_tool(&state, &approval_id))
}

/// Size of the Recycle Bin of a drive (the shell walks it: async pool).
#[tauri::command(async)]
pub fn get_recycle_bin(
    state: State<'_, AppState>,
    letter: String,
) -> IpcResult<Option<RecycleBinDto>> {
    guard::run(|| clean::get_recycle_bin(&state, &letter))
}

#[tauri::command(async)]
pub fn empty_recycle_bin(state: State<'_, AppState>, letter: String) -> IpcResult<EmptiedBinDto> {
    guard::run(|| clean::empty_recycle_bin(&state, &letter))
}

#[tauri::command(async)]
pub fn get_oplog(
    state: State<'_, AppState>,
    letter: Option<String>,
    offset: u32,
    limit: u32,
) -> IpcResult<OplogPage> {
    guard::run(|| oplog::get_oplog(&state, letter.as_deref(), offset, limit))
}

/// Digests of the completed scans per drive (REQ-086); reads files: async pool.
#[tauri::command(async)]
pub fn get_scan_history(state: State<'_, AppState>) -> IpcResult<ScanHistoryDto> {
    guard::run(|| history::get_scan_history(&state))
}

#[tauri::command(async)]
pub fn export_oplog(state: State<'_, AppState>) -> IpcResult<ExportDto> {
    guard::run(|| clean::export_oplog(&state))
}

#[tauri::command(async)]
pub fn get_cleanup_busy(state: State<'_, AppState>) -> IpcResult<bool> {
    guard::run(|| clean::get_cleanup_busy(&state))
}

#[tauri::command]
pub fn open_settings(state: State<'_, AppState>, candidate_id: u32) -> IpcResult<()> {
    guard::run(|| open::open_settings(&state, candidate_id))
}

#[tauri::command]
pub fn open_releases_page(state: State<'_, AppState>) -> IpcResult<()> {
    guard::run(|| open::open_releases_page(&state))
}

/// The Recycle Bin, in Windows Explorer (async pool, like the other shell calls).
#[tauri::command(async)]
pub fn open_recycle_bin(state: State<'_, AppState>) -> IpcResult<()> {
    guard::run(|| open::open_recycle_bin(&state))
}

/// The provider's storage page, in the default browser (async pool, like the other shell calls).
#[tauri::command(async)]
pub fn open_cloud_storage(state: State<'_, AppState>, letter: String) -> IpcResult<()> {
    guard::run(|| open::open_cloud_storage(&state, &letter))
}

#[tauri::command]
pub fn open_in_explorer(state: State<'_, AppState>, scan_id: u64, node_id: u32) -> IpcResult<()> {
    guard::run(|| open::open_in_explorer(&state, scan_id, node_id))
}

/// Sends the progress of a duplicate search to the window.
struct TauriDupesSink<R: Runtime>(AppHandle<R>);

impl<R: Runtime> DuplicatesSink for TauriDupesSink<R> {
    fn progress(&self, event: &DuplicatesProgressEvent) {
        if let Err(error) = self.0.emit(DUPLICATES_PROGRESS_EVENT, event) {
            tracing::warn!(%error, "no se pudo emitir el progreso de duplicados");
        }
    }
}

#[tauri::command]
pub fn get_expert_mode(state: State<'_, AppState>) -> IpcResult<bool> {
    guard::run(|| Ok(manual::get_expert_mode(&state)))
}

/// Turning expert mode on opens a native dialog: off the main thread.
#[tauri::command(async)]
pub fn set_expert_mode(state: State<'_, AppState>, on: bool) -> IpcResult<bool> {
    guard::run(|| manual::set_expert_mode(&state, on))
}

/// Node ids of the live scan, never paths (REQ-091).
#[tauri::command(async)]
pub fn expert_recycle(
    state: State<'_, AppState>,
    scan_id: u64,
    node_ids: Vec<u32>,
) -> IpcResult<ManualReportDto> {
    guard::run(|| manual::expert_recycle(&state, scan_id, &node_ids))
}

#[tauri::command(async)]
pub fn find_duplicates<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    scan_id: u64,
    min_size: u64,
) -> IpcResult<DuplicatesDto> {
    guard::run(|| manual::find_duplicates(&state, &TauriDupesSink(app), scan_id, min_size))
}

#[tauri::command]
pub fn cancel_duplicates(state: State<'_, AppState>) -> IpcResult<()> {
    guard::run(|| manual::cancel_duplicates(&state))
}

/// Indices into the last search, never paths (REQ-096).
#[tauri::command(async)]
pub fn recycle_duplicates(
    state: State<'_, AppState>,
    scan_id: u64,
    search_id: u64,
    selections: Vec<DuplicateSelection>,
) -> IpcResult<ManualReportDto> {
    guard::run(|| manual::recycle_duplicates(&state, scan_id, search_id, &selections))
}

#[tauri::command]
pub fn elevation_available(state: State<'_, AppState>) -> IpcResult<bool> {
    guard::run(|| Ok(elevated::elevation_available(&state)))
}

/// Whether administrator actions can be offered and, if not, why (no helper, or a folder that
/// other accounts can write).
#[tauri::command(async)]
pub fn elevation_status(
    state: State<'_, AppState>,
) -> IpcResult<crate::helper_client::ElevationStatus> {
    guard::run(|| Ok(elevated::elevation_status(&state)))
}

/// Opens the native confirmation and the UAC prompt, and waits for the helper (async pool).
#[tauri::command(async)]
pub fn run_elevated_rules<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    scan_id: u64,
    candidate_ids: Vec<u32>,
) -> IpcResult<ElevatedReportDto> {
    guard::run(|| {
        elevated::run_elevated_rules(&state, scan_id, &candidate_ids, &|event| {
            if let Err(error) = app.emit(CLEANUP_PROGRESS_EVENT, event) {
                tracing::warn!(%error, "no se pudo emitir el progreso de la limpieza");
            }
        })
    })
}

/// Opens the UAC prompt and, once accepted, scans like `start_scan` (async pool).
#[tauri::command(async)]
pub fn start_scan_elevated<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    letter: String,
) -> IpcResult<ScanStarted> {
    guard::run(|| elevated::start_scan_elevated(&state, Arc::new(TauriSink(app)), &letter))
}

/// The UI has painted its first frame with content: shows the window created hidden. Takes no
/// argument; the capability allows it only for the `main` window.
#[tauri::command]
pub fn app_ready<R: Runtime>(app: AppHandle<R>) {
    crate::window::reveal_main_window(&app);
}

/// The inline splash has been painted (double `requestAnimationFrame` in `splash-boot.ts`): shows
/// the window created hidden, so the first thing seen is the splash. Takes no argument; the
/// capability allows it only for the `main` window.
#[tauri::command]
pub fn splash_painted<R: Runtime>(app: AppHandle<R>) {
    crate::window::reveal_main_window(&app);
}

/// Sync roots measured by attributes and the Google Drive cache (REQ-087). Walks folders: async
/// pool.
#[tauri::command(async)]
pub fn get_cloud_storage(state: State<'_, AppState>) -> IpcResult<CloudStorageDto> {
    guard::run(|| Ok(cloud::get_cloud_storage(&state)))
}

/// The «Liberar espacio» list of the live scan (REQ-088).
#[tauri::command(async)]
pub fn get_free_up(state: State<'_, AppState>, scan_id: u64) -> IpcResult<FreeUpDto> {
    guard::run(|| cloud::get_free_up(&state, scan_id))
}

/// Frees up the chosen folders of the stored list after the native confirmation (REQ-088).
#[tauri::command(async)]
pub fn run_free_up(
    state: State<'_, AppState>,
    scan_id: u64,
    group_ids: Vec<u32>,
) -> IpcResult<FreeUpReportDto> {
    guard::run(|| cloud::run_free_up(&state, scan_id, &group_ids))
}

/// Names of the commands above; a test keeps `build.rs`, `main.rs` and the capability in step.
#[cfg(test)]
pub const COMMAND_NAMES: &[&str] = &[
    "list_drives",
    "start_scan",
    "start_cloud_scan",
    "cancel_scan",
    "get_node",
    "get_recommendations",
    "get_cleaned_since",
    "list_saved_scans",
    "load_saved_scan",
    "get_saved_scans_size",
    "delete_saved_scans",
    "get_settings",
    "set_settings",
    "pick_marker_folder",
    "delete_local_data",
    "build_preview",
    "get_plan_files",
    "dry_run",
    "run_cleanup",
    "cancel_cleanup",
    "confirm_unknown_tool",
    "list_approved_tools",
    "revoke_approved_tool",
    "get_recycle_bin",
    "empty_recycle_bin",
    "get_oplog",
    "export_oplog",
    "get_cleanup_busy",
    "open_settings",
    "open_releases_page",
    "open_recycle_bin",
    "open_cloud_storage",
    "open_in_explorer",
    "app_ready",
    "splash_painted",
    "get_cloud_storage",
    "get_free_up",
    "run_free_up",
    "get_stale_tasks",
    "list_scheduled",
    "create_scheduled",
    "update_scheduled",
    "delete_scheduled",
    "get_scheduled_result",
    "mark_scheduled_result_seen",
    "check_for_update",
    "install_update",
    "get_scan_history",
    "get_expert_mode",
    "set_expert_mode",
    "expert_recycle",
    "find_duplicates",
    "cancel_duplicates",
    "recycle_duplicates",
    "elevation_available",
    "elevation_status",
    "run_elevated_rules",
    "start_scan_elevated",
    "get_appearance",
    "get_about",
    "open_link",
    "get_crash_reports",
    "answer_crash_reports",
    "set_crash_permission",
    "record_ui_crash",
];
