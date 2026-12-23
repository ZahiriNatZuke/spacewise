//! Deleting what the app keeps in its data folder ("Borrar datos locales"), shared by the app and
//! by `spacewise-cli data clear` (REQ-030). A reparse point is never followed: a link inside the
//! folder is removed as a link, and a data folder that is itself a link is refused.

use std::fs;
use std::path::Path;

/// What deleting the local data did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteReport {
    pub removed_files: u64,
    pub removed_dirs: u64,
    /// Entries that could not be removed (for example the log that is open), with the reason.
    pub failed: Vec<String>,
}

/// Why nothing was deleted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LocalDataError {
    /// The data folder is a symlink, a junction or another reparse point: it is never entered.
    #[error("the data folder is a reparse point")]
    RootIsLink,
    /// The data folder could not be read.
    #[error("{0}")]
    Unreadable(String),
}

/// Removes everything inside `root` except the top-level names in `keep` (case-insensitive),
/// without following reparse points. The root itself stays. A missing root is not an error:
/// there is nothing to do.
///
/// # Errors
/// [`LocalDataError::RootIsLink`] when the root is a reparse point, and
/// [`LocalDataError::Unreadable`] when it cannot be listed. Nothing is deleted in either case.
pub fn delete_contents(root: &Path, keep: &[&str]) -> Result<DeleteReport, LocalDataError> {
    let mut report = DeleteReport::default();
    let meta = match fs::symlink_metadata(root) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(report),
        Err(e) => return Err(LocalDataError::Unreadable(e.to_string())),
    };
    if is_link(&meta) {
        return Err(LocalDataError::RootIsLink);
    }
    let entries = fs::read_dir(root).map_err(|e| LocalDataError::Unreadable(e.to_string()))?;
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

/// A symlink, junction or any other reparse point.
#[must_use]
pub fn is_link(meta: &fs::Metadata) -> bool {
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

/// Removes `path` and everything under it, counting into `report`. A link is removed as a link:
/// its target is never touched or entered.
pub fn remove_entry(path: &Path, report: &mut DeleteReport) {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => {
            report.failed.push(format!("{}: {e}", path.display()));
            return;
        }
    };
    if is_link(&meta) {
        // A directory link needs `remove_dir`, a file link `remove_file`.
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
