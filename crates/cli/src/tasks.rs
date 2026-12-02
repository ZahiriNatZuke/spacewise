//! `spacewise-cli tasks`: management of the scheduled tasks without the Tauri app (REQ-066, REQ-072).

use std::io::Write;

use clap::Subcommand;
use serde::Serialize;
use spacewise_scheduler::{TaskScheduler, remove_all};

#[derive(Debug, Subcommand)]
pub enum TasksCommand {
    /// Deletes every task of the `\Spacewise\` folder and the folder itself (used by the uninstaller).
    RemoveAll,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RemoveAllReport {
    pub removed: usize,
}

/// Runs a `tasks` subcommand against `scheduler`, writing the JSON result to `out`.
pub fn run(
    command: &TasksCommand,
    scheduler: &dyn TaskScheduler,
    out: &mut dyn Write,
) -> Result<(), String> {
    match command {
        TasksCommand::RemoveAll => {
            let removed = remove_all(scheduler).map_err(|e| e.to_string())?;
            let json = serde_json::to_string_pretty(&RemoveAllReport { removed })
                .map_err(|e| format!("cannot serialize report: {e}"))?;
            // A closed stdout (no console, no pipe) is not an error of the operation itself.
            let _ = writeln!(out, "{json}");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::path::Path;

    use spacewise_scheduler::fake::FakeScheduler;
    use spacewise_scheduler::{SPACEWISE_FOLDER, Schedule, TaskDefinition};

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
        fake.plant(SPACEWISE_FOLDER, &definition("one"));
        fake.plant(SPACEWISE_FOLDER, &definition("two"));
        fake.plant(r"\Other", &definition("foreign"));

        let mut out = Vec::new();
        run(&TasksCommand::RemoveAll, &fake, &mut out).unwrap();

        let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["removed"], 2);
        assert!(!fake.has_folder(SPACEWISE_FOLDER));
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
}
