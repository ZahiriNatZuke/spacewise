//! Where the local data lives, shared by the app and the CLI (REQ-049, REQ-060, REQ-079, T42).
//!
//! * No `portable` file next to the `.exe`: `%LOCALAPPDATA%\Spacewise\`.
//! * A regular `portable` file (not a folder, not a reparse point): `data\` next to the `.exe`,
//!   with its own protected DACL as best effort (only a warning when it cannot be protected:
//!   other writers, FAT32 or exFAT); it runs from any folder and volume. If `data\` is a
//!   reparse point, a file or not writable the answer is [`DataDirError::Unavailable`], never a
//!   silent fallback to `%LOCALAPPDATA%`.
//!
//! Installed or portable (for scheduling, updates and `cli-running`) is a separate question,
//! answered by [`is_installed`] and failing to the safe side: anything that is not an exact match
//! with the `InstallLocation` of the per-user uninstall key is portable.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::ffi::data_dir as sys;
use crate::ffi::mutex::current_user_sid;

/// Name of the folder under `%LOCALAPPDATA%`.
pub const APP_FOLDER: &str = "Spacewise";
/// Marker file that turns on the portable data layout.
pub const PORTABLE_MARKER: &str = "portable";
/// Data folder next to the `.exe` in the portable layout.
pub const PORTABLE_DATA: &str = "data";
/// SID of the SYSTEM account.
const SYSTEM_SID: &str = "S-1-5-18";
/// SID of the local Administrators group.
const ADMINISTRATORS_SID: &str = "S-1-5-32-544";

/// Which data layout is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataDirMode {
    /// `%LOCALAPPDATA%\Spacewise\`.
    Installed,
    /// `data\` next to the executable.
    Portable,
}

/// Why the data folder cannot be used (REQ-079).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DataDirError {
    #[error("DataDirUnavailable: {reason}")]
    Unavailable { reason: String },
}

fn unavailable(reason: impl Into<String>) -> DataDirError {
    DataDirError::Unavailable {
        reason: reason.into(),
    }
}

/// The decided data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDataDir {
    pub mode: DataDirMode,
    pub root: PathBuf,
}

/// Decides the data folder from the folder of the `.exe` and an explicit `%LOCALAPPDATA%`.
/// In portable layout `data\` is created if missing and given its protected DACL on every call.
///
/// # Errors
/// [`DataDirError::Unavailable`] when the portable `data\` cannot be trusted or used.
pub fn resolve(exe_dir: &Path, local_app_data: &Path) -> Result<ResolvedDataDir, DataDirError> {
    if has_portable_marker(exe_dir) {
        let root = exe_dir.join(PORTABLE_DATA);
        prepare_portable(exe_dir, &root)?;
        Ok(ResolvedDataDir {
            mode: DataDirMode::Portable,
            root,
        })
    } else {
        Ok(ResolvedDataDir {
            mode: DataDirMode::Installed,
            root: local_app_data.join(APP_FOLDER),
        })
    }
}

/// Whether `portable` next to the `.exe` is a regular file (no folder, no reparse point).
#[must_use]
pub fn has_portable_marker(exe_dir: &Path) -> bool {
    fs::symlink_metadata(exe_dir.join(PORTABLE_MARKER))
        .is_ok_and(|m| m.is_file() && !is_reparse(&m))
}

fn is_reparse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0 || meta.is_symlink()
}

