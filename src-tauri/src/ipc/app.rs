//! Settings and local data commands (REQ-049, REQ-062).

use serde::Serialize;
use spacewise_rules::exclusions::{MAX_EXCLUSIONS, MAX_PATTERN_CHARS};

use super::error::{IpcError, IpcResult};
use super::scan::RecommendationsChangedEvent;
use super::validate;
use crate::data_dir::DataMode;
use crate::scheduled_ipc;
use crate::settings::{self, Settings, SettingsError};
use crate::state::AppState;

/// Settings as the UI sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsDto {
    pub settings: Settings,
    pub read_only: bool,
    /// Why the file on disk was not honoured, when it was not.
    pub rejected: Option<String>,
    /// This copy is portable (REQ-079): no scheduling section, updates as a notice only.
    pub portable: bool,
    /// "Borrar datos locales" leaves `scheduled` alone (portable build on the shared
    /// `%LOCALAPPDATA%` data): the dialog must say so (REQ-079).
    pub keeps_scheduled: bool,
    /// Scheduled tasks can be created: there is a CLI for them (the installed one, or the
    /// portable one on a fixed drive, REQ-100).
    pub scheduling: bool,
}

/// Result of `pick_marker_folder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PickedFolderDto {
    /// A folder was chosen and saved; `false` when the user cancelled.
    pub picked: bool,
    pub settings: SettingsDto,
}

/// What "Borrar datos locales" did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteLocalDataDto {
    pub removed_files: u64,
    pub removed_dirs: u64,
    pub failed_count: u64,
    /// The first reasons (capped at 20).
    pub failed: Vec<String>,
    /// Scheduled tasks of the current user that were removed (decision of 2026-12-02).
    pub tasks_removed: u64,
    pub tasks_failed_count: u64,
    /// The first reasons a task (or the whole folder) could not be removed (capped at 20).
    pub tasks_failed: Vec<String>,
}

fn map_error(error: SettingsError) -> IpcError {
    match error {
        SettingsError::ReadOnly => IpcError::read_only(error.to_string()),
        SettingsError::Io(_) | SettingsError::TooLarge { .. } => {
            IpcError::failed(error.to_string())
        }
        other => IpcError::invalid(other.to_string()),
    }
}

/// `get_settings`.
#[must_use]
pub fn get_settings(state: &AppState) -> SettingsDto {
    let held = state.lock_settings();
    SettingsDto {
        settings: held.settings.clone(),
        read_only: held.read_only,
        rejected: held.rejected.clone(),
        portable: state.data_dir.mode() == DataMode::Portable,
        keeps_scheduled: state.data_dir.keeps_scheduled(),
        scheduling: state.cli_path.is_some(),
    }
}

/// `set_settings(settings)`: validated, written atomically and kept in memory.
///
/// # Errors
/// `InvalidArgument` (sizes, unknown or unsafe marker), `ReadOnly` or `Failed`.
pub fn set_settings(state: &AppState, new: &Settings) -> IpcResult<SettingsDto> {
    set_settings_notify(state, new, &|_| {})
}

/// [`set_settings`], calling `notify` when a change of the exclusions recomputed the
/// recommendations of the tree in memory (REQ-097).
///
/// # Errors
/// As [`set_settings`].
pub fn set_settings_notify(
    state: &AppState,
    new: &Settings,
    notify: &dyn Fn(&RecommendationsChangedEvent),
) -> IpcResult<SettingsDto> {
    store_settings(state, new, notify, MarkerSource::Picker)
}

/// `set_settings` as the window calls it: marker folders are not taken from the page. A marker
/// keeps its stored folder or is removed; a new or changed folder only enters through the native
/// folder picker (`pick_marker_folder`), which the page cannot press.
///
/// # Errors
/// As [`set_settings`], plus `InvalidArgument` for a marker folder that is not the stored one.
pub fn set_settings_from_ui(
    state: &AppState,
    new: &Settings,
    notify: &dyn Fn(&RecommendationsChangedEvent),
) -> IpcResult<SettingsDto> {
    store_settings(state, new, notify, MarkerSource::Page)
}

