//! Local data folder (REQ-049, REQ-060, REQ-079).
//!
//! Two independent facts are kept apart. The *layout* (where the data lives) is decided by
//! `spacewise_cleaner::data_dir::resolve`, the same function the CLI uses: `%LOCALAPPDATA%\Spacewise\`
//! (which inherits the ACL of the user profile) or, with a `portable` file next to the `.exe`,
//! `data\` with its own protected DACL. The *mode* ([`DataMode`]) says whether this build counts
//! as installed (exact match with the `InstallLocation` of the uninstall key) or portable; it
//! fails to the safe side and drives scheduling, updates and what "Borrar datos locales" keeps.
//!
//! "Borrar datos locales" removes the contents without following reparse points: a junction or
//! symlink inside the folder is removed as a link and its target is never entered.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use spacewise_cleaner::data_dir as shared;

/// Name of the folder under `%LOCALAPPDATA%`.
#[cfg(test)]
pub const APP_FOLDER: &str = "Spacewise";

/// Which layout the data folder follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataMode {
    /// `%LOCALAPPDATA%\Spacewise\`.
    Installed,
    /// Not the registered installation: no scheduled tasks, updates as a notice only (T42).
    Portable,
}

/// Why the data folder cannot be used (REQ-079 `DataDirUnavailable`).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DataDirError {
    #[error("DataDirUnavailable: {0}")]
    Unavailable(String),
}

/// A data folder root and the paths inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
    mode: DataMode,
    /// Where the data lives: `data\` next to the `.exe` or `%LOCALAPPDATA%\Spacewise\`.
    layout: shared::DataDirMode,
}

/// What "Borrar datos locales" did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteReport {
    pub removed_files: u64,
    pub removed_dirs: u64,
    /// Entries that could not be removed (for example the log that is open), with the reason.
    pub failed: Vec<String>,
}

impl DataDir {
    /// Default WebView2 profile of the installed layout: `%LOCALAPPDATA%\<identifier>`, a sibling of
    /// the data folder. The identifier comes from `tauri.conf.json`. `None` in the portable
    /// layout (its profile is inside `data\`) or when the identifier is not a plain folder name.
    #[must_use]
    pub fn webview_profile_dir(&self) -> Option<PathBuf> {
        if self.layout != shared::DataDirMode::Installed {
            return None;
        }
        let id = app_identifier()?;
        self.root.parent().map(|local| local.join(id))
    }

    /// Part of "Borrar datos locales" (REQ-049): deletes the default WebView2 profile without
    /// following links. While the window is open WebView2 locks some files, so when anything is
    /// left a marker file is written in the data folder and the next start finishes the job.
    pub fn delete_webview_profile(&self) {
        let Some(profile) = self.webview_profile_dir() else {
            return;
        };
        if !remove_tree(&profile) {
            let _ = fs::write(self.root.join(WEBVIEW_PENDING_MARKER), b"");
        }
    }

