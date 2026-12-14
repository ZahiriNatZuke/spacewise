//! Operations log (REQ-034, REQ-060, T17): JSON Lines in `<data>\operations\`, one line per
//! item with time, rule, path, size, action and result. The path of each item is the original
//! one, so the user can restore it from the Windows Recycle Bin. `run_id` (0.4) tells which lines
//! are of the same cleanup; older lines do not have it.
//!
//! The file rotates at 10 MB and keeps at most 5 files (`operations.jsonl` and
//! `operations.1.jsonl` to `operations.4.jsonl`). Writing and rotating need the cleanup
//! mutex: [`OpLog::append`] takes the [`CleanupGuard`], so there is no way to write without it
//! (REQ-078).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::lock::CleanupGuard;

/// Maximum bytes of a log file (REQ-060).
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
/// Maximum number of log files, the current one included (REQ-060).
pub const MAX_FILES: usize = 5;

const BASE: &str = "operations";

/// What was done with the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpAction {
    /// Sent to the Recycle Bin.
    Recycle,
    /// Deleted for good (REQ-050).
    PermanentDelete,
    /// Ran an allow-listed tool.
    Command,
    /// Emptied the Recycle Bin (separate step, REQ-029).
    EmptyRecycleBin,
    /// Asked the sync engine to free up a cloud file; it stays in the cloud (REQ-088).
    Dehydrate,
    /// A note about the run itself (abandoned mutex, cancellation).
    Note,
}

impl OpAction {
    /// Stable text in the log.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Recycle => "recycle",
            Self::PermanentDelete => "permanent_delete",
            Self::Command => "command",
            Self::EmptyRecycleBin => "empty_recycle_bin",
            Self::Dehydrate => "dehydrate",
            Self::Note => "note",
        }
    }
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpRecord {
    /// Rule id (empty for a note about the run).
    pub rule_id: String,
    /// Original path of the item (for a command, the folder the rule shows).
    pub path: String,
    /// Bytes on disk the preview showed.
    pub size: u64,
    /// Action.
    pub action: OpAction,
    /// Stable result token.
    pub result: String,
    /// The run was a dry-run: nothing happened (REQ-027).
    pub dry_run: bool,
    /// Extra text: reason, command line, bin path.
    pub detail: Option<String>,
    /// SHA-256 of the tool that ran (REQ-076).
    pub sha256: Option<String>,
    /// The launch rested on a manual approval of that hash.
    pub approved_by_user: bool,
    /// The item was removed with expert mode on (REQ-091): the line carries `"mode":"expert"`.
    pub expert: bool,
}

impl OpRecord {
    /// A note about the run.
    #[must_use]
    pub fn note(result: &str, detail: Option<String>) -> Self {
        Self {
            rule_id: String::new(),
            path: String::new(),
            size: 0,
            action: OpAction::Note,
            result: result.to_owned(),
            dry_run: false,
            detail,
            sha256: None,
            approved_by_user: false,
            expert: false,
        }
    }

    fn to_line(&self, time: &str, run_id: &str) -> String {
        let mut v = json!({
            "time": time,
            "run_id": run_id,
            "rule": self.rule_id,
            "path": self.path,
            "size": self.size,
            "action": self.action.token(),
            "result": self.result,
            "dry_run": self.dry_run,
        });
        if let Some(map) = v.as_object_mut() {
            if let Some(d) = &self.detail {
                map.insert("detail".to_owned(), Value::String(d.clone()));
            }
            if self.expert {
                map.insert("mode".to_owned(), Value::String("expert".to_owned()));
            }
            if let Some(h) = &self.sha256 {
                map.insert("sha256".to_owned(), Value::String(h.clone()));
                map.insert(
                    "approved_by_user".to_owned(),
                    Value::Bool(self.approved_by_user),
                );
            }
        }
        v.to_string()
    }
}

/// The operations log of one data folder.
#[derive(Debug, Clone)]
pub struct OpLog {
    dir: PathBuf,
    max_file_bytes: u64,
    max_files: usize,
}

