//! The `TaskScheduler` trait and the logic built on it (REQ-067, REQ-070, REQ-072).
//!
//! Every user has their own subfolder `\Spacewise\<SID>\`, created with a DACL that grants access
//! only to that user, SYSTEM and Administrators (T23 B3). `\Spacewise\` itself is shared by every
//! account of the machine and holds no tasks.

use crate::definition::{TaskDefinition, validate_cli_path};
use crate::error::Result;
use std::collections::BTreeSet;
use std::path::Path;

/// Name of the shared Task Scheduler folder that holds the per-user Spacewise folders.
pub const SPACEWISE_FOLDER: &str = "Spacewise";

/// One task found in the user's Spacewise folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEntry {
    /// Task name in the folder.
    pub id: String,
    /// Its definition, or the reason it could not be read.
    pub definition: std::result::Result<TaskDefinition, String>,
}

/// Outcome of [`TaskScheduler::remove_all`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoveReport {
    /// Tasks deleted.
    pub deleted: usize,
    /// Tasks (or the user's folder, under its own path) that could not be deleted, with the
    /// reason. The rest were still deleted.
    pub failed: Vec<(String, String)>,
    /// Not errors: e.g. the shared `\Spacewise\` folder stays because other users have tasks.
    pub warnings: Vec<String>,
}

/// Registers, reads and deletes Spacewise tasks. Every implementation works only inside the
/// current user's Spacewise folder and never touches other tasks.
pub trait TaskScheduler {
    /// Creates the task, or replaces the one with the same id.
    fn upsert(&self, definition: &TaskDefinition) -> Result<()>;
    /// Reads one task. `Ok(None)` when it does not exist.
    fn get(&self, id: &str) -> Result<Option<TaskDefinition>>;
    /// Lists the tasks of the user's Spacewise folder.
    fn list(&self) -> Result<Vec<TaskEntry>>;
    /// Deletes one task. Returns whether it existed.
    fn delete(&self, id: &str) -> Result<bool>;
    /// Deletes every task of the user's Spacewise folder, then that folder, then the shared
    /// `\Spacewise\` folder when it is left empty. A task that cannot be deleted goes to
    /// [`RemoveReport::failed`] and the others are still deleted. A missing folder is not an
    /// error (0 deleted).
    ///
    /// # Errors
    /// Only when the folder itself cannot be opened or listed (or is not trusted).
    fn remove_all(&self) -> Result<RemoveReport>;
    /// Next time the task runs, as local time `YYYY-MM-DDTHH:MM:SS` (no offset), from the Task
    /// Scheduler's `NextRunTime`. `Ok(None)` when the task does not exist or has no next run.
    ///
    /// # Errors
    /// The Task Scheduler could not be read.
    fn next_run(&self, _id: &str) -> Result<Option<String>> {
        Ok(None)
    }
}

/// Local `YYYY-MM-DDTHH:MM:SS` of an OLE automation date (days since 1899-12-30, as the Task
/// Scheduler returns `NextRunTime`). `None` for the zero date it uses for "never", and for
/// anything that is not a plausible date.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn ole_date_to_local_iso(date: f64) -> Option<String> {
    if !date.is_finite() || !(1.0..2_958_465.0).contains(&date) {
        return None;
    }
    let whole = date.floor();
    let mut seconds = ((date - whole) * 86_400.0).round() as i64;
    let mut days = whole as i64;
    if seconds >= 86_400 {
        days += 1;
        seconds -= 86_400;
    }
    // Days since 1970-01-01 (1899-12-30 is day -25569), then the civil date (Hinnant).
    let z = days - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        seconds / 3_600,
        seconds % 3_600 / 60,
        seconds % 60
    ))
}

/// Outcome of [`correct_cli_paths`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathCorrection {
    /// Ids whose action pointed elsewhere and were rewritten to the installed CLI.
    pub corrected: Vec<String>,
    /// Ids whose action already pointed at the installed CLI.
    pub unchanged: Vec<String>,
    /// Ids that point at another CLI and are not tasks of this copy (left untouched).
    pub foreign: Vec<String>,
    /// Ids that could not be read (left untouched), with the reason.
    pub unreadable: Vec<(String, String)>,
    /// Ids whose rewrite failed (left as they were), with the reason. The others still ran.
    pub failed: Vec<(String, String)>,
}