    /// Start-up, before the window exists: finishes a deletion left pending by
    /// [`Self::delete_webview_profile`]. The marker only says "do it"; the path is recomputed.
    pub fn finish_pending_webview_cleanup(&self) {
        let marker = self.root.join(WEBVIEW_PENDING_MARKER);
        let is_file = fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file() && !is_link(&m));
        if !is_file {
            return;
        }
        if let Some(profile) = self.webview_profile_dir()
            && !remove_tree(&profile)
        {
            return;
        }
        let _ = fs::remove_file(&marker);
    }

    /// Data folder rooted at `root` (the single entry point T42 uses for `data\`).
    #[cfg(test)]
    #[must_use]
    pub fn at_root(root: PathBuf, mode: DataMode) -> Self {
        Self {
            root,
            mode,
            layout: shared::DataDirMode::Installed,
        }
    }

    /// Start-up decision (REQ-079): the layout from the shared `resolve` (the portable `data\`
    /// is created and protected there) and the mode from [`process_is_installed`].
    ///
    /// # Errors
    /// [`DataDirError::Unavailable`] when `LOCALAPPDATA` is missing or the portable `data\`
    /// cannot be trusted; there is never a silent fallback to `%LOCALAPPDATA%`.
    pub fn resolve() -> Result<Self, DataDirError> {
        let local = local_app_data()?;
        let exe = std::env::current_exe()
            .map_err(|e| DataDirError::Unavailable(format!("the executable was not found: {e}")))?;
        let exe_dir = exe
            .parent()
            .ok_or_else(|| DataDirError::Unavailable("the executable has no folder".to_owned()))?;
        let resolved = shared::resolve(exe_dir, &local).map_err(|e| {
            let shared::DataDirError::Unavailable { reason } = e;
            DataDirError::Unavailable(reason)
        })?;
        let mode = if process_is_installed() {
            DataMode::Installed
        } else {
            DataMode::Portable
        };
        Ok(Self {
            root: resolved.root,
            mode,
            layout: resolved.mode,
        })
    }

    /// WebView2 user data folder for the window: `data\EBWebView` in the portable layout, so
    /// Tauri creates nothing under `%LOCALAPPDATA%\<identifier>` or `%APPDATA%\<identifier>`.
    /// `None` keeps the default (installed layout).
    #[must_use]
    pub fn webview_data_dir(&self) -> Option<PathBuf> {
        (self.layout == shared::DataDirMode::Portable).then(|| self.root.join("EBWebView"))
    }

    /// Installed layout under an explicit `%LOCALAPPDATA%` value.
    #[cfg(test)]
    #[must_use]
    pub fn installed(local_app_data: &Path) -> Self {
        Self::at_root(local_app_data.join(APP_FOLDER), DataMode::Installed)
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn mode(&self) -> DataMode {
        self.mode
    }

    #[must_use]
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    #[must_use]
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Saved scans, one per volume (REQ-082); emptied by "Borrar datos locales" like the rest.
    #[must_use]
    pub fn scans_dir(&self) -> PathBuf {
        self.root.join("scans")
    }

    /// Scan digests, one file per volume (REQ-086); removed by "Borrar datos locales".
    #[must_use]
    pub fn history_dir(&self) -> PathBuf {
        self.root.join("history")
    }

    /// Definitions and history of scheduled tasks (T22); kept by the portable delete.
    #[cfg(test)]
    #[must_use]
    pub fn scheduled_dir(&self) -> PathBuf {
        self.root.join("scheduled")
    }

    /// Whether "Borrar datos locales" leaves `scheduled\` alone: a portable build that shares
    /// `%LOCALAPPDATA%\Spacewise\` with an installed one must not touch its tasks.
    #[must_use]
    pub fn keeps_scheduled(&self) -> bool {
        self.mode == DataMode::Portable && self.layout == shared::DataDirMode::Installed
    }

    /// Creates the folder if needed and checks it is usable: a real directory (not a reparse
    /// point) that accepts a temporary file.
    ///
    /// # Errors
    /// [`DataDirError::Unavailable`] with the reason.
    pub fn ensure(&self) -> Result<(), DataDirError> {
        let unavailable = |what: &str, e: &dyn std::fmt::Display| {
            DataDirError::Unavailable(format!("{what}: {e}"))
        };
        fs::create_dir_all(&self.root).map_err(|e| unavailable("could not be created", &e))?;
        let meta =
            fs::symlink_metadata(&self.root).map_err(|e| unavailable("could not be read", &e))?;
        if is_link(&meta) {
            return Err(DataDirError::Unavailable(
                "the data folder is a reparse point".to_owned(),
            ));
        }
        if !meta.is_dir() {
            return Err(DataDirError::Unavailable(
                "the data path is not a folder".to_owned(),
            ));
        }
        let probe = self
            .root
            .join(format!(".write-test-{}", std::process::id()));
        let result = fs::File::create(&probe).and_then(|mut f| f.write_all(b"x"));
        let _ = fs::remove_file(&probe);
        result.map_err(|e| unavailable("not writable", &e))
    }

    /// Removes everything inside the folder except the top-level names in `keep`
    /// (case-insensitive), without following reparse points. The root itself stays. A portable
    /// build whose data is in `%LOCALAPPDATA%` also keeps `scheduled\` (definitions and history
    /// of the installed build, REQ-079); [`DataDir::keeps_scheduled`] tells the dialog.
    ///
    /// # Errors
    /// [`DataDirError::Unavailable`] when the root is missing is not an error (nothing to do);
    /// it fails only when the root is a reparse point, which is never entered.
    pub fn delete_local_data(&self, keep: &[&str]) -> Result<DeleteReport, DataDirError> {
        let mut report = DeleteReport::default();
        let mut keep = keep.to_vec();
        if self.keeps_scheduled() {
            keep.push("scheduled");
        }
        let meta = match fs::symlink_metadata(&self.root) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(report),
            Err(e) => return Err(DataDirError::Unavailable(e.to_string())),
        };
        if is_link(&meta) {
            return Err(DataDirError::Unavailable(
                "la carpeta de datos es un punto de reanálisis".to_owned(),
            ));
        }
        let entries = match fs::read_dir(&self.root) {
            Ok(e) => e,
            Err(e) => return Err(DataDirError::Unavailable(e.to_string())),
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if keep
                .iter()
                .any(|k| name.to_string_lossy().eq_ignore_ascii_case(k))
            {
                continue;
            }
            remove_entry(&entry.path(), &mut report);
        }
        Ok(report)
    }
}

