//! What the portable build does not do (REQ-079, T42, REQ-100).
//!
//! "Installed" means the exe runs from the `InstallLocation` of the uninstall key (an exact match,
//! see `spacewise_cleaner::data_dir::is_installed`); anything else is portable. A portable CLI
//! never manages the Task Scheduler (`tasks`), runs a scheduled task (`clean --task`) only from a
//! fixed drive (REQ-100: a portable folder moved to a USB drive does nothing), and never takes
//! `cli-running`: only the installed CLI does, because only the installer waits for it, so a
//! portable run in progress does not block an update or an uninstall.

use std::io::Write;

use spacewise_scheduler::TaskScheduler;

use crate::{Command, tasks};

/// Usage error shown for the commands that need the Task Scheduler.
pub const REFUSAL: &str =
    "this is the portable version: scheduled tasks need the installed version; nothing was touched";

/// Usage error of `data` in a portable copy (REQ-030): only the uninstaller of the installed
/// version calls it.
pub const DATA_REFUSAL: &str =
    "this is the portable version: delete its data from the app; nothing was touched";

/// Usage error of a scheduled run of a portable CLI that is not on a fixed drive (REQ-100).
pub const NOT_ON_FIXED_DRIVE: &str = "this portable copy is not on a fixed drive: scheduled tasks only run from a fixed drive; nothing was touched";

/// The reason the portable build refuses `command`, if it does. `on_fixed_drive`: this executable
/// sits on a fixed drive, read now (REQ-100).
#[must_use]
pub fn refusal(command: &Command, installed: bool, on_fixed_drive: bool) -> Option<&'static str> {
    if installed {
        return None;
    }
    match command {
        Command::Tasks { .. } => Some(REFUSAL),
        Command::Data { .. } => Some(DATA_REFUSAL),
        Command::Clean(args) if args.task.is_some() && !on_fixed_drive => Some(NOT_ON_FIXED_DRIVE),
        _ => None,
    }
}

/// Whether this run keeps `cli-running` for its whole life (REQ-072): only the installed CLI.
#[must_use]
pub fn holds_cli_running(installed: bool) -> bool {
    installed
}

/// Runs a `tasks` subcommand, or refuses it in the portable build before the scheduler is touched.
///
/// # Errors
/// `Usage` when portable; `Failed` with the error of the command otherwise.
pub fn run_tasks(
    installed: bool,
    command: &tasks::TasksCommand,
    scheduler: &dyn TaskScheduler,
    owner: &tasks::Owner,
    out: &mut dyn Write,
) -> Result<(), TasksFail> {
    if !installed {
        return Err(TasksFail::Usage(REFUSAL.to_owned()));
    }
    tasks::run(command, scheduler, owner, out).map_err(TasksFail::Failed)
}

/// Why `tasks` did not complete.
#[derive(Debug, PartialEq, Eq)]
pub enum TasksFail {
    /// Exit code 2, nothing touched.
    Usage(String),
    /// Exit code 1.
    Failed(String),
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::path::Path;

    use clap::Parser;
    use spacewise_scheduler::fake::{FakeScheduler, OWN_FOLDER};
    use spacewise_scheduler::{Schedule, TaskDefinition};

    use super::*;
    use crate::Cli;

    fn parse(args: &[&str]) -> Command {
        let mut full = vec!["spacewise-cli"];
        full.extend_from_slice(args);
        Cli::try_parse_from(full).expect("parses").command
    }

    const CLI: &str = r"C:\Program Files\Spacewise\spacewise-cli.exe";

    fn owner() -> tasks::Owner {
        tasks::Owner::new(Some(CLI.into()), None)
    }

    fn planted() -> FakeScheduler {
        let fake = FakeScheduler::new();
        let def = TaskDefinition::new(
            "uno",
            Path::new(CLI),
            Schedule::Daily { hour: 3, minute: 0 },
        )
        .unwrap();
        fake.plant(OWN_FOLDER, &def);
        fake
    }

