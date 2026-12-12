//! Cloud storage on this PC (REQ-087): the sync roots registered with the Cloud Files API, how
//! much of each is on the disk, and the content cache of Google Drive for desktop.
//!
//! Read-only. Roots come from the `SyncRootManager` registry key and are confirmed with
//! `CfGetSyncRootInfoByPath`; a leftover `OneDrive` folder or environment variable is not
//! enough. Sizes come from the scanner's walk, which lists attributes and sizes without opening
//! any file (REQ-010), so nothing is downloaded.
//!
//! Google Drive for desktop does not register its sync roots there: «Mi unidad» in stream mode is
//! a virtual drive (recognised by the volume list), mirrored folders are plain local files, and
//! what it keeps on the disk is its content cache, measured here.

use std::path::{Path, PathBuf};

use spacewise_scanner::syncroots::{Provider, SyncRoot, Usage};
use spacewise_scanner::walk::ScanResult;

/// `SyncRootManager` key under `HKEY_LOCAL_MACHINE`.
pub const SYNC_ROOT_MANAGER: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";

/// What a walk of a sync root holds (the root entry itself is a folder and does not count).
#[must_use]
pub fn usage_of(scan: &ScanResult) -> Usage {
    let mut usage = Usage::default();
    for e in scan.entries.iter() {
        usage.add(e.attributes, e.logical_size, e.allocation_size);
    }
    usage
}

/// The content cache of Google Drive for desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveFsCache {
    /// The DriveFS folder (`%LOCALAPPDATA%\Google\DriveFS` or the configured one).
    pub path: PathBuf,
    /// Bytes on the disk of every `<account>\content_cache` folder.
    pub content_cache_bytes: u64,
    /// Bytes on the disk of the whole DriveFS folder (databases and logs included).
    pub total_bytes: u64,
    /// Accounts with a content cache.
    pub accounts: u32,
}

/// The `content_cache` folders of a DriveFS folder: one per account folder that has one.
#[must_use]
pub fn content_cache_dirs(drivefs: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(drivefs) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path().join("content_cache"))
        .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
        .collect();
    out.sort();
    out
}

