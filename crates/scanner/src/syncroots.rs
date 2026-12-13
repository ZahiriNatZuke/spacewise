//! Cloud sync roots and how much of them is on the disk (REQ-087, REQ-088). Pure: the registry,
//! the Cloud Files API and the directory walk live in the cleaner crate and the app; this module
//! names the providers, decides which of them may be asked to free up space and adds up the
//! files of a root by their attributes alone (no file is opened, REQ-010).

use crate::cloud;

/// `FILE_ATTRIBUTE_PINNED`: «Mantener siempre en este dispositivo».
pub const ATTR_PINNED: u32 = 0x0008_0000;
/// `FILE_ATTRIBUTE_UNPINNED`: «Liberar espacio»; the sync engine dehydrates the file.
pub const ATTR_UNPINNED: u32 = 0x0010_0000;
/// `FILE_ATTRIBUTE_DIRECTORY`.
const ATTR_DIRECTORY: u32 = 0x10;

/// Who registered a sync root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    OneDrive,
    GoogleDrive,
    Dropbox,
    ICloud,
    Box,
    Other,
}

impl Provider {
    /// Provider of a `SyncRootManager` id (`OneDrive!S-1-5-21-…!Personal|…`): the text before
    /// the first `!`, compared without case.
    #[must_use]
    pub fn from_sync_root_id(id: &str) -> Self {
        let head = id.split('!').next().unwrap_or("").trim();
        let lower = head.to_ascii_lowercase();
        if lower.starts_with("onedrive") {
            Self::OneDrive
        } else if lower.starts_with("googledrive") || lower.starts_with("drivefs") {
            Self::GoogleDrive
        } else if lower.starts_with("dropbox") {
            Self::Dropbox
        } else if lower.starts_with("icloud") {
            Self::ICloud
        } else if lower == "box" || lower.starts_with("box.") || lower.starts_with("boxdrive") {
            Self::Box
        } else {
            Self::Other
        }
    }

    /// Stable token for the UI.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::OneDrive => "onedrive",
            Self::GoogleDrive => "google_drive",
            Self::Dropbox => "dropbox",
            Self::ICloud => "icloud",
            Self::Box => "box",
            Self::Other => "other",
        }
    }

    /// The provider frees up a file when its attributes go from pinned to `UNPINNED`, the same
    /// switch as «Liberar espacio» in the File Explorer (REQ-088). Only OneDrive documents it;
    /// the others are shown and measured, never asked (non-goal: providers without
    /// dehydration).
    #[must_use]
    pub const fn supports_dehydration(self) -> bool {
        matches!(self, Self::OneDrive)
    }
}

/// The SID of a `SyncRootManager` id (`Provider!SID!Account`), when it has one.
#[must_use]
pub fn sid_of_sync_root_id(id: &str) -> Option<&str> {
    id.split('!').nth(1).filter(|s| s.starts_with("S-1-"))
}

/// What a sync root holds, from the attributes and sizes of its files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Bytes on the disk of the files whose content is local.
    pub local_bytes: u64,
    /// Logical bytes of the files that are only in the cloud.
    pub online_only_bytes: u64,
    /// Bytes on the disk of the files marked «Mantener siempre en este dispositivo».
    pub pinned_bytes: u64,
    pub files: u64,
    pub local_files: u64,
    pub online_only_files: u64,
}

impl Usage {
    /// Counts one entry. Folders are ignored; a cloud-only file counts its logical size as
    /// «solo en la nube» and nothing as local.
    pub fn add(&mut self, attributes: u32, logical: u64, allocated: u64) {
        if attributes & ATTR_DIRECTORY != 0 {
            return;
        }
        self.files += 1;
        if cloud::is_cloud_only(attributes) {
            self.online_only_files += 1;
            self.online_only_bytes = self.online_only_bytes.saturating_add(logical);
            return;
        }
        self.local_files += 1;
        self.local_bytes = self.local_bytes.saturating_add(allocated);
        if attributes & ATTR_PINNED != 0 {
            self.pinned_bytes = self.pinned_bytes.saturating_add(allocated);
        }
    }

    /// Adds another usage (two roots of one account, or the parts of one walk).
    pub fn merge(&mut self, other: &Self) {
        self.local_bytes = self.local_bytes.saturating_add(other.local_bytes);
        self.online_only_bytes = self
            .online_only_bytes
            .saturating_add(other.online_only_bytes);
        self.pinned_bytes = self.pinned_bytes.saturating_add(other.pinned_bytes);
        self.files += other.files;
        self.local_files += other.local_files;
        self.online_only_files += other.online_only_files;
    }
}

/// A registered sync root as read from the system, before it is measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRoot {
    /// `SyncRootManager` id.
    pub id: String,
    pub provider: Provider,
    /// Name the provider gave (`CfGetSyncRootInfoByPath`) or the id when it gave none.
    pub display_name: String,
    /// Folder of the root, as registered (`C:\Users\…\OneDrive`).
    pub path: String,
}