    #[test]
    fn portable_refuses_tasks_and_clean_task_off_a_fixed_drive() {
        for fixed in [false, true] {
            assert_eq!(
                refusal(&parse(&["tasks", "remove-all"]), false, fixed),
                Some(REFUSAL)
            );
        }
        assert_eq!(
            refusal(&parse(&["clean", "--task", "t1"]), false, false),
            Some(NOT_ON_FIXED_DRIVE)
        );
    }

    /// REQ-030: a portable copy never clears a data folder.
    #[test]
    fn portable_refuses_data_clear() {
        for fixed in [false, true] {
            assert_eq!(
                refusal(&parse(&["data", "clear", "--yes"]), false, fixed),
                Some(DATA_REFUSAL)
            );
        }
        assert_eq!(
            refusal(&parse(&["data", "clear", "--yes"]), true, false),
            None
        );
    }

    /// REQ-100: a portable CLI on a fixed drive runs its scheduled tasks.
    #[test]
    fn req100_portable_on_a_fixed_drive_runs_scheduled_tasks() {
        assert_eq!(
            refusal(&parse(&["clean", "--task", "t1"]), false, true),
            None
        );
    }

    #[test]
    fn portable_allows_everything_else() {
        let plan_id = "0123456789abcdef0123456789abcdef";
        for args in [
            vec!["scan", r"C:\x"],
            vec!["plan", r"C:\x"],
            vec!["clean", plan_id],
            vec!["clean", plan_id, "--dry-run"],
            vec!["wait-idle"],
        ] {
            assert_eq!(refusal(&parse(&args), false, false), None, "{args:?}");
        }
    }

    #[test]
    fn installed_refuses_nothing() {
        assert_eq!(refusal(&parse(&["tasks", "remove-all"]), true, false), None);
        assert_eq!(
            refusal(&parse(&["clean", "--task", "t1"]), true, false),
            None
        );
    }

    // REQ-079: `tasks remove-all` in the portable build is a usage error and the Task Scheduler
    // double keeps its task.
    #[test]
    fn portable_tasks_remove_all_does_not_reach_the_scheduler() {
        let fake = planted();
        let mut out = Vec::new();
        let result = run_tasks(
            false,
            &tasks::TasksCommand::RemoveAll,
            &fake,
            &owner(),
            &mut out,
        );
        assert_eq!(result, Err(TasksFail::Usage(REFUSAL.to_owned())));
        assert!(out.is_empty());
        assert_eq!(fake.names(OWN_FOLDER), vec!["uno".to_owned()]);
    }

    #[test]
    fn installed_tasks_remove_all_runs() {
        let fake = planted();
        let mut out = Vec::new();
        run_tasks(
            true,
            &tasks::TasksCommand::RemoveAll,
            &fake,
            &owner(),
            &mut out,
        )
        .unwrap();
        assert!(!fake.has_folder(OWN_FOLDER));
    }

    // REQ-079 / REQ-072: a portable CLI holds no `cli-running`, so `wait-idle` finds it free
    // (exit 0) while the portable run is alive; an installed run does hold it.
    #[test]
    fn a_portable_run_does_not_block_wait_idle() {
        use crate::idle::{self, RunningMarker, RunningProbe};
        let name = format!(r"Local\Spacewise-test-{}-cli-running", std::process::id());
        let probe = idle::SystemProbe::named(&name);
        assert!(!holds_cli_running(false));
        let portable_marker = holds_cli_running(false).then(|| RunningMarker::hold(&name));
        assert!(portable_marker.is_none());
        assert!(
            !probe.busy(),
            "nothing holds cli-running: wait-idle exits 0"
        );
        assert!(holds_cli_running(true));
        let _installed = RunningMarker::hold(&name).unwrap();
        assert!(probe.busy());
    }
}
