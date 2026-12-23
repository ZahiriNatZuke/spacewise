//! `spacewise-cli tasks`: management of the scheduled tasks without the Tauri app (REQ-066, REQ-072).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde::Serialize;
use spacewise_cleaner::env::CleanEnv;
use spacewise_cleaner::scheduled_store::ScheduledStore;
use spacewise_scheduler::{TaskScheduler, remove_own};

#[derive(Debug, Subcommand)]
pub enum TasksCommand {
    /// Deletes the tasks of this copy from the user's `\Spacewise\<SID>\` folder, that folder when
    /// nothing is left in it, and `\Spacewise\` when no other user has tasks in it (used by the
    /// uninstaller). The tasks of a portable copy stay.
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

/// How the tasks of this copy are told from the ones of another copy of the same user (REQ-018 of
/// the 0.8.1 review).
#[derive(Debug, Default)]
pub struct Owner {
    /// This executable, as the tasks name it.
    pub cli: Option<PathBuf>,
    /// Ids of `tasks.json`; none when it is missing or damaged.
    pub ids: BTreeSet<String>,
}

impl Owner {
    /// The owner whose data folder is `data_root` (`None` when there is none).
    #[must_use]
    pub fn new(cli: Option<PathBuf>, data_root: Option<&Path>) -> Self {
        let ids = data_root
            .map(|root| ScheduledStore::new(&CleanEnv::new(root)))
            .and_then(|store| store.load_tasks().ok())
            .unwrap_or_default()
            .into_iter()
            .map(|task| task.id)
            .collect();
        Self { cli, ids }
    }
}

/// Runs a `tasks` subcommand against `scheduler`, writing the JSON result to `out`.
pub fn run(
    command: &TasksCommand,
    scheduler: &dyn TaskScheduler,
    owner: &Owner,
    out: &mut dyn Write,
) -> Result<(), String> {
    match command {
        TasksCommand::RemoveAll => {
            let report = remove_own(scheduler, owner.cli.as_deref(), &owner.ids)
                .map_err(|e| e.to_string())?;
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

    use spacewise_cleaner::scheduled_store::ScheduledTask;
    use spacewise_scheduler::fake::{FakeScheduler, OWN_FOLDER};
    use spacewise_scheduler::{Schedule, TaskDefinition};

    use super::*;

    const CLI: &str = r"C:\Program Files\Spacewise\spacewise-cli.exe";

    fn definition(id: &str) -> TaskDefinition {
        at(id, CLI)
    }

    fn installed() -> Owner {
        Owner::new(Some(PathBuf::from(CLI)), None)
    }

    fn at(id: &str, cli: &str) -> TaskDefinition {
        TaskDefinition::new(id, Path::new(cli), Schedule::Daily { hour: 3, minute: 0 }).unwrap()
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
        run(&TasksCommand::RemoveAll, &fake, &installed(), &mut out).unwrap();

        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["removed"], 2);
        assert!(!fake.has_folder(OWN_FOLDER));
        assert_eq!(fake.names(r"\Other"), vec!["foreign".to_owned()]);
    }

    /// REQ-018 of the 0.8.1 review: uninstalling leaves the tasks of a portable copy. Its own ones
    /// go by `tasks.json` or by the CLI they run, also when that file is missing or damaged.
    #[test]
    fn remove_all_leaves_the_tasks_of_another_copy() {
        let data = tempfile::tempdir().unwrap();
        let store = ScheduledStore::new(&CleanEnv::new(data.path()));
        store
            .save_tasks(&[ScheduledTask::new("moved", &["crashdumps"])])
            .unwrap();
        let remaining = || {
            let fake = FakeScheduler::new();
            fake.plant(OWN_FOLDER, &definition("one"));
            fake.plant(OWN_FOLDER, &at("moved", r"C:\Old\spacewise-cli.exe"));
            fake.plant(OWN_FOLDER, &at("theirs", r"D:\Tools\spacewise-cli.exe"));
            let owner = Owner::new(Some(PathBuf::from(CLI)), Some(data.path()));
            run(&TasksCommand::RemoveAll, &fake, &owner, &mut Vec::new()).unwrap();
            fake.names(OWN_FOLDER)
        };
        assert_eq!(remaining(), ["theirs"]);
        std::fs::write(store.tasks_path(), b"{ not json").unwrap();
        assert_eq!(remaining(), ["moved", "theirs"]);
        std::fs::remove_file(store.tasks_path()).unwrap();
        assert_eq!(remaining(), ["moved", "theirs"]);
    }

    /// REQ-072: a missing folder is not an error (uninstall of a never-scheduled install).
    #[test]
    fn remove_all_without_folder_reports_zero() {
        let fake = FakeScheduler::new();
        let mut out = Vec::new();
        run(&TasksCommand::RemoveAll, &fake, &installed(), &mut out).unwrap();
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
        assert!(run(&TasksCommand::RemoveAll, &fake, &installed(), &mut out).is_err());
        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["removed"], 1);
        assert_eq!(v["failed"][0][0], "one");
        assert_eq!(fake.names(OWN_FOLDER), vec!["one".to_owned()]);
    }
}
