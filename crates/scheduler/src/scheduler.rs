//! The `TaskScheduler` trait and the logic built on it (REQ-067, REQ-070, REQ-072).
//!
//! Every user has their own subfolder `\Spacewise\<SID>\`, created with a DACL that grants access
//! only to that user, SYSTEM and Administrators (T23 B3). `\Spacewise\` itself is shared by every
//! account of the machine and holds no tasks.

use crate::definition::{TaskDefinition, validate_cli_path};
use crate::error::Result;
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
}

/// Outcome of [`correct_cli_paths`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathCorrection {
    /// Ids whose action pointed elsewhere and were rewritten to the installed CLI.
    pub corrected: Vec<String>,
    /// Ids whose action already pointed at the installed CLI.
    pub unchanged: Vec<String>,
    /// Ids that could not be read (left untouched), with the reason.
    pub unreadable: Vec<(String, String)>,
    /// Ids whose rewrite failed (left as they were), with the reason. The others still ran.
    pub failed: Vec<(String, String)>,
}

/// Revalidates the CLI path of every Spacewise task of the user and rewrites those that differ
/// from `installed_cli` (REQ-070). Only tasks inside the user's Spacewise folder are considered.
/// A rewritten task is rebuilt from its id and schedule with [`TaskDefinition::new`], so every
/// other field returns to the fixed definition (T23 B6). One failure does not stop the others
/// (T23 B4).
///
/// # Errors
/// `installed_cli` is not a valid CLI path, or the folder cannot be listed.
pub fn correct_cli_paths(
    scheduler: &dyn TaskScheduler,
    installed_cli: &Path,
) -> Result<PathCorrection> {
    validate_cli_path(installed_cli)?;
    let mut report = PathCorrection::default();
    for entry in scheduler.list()? {
        match entry.definition {
            Ok(def) if paths_equal(&def.command, installed_cli) => report.unchanged.push(entry.id),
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

fn paths_equal(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

/// What `spacewise-cli tasks remove-all` does: deletes only the user's Spacewise tasks and folder
/// (and the shared folder when it is left empty).
///
/// # Errors
/// See [`TaskScheduler::remove_all`].
pub fn remove_all(scheduler: &dyn TaskScheduler) -> Result<RemoveReport> {
    scheduler.remove_all()
}
