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
use crate::ipc::cloud::FreeUpPreview;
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

/// State shared by the commands.
pub struct AppState {
    pub data_dir: DataDir,
    pub log: Option<Arc<RotatingLog>>,
    pub settings: Mutex<SettingsState>,
    pub platform: Arc<dyn Platform>,
    pub hub: ScanHub,
    /// Stored cleanup plans (REQ-026): the only source of paths for a cleanup.
    pub plans: Arc<PlanStore>,
    /// Mutex, log, executor and Recycle Bin of the cleaning engine.
    pub backend: Arc<dyn CleanupBackend>,
    /// Native confirmations (REQ-050, REQ-076): opened by Rust, the UI cannot press them.
    pub dialog: Arc<dyn NativeDialog>,
    /// Native «Guardar como» of the log export (REQ-034).
    pub save: Arc<dyn SaveDialog>,
    /// Token of the cleanup running in this process, if any (`cancel_cleanup`).
    pub cleanup_run: Mutex<Option<CancelToken>>,
    /// Windows Task Scheduler folder `\Spacewise\` (REQ-067); tests inject the in-memory double.
    pub scheduler: Arc<dyn TaskScheduler + Send + Sync>,
    /// Installed `spacewise-cli.exe`; `None` when there is none next to the executable and
    /// always in portable mode, which never touches the Task Scheduler (REQ-079).
    pub cli_path: Option<PathBuf>,
    /// Opens the compiled releases page and the `ms-settings:` page of a rule (`shell_open.rs`).
    pub shell: Arc<dyn ShellOpener>,
    /// Sync roots and the Google Drive cache (REQ-087, REQ-088); tests inject a double.
    pub cloud: Arc<dyn CloudSource>,
    /// The «Liberar espacio» list of the live scan: the only source of paths for a free-up.
    pub free_up: Mutex<Option<FreeUpPreview>>,
}

/// The installed CLI, except in portable mode: a copy with a `portable` file never registers,
/// corrects or lists tasks, even if it sits in the installation folder (REQ-079).
fn portable_aware_cli(
    portable: bool,
    installed: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    if portable { None } else { installed() }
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
        let outcome = settings::load(&data_dir.settings_file(), &platform.validation_context());
        if let Some(reason) = &outcome.rejected {
            tracing::warn!(%reason, "ajustes rechazados, se usan los valores por defecto");
        }
        let portable = data_dir.mode() == DataMode::Portable;
        let backend: Arc<dyn CleanupBackend> = Arc::new(SystemBackend::new(data_dir.root()));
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
            backend,
            dialog: Arc::new(SystemDialogs),
            save: Arc::new(SystemDialogs),
            cleanup_run: Mutex::new(None),
            scheduler: Arc::new(ComTaskScheduler::new()),
            cli_path: portable_aware_cli(portable, scheduled_ipc::installed_cli),
            shell: Arc::new(SystemShell),
            cloud: Arc::new(SystemCloud),
            free_up: Mutex::new(None),
        }
    }

    /// The running-cleanup slot, recovering from a poisoned lock.
    pub fn lock_cleanup_run(&self) -> MutexGuard<'_, Option<CancelToken>> {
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