/// Where the marker folders of a save come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkerSource {
    /// The native folder picker or the app itself: the folders are taken as given.
    Picker,
    /// The page: only folders that are already stored are accepted.
    Page,
}

fn store_settings(
    state: &AppState,
    new: &Settings,
    notify: &dyn Fn(&RecommendationsChangedEvent),
    markers: MarkerSource,
) -> IpcResult<SettingsDto> {
    if new.markers.len() > validate::MAX_MARKER_ENTRIES {
        return Err(IpcError::invalid("demasiados marcadores"));
    }
    for (name, value) in &new.markers {
        validate::text("marcador", name, validate::MAX_MARKER_NAME_CHARS)?;
        validate::text(
            "valor del marcador",
            value,
            validate::MAX_MARKER_VALUE_CHARS,
        )?;
    }
    // REQ-097: the list and each pattern are bounded before they are parsed.
    if new.exclusions.len() > MAX_EXCLUSIONS {
        return Err(IpcError::invalid(format!(
            "hay {} exclusiones y el máximo es {MAX_EXCLUSIONS}",
            new.exclusions.len()
        )));
    }
    for pattern in &new.exclusions {
        validate::text("exclusión", pattern, MAX_PATTERN_CHARS)?;
    }
    let ctx = state.platform.validation_context();
    let mut held = state.lock_settings();
    if markers == MarkerSource::Page
        && new
            .markers
            .iter()
            .any(|(name, value)| held.settings.markers.get(name) != Some(value))
    {
        return Err(IpcError::invalid(
            "la carpeta de un marcador solo se cambia con el selector de carpetas",
        ));
    }
    // The permission to send reports only changes through its own commands: a screen holding older
    // settings must never bring back a permission that was withdrawn.
    let new = &Settings {
        crash_reports: held.settings.crash_reports,
        // Once closed, the welcome stays closed: a screen holding older settings cannot bring it back.
        welcome_seen: held.settings.welcome_seen || new.welcome_seen,
        ..new.clone()
    };
    settings::save(&state.data_dir.settings_file(), new, &ctx, held.read_only)
        .map_err(map_error)?;
    let mut stored = settings::normalized(new).map_err(map_error)?;
    stored.version = settings::CURRENT_VERSION;
    let exclusions_changed = held.settings.exclusions != stored.exclusions;
    if exclusions_changed {
        // Recorded under the settings lock: two saves record their lists in the order they wrote
        // them, and the newest one is the one applied.
        state.hub.set_exclusions(stored.exclusions.clone());
        // Already now: recomputing the trees takes a while, and no plan built with the old list may
        // run meanwhile. The ones built while it lasts go after it.
        state.plans.clear();
    }
    held.settings = stored;
    held.rejected = None;
    state.reports.permission_was_saved();
    state.reports.recorder.set_language(held.settings.language);
    let dto = SettingsDto {
        settings: held.settings.clone(),
        read_only: held.read_only,
        rejected: None,
        portable: state.data_dir.mode() == DataMode::Portable,
        keeps_scheduled: state.data_dir.keeps_scheduled(),
        scheduling: state.cli_path.is_some(),
    };
    drop(held);
    if exclusions_changed {
        apply_new_exclusions(state, notify);
    }
    Ok(dto)
}

/// REQ-097: once the exclusions changed, the recommendations of the trees in memory (live or
/// saved) follow them without a new scan, and every stored preview goes: its sizes and its «contents
/// only» items came from the old list, so a plan built before can no longer run nor be approved
/// for a scheduled task. A scan that is running applies the new list itself when it ends.
fn apply_new_exclusions(state: &AppState, notify: &dyn Fn(&RecommendationsChangedEvent)) {
    let changed = state
        .hub
        .apply_exclusions_to_loaded(state.platform.as_ref());
    state.plans.clear();
    for event in &changed {
        notify(event);
    }
}