/// Marker (inside the data folder) that asks the next start to finish deleting the WebView2 profile.
pub const WEBVIEW_PENDING_MARKER: &str = "pending-webview-cleanup";

/// Application identifier from `tauri.conf.json`, accepted only as a single plain folder name.
fn app_identifier() -> Option<&'static str> {
    static ID: OnceLock<Option<String>> = OnceLock::new();
    ID.get_or_init(|| {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).ok()?;
        let id = conf.get("identifier")?.as_str()?.to_owned();
        let plain = !id.is_empty()
            && id != "."
            && id != ".."
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_');
        plain.then_some(id)
    })
    .as_deref()
}

/// Removes `path` and everything under it without following links; `true` when nothing is left.
fn remove_tree(path: &Path) -> bool {
    if fs::symlink_metadata(path).is_err() {
        return true;
    }
    let mut report = DeleteReport::default();
    remove_entry(path, &mut report);
    report.failed.is_empty() && fs::symlink_metadata(path).is_err()
}

/// `%LOCALAPPDATA%` as an absolute path.
fn local_app_data() -> Result<PathBuf, DataDirError> {
    let value = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| DataDirError::Unavailable("LOCALAPPDATA is missing".to_owned()))?;
    let base = PathBuf::from(value);
    if base.is_absolute() {
        Ok(base)
    } else {
        Err(DataDirError::Unavailable(
            "LOCALAPPDATA is not an absolute path".to_owned(),
        ))
    }
}

/// Whether this process runs from the registered installation, decided once (REQ-079): the
/// answer is cached so the DLL search, the data folder and the rest of start-up agree.
#[must_use]
pub fn process_is_installed() -> bool {
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    *INSTALLED.get_or_init(|| std::env::current_exe().is_ok_and(|exe| shared::is_installed(&exe)))
}

/// A symlink, junction or any other reparse point.
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || meta.is_symlink()
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

