//! The `TaskScheduler` trait and the logic built on it (REQ-067, REQ-070, REQ-072).

use crate::definition::{TaskDefinition, validate_cli_path};
use crate::error::Result;
use std::path::Path;

/// Name of the Task Scheduler folder that holds every Spacewise task.
pub const SPACEWISE_FOLDER: &str = "Spacewise";

/// One task found in the Spacewise folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEntry {
    /// Task name in the folder.
    pub id: String,
    /// Its definition, or the reason it could not be read.
    pub definition: std::result::Result<TaskDefinition, String>,
}

/// Registers, reads and deletes Spacewise tasks. Every implementation works only inside its own
/// Spacewise folder and never touches other tasks.
pub trait TaskScheduler {
    /// Creates the task, or replaces the one with the same id.
    fn upsert(&self, definition: &TaskDefinition) -> Result<()>;
    /// Reads one task. `Ok(None)` when it does not exist.
    fn get(&self, id: &str) -> Result<Option<TaskDefinition>>;
    /// Lists the tasks of the Spacewise folder.
    fn list(&self) -> Result<Vec<TaskEntry>>;
    /// Deletes one task. Returns whether it existed.
    fn delete(&self, id: &str) -> Result<bool>;
    /// Deletes every task of the Spacewise folder and then the folder. Returns how many tasks
    /// were deleted. A missing folder is not an error (returns 0).
    fn remove_all(&self) -> Result<usize>;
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
}

/// Revalidates the CLI path of every Spacewise task and rewrites those that differ from
/// `installed_cli` (REQ-070). Only tasks inside the scheduler's Spacewise folder are considered.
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
                scheduler.upsert(&def.with_command(installed_cli)?)?;
                report.corrected.push(entry.id);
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

/// What `spacewise-cli tasks remove-all` does: deletes only the Spacewise folder tasks and the
/// folder itself. Returns the number of deleted tasks.
pub fn remove_all(scheduler: &dyn TaskScheduler) -> Result<usize> {
    scheduler.remove_all()
}