/// `pick_marker_folder(marker)`: Rust opens the native folder picker and saves the folder the
/// user chooses as the value of `marker` (`Projects` or `SteamLibrary`), validated like any
/// setting. The path never travels over the IPC (REQ-057): the UI only names the marker.
///
/// # Errors
/// `InvalidArgument` (unknown marker, or a folder that is not safe for it), `ReadOnly`, `Failed`
/// (the picker could not be shown).
pub fn pick_marker_folder(state: &AppState, marker: &str) -> IpcResult<PickedFolderDto> {
    let marker = spacewise_rules::pattern::Marker::from_name(marker)
        .ok_or_else(|| IpcError::invalid(format!("el marcador «{marker}» no existe")))?;
    let title = match marker {
        spacewise_rules::pattern::Marker::Projects => "dialog.pick.projects",
        spacewise_rules::pattern::Marker::SteamLibrary => "dialog.pick.steam",
    };
    let language = state.lock_settings().settings.language;
    let title = spacewise_cleaner::texts::text(language, title, &[]);
    let chosen = state
        .save
        .choose_folder(&title, language)
        .map_err(|e| IpcError::failed(format!("no se pudo abrir el selector de carpeta: {e}")))?;
    let Some(folder) = chosen else {
        return Ok(PickedFolderDto {
            picked: false,
            settings: get_settings(state),
        });
    };
    let mut new = get_settings(state).settings;
    let picked = std::collections::BTreeMap::from([(
        marker.name().to_owned(),
        folder.to_string_lossy().into_owned(),
    )]);
    // Always checked, also when it is the folder already stored: a save only checks what changed.
    settings::validate(
        &Settings {
            markers: picked.clone(),
            ..Settings::default()
        },
        &state.platform.validation_context(),
    )
    .map_err(map_error)?;
    new.markers.extend(picked);
    let settings = set_settings(state, &new)?;
    Ok(PickedFolderDto {
        picked: true,
        settings,
    })
}

/// `delete_local_data` without the event, for the tests.
#[cfg(test)]
pub fn delete_local_data(state: &AppState) -> IpcResult<DeleteLocalDataDto> {
    delete_local_data_notify(state, &|_| {})
}

/// `delete_local_data`: closes the log, empties the data folder without following links and
/// recreates it. Settings go back to the defaults; the log stays closed until the next start.
/// `notify` is called when the exclusions it removed recomputed the recommendations of the live
/// scan in memory (REQ-097).
///
/// # Errors
/// `Busy` while a scan runs or a finished scan is still being saved, `Failed` when the folder is
/// not usable.
pub fn delete_local_data_notify(
    state: &AppState,
    notify: &dyn Fn(&RecommendationsChangedEvent),
) -> IpcResult<DeleteLocalDataDto> {
    if state.lock_cleanup_run().is_some() {
        return Err(IpcError::busy("hay una limpieza en curso"));
    }
    // The same cleanup mutex as run_cleanup and the CLI (REQ-078): the operations log and the
    // approvals are never deleted in the middle of a cleanup. The scan check is repeated under
    // the mutex and holds the hub lock for the whole deletion, so no scan can start in between
    // (T23 C3).
    let (report, tasks) = super::clean::with_mutex(state, |_guard| {
        state.hub.while_idle_and_saved(|| delete_under_locks(state))
    })?;
    // The saved scans went with the folder (REQ-085): a saved tree in memory goes too.
    state.hub.forget_saved();
    // The exclusions went back to none: a live scan in memory shows the full estimates again.
    let changed = state
        .hub
        .apply_exclusions_to_loaded(state.platform.as_ref());
    if !changed.is_empty() {
        state.plans.clear();
    }
    for event in &changed {
        notify(event);
    }
    let tasks_failed_count = tasks.failed.len() as u64;
    Ok(DeleteLocalDataDto {
        tasks_removed: tasks.removed,
        tasks_failed_count,
        tasks_failed: tasks.failed.into_iter().take(20).collect(),
        removed_files: report.removed_files,
        removed_dirs: report.removed_dirs,
        failed_count: report.failed.len() as u64,
        failed: report.failed.into_iter().take(20).collect(),
    })
}