#[cfg(windows)]
mod system {
    use super::{DriveFsCache, SYNC_ROOT_MANAGER, content_cache_dirs, usage_of};
    use crate::ffi::cfapi;
    use crate::ffi::registry::{self, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use spacewise_scanner::cancel::CancelToken;
    use spacewise_scanner::progress::{NoProgress, SystemClock};
    use spacewise_scanner::syncroots::{self, Provider, SyncRoot, Usage};
    use spacewise_scanner::walk::{self, ScanConfig, ScanError, ScanResult};
    use std::path::{Path, PathBuf};

    /// Registered sync roots of the current user that the Cloud Files API confirms, sorted by
    /// path.
    #[must_use]
    pub fn enumerate() -> Vec<SyncRoot> {
        let Ok(sid) = crate::ffi::mutex::current_user_sid() else {
            return Vec::new();
        };
        let mut roots = Vec::new();
        for id in registry::subkeys(HKEY_LOCAL_MACHINE, SYNC_ROOT_MANAGER) {
            let key = format!(r"{SYNC_ROOT_MANAGER}\{id}\UserSyncRoots");
            for (value_sid, path) in registry::string_values(HKEY_LOCAL_MACHINE, &key) {
                if !value_sid.eq_ignore_ascii_case(&sid) {
                    continue;
                }
                roots.push(SyncRoot {
                    provider: Provider::from_sync_root_id(&id),
                    display_name: String::new(),
                    id: id.clone(),
                    path,
                });
            }
        }
        let mut roots = syncroots::select_roots(roots, &sid);
        roots.retain_mut(|r| match cfapi::sync_root_provider(Path::new(&r.path)) {
            Some(info) => {
                r.display_name = if info.name.trim().is_empty() {
                    r.id.split('!').next().unwrap_or_default().to_owned()
                } else {
                    info.name.trim().to_owned()
                };
                if r.provider == Provider::Other {
                    r.provider = Provider::from_sync_root_id(&r.display_name);
                }
                true
            }
            None => false,
        });
        roots
    }

    fn config() -> ScanConfig {
        ScanConfig {
            resolve_reparse_targets: false,
            ..ScanConfig::default()
        }
    }

    /// Walks `path` (attributes and sizes only).
    ///
    /// # Errors
    /// The root cannot be opened.
    pub fn walk(path: &Path, cancel: &CancelToken) -> Result<ScanResult, ScanError> {
        walk::scan(path, &config(), cancel, &NoProgress, &SystemClock::new())
    }

    /// What `root` holds on the disk and in the cloud; `None` when it cannot be walked.
    #[must_use]
    pub fn measure(root: &SyncRoot, cancel: &CancelToken) -> Option<Usage> {
        walk(Path::new(&root.path), cancel)
            .ok()
            .map(|s| usage_of(&s))
    }

    fn on_disk(path: &Path, cancel: &CancelToken) -> u64 {
        walk(path, cancel).map_or(0, |s| {
            s.entries
                .iter()
                .filter(|e| e.attributes & 0x10 == 0)
                .map(|e| e.allocation_size)
                .fold(0u64, u64::saturating_add)
        })
    }

    /// The DriveFS folder: the configured cache path when there is one, else
    /// `%LOCALAPPDATA%\Google\DriveFS`.
    fn drivefs_dir() -> Option<PathBuf> {
        for (hive, key) in [
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\Policies\Google\DriveFS"),
            (HKEY_CURRENT_USER, r"Software\Google\DriveFS"),
        ] {
            if let Some(p) = registry::string(hive, key, "ContentCachePath")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
            {
                return Some(p);
            }
        }
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        let dir = local.join("Google").join("DriveFS");
        dir.is_dir().then_some(dir)
    }

    /// The content cache of Google Drive for desktop, when it is installed for this user.
    #[must_use]
    pub fn drivefs_cache(cancel: &CancelToken) -> Option<DriveFsCache> {
        let path = drivefs_dir()?;
        let caches = content_cache_dirs(&path);
        let content_cache_bytes = caches
            .iter()
            .map(|c| on_disk(c, cancel))
            .fold(0u64, u64::saturating_add);
        Some(DriveFsCache {
            total_bytes: on_disk(&path, cancel),
            content_cache_bytes,
            accounts: u32::try_from(caches.len()).unwrap_or(u32::MAX),
            path,
        })
    }

    /// The provider of the registered sync root that holds `path` (confirmed by the Cloud Files
    /// API for `path` itself).
    #[must_use]
    pub fn provider_of(path: &Path) -> Option<Provider> {
        provider_in(&enumerate(), path)
    }

    /// Like [`provider_of`] with roots already enumerated.
    #[must_use]
    pub fn provider_in(roots: &[SyncRoot], path: &Path) -> Option<Provider> {
        let text = path.to_string_lossy();
        let text = text.trim_start_matches(r"\\?\");
        let root = roots.iter().find(|r| syncroots::is_within(text, &r.path))?;
        cfapi::sync_root_provider(path)?;
        Some(root.provider)
    }
}

#[cfg(windows)]
pub use system::{drivefs_cache, enumerate, measure, provider_in, provider_of, walk};

/// A sync root with what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasuredRoot {
    pub root: SyncRoot,
    /// `None` when the folder could not be walked.
    pub usage: Option<Usage>,
}

impl MeasuredRoot {
    /// The provider frees up space on request (REQ-088).
    #[must_use]
    pub const fn dehydrates(&self) -> bool {
        Provider::supports_dehydration(self.root.provider)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_caches_are_found_per_account() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("111").join("content_cache")).unwrap();
        std::fs::create_dir_all(dir.path().join("222")).unwrap();
        std::fs::create_dir_all(dir.path().join("Logs")).unwrap();
        std::fs::write(dir.path().join("333"), b"x").unwrap();
        let found = content_cache_dirs(dir.path());
        assert_eq!(found, vec![dir.path().join("111").join("content_cache")]);
        assert!(content_cache_dirs(&dir.path().join("missing")).is_empty());
    }
}