fn remove_entry(path: &Path, report: &mut DeleteReport) {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => {
            report.failed.push(format!("{}: {e}", path.display()));
            return;
        }
    };
    if is_link(&meta) {
        // Remove the link itself; its target is never touched or entered. A directory link
        // needs `remove_dir`, a file link `remove_file`.
        let result = fs::remove_file(path).or_else(|_| fs::remove_dir(path));
        match result {
            Ok(()) => report.removed_files += 1,
            Err(e) => report.failed.push(format!("{}: {e}", path.display())),
        }
    } else if meta.is_dir() {
        match fs::read_dir(path) {
            Ok(entries) => {
                for child in entries.flatten() {
                    remove_entry(&child.path(), report);
                }
            }
            Err(e) => report.failed.push(format!("{}: {e}", path.display())),
        }
        match fs::remove_dir(path) {
            Ok(()) => report.removed_dirs += 1,
            Err(e) => report.failed.push(format!("{}: {e}", path.display())),
        }
    } else {
        match fs::remove_file(path) {
            Ok(()) => report.removed_files += 1,
            Err(e) => report.failed.push(format!("{}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_path_is_spacewise_under_local_app_data() {
        let dir = DataDir::installed(Path::new("C:\\Users\\usuario\\AppData\\Local"));
        assert_eq!(
            dir.root(),
            Path::new("C:\\Users\\usuario\\AppData\\Local\\Spacewise")
        );
        assert_eq!(dir.mode(), DataMode::Installed);
        assert_eq!(dir.settings_file(), dir.root().join("settings.json"));
        assert_eq!(dir.logs_dir(), dir.root().join("logs"));
    }

    #[test]
    fn at_root_lets_portable_mode_use_its_own_folder() {
        let dir = DataDir::at_root(PathBuf::from("E:\\app\\data"), DataMode::Portable);
        assert_eq!(dir.root(), Path::new("E:\\app\\data"));
        assert_eq!(dir.mode(), DataMode::Portable);
    }

    #[test]
    fn ensure_creates_the_folder_and_leaves_no_probe_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        dir.ensure().unwrap();
        assert!(dir.root().is_dir());
        assert_eq!(fs::read_dir(dir.root()).unwrap().count(), 0);
        dir.ensure().unwrap();
    }

    #[test]
    fn ensure_fails_when_the_path_is_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::at_root(tmp.path().join("data"), DataMode::Portable);
        fs::write(dir.root(), b"x").unwrap();
        assert!(dir.ensure().is_err());
    }

    // REQ-049: "Borrar datos locales" empties the folder.
    #[test]
    fn delete_local_data_removes_everything_and_keeps_the_root() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        fs::create_dir_all(dir.logs_dir()).unwrap();
        fs::write(dir.settings_file(), b"{}").unwrap();
        fs::write(dir.logs_dir().join("spacewise.log"), b"x").unwrap();
        let report = dir.delete_local_data(&[]).unwrap();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.removed_files, 2);
        assert_eq!(report.removed_dirs, 1);
        assert!(dir.root().is_dir());
        assert_eq!(fs::read_dir(dir.root()).unwrap().count(), 0);
    }

    // The sibling file of the language goes with the rest (REQ-006).
    #[test]
    fn delete_local_data_removes_the_language_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        fs::create_dir_all(dir.root()).unwrap();
        fs::write(dir.settings_file(), b"{}").unwrap();
        spacewise_cleaner::language::Language::save_sibling(
            &dir.settings_file(),
            spacewise_cleaner::language::Language::Pt,
        )
        .unwrap();
        let sibling = spacewise_cleaner::language::Language::sibling_path(&dir.settings_file());
        assert!(sibling.is_file());
        dir.delete_local_data(&[]).unwrap();
        assert!(!sibling.exists());
    }

    // REQ-079: portable mode with data in %LOCALAPPDATA% keeps `scheduled\`.
    #[test]
    fn delete_local_data_keeps_the_named_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        fs::create_dir_all(dir.scheduled_dir()).unwrap();
        fs::write(dir.scheduled_dir().join("tasks.json"), b"{}").unwrap();
        fs::write(dir.settings_file(), b"{}").unwrap();
        dir.delete_local_data(&["Scheduled"]).unwrap();
        assert!(dir.scheduled_dir().join("tasks.json").is_file());
        assert!(!dir.settings_file().exists());
    }

    // REQ-079: a portable build with its data in %LOCALAPPDATA% leaves `scheduled\` to the
    // installed build, with no help from the caller; an installed build does not keep it.
    #[test]
    fn a_portable_build_on_shared_data_keeps_scheduled_by_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(APP_FOLDER);
        let dir = DataDir::at_root(root, DataMode::Portable);
        assert!(dir.keeps_scheduled());
        fs::create_dir_all(dir.scheduled_dir()).unwrap();
        fs::write(dir.scheduled_dir().join("tasks.json"), b"{}").unwrap();
        fs::write(dir.settings_file(), b"{}").unwrap();
        dir.delete_local_data(&[]).unwrap();
        assert!(dir.scheduled_dir().join("tasks.json").is_file());
        assert!(!dir.settings_file().exists());
        let installed = DataDir::at_root(tmp.path().join(APP_FOLDER), DataMode::Installed);
        assert!(!installed.keeps_scheduled());
    }

    // REQ-079: the portable layout (`data\`) owns its folder, so nothing is kept, and WebView2
    // gets `data\EBWebView`; the installed layout keeps the default profile folder.
    #[test]
    fn the_portable_layout_deletes_everything_and_names_the_webview_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let mut dir = DataDir::at_root(tmp.path().join("data"), DataMode::Portable);
        assert_eq!(dir.webview_data_dir(), None);
        dir.layout = shared::DataDirMode::Portable;
        assert_eq!(
            dir.webview_data_dir(),
            Some(tmp.path().join("data").join("EBWebView"))
        );
        assert!(!dir.keeps_scheduled());
        fs::create_dir_all(dir.scheduled_dir()).unwrap();
        dir.delete_local_data(&[]).unwrap();
        assert!(!dir.scheduled_dir().exists());
    }

    #[test]
    fn delete_local_data_on_a_missing_root_is_a_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        assert_eq!(dir.delete_local_data(&[]).unwrap(), DeleteReport::default());
    }

    // REQ-049 / REQ-079: a junction inside the data folder is removed as a link; its target and
    // the target's contents survive.
    #[cfg(windows)]
    #[test]
    fn delete_local_data_does_not_follow_a_junction() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("fuera");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("importante.txt"), b"no borrar").unwrap();
        let dir = DataDir::installed(tmp.path());
        fs::create_dir_all(dir.root()).unwrap();
        let link = dir.root().join("enlace");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .unwrap();
        assert!(status.status.success(), "mklink /J falló");
        let report = dir.delete_local_data(&[]).unwrap();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(!link.exists());
        assert!(outside.join("importante.txt").is_file());
    }

    #[cfg(windows)]
    #[test]
    fn delete_local_data_refuses_a_root_that_is_a_junction() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("fuera");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("importante.txt"), b"no borrar").unwrap();
        let root = tmp.path().join("datos");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&root)
            .arg(&outside)
            .output()
            .unwrap();
        assert!(status.status.success());
        let dir = DataDir::at_root(root, DataMode::Portable);
        assert!(dir.delete_local_data(&[]).is_err());
        assert!(dir.ensure().is_err());
        assert!(outside.join("importante.txt").is_file());
    }

    #[test]
    fn installed_webview_profile_is_the_identifier_next_to_the_data_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let id = conf["identifier"].as_str().unwrap();
        assert_eq!(dir.webview_profile_dir(), Some(tmp.path().join(id)));
        let mut portable = DataDir::at_root(tmp.path().join("data"), DataMode::Portable);
        portable.layout = shared::DataDirMode::Portable;
        assert_eq!(portable.webview_profile_dir(), None);
    }

    #[test]
    fn deleting_the_webview_profile_removes_it_and_leaves_no_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        dir.ensure().unwrap();
        let profile = dir.webview_profile_dir().unwrap();
        fs::create_dir_all(profile.join("EBWebView").join("Default")).unwrap();
        fs::write(profile.join("EBWebView").join("Default").join("c"), b"x").unwrap();
        let other = tmp.path().join("other");
        fs::create_dir_all(&other).unwrap();
        dir.delete_webview_profile();
        assert!(!profile.exists());
        assert!(other.exists());
        assert!(!dir.root().join(WEBVIEW_PENDING_MARKER).exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_webview_file_leaves_a_marker_and_the_next_start_finishes() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        dir.ensure().unwrap();
        let profile = dir.webview_profile_dir().unwrap();
        fs::create_dir_all(&profile).unwrap();
        let locked = profile.join("locked");
        fs::write(&locked, b"x").unwrap();
        // share_mode(0): no sharing, so deleting the file fails like a file held by WebView2.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .unwrap();
        dir.delete_webview_profile();
        assert!(locked.exists());
        assert!(dir.root().join(WEBVIEW_PENDING_MARKER).exists());
        dir.finish_pending_webview_cleanup();
        assert!(
            dir.root().join(WEBVIEW_PENDING_MARKER).exists(),
            "still locked"
        );
        drop(held);
        dir.finish_pending_webview_cleanup();
        assert!(!profile.exists());
        assert!(!dir.root().join(WEBVIEW_PENDING_MARKER).exists());
    }

    #[test]
    fn a_marker_without_a_profile_is_just_cleared() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = DataDir::installed(tmp.path());
        dir.ensure().unwrap();
        fs::write(dir.root().join(WEBVIEW_PENDING_MARKER), b"").unwrap();
        dir.finish_pending_webview_cleanup();
        assert!(!dir.root().join(WEBVIEW_PENDING_MARKER).exists());
    }
}