/// Outcome of removing the current user's scheduled tasks.
struct TasksOutcome {
    removed: u64,
    failed: Vec<String>,
}

/// Removes the tasks of this copy from the user's `\Spacewise\<SID>\` folder through the same
/// `remove_own` as `spacewise-cli tasks remove-all`. A failure never stops the deletion of the
/// data: it is returned so the UI can report it.
fn remove_user_tasks(state: &AppState) -> TasksOutcome {
    // The portable build removes only the tasks that run its own CLI (REQ-100): the folder may
    // also hold the tasks of an installed build.
    if state.data_dir.mode() == DataMode::Portable {
        return remove_portable_tasks(state);
    }
    // Nor does the installed one remove the tasks of a portable copy (REQ-018 of the 0.8.1 review).
    match spacewise_scheduler::remove_own(
        state.scheduler.as_ref(),
        scheduled_ipc::own_cli(state).as_deref(),
        &scheduled_ipc::owned_ids(state),
    ) {
        Ok(report) => TasksOutcome {
            removed: report.deleted as u64,
            failed: report
                .failed
                .into_iter()
                .map(|(task, reason)| format!("{task}: {reason}"))
                .collect(),
        },
        Err(error) => TasksOutcome {
            removed: 0,
            failed: vec![error.to_string()],
        },
    }
}

/// The tasks of the user's folder that point at this portable CLI, removed one by one.
fn remove_portable_tasks(state: &AppState) -> TasksOutcome {
    let mut outcome = TasksOutcome {
        removed: 0,
        failed: Vec::new(),
    };
    let Some(cli) = state.cli_path.as_deref() else {
        return outcome;
    };
    let mine = |command: &std::path::Path| {
        command
            .to_string_lossy()
            .eq_ignore_ascii_case(&cli.to_string_lossy())
    };
    let entries = match state.scheduler.list() {
        Ok(entries) => entries,
        Err(error) => {
            outcome.failed.push(error.to_string());
            return outcome;
        }
    };
    for entry in entries {
        let Ok(definition) = &entry.definition else {
            continue;
        };
        if !mine(&definition.command) {
            continue;
        }
        match state.scheduler.delete(&entry.id) {
            Ok(true) => outcome.removed += 1,
            Ok(false) => {}
            Err(error) => outcome.failed.push(format!("{}: {error}", entry.id)),
        }
    }
    outcome
}

/// The deletion itself, with the cleanup mutex and the idle hub held by the caller.
///
/// Tasks go first: the hub is idle and the mutex held, so a task that fires meanwhile cannot
/// start a scan or a cleanup (its CLI waits on the same mutex), and once its trigger is gone no
/// new run starts while the data is being emptied. The log is still open here, but it is closed
/// right after, so the failure travels in the result instead.
fn delete_under_locks(
    state: &AppState,
) -> IpcResult<(crate::data_dir::DeleteReport, TasksOutcome)> {
    // Before anything is removed: a send in flight must not touch the files after this.
    state.reports.data_deleted();
    let tasks = remove_user_tasks(state);
    if let Some(log) = &state.log {
        log.close();
    }
    let report = state
        .data_dir
        .delete_local_data(&[])
        .map_err(|e| IpcError::failed(e.to_string()))?;
    state
        .data_dir
        .ensure()
        .map_err(|e| IpcError::failed(e.to_string()))?;
    // The WebView2 profile; what stays locked is finished at next start.
    state.data_dir.delete_webview_profile();
    {
        let mut held = state.lock_settings();
        if !held.settings.exclusions.is_empty() {
            state.hub.set_exclusions(Settings::default().exclusions);
        }
        held.settings = Settings::default();
        held.read_only = false;
        held.rejected = None;
    }
    state.reports.sync(state);
    Ok((report, tasks))
}