fn prepare_portable(exe_dir: &Path, data: &Path) -> Result<(), DataDirError> {
    // The portable runs from any folder and any volume (decision of 2026-12-03): nothing about
    // who can write in the program folder, or whether the volume keeps ACLs, stops it. Only
    // what would do real damage does: `data` as a reparse point, as a file, or not writable.
    // Protecting `data\` is best effort and only logged when it is not possible.
    let me = match current_user_sid() {
        Ok(me) => Some(me),
        Err(e) => {
            tracing::warn!(error = %e, "portable: no se pudo leer el usuario actual, data sin proteger");
            None
        }
    };
    let protectable = me.is_some()
        && match sys::volume_has_persistent_acls(exe_dir) {
            Ok(true) => true,
            Ok(false) => {
                tracing::warn!(
                    "portable: el volumen no guarda permisos (FAT32 o exFAT), data sin proteger"
                );
                false
            }
            Err(e) => {
                tracing::warn!(error = %e, "portable: no se pudo leer el volumen, data sin proteger");
                false
            }
        };
    let me = me.filter(|_| protectable);
    match fs::symlink_metadata(data) {
        Ok(meta) => {
            if is_reparse(&meta) {
                return Err(unavailable("data is a reparse point"));
            }
            if !meta.is_dir() {
                return Err(unavailable("data is not a folder"));
            }
            write_probe(data)?;
            if let Some(me) = &me {
                if let Err(e) = check_exposure(data, me) {
                    tracing::warn!(error = %e, "portable: data no estaba cerrada, se intenta protegerla");
                }
                if let Err(e) = sys::protect_dir(data, me) {
                    tracing::warn!(error = %e, "portable: no se pudo proteger data");
                } else if let Err(e) = check_exposure(data, me) {
                    tracing::warn!(error = %e, "portable: data sigue abierta a otros usuarios");
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let protected = me.as_ref().is_some_and(|me| {
                // Born with its protected DACL: no window with an inherited, open one.
                sys::create_protected_dir(data, me)
                    .map_err(
                        |e| tracing::warn!(error = %e, "portable: data could not be created protegida"),
                    )
                    .is_ok()
            });
            if !protected {
                fs::create_dir(data)
                    .map_err(|e| unavailable(format!("no se pudo crear data: {e}")))?;
            }
            if let Some(Err(e)) = me.as_ref().map(|me| check_exposure(data, me)) {
                tracing::warn!(error = %e, "portable: data queda abierta a otros usuarios");
            }
        }
        Err(e) => return Err(unavailable(format!("data could not be read: {e}"))),
    }
    write_probe(data)
}

/// Owner must be the current user and nobody but the user and SYSTEM may write.
fn check_exposure(data: &Path, me: &str) -> Result<(), DataDirError> {
    let found = crate::ffi::acl::exposure(data)
        .map_err(|e| unavailable(format!("the DACL of data could not be read: {e}")))?;
    judge_exposure(&found.owner, &found.writers, me)
}

/// The owner is the user, SYSTEM or Administrators: with an elevated token Windows makes the
/// Administrators group the default owner of what the user creates. The same trust as
/// the trust applied to the owner of `data`.
fn owner_is_trusted(owner: &str, me: &str) -> bool {
    owner == me || owner == SYSTEM_SID || owner == ADMINISTRATORS_SID
}

/// The decision of [`check_exposure`], on plain values.
fn judge_exposure(owner: &str, writers: &[String], me: &str) -> Result<(), DataDirError> {
    if !owner_is_trusted(owner, me) {
        return Err(unavailable("data belongs to another user"));
    }
    if let Some(other) = writers
        .iter()
        .find(|s| s.as_str() != me && *s != SYSTEM_SID)
    {
        return Err(unavailable(format!(
            "data grants write access to another SID ({other})"
        )));
    }
    Ok(())
}

/// Proves the folder accepts a new file, written under a name that is not predictable.
fn write_probe(data: &Path) -> Result<(), DataDirError> {
    let name = format!(
        ".write-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let probe = data.join(name);
    let result = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|mut f| f.write_all(b"x"));
    let _ = fs::remove_file(&probe);
    result.map_err(|e| unavailable(format!("data is not writable: {e}")))
}

/// Whether the `.exe` runs from the folder the installer registered. Reads
/// `InstallLocation` of the uninstall key of `HKCU` (read only) and fails to the safe side.
#[must_use]
pub fn is_installed(exe_path: &Path) -> bool {
    is_installed_with(exe_path, install_location().as_deref())
}

/// Name of the variable that stands in for `InstallLocation` in debug builds, so the integration
/// tests can run a test binary as "installed" without writing to the registry.
#[cfg(debug_assertions)]
pub const TEST_INSTALL_LOCATION_VAR: &str = "SPACEWISE_TEST_INSTALL_LOCATION";

#[cfg(debug_assertions)]
fn install_location() -> Option<String> {
    std::env::var(TEST_INSTALL_LOCATION_VAR)
        .ok()
        .or_else(|| sys::read_install_location(sys::UNINSTALL_KEY))
}

/// Release builds read the registry only: no environment variable can make a copy "installed".
#[cfg(not(debug_assertions))]
fn install_location() -> Option<String> {
    sys::read_install_location(sys::UNINSTALL_KEY)
}

/// [`is_installed`] with the registry value given (`None`: key or value missing or unreadable).
/// Quotes and a trailing slash are removed; both folders are resolved with
/// `GetFinalPathNameByHandleW` and compared for exact equality, ignoring case.
#[must_use]
pub fn is_installed_with(exe_path: &Path, install_location: Option<&str>) -> bool {
    let Some(raw) = install_location else {
        return false;
    };
    let cleaned = raw.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    if cleaned.is_empty() {
        return false;
    }
    let Some(exe_dir) = exe_path.parent() else {
        return false;
    };
    let (Ok(a), Ok(b)) = (
        sys::final_dir_path(exe_dir),
        sys::final_dir_path(Path::new(cleaned)),
    ) else {
        return false;
    };
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    norm(&a) == norm(&b)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn me() -> String {
        current_user_sid().unwrap()
    }

    /// Replaces the DACL of `path` (protected) with the one in `sddl`.
    fn set_dacl(path: &Path, sddl: &str) {
        sys::set_dacl_for_test(path, sddl).unwrap();
    }

    fn exe_dir_with_marker() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(PORTABLE_MARKER), b"").unwrap();
        // A closed program folder (user and SYSTEM), whatever the ACL of the temp folder is.
        set_dacl(
            dir.path(),
            &format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", me()),
        );
        dir
    }

    fn unavailable_reason(r: Result<ResolvedDataDir, DataDirError>) -> String {
        match r {
            Err(DataDirError::Unavailable { reason }) => reason,
            Ok(ok) => panic!("expected DataDirUnavailable, got {ok:?}"),
        }
    }

    #[test]
    fn without_marker_data_goes_to_local_app_data() {
        let exe = tempfile::tempdir().unwrap();
        let local = Path::new(r"C:\Users\user\AppData\Local");
        let got = resolve(exe.path(), local).unwrap();
        assert_eq!(got.mode, DataDirMode::Installed);
        assert_eq!(got.root, local.join("Spacewise"));
        assert!(!exe.path().join("data").exists());
    }

    #[test]
    fn a_marker_that_is_a_folder_means_installed_layout() {
        let exe = tempfile::tempdir().unwrap();
        fs::create_dir(exe.path().join(PORTABLE_MARKER)).unwrap();
        let got = resolve(exe.path(), Path::new(r"C:\Users\user\AppData\Local")).unwrap();
        assert_eq!(got.mode, DataDirMode::Installed);
    }

    #[test]
    fn a_marker_that_is_a_junction_means_installed_layout() {
        let exe = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        mklink_junction(&exe.path().join(PORTABLE_MARKER), other.path());
        assert!(!has_portable_marker(exe.path()));
    }

    fn mklink_junction(link: &Path, target: &Path) {
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J failed");
    }

    #[test]
    fn a_marker_file_creates_data_next_to_the_exe_and_is_idempotent() {
        let exe = exe_dir_with_marker();
        let local = Path::new(r"C:\Users\user\AppData\Local");
        let got = resolve(exe.path(), local).unwrap();
        assert_eq!(got.mode, DataDirMode::Portable);
        assert_eq!(got.root, exe.path().join("data"));
        assert!(got.root.is_dir());
        // Every start re-applies and re-checks it.
        assert_eq!(resolve(exe.path(), local).unwrap(), got);
        assert_eq!(fs::read_dir(&got.root).unwrap().count(), 0, "no probe left");
    }

    // Decision of 2026-12-03: who can write in the program folder does not stop the portable;
    // `data\` is still born protected, so it is closed whatever the folder allows.
    #[test]
    fn a_program_folder_open_to_everyone_still_starts_with_data_protected() {
        let exe = exe_dir_with_marker();
        set_dacl(
            exe.path(),
            &format!("D:(A;OICI;FA;;;{})(A;OICI;0x1301bf;;;WD)", me()),
        );
        let got = resolve(exe.path(), Path::new(r"C:\x")).unwrap();
        assert_eq!(got.mode, DataDirMode::Portable);
        let found = crate::ffi::acl::exposure(&got.root).unwrap();
        assert!(
            found.writers.iter().all(|s| *s == me() || s == SYSTEM_SID),
            "{found:?}"
        );
    }

    #[test]
    fn a_program_folder_where_others_can_delete_children_still_starts() {
        let exe = exe_dir_with_marker();
        set_dacl(
            exe.path(),
            &format!("D:(A;OICI;FA;;;{})(A;OICI;0x40;;;BU)", me()),
        );
        assert!(resolve(exe.path(), Path::new(r"C:\x")).is_ok());
    }

    // The ACL test of REQ-079: in a closed program folder (user and SYSTEM) `data\` is born
    // protected and what is created inside inherits only the protected entries.
    #[test]
    fn data_created_under_a_closed_folder_is_protected_from_the_start() {
        let exe = exe_dir_with_marker();
        set_dacl(
            exe.path(),
            &format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", me()),
        );
        let got = resolve(exe.path(), Path::new(r"C:\x")).unwrap();
        let found = crate::ffi::acl::exposure(&got.root).unwrap();
        assert_eq!(found.owner, me());
        assert!(
            found.writers.iter().all(|s| *s == me() || s == SYSTEM_SID),
            "{found:?}"
        );
        let child = got.root.join("settings.json");
        fs::write(&child, b"{}").unwrap();
        let child_found = crate::ffi::acl::exposure(&child).unwrap();
        assert!(
            child_found
                .writers
                .iter()
                .all(|s| *s == me() || s == SYSTEM_SID),
            "{child_found:?}"
        );
    }

    #[test]
    fn create_protected_dir_is_closed_even_when_the_parent_is_open() {
        let parent = tempfile::tempdir().unwrap();
        set_dacl(
            parent.path(),
            &format!("D:(A;OICI;FA;;;{})(A;OICI;0x1301bf;;;WD)", me()),
        );
        let dir = parent.path().join("data");
        sys::create_protected_dir(&dir, &me()).unwrap();
        let found = crate::ffi::acl::exposure(&dir).unwrap();
        assert!(!found.writers.iter().any(|s| s == "S-1-1-0"), "{found:?}");
        assert!(sys::create_protected_dir(&dir, &me()).is_err(), "exists");
    }

    #[test]
    fn data_that_is_a_junction_is_unavailable_and_its_target_untouched() {
        let exe = exe_dir_with_marker();
        let target = tempfile::tempdir().unwrap();
        fs::write(target.path().join("importante.txt"), b"x").unwrap();
        mklink_junction(&exe.path().join("data"), target.path());
        let reason = unavailable_reason(resolve(exe.path(), Path::new(r"C:\x")));
        assert!(reason.contains("reparse point"), "{reason}");
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 1);
    }

    #[test]
    fn data_that_is_a_file_is_unavailable() {
        let exe = exe_dir_with_marker();
        fs::write(exe.path().join("data"), b"x").unwrap();
        let reason = unavailable_reason(resolve(exe.path(), Path::new(r"C:\x")));
        assert!(reason.contains("is not a folder"), "{reason}");
    }

    #[test]
    fn existing_data_with_a_deny_write_ace_is_unavailable() {
        let exe = exe_dir_with_marker();
        let data = exe.path().join("data");
        fs::create_dir(&data).unwrap();
        // Deny add-file and add-subdirectory to the current user (deny comes first).
        set_dacl(
            &data,
            &format!(
                "D:P(D;OICI;0x6;;;{0})(A;OICI;FA;;;{0})(A;OICI;FA;;;SY)",
                me()
            ),
        );
        let reason = unavailable_reason(resolve(exe.path(), Path::new(r"C:\x")));
        assert!(reason.contains("not writable"), "{reason}");
        // Nothing was written or fixed behind the user's back.
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
    }

    #[test]
    fn existing_data_that_lets_another_sid_write_starts_and_is_closed() {
        let exe = exe_dir_with_marker();
        let data = exe.path().join("data");
        fs::create_dir(&data).unwrap();
        set_dacl(
            &data,
            &format!(
                "D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)(A;OICI;0x1301bf;;;BU)",
                me()
            ),
        );
        resolve(exe.path(), Path::new(r"C:\x")).unwrap();
        let found = crate::ffi::acl::exposure(&data).unwrap();
        assert!(
            found.writers.iter().all(|s| *s == me() || s == SYSTEM_SID),
            "{found:?}"
        );
    }

    #[test]
    fn the_owner_judge_accepts_user_system_and_administrators_only() {
        let me = "S-1-5-21-1-2-3-1000";
        for ok in [me, "S-1-5-18", "S-1-5-32-544"] {
            assert!(judge_exposure(ok, &[], me).is_ok(), "{ok}");
        }
        for bad in ["S-1-5-21-1-2-3-1001", "S-1-5-32-545", "S-1-1-0"] {
            assert!(judge_exposure(bad, &[], me).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_foreign_owner_is_refused() {
        let result = judge_exposure("S-1-5-21-1-2-3-1001", &[], "S-1-5-21-1-2-3-1000");
        assert!(matches!(result, Err(DataDirError::Unavailable { .. })));
        assert!(
            judge_exposure(
                "S-1-5-21-1-2-3-1000",
                &["S-1-5-18".to_owned()],
                "S-1-5-21-1-2-3-1000"
            )
            .is_ok()
        );
    }

    #[test]
    fn the_volume_of_a_temp_folder_keeps_acls() {
        let dir = tempfile::tempdir().unwrap();
        assert!(sys::volume_has_persistent_acls(dir.path()).unwrap());
    }

    // --- is_installed ---

    fn fake_install() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Spacewise.exe");
        fs::write(&exe, b"").unwrap();
        (dir, exe)
    }

    #[test]
    fn the_same_folder_with_another_case_is_installed() {
        let (dir, exe) = fake_install();
        let upper = dir.path().to_string_lossy().to_uppercase();
        assert!(is_installed_with(&exe, Some(&upper)));
        let lower = dir.path().to_string_lossy().to_lowercase();
        assert!(is_installed_with(&exe, Some(&lower)));
    }

    #[test]
    fn quotes_and_a_trailing_slash_are_removed_before_comparing() {
        let (dir, exe) = fake_install();
        let text = dir.path().to_string_lossy().into_owned();
        assert!(is_installed_with(&exe, Some(&format!("\"{text}\""))));
        assert!(is_installed_with(&exe, Some(&format!("{text}\\"))));
        assert!(is_installed_with(&exe, Some(&format!("\"{text}\\\""))));
    }

    #[test]
    fn a_different_folder_is_portable() {
        let (dir, exe) = fake_install();
        let sibling = dir.path().join("Spacewise-portable");
        fs::create_dir(&sibling).unwrap();
        assert!(!is_installed_with(&exe, Some(&sibling.to_string_lossy())));
        // A name that only shares the prefix with the exe folder.
        let prefix = format!("{}-portable", dir.path().to_string_lossy());
        assert!(!is_installed_with(&exe, Some(&prefix)));
    }

    #[test]
    fn a_missing_or_empty_key_is_portable() {
        let (_dir, exe) = fake_install();
        assert!(!is_installed_with(&exe, None));
        assert!(!is_installed_with(&exe, Some("")));
        assert!(!is_installed_with(&exe, Some("\"\"")));
        assert!(!is_installed_with(&exe, Some(r"C:\no\existe\nunca")));
    }

    #[test]
    fn an_exe_in_a_junction_to_the_install_folder_is_installed() {
        let (dir, _exe) = fake_install();
        let holder = tempfile::tempdir().unwrap();
        let link = holder.path().join("atajo");
        mklink_junction(&link, dir.path());
        assert!(is_installed_with(
            &link.join("Spacewise.exe"),
            Some(&dir.path().to_string_lossy())
        ));
    }
}