/// Revalidates the CLI path of every Spacewise task of the user and rewrites those that differ
/// from `installed_cli` (REQ-070). Only tasks inside the user's Spacewise folder are considered, and
/// only the ones in `owned` (the ids of this copy's `tasks.json`) are rewritten: the folder also
/// holds the tasks of a portable copy of the same user (REQ-018 of the 0.8.1 review).
/// A rewritten task is rebuilt from its id and schedule with [`TaskDefinition::new`], so every
/// other field returns to the fixed definition (T23 B6). One failure does not stop the others
/// (T23 B4).
///
/// # Errors
/// `installed_cli` is not a valid CLI path, or the folder cannot be listed.
pub fn correct_cli_paths(
    scheduler: &dyn TaskScheduler,
    installed_cli: &Path,
    owned: &BTreeSet<String>,
) -> Result<PathCorrection> {
    validate_cli_path(installed_cli)?;
    let mut report = PathCorrection::default();
    for entry in scheduler.list()? {
        match entry.definition {
            Ok(def) if paths_equal(&def.command, installed_cli) => report.unchanged.push(entry.id),
            Ok(_) if !owned.contains(&entry.id) => report.foreign.push(entry.id),
            Ok(def) => {
                let rewrite = TaskDefinition::new(&def.id, installed_cli, def.schedule)
                    .and_then(|fresh| scheduler.upsert(&fresh));
                match rewrite {
                    Ok(()) => report.corrected.push(entry.id),
                    Err(error) => report.failed.push((entry.id, error.to_string())),
                }
            }
            Err(reason) => report.unreadable.push((entry.id, reason)),
        }
    }
    Ok(report)
}

/// Whether two paths name the same file for the Task Scheduler: case, slash style and the `\\?\`
/// prefix of a final path do not count.
#[must_use]
pub fn paths_equal(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let text = p.to_string_lossy().replace('/', "\\").to_lowercase();
        text.strip_prefix(r"\\?\")
            .map(str::to_owned)
            .unwrap_or(text)
    };
    norm(a) == norm(b)
}

/// What the installed app and `spacewise-cli tasks remove-all` do: deletes the tasks of this copy,
/// the ones that run `own_cli` or whose id is in `owned` (the ids of its `tasks.json`), and, when
/// nothing is left, the user's folder (and the shared one when it is empty). The tasks of another
/// copy of the same user stay and are a warning (REQ-018 of the 0.8.1 review).
///
/// # Errors
/// The folder cannot be opened or listed (or is not trusted).
pub fn remove_own(
    scheduler: &dyn TaskScheduler,
    own_cli: Option<&Path>,
    owned: &BTreeSet<String>,
) -> Result<RemoveReport> {
    let mut report = RemoveReport::default();
    let mut others = 0_usize;
    for entry in scheduler.list()? {
        let runs_own_cli = match (&entry.definition, own_cli) {
            (Ok(def), Some(cli)) => paths_equal(&def.command, cli),
            _ => false,
        };
        if !runs_own_cli && !owned.contains(&entry.id) {
            others += 1;
            continue;
        }
        match scheduler.delete(&entry.id) {
            Ok(true) => report.deleted += 1,
            Ok(false) => {}
            Err(error) => report.failed.push((entry.id, error.to_string())),
        }
    }
    if others > 0 {
        report
            .warnings
            .push(format!("{others} task(s) of another copy were left"));
    }
    // Only an empty folder goes: a task that could not be deleted, or of another copy, keeps it.
    if others == 0 && report.failed.is_empty() {
        let folders = scheduler.remove_all()?;
        report.deleted += folders.deleted;
        report.failed.extend(folders.failed);
        report.warnings.extend(folders.warnings);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::ole_date_to_local_iso;

    #[test]
    fn ole_dates_become_local_iso_text() {
        assert_eq!(ole_date_to_local_iso(0.0), None);
        assert_eq!(ole_date_to_local_iso(f64::NAN), None);
        assert_eq!(
            ole_date_to_local_iso(25_569.0).as_deref(),
            Some("1970-01-01T00:00:00")
        );
        assert_eq!(
            ole_date_to_local_iso(46_359.0 + 8.0 / 24.0).as_deref(),
            Some("2026-12-03T08:00:00")
        );
        assert_eq!(
            ole_date_to_local_iso(43_890.5).as_deref(),
            Some("2020-02-29T12:00:00")
        );
        // A fraction that rounds up to midnight moves to the next day.
        assert_eq!(
            ole_date_to_local_iso(43_890.999_999_9).as_deref(),
            Some("2020-03-01T00:00:00")
        );
    }
}
