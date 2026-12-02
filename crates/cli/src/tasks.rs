//! `spacewise-cli tasks`: management of the scheduled tasks without the Tauri app (REQ-066, REQ-072).

use std::io::Write;

use clap::Subcommand;
use serde::Serialize;
use spacewise_scheduler::{TaskScheduler, remove_all};

#[derive(Debug, Subcommand)]
pub enum TasksCommand {
    /// Deletes every task of the user's `\Spacewise\<SID>\` folder and that folder, and
    /// `\Spacewise\` when no other user has tasks in it (used by the uninstaller).
    RemoveAll,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RemoveAllReport {
    pub removed: usize,
    /// Tasks that could not be deleted, with the reason (the others were deleted).
    pub failed: Vec<(String, String)>,
    /// Not errors (e.g. `\Spacewise\` stays because other users have tasks in it).
    pub warnings: Vec<String>,
}

/// Runs a `tasks` subcommand against `scheduler`, writing the JSON result to `out`.
pub fn run(
    command: &TasksCommand,
    scheduler: &dyn TaskScheduler,
    out: &mut dyn Write,
) -> Result<(), String> {
    match command {
        TasksCommand::RemoveAll => {
            let report = remove_all(scheduler).map_err(|e| e.to_string())?;
            let failed = report.failed.len();
            let json = serde_json::to_string_pretty(&RemoveAllReport {
                removed: report.deleted,
                failed: report.failed,
                warnings: report.warnings,
            })
            .map_err(|e| format!("cannot serialize report: {e}"))?;
            // A closed stdout (no console, no pipe) is not an error of the operation itself.
            let _ = writeln!(out, "{json}");
            if failed == 0 {
                Ok(())
            } else {
                Err(format!("{failed} task(s) could not be deleted"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::path::Path;

    use spacewise_scheduler::fake::{FakeScheduler, OWN_FOLDER};
    use spacewise_scheduler::{Schedule, TaskDefinition};

    use super::*;

    fn definition(id: &str) -> TaskDefinition {
        TaskDefinition::new(
            id,
            Path::new(r"C:\Program Files\Spacewise\spacewise-cli.exe"),
            Schedule::Daily { hour: 3, minute: 0 },
        )
        .unwrap()
    }

    /// REQ-066 / REQ-072: `tasks remove-all` deletes the Spacewise tasks and the folder, and
    /// nothing outside it.
    #[test]
    fn remove_all_deletes_only_the_spacewise_folder() {
        let fake = FakeScheduler::new();
        fake.plant(OWN_FOLDER, &definition("one"));
        fake.plant(OWN_FOLDER, &definition("two"));
        fake.plant(r"\Other", &definition("foreign"));

        let mut out = Vec::new();
        run(&TasksCommand::RemoveAll, &fake, &mut out).unwrap();

        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["removed"], 2);
        assert!(!fake.has_folder(OWN_FOLDER));
        assert_eq!(fake.names(r"\Other"), vec!["foreign".to_owned()]);
    }

    /// REQ-072: a missing folder is not an error (uninstall of a never-scheduled install).
    #[test]
    fn remove_all_without_folder_reports_zero() {
        let fake = FakeScheduler::new();
        let mut out = Vec::new();
        run(&TasksCommand::RemoveAll, &fake, &mut out).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["removed"], 0);
    }

    /// T23 B4: a task that cannot be deleted is reported, the others are deleted, and the
    /// command ends in error so the uninstaller can log it.
    #[test]
    fn remove_all_reports_a_failed_task_and_deletes_the_rest() {
        let fake = FakeScheduler::new();
        fake.plant(OWN_FOLDER, &definition("one"));
        fake.plant(OWN_FOLDER, &definition("two"));
        fake.fail_on("one");
        let mut out = Vec::new();
        assert!(run(&TasksCommand::RemoveAll, &fake, &mut out).is_err());
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["removed"], 1);
        assert_eq!(v["failed"][0][0], "one");
        assert_eq!(fake.names(OWN_FOLDER), vec!["one".to_owned()]);
    }
}
