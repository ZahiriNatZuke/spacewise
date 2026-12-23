//! What a rule with `keep_newer_than_hours` keeps: the entries that are too recent to clean.
//!
//! An entry is recent when the later of its creation and write dates falls in the last hours of
//! the rule or in the future; a folder also when anything inside is; and any of them when a date
//! cannot be read. The scanned tree has no dates, so they are read from the disk, and they are
//! read again when the cleanup runs.
//!
//! The listing of a folder answers first, because it is cheap. NTFS only updates it when a file is
//! closed, so before calling a folder old every file in it is asked for its own dates. Asking
//! opens no data and follows no link; a cloud file is not asked, because it stays anyway.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::model::Rule;

/// `FILETIME` ticks (100 ns since 1601) of the Unix epoch.
const UNIX_EPOCH_TICKS: u128 = 116_444_736_000_000_000;

/// Dates and kind of one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryDates {
    /// Creation date, in `FILETIME` ticks; 0 when the file system has none.
    pub created: u64,
    /// Last write date, in `FILETIME` ticks; 0 when the file system has none.
    pub written: u64,
    /// A real folder, whose content counts too. Links are never entered.
    pub is_folder: bool,
    /// Only in the cloud: never opened.
    pub is_cloud: bool,
}

/// Where the dates come from. Production uses [`SystemDates`].
pub trait DateSource: Sync {
    /// Dates of the entry at `path`, without following a link.
    ///
    /// # Errors
    /// They cannot be read.
    fn entry(&self, path: &Path) -> io::Result<EntryDates>;

    /// The entries of a folder.
    ///
    /// # Errors
    /// The folder, or any entry of it, cannot be read.
    fn children(&self, folder: &Path) -> io::Result<Vec<(PathBuf, EntryDates)>>;
}

/// How old an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// Nothing in it is recent.
    Old,
    /// It is recent, or it could not be told.
    Recent,
    /// It is not there any more.
    Gone,
}

/// The moment from which an entry is recent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeepRecent {
    since: u64,
}

impl KeepRecent {
    /// What `rule` keeps at `now`; `None` when it cleans by path alone.
    #[must_use]
    pub fn of(rule: &Rule, now: SystemTime) -> Option<Self> {
        let window = Duration::from_secs(u64::from(rule.keep_newer_than_hours?) * 3600);
        // A clock before 1970 tells nothing: everything is recent.
        let since = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| elapsed.checked_sub(window))
            .and_then(|at| u64::try_from(at.as_nanos() / 100 + UNIX_EPOCH_TICKS).ok())
            .unwrap_or(0);
        Some(Self { since })
    }

    /// Whether the entry behind the open handle `file` is recent by its own dates.
    #[cfg(windows)]
    #[must_use]
    pub fn keeps_open(self, file: &std::fs::File) -> bool {
        file.metadata()
            .map_or(true, |meta| self.keeps(&system::dates(&meta)))
    }

    fn keeps(self, dates: &EntryDates) -> bool {
        dates.created == 0 || dates.written == 0 || dates.created.max(dates.written) >= self.since
    }

    /// Age of the entry at `path`. The walk stops at the first recent thing it finds, or when
    /// `cancelled()` turns true (the answer is then [`Age::Recent`]).
    pub fn age(self, source: &dyn DateSource, path: &Path, cancelled: &dyn Fn() -> bool) -> Age {
        let dates = match source.entry(path) {
            Ok(dates) => dates,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Age::Gone,
            Err(_) => return Age::Recent,
        };
        if self.keeps(&dates) {
            return Age::Recent;
        }
        let mut pending = Vec::new();
        let mut files = Vec::new();
        if dates.is_folder {
            pending.push(path.to_path_buf());
        }
        while let Some(folder) = pending.pop() {
            if cancelled() {
                return Age::Recent;
            }
            let Ok(children) = source.children(&folder) else {
                return Age::Recent;
            };
            for (child, dates) in children {
                if self.keeps(&dates) {
                    return Age::Recent;
                }
                if dates.is_folder {
                    pending.push(child);
                } else if !dates.is_cloud {
                    files.push(child);
                }
            }
        }
        let still_written = |file: &PathBuf| {
            cancelled() || source.entry(file).map_or(true, |dates| self.keeps(&dates))
        };
        if files.iter().any(still_written) {
            return Age::Recent;
        }
        Age::Old
    }
}

/// Dates read from the file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemDates;

#[cfg(windows)]
mod system {
    use std::ffi::OsString;
    use std::fs::{self, Metadata};
    use std::io;
    use std::os::windows::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    use spacewise_scanner::cloud::is_cloud_only;
    use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT};

    use super::{DateSource, EntryDates, SystemDates};

    /// `\\?\` form, so a name Windows would alter (`x.`) is never read as its neighbour.
    fn verbatim(path: &Path) -> PathBuf {
        let text = path.as_os_str().to_string_lossy();
        if text.as_bytes().get(1) != Some(&b':') {
            return path.to_path_buf();
        }
        let mut out = OsString::from(r"\\?\");
        out.push(path.as_os_str());
        PathBuf::from(out)
    }

    pub(super) fn dates(meta: &Metadata) -> EntryDates {
        let attributes = meta.file_attributes();
        EntryDates {
            created: meta.creation_time(),
            written: meta.last_write_time(),
            is_folder: attributes & ATTR_DIRECTORY != 0 && attributes & ATTR_REPARSE_POINT == 0,
            is_cloud: is_cloud_only(attributes),
        }
    }

    impl DateSource for SystemDates {
        fn entry(&self, path: &Path) -> io::Result<EntryDates> {
            fs::symlink_metadata(verbatim(path)).map(|meta| dates(&meta))
        }

        fn children(&self, folder: &Path) -> io::Result<Vec<(PathBuf, EntryDates)>> {
            fs::read_dir(verbatim(folder))?
                .map(|entry| {
                    let entry = entry?;
                    Ok((entry.path(), dates(&entry.metadata()?)))
                })
                .collect()
        }
    }
}

#[cfg(not(windows))]
impl DateSource for SystemDates {
    fn entry(&self, _path: &Path) -> io::Result<EntryDates> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn children(&self, _folder: &Path) -> io::Result<Vec<(PathBuf, EntryDates)>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
