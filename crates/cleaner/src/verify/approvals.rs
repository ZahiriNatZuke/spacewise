//! Manual approvals of «versión desconocida» (REQ-076): one SHA-256 per line in
//! `%LOCALAPPDATA%\Spacewise\approved-tools.txt`. An approval only covers that exact hash.
//!
//! Writing an approval is reserved to the backend after the native Windows dialog (T20); this
//! module only stores and reads them. The verifier consults the store only when its caller passes
//! one (manual mode); unattended runs never do (REQ-068).
//!
//! That file is the only one that authorizes, and its format does not change: the 0.3 reads what
//! the 0.4 writes. Where each tool was and when it was allowed go to a second file that only
//! informs (REQ-013 of 0.4): losing or forging it neither gives nor takes a permission.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::hash::{Digest, hex, parse_hex};
use crate::scheduled_store::write_atomic;

/// Largest store file read.
pub const MAX_STORE_BYTES: u64 = 64 * 1024;
/// Largest informative file read.
pub const MAX_INFO_BYTES: u64 = 1024 * 1024;

/// Where an approved tool was and when it was approved. Only to show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalInfo {
    /// Path of the executable.
    pub path: String,
    /// Milliseconds since the Unix epoch.
    pub approved_at_ms: u64,
}

/// An approved tool, as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// The approved hash.
    pub digest: Digest,
    /// `None` for the ones given before the 0.4.
    pub info: Option<ApprovalInfo>,
}

