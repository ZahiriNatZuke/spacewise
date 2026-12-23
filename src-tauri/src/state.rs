//! Shared state of the app, managed by Tauri and passed to every command.
//!
//! Holds the data folder, the open log, the settings in memory, the platform and the scan hub.
//! Cleanup plans (`plan_id`), the cleaning backend and the native dialogs come with T20 proper.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use spacewise_cleaner::engine::CancelToken;
use spacewise_cleaner::plan::PlanStore;
use spacewise_scheduler::{ComTaskScheduler, TaskScheduler};

use crate::cleanup::{CleanupBackend, SystemBackend};
use crate::cloud::{CloudSource, SystemCloud};
use crate::data_dir::{DataDir, DataDirError, DataMode};
use crate::helper_client::{Elevation, SystemElevation};
use crate::ipc::cloud::FreeUpPreview;
use crate::ipc::manual::ManualState;
use crate::ipc::scan::ScanHub;
use crate::logging::{self, RotatingLog};
use crate::native_confirm::{NativeDialog, SaveDialog, SystemDialogs};
use crate::platform::Platform;
use crate::scheduled_ipc;
use crate::settings::{self, Settings};
use crate::shell_open::{ShellOpener, SystemShell};

/// Why the app cannot start.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("{0}")]
    DataDir(#[from] DataDirError),
}

/// Settings as the app holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsState {
    pub settings: Settings,
    /// The file came from a newer version: it is not rewritten.
    pub read_only: bool,
    /// Why the file was not honoured (the defaults are in use).
    pub rejected: Option<String>,
}

/// What runs in this process and must not be cut by closing the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// A cleanup of this process: a plan, expert mode or duplicates.
    Cleanup,
    /// Rules the helper runs with admin: the one that started goes on without the app.
    Elevated,
    /// An accepted update, from its download to the installer: nothing is lost by closing.
    Update,
}

/// The work that holds the cleanup slot.
#[derive(Debug, Clone)]
pub struct Running {
    pub kind: RunKind,
    pub cancel: CancelToken,
}

/// State shared by the commands.
pub struct AppState {
    pub data_dir: DataDir,
    pub log: Option<Arc<RotatingLog>>,
    pub settings: Mutex<SettingsState>,
    pub platform: Arc<dyn Platform>,
    pub hub: ScanHub,
    /// Stored cleanup plans (REQ-026): the only source of paths for a cleanup.
    pub plans: Arc<PlanStore>,
    /// Where the items of those plans come from, for their list of files.
    pub plan_files: crate::ipc::plan_files::PlanFiles,
    /// Mutex, log, executor and Recycle Bin of the cleaning engine.
    pub backend: Arc<dyn CleanupBackend>,
    /// Native confirmations (REQ-050, REQ-076): opened by Rust, the UI cannot press them.
    pub dialog: Arc<dyn NativeDialog>,
    /// Native «Guardar como» of the log export (REQ-034).
    pub save: Arc<dyn SaveDialog>,
    /// The cleanup running in this process, if any (`cancel_cleanup`, closing the window).
    pub cleanup_run: Mutex<Option<Running>>,
    /// Windows Task Scheduler folder `\Spacewise\` (REQ-067); tests inject the in-memory double.
    pub scheduler: Arc<dyn TaskScheduler + Send + Sync>,
    /// The `spacewise-cli.exe` the tasks point at: the installed one, or the portable one when it
    /// sits on a fixed drive (REQ-100); `None` when there is none, and then the scheduling
    /// commands answer `UnsupportedInPortable`.
    pub cli_path: Option<PathBuf>,
    /// Opens the compiled releases page and the `ms-settings:` page of a rule (`shell_open.rs`).
    pub shell: Arc<dyn ShellOpener>,
    /// Expert mode and the last duplicate search (REQ-090, REQ-095): memory only, so every
    /// start of the app begins with expert mode off.
    pub manual: ManualState,
    /// Sync roots and the Google Drive cache (REQ-087, REQ-088); tests inject a double.
    pub cloud: Arc<dyn CloudSource>,
    /// The «Liberar espacio» list of the live scan: the only source of paths for a free-up.
    pub free_up: Mutex<Option<FreeUpPreview>>,
    /// Starts `spacewise-helper.exe` (REQ-092): the only way anything runs with admin.
    pub elevation: Arc<dyn Elevation>,
    /// What Windows says about transparency, contrast and accent (REQ-009, REQ-017).
    pub facts: Arc<dyn crate::appearance::SystemFacts>,
    /// Crash reports: permission, pending list and sending (REQ-012, REQ-013).
    pub reports: Arc<crate::reports::Reports>,
}

/// The CLI the scheduled tasks point at: the installed one, or in portable mode the portable one
/// when it is on a fixed drive (REQ-079, REQ-100). A portable copy whose data shares
/// `%LOCALAPPDATA%\Spacewise\` with an installed build never schedules: the tasks there belong
/// to the installed build.
fn portable_aware_cli(
    portable: bool,
    shares_installed_data: bool,
    installed: impl FnOnce() -> Option<PathBuf>,
    portable_cli: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    match (portable, shares_installed_data) {
        (false, _) => installed(),
        (true, true) => None,
        (true, false) => portable_cli(),
    }
}