impl OpLog {
    /// A log in `dir` with the limits of REQ-060.
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            max_file_bytes: MAX_FILE_BYTES,
            max_files: MAX_FILES,
        }
    }

    /// A smaller rotation threshold, so tests do not write 10 MB.
    #[must_use]
    pub fn with_max_file_bytes(mut self, bytes: u64) -> Self {
        self.max_file_bytes = bytes.max(1);
        self
    }

    /// Folder of the log.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Path of file number `n` (0 is the current one).
    #[must_use]
    pub fn file_path(&self, n: usize) -> PathBuf {
        if n == 0 {
            self.dir.join(format!("{BASE}.jsonl"))
        } else {
            self.dir.join(format!("{BASE}.{n}.jsonl"))
        }
    }

    /// Appends one line, rotating first when it would pass the size limit. Needs the cleanup
    /// mutex (REQ-078).
    ///
    /// # Errors
    /// The folder, the rotation or the write failed.
    pub fn append(&self, guard: &CleanupGuard<'_>, record: &OpRecord) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let mut line = record.to_line(&utc_now(), guard.run_id());
        line.push('\n');
        let current = self.file_path(0);
        let len = fs::metadata(&current).map_or(0, |m| m.len());
        if len > 0 && len + line.len() as u64 > self.max_file_bytes {
            self.rotate()?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&current)?;
        file.write_all(line.as_bytes())
    }

    fn rotate(&self) -> io::Result<()> {
        let oldest = self.max_files.saturating_sub(1).max(1);
        let last = self.file_path(oldest);
        if last.exists() {
            fs::remove_file(&last)?;
        }
        for n in (0..oldest).rev() {
            let from = self.file_path(n);
            if from.exists() {
                fs::rename(&from, self.file_path(n + 1))?;
            }
        }
        Ok(())
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ` (UTC) for now.
#[must_use]
pub fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format_utc(secs)
}

/// `YYYY-MM-DDTHH:MM:SSZ` (UTC) of `secs` since 1970-01-01: the time of a log line (Howard Hinnant's algorithm).
#[must_use]
pub fn format_utc(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Local day (`YYYY-MM-DD`) of the time of a log line; `None` if it is not a valid one.
#[must_use]
pub fn local_day(time: &str) -> Option<String> {
    let shape = time
        .bytes()
        .map(|b| if b.is_ascii_digit() { b'0' } else { b });
    if !shape.eq(*b"0000-00-00T00:00:00Z") {
        return None;
    }
    let part = |from: usize, to: usize| time.get(from..to)?.parse::<u16>().ok();
    let (year, month, day) = local_date(
        (part(0, 4)?, part(5, 7)?, part(8, 10)?),
        (part(11, 13)?, part(14, 16)?, part(17, 19)?),
    )?;
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

#[cfg(windows)]
use crate::ffi::local_time::local_date;

/// Without the time zone of Windows the day is the UTC one.
#[cfg(not(windows))]
fn local_date(utc: (u16, u16, u16), _time: (u16, u16, u16)) -> Option<(u16, u16, u16)> {
    Some(utc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_format_matches_known_instants() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_utc(1_796_169_599), "2026-12-01T23:59:59Z");
    }

    #[test]
    fn local_day_takes_only_the_times_the_log_writes() {
        // Noon UTC is the same day from UTC-12 to UTC+11.
        let day = local_day("2026-12-01T12:00:00Z").expect("day");
        assert!(day == "2026-12-01" || day == "2026-12-02", "{day}");
        for bad in [
            "",
            "ayer",
            "2026-13-01T12:00:00Z",
            "2026-02-30T12:00:00Z",
            "2026-12-01",
            "2026-12-01T12:00:00+0",
            "2026-12-01T12:00:00Z ",
            "２026-12-01T12:00:00Z",
        ] {
            assert_eq!(local_day(bad), None, "{bad}");
        }
    }
}
