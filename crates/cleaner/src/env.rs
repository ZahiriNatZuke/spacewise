//! Roots injected into the engine (T17): it never reads the real environment on its own.

use std::path::{Path, PathBuf};

/// Where the engine keeps its local data (REQ-060).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanEnv {
    data_root: PathBuf,
}

impl CleanEnv {
    /// Data lives in `data_root` (`%LOCALAPPDATA%\Spacewise`, or `data\` of the portable).
    #[must_use]
    pub fn new(data_root: impl Into<PathBuf>) -> Self {
        Self {
            data_root: data_root.into(),
        }
    }

    /// `<local_app_data>\Spacewise`.
    #[must_use]
    pub fn in_local_app_data(local_app_data: &Path) -> Self {
        Self::new(local_app_data.join("Spacewise"))
    }

    /// Folder of the operations log.
    #[must_use]
    pub fn operations_dir(&self) -> PathBuf {
        self.data_root.join("operations")
    }

    /// Root of the data.
    #[must_use]
    pub fn data_root(&self) -> &Path {
        &self.data_root
    }
}
