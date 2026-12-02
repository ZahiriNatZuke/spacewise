//! The Tauri commands: thin wrappers that run the logic inside the panic fence (REQ-061).
//! No command takes a path or a rule flag from the UI (REQ-057). The cleanup commands
//! (`build_preview`, `dry_run`, `run_cleanup`, `confirm_unknown_tool`, exports) arrive with T20
//! proper, after the cleanup engine checkpoint.

use std::sync::Arc;

use spacewise_scanner::tree::NodeId;
use spacewise_scanner::view::ExplorerView;
use tauri::{AppHandle, Emitter, Runtime, State};

use super::app::{self, DeleteLocalDataDto, SettingsDto};
use super::error::IpcResult;
use super::guard;
use super::read::{self, DriveDto, RecommendationsPage, ScanStarted};
use super::scan::{EventSink, FINISHED_EVENT, FinishedEvent, PROGRESS_EVENT, ProgressEvent};
use crate::settings::Settings;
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
}

#[tauri::command]
pub fn list_drives(state: State<'_, AppState>) -> IpcResult<Vec<DriveDto>> {
    guard::run(|| Ok(read::list_drives(&state)))
}

#[tauri::command]
pub fn start_scan<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    letter: String,
) -> IpcResult<ScanStarted> {
    guard::run(|| read::start_scan(&state, Arc::new(TauriSink(app)), &letter))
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
) -> IpcResult<ExplorerView> {
    guard::run(|| read::get_node(&state, scan_id, node_id, depth))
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

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> IpcResult<SettingsDto> {
    guard::run(|| Ok(app::get_settings(&state)))
}

#[tauri::command]
pub fn set_settings(state: State<'_, AppState>, settings: Settings) -> IpcResult<SettingsDto> {
    guard::run(|| app::set_settings(&state, &settings))
}

#[tauri::command]
pub fn delete_local_data(state: State<'_, AppState>) -> IpcResult<DeleteLocalDataDto> {
    guard::run(|| app::delete_local_data(&state))
}

/// Names of the commands above; a test keeps `build.rs`, `main.rs` and the capability in step.
#[cfg(test)]
pub const COMMAND_NAMES: &[&str] = &[
    "list_drives",
    "start_scan",
    "cancel_scan",
    "get_node",
    "get_recommendations",
    "get_settings",
    "set_settings",
    "delete_local_data",
];