/// Keeps the roots registered for `user_sid` whose path is an absolute drive path, without
/// duplicates (the same folder can be listed under two ids), sorted by path.
#[must_use]
pub fn select_roots(mut roots: Vec<SyncRoot>, user_sid: &str) -> Vec<SyncRoot> {
    for r in &mut roots {
        let trimmed = r.path.trim().trim_end_matches('\\');
        r.path = if trimmed.len() == 2 {
            format!("{trimmed}\\")
        } else {
            trimmed.to_owned()
        };
    }
    roots.retain(|r| {
        let sid_ok = sid_of_sync_root_id(&r.id).is_none_or(|s| s.eq_ignore_ascii_case(user_sid));
        let b = r.path.as_bytes();
        let path_ok = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
        sid_ok && path_ok
    });
    roots.sort_by_key(|r| r.path.to_lowercase());
    roots.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));
    roots
}

/// Whether `path` is `root` or below it (case-insensitive, `\` separators).
#[must_use]
pub fn is_within(path: &str, root: &str) -> bool {
    let p = path.trim_end_matches('\\').to_lowercase();
    let r = root.trim_end_matches('\\').to_lowercase();
    p == r
        || p.strip_prefix(&r)
            .is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "S-1-5-21-1-2-3-1001";

    fn root(id: &str, path: &str) -> SyncRoot {
        SyncRoot {
            id: id.to_owned(),
            provider: Provider::from_sync_root_id(id),
            display_name: String::new(),
            path: path.to_owned(),
        }
    }

    #[test]
    fn providers_from_ids() {
        assert_eq!(
            Provider::from_sync_root_id(&format!("OneDrive!{ME}!Personal|1")),
            Provider::OneDrive
        );
        assert_eq!(
            Provider::from_sync_root_id("Dropbox!S-1-5-21-1!x"),
            Provider::Dropbox
        );
        assert_eq!(
            Provider::from_sync_root_id("iCloudDrive!S-1-5!a"),
            Provider::ICloud
        );
        assert_eq!(Provider::from_sync_root_id("Foo!S-1-5!a"), Provider::Other);
        assert!(Provider::OneDrive.supports_dehydration());
        for p in [
            Provider::GoogleDrive,
            Provider::Dropbox,
            Provider::ICloud,
            Provider::Box,
            Provider::Other,
        ] {
            assert!(!p.supports_dehydration(), "{p:?}");
        }
    }

    /// REQ-087: the aggregator with simulated files: local, cloud-only, pinned and folders.
    #[test]
    fn usage_adds_local_online_and_pinned() {
        let mut u = Usage::default();
        u.add(0x20, 100, 4096); // local
        u.add(0x20 | ATTR_PINNED, 10, 4096); // pinned local
        u.add(0x20 | 0x0040_0000, 5000, 0); // online-only (recall on data access)
        u.add(0x20 | 0x1000, 7, 0); // offline
        u.add(ATTR_DIRECTORY, 0, 0); // folder: ignored
        assert_eq!(
            u,
            Usage {
                local_bytes: 8192,
                online_only_bytes: 5007,
                pinned_bytes: 4096,
                files: 4,
                local_files: 2,
                online_only_files: 2,
            }
        );
        let mut total = Usage::default();
        total.merge(&u);
        total.merge(&u);
        assert_eq!(total.local_bytes, 16384);
        assert_eq!(total.files, 8);
    }

    #[test]
    fn roots_of_other_users_and_odd_paths_are_dropped() {
        let roots = vec![
            root(&format!("OneDrive!{ME}!Personal|1"), r"D:\OneDrive"),
            root(
                "OneDrive!S-1-5-21-9-9-9-1002!Personal|1",
                r"C:\Users\usuario\OneDrive",
            ),
            root(&format!("OneDrive!{ME}!Business1|2"), r"\\server\share"),
            root(&format!("Dropbox!{ME}!x"), r"C:\Dropbox"),
            root(&format!("OneDrive!{ME}!Dup|3"), r"d:\onedrive\"),
        ];
        let kept = select_roots(roots, ME);
        let paths: Vec<&str> = kept.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, vec![r"C:\Dropbox", r"D:\OneDrive"]);
    }

    #[test]
    fn within_a_root() {
        assert!(is_within(
            r"C:\Users\user\OneDrive\x",
            r"C:\Users\user\OneDrive"
        ));
        assert!(is_within(
            r"c:\users\user\onedrive",
            r"C:\Users\user\OneDrive\"
        ));
        assert!(!is_within(
            r"C:\Users\user\OneDriveX\x",
            r"C:\Users\user\OneDrive"
        ));
        assert!(!is_within(r"D:\x", r"C:\x"));
    }
}
