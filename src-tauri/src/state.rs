//! Shared state of the app, managed by Tauri and passed to every command.
//!
//! Holds the data folder, the open log, the settings in memory, the platform and the scan hub.
//! Cleanup plans (`plan_id`) are added by T20 proper when T17 and T19 land.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::data_dir::{DataDir, DataDirError};
use crate::ipc::scan::ScanHub;
use crate::logging::{self, RotatingLog};
use crate::platform::Platform;
use crate::settings::{self, Settings};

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
}

impl AppState {
    /// Start-up: data folder from the environment, log, settings.
    ///
    /// # Errors
    /// The data folder is not usable (REQ-079 `DataDirUnavailable`).
    pub fn init(platform: Arc<dyn Platform>) -> Result<Self, StartupError> {
        let data_dir = DataDir::from_env()?;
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
        }
    }

    /// The settings, recovering from a poisoned lock (a panic elsewhere must not block them).
    pub fn lock_settings(&self) -> MutexGuard<'_, SettingsState> {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
