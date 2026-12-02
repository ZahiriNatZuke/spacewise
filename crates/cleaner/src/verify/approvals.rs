//! Manual approvals of «versión desconocida» (REQ-076): one SHA-256 per line in
//! `%LOCALAPPDATA%\Spacewise\approved-tools.txt`. An approval only covers that exact hash.
//!
//! Writing an approval is reserved to the backend after the native Windows dialog (T20); this
//! module only stores and reads them. The verifier consults the store only when its caller passes
//! one (manual mode); unattended runs never do (REQ-068).

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use super::hash::{Digest, hex, parse_hex};

/// Largest store file read.
pub const MAX_STORE_BYTES: u64 = 64 * 1024;

/// File-backed set of approved hashes.
#[derive(Debug, Clone)]
pub struct ApprovalStore {
    path: PathBuf,
}

impl ApprovalStore {
    /// Store at `path` (tests use a temporary folder).
    #[must_use]
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// Default store under `local_app_data` (`%LOCALAPPDATA%`).
    #[must_use]
    pub fn in_local_app_data(local_app_data: &Path) -> Self {
        Self::at(local_app_data.join("Spacewise").join("approved-tools.txt"))
    }

    /// Store path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load(&self) -> BTreeSet<Digest> {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return BTreeSet::new();
        };
        if !meta.is_file() || meta.len() > MAX_STORE_BYTES {
            return BTreeSet::new();
        }
        std::fs::read_to_string(&self.path)
            .map(|t| t.lines().filter_map(|l| parse_hex(l.trim())).collect())
            .unwrap_or_default()
    }

    /// The hash was approved.
    #[must_use]
    pub fn is_approved(&self, digest: &Digest) -> bool {
        self.load().contains(digest)
    }

    /// Records an approval of `digest`.
    ///
    /// # Errors
    /// The store cannot be written or is full.
    pub fn approve(&self, digest: &Digest) -> io::Result<()> {
        let mut set = self.load();
        set.insert(*digest);
        let mut text = String::new();
        for d in &set {
            text.push_str(&hex(d));
            text.push('\n');
        }
        if text.len() as u64 > MAX_STORE_BYTES {
            return Err(io::Error::other("approval store is full"));
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)
    }
}