impl AppState {
    /// Start-up: data folder from the environment, log, settings.
    ///
    /// # Errors
    /// The data folder is not usable (REQ-079 `DataDirUnavailable`).
    pub fn init(platform: Arc<dyn Platform>) -> Result<Self, StartupError> {
        let data_dir = DataDir::resolve()?;
        data_dir.ensure()?;
        // A log that cannot open is not worth stopping the app for.
        let log = logging::init(&data_dir.logs_dir()).ok();
        Ok(Self::with_data_dir(data_dir, log, platform))
    }

    /// Builds the state over an already prepared data folder (tests pass a temporary one).
    #[must_use]
    pub fn with_data_dir(
        data_dir: DataDir,
        log: Option<Arc<RotatingLog>>,
        platform: Arc<dyn Platform>,
    ) -> Self {
        let mut outcome = settings::load(&data_dir.settings_file());
        if let Some(reason) = &outcome.rejected {
            tracing::warn!(%reason, "ajustes rechazados, se usan los valores por defecto");
        }
        // The welcome is for a first install. Someone who never changed a setting has no settings
        // file, but a saved scan or a history point says they already used the app.
        if !outcome.settings.welcome_seen && used_before(&data_dir) {
            outcome.settings.welcome_seen = true;
        }
        let portable = data_dir.mode() == DataMode::Portable;
        let shares_installed_data = data_dir.keeps_scheduled();
        let backend: Arc<dyn CleanupBackend> = Arc::new(SystemBackend::new(data_dir.root()));
        let recorder = Arc::new(crate::reports::Recorder::new(
            data_dir.root().join("reports"),
            if portable {
                crate::reports::model::Install::Portable
            } else {
                crate::reports::model::Install::Installed
            },
            crate::appearance::read_windows_build(),
            crate::reports::service::endpoint_from(crate::reports::service::COMPILED_URL),
            outcome.settings.language,
            outcome.settings.crash_reports,
        ));
        Self {
            data_dir,
            log,
            settings: Mutex::new(SettingsState {
                settings: outcome.settings,
                read_only: outcome.read_only,
                rejected: outcome.rejected,
            }),
            platform,
            hub: ScanHub::default(),
            plans: Arc::new(PlanStore::new()),
            plan_files: crate::ipc::plan_files::PlanFiles::default(),
            backend,
            dialog: Arc::new(SystemDialogs),
            save: Arc::new(SystemDialogs),
            cleanup_run: Mutex::new(None),
            scheduler: Arc::new(ComTaskScheduler::new()),
            cli_path: portable_aware_cli(
                portable,
                shares_installed_data,
                scheduled_ipc::installed_cli,
                scheduled_ipc::portable_cli,
            ),
            shell: Arc::new(SystemShell),
            manual: ManualState::default(),
            cloud: Arc::new(SystemCloud),
            free_up: Mutex::new(None),
            elevation: Arc::new(SystemElevation),
            facts: crate::appearance::system_facts(),
            reports: Arc::new(crate::reports::Reports::new(
                recorder,
                Arc::new(crate::reports::service::HttpsTransport),
            )),
        }
    }

    /// The running-cleanup slot, recovering from a poisoned lock.
    pub fn lock_cleanup_run(&self) -> MutexGuard<'_, Option<Running>> {
        self.cleanup_run
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The stored free-up list, recovering from a poisoned lock.
    pub fn lock_free_up(&self) -> MutexGuard<'_, Option<FreeUpPreview>> {
        self.free_up
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The settings, recovering from a poisoned lock (a panic elsewhere must not block them).
    pub fn lock_settings(&self) -> MutexGuard<'_, SettingsState> {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Whether this data folder already holds a saved scan or a history point: the mark of someone
/// who used an earlier version, even without a settings file.
fn used_before(data_dir: &DataDir) -> bool {
    [data_dir.scans_dir(), data_dir.history_dir()]
        .iter()
        .any(|dir| std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()))
}

#[cfg(test)]
mod tests {
    use super::portable_aware_cli;
    use std::path::PathBuf;

    fn some(p: &str) -> impl FnOnce() -> Option<PathBuf> {
        let p = PathBuf::from(p);
        move || Some(p)
    }

    /// REQ-100: the portable build schedules with its own CLI, unless its data is the installed
    /// build's.
    #[test]
    fn req100_which_cli_the_tasks_use() {
        let installed = r"C:\Users\user\AppData\Local\Programs\Spacewise\spacewise-cli.exe";
        let portable = r"D:\Spacewise\spacewise-cli.exe";
        assert_eq!(
            portable_aware_cli(false, false, some(installed), some(portable)),
            Some(PathBuf::from(installed))
        );
        assert_eq!(
            portable_aware_cli(true, false, some(installed), some(portable)),
            Some(PathBuf::from(portable))
        );
        assert_eq!(
            portable_aware_cli(true, true, some(installed), some(portable)),
            None
        );
    }
}