/// One change at a time: each one reads the file, edits the set and writes it whole, so two at
/// once could bring back a permission just withdrawn.
fn writing() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Text of a file no larger than `max`; `None` when there is no file.
fn read_bounded(path: &Path, max: u64) -> io::Result<Option<String>> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !meta.is_file() || meta.len() > max {
        return Err(io::Error::other("not a file, or too large"));
    }
    std::fs::read_to_string(path).map(Some)
}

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

    fn info_path(&self) -> PathBuf {
        self.path.with_file_name("approved-tools-info.json")
    }

    /// The approved hashes.
    ///
    /// # Errors
    /// The file is there and cannot be read: what it holds is not known, so nobody may write it.
    fn load(&self) -> io::Result<BTreeSet<Digest>> {
        let text = read_bounded(&self.path, MAX_STORE_BYTES)?.unwrap_or_default();
        Ok(text.lines().filter_map(|l| parse_hex(l.trim())).collect())
    }

    fn save(&self, set: &BTreeSet<Digest>) -> io::Result<()> {
        let mut text = String::new();
        for d in set {
            text.push_str(&hex(d));
            text.push('\n');
        }
        if text.len() as u64 > MAX_STORE_BYTES {
            return Err(io::Error::other("approval store is full"));
        }
        write_atomic(&self.path, text.as_bytes())
    }

    /// What is known of each hash; a damaged file knows nothing.
    fn load_info(&self) -> io::Result<BTreeMap<String, ApprovalInfo>> {
        Ok(read_bounded(&self.info_path(), MAX_INFO_BYTES)?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    /// Best effort: the permission already holds without it.
    fn edit_info(&self, edit: impl FnOnce(&mut BTreeMap<String, ApprovalInfo>)) {
        let done = self.load_info().and_then(|mut all| {
            edit(&mut all);
            write_atomic(&self.info_path(), &serde_json::to_vec(&all)?)
        });
        if let Err(error) = done {
            tracing::warn!(%error, "approval details not saved");
        }
    }

    /// The hash was approved. A store that cannot be read approves nothing.
    #[must_use]
    pub fn is_approved(&self, digest: &Digest) -> bool {
        self.load().is_ok_and(|set| set.contains(digest))
    }

    /// The approved tools.
    ///
    /// # Errors
    /// The store is there and cannot be read.
    pub fn list(&self) -> io::Result<Vec<Approval>> {
        let mut info = self.load_info().unwrap_or_default();
        Ok(self
            .load()?
            .into_iter()
            .map(|digest| Approval {
                digest,
                info: info.remove(&hex(&digest)),
            })
            .collect())
    }

    /// Records an approval of `digest`, and where the tool was when it is known.
    ///
    /// # Errors
    /// The store cannot be read (it is left as it was), cannot be written or is full.
    pub fn approve(&self, digest: &Digest, info: Option<ApprovalInfo>) -> io::Result<()> {
        let _writing = writing();
        let mut set = self.load()?;
        set.insert(*digest);
        self.save(&set)?;
        if let Some(info) = info {
            self.edit_info(|all| {
                all.insert(hex(digest), info);
            });
        }
        Ok(())
    }

    /// Withdraws the approval of `digest`: from the next check on, the tool asks again. Says
    /// whether it was approved.
    ///
    /// # Errors
    /// The store cannot be read (it is left as it was) or written.
    pub fn revoke(&self, digest: &Digest) -> io::Result<bool> {
        let _writing = writing();
        let mut set = self.load()?;
        if !set.remove(digest) {
            return Ok(false);
        }
        self.save(&set)?;
        self.edit_info(|all| {
            all.remove(&hex(digest));
        });
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    const A: Digest = [0xAA; 32];
    const B: Digest = [0xBB; 32];

    fn info(path: &str) -> ApprovalInfo {
        ApprovalInfo {
            path: path.to_owned(),
            approved_at_ms: 42,
        }
    }

    fn store() -> (tempfile::TempDir, ApprovalStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ApprovalStore::at(dir.path().join("approved-tools.txt"));
        (dir, store)
    }

    /// The reader of the 0.3.2, as it was.
    fn read_like_0_3_2(path: &Path) -> BTreeSet<Digest> {
        std::fs::read_to_string(path)
            .map(|t| t.lines().filter_map(|l| parse_hex(l.trim())).collect())
            .unwrap_or_default()
    }

    #[test]
    fn approvals_go_both_ways_with_the_0_3_2() {
        let (_dir, store) = store();
        assert!(store.list().unwrap().is_empty());
        // Given by the 0.3.2: it counts, and nothing else is known of it.
        std::fs::write(store.path(), format!("{}\n", hex(&A))).unwrap();
        assert!(store.is_approved(&A));
        store.approve(&B, Some(info(r"C:\uv.exe"))).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(
            listed,
            [
                Approval {
                    digest: A,
                    info: None
                },
                Approval {
                    digest: B,
                    info: Some(info(r"C:\uv.exe"))
                }
            ]
        );
        // Given by the 0.4: the 0.3.2 reads it, and the file holds nothing but hashes.
        assert_eq!(read_like_0_3_2(store.path()), BTreeSet::from([A, B]));
        let text = std::fs::read_to_string(store.path()).unwrap();
        assert_eq!(text, format!("{}\n{}\n", hex(&A), hex(&B)));
    }

    #[test]
    fn a_withdrawn_approval_stops_counting_and_the_others_stay() {
        let (_dir, store) = store();
        store.approve(&A, Some(info("a"))).unwrap();
        store.approve(&B, Some(info("b"))).unwrap();
        assert!(store.revoke(&A).unwrap());
        assert!(!store.is_approved(&A) && store.is_approved(&B));
        assert!(!store.revoke(&A).unwrap(), "already withdrawn");
        // Its details went too: approved again without them, it knows nothing.
        store.approve(&A, None).unwrap();
        assert_eq!(store.list().unwrap()[0].info, None);
    }

    #[test]
    fn a_store_that_cannot_be_read_is_never_written_over() {
        let too_large = "x\n".repeat(40_000).into_bytes();
        let not_text = vec![0xFF, 0xFE, 0x00, 0xD8];
        for content in [too_large, not_text] {
            let (_dir, store) = store();
            std::fs::write(store.path(), &content).unwrap();
            assert!(store.approve(&A, None).is_err());
            assert!(store.revoke(&A).is_err());
            assert!(store.list().is_err());
            assert!(!store.is_approved(&A), "and it approves nothing");
            assert_eq!(std::fs::read(store.path()).unwrap(), content);
        }
    }

    #[test]
    fn the_informative_file_neither_gives_nor_takes_a_permission() {
        let (_dir, store) = store();
        // Forged: a hash only there is not approved nor listed.
        let forged = serde_json::json!({ hex(&B): info("b") }).to_string();
        std::fs::write(store.info_path(), forged).unwrap();
        assert!(!store.is_approved(&B) && store.list().unwrap().is_empty());
        // Damaged: the permission is given, and withdrawn, the same.
        std::fs::write(store.info_path(), "{ roto").unwrap();
        store.approve(&A, Some(info("a"))).unwrap();
        assert_eq!(store.list().unwrap()[0].info, Some(info("a")));
        // It cannot even be written.
        std::fs::remove_file(store.info_path()).unwrap();
        std::fs::create_dir(store.info_path()).unwrap();
        store.approve(&B, Some(info("b"))).unwrap();
        assert!(store.is_approved(&B));
        assert!(store.revoke(&A).unwrap() && !store.is_approved(&A));
    }
}
