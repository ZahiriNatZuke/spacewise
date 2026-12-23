//! `spacewise-cli`: headless entry point for the Spacewise engine.
//!
//! Built with the `windows` subsystem so a scheduled run never opens a console window
//! (REQ-067). From a terminal, `ffi::attach_parent_console` re-attaches the parent console.
//!
//! Exit codes: 0 ok; 1 error; 2 usage error (nothing was touched); 5 another cleanup is running
//! (`clean <plan_id>`); `wait-idle`: 0 free, 3 ended by force, 4 could not be released.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod bench;
mod clean;
mod data;
mod diag;
mod ffi;
mod idle;
mod notify;
mod plan;
mod portable;
mod scan;
mod scheduled;
mod services;
mod tasks;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "spacewise-cli", version, about = "Spacewise engine, headless")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Read-only performance gate: full scan + tree build, JSON report on stdout.
    Bench(bench::BenchArgs),
    /// Read-only scan of a drive or folder on the real engine, JSON report on stdout.
    Scan(scan::ScanArgs),
    /// Scans a drive or folder and saves a cleanup plan of the safe candidates; prints its id.
    Plan(plan::PlanArgs),
    /// Runs a saved plan (`clean <plan_id>`) or a scheduled task (`clean --task <id>`).
    Clean(clean::CleanArgs),
    /// Waits until no `spacewise-cli` is running (used by the installer).
    WaitIdle(idle::WaitIdleArgs),
    /// Scheduled task management.
    Tasks {
        #[command(subcommand)]
        command: tasks::TasksCommand,
    },
    /// The data this copy keeps.
    Data {
        #[command(subcommand)]
        command: data::DataCommand,
    },
}

fn main() -> ExitCode {
    // Before anything else loads a DLL, and before `AttachConsole` (REQ-070). System32 only at
    // first; the folder of the .exe joins the search only for the registered installation,
    // because a portable copy can sit in any folder (REQ-079).
    let hardening = ffi::harden_dll_search(false).and_then(|()| {
        if services::is_installed() {
            ffi::harden_dll_search(true)
        } else {
            Ok(())
        }
    });
    ffi::attach_parent_console();
    if let Err(e) = hardening {
        return fail(&format!("cannot restrict the DLL search path: {e}"));
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            if error.use_stderr() {
                record_usage_failure(&error.to_string());
            }
            error.exit()
        }
    };
    if let Command::WaitIdle(args) = &cli.command {
        return wait_idle(args);
    }
    let installed = services::is_installed();
    // REQ-079, REQ-100: the portable build never manages the Task Scheduler and runs a scheduled
    // task only from a fixed drive; refused before anything else (no log, no data folder, no
    // marker).
    if let Some(message) = portable::refusal(&cli.command, installed, services::on_fixed_drive()) {
        return usage(message);
    }
    // Best effort: a log that cannot open never stops a command. `data` opens none: its file
    // is inside the folder to empty.
    let _log = if matches!(cli.command, Command::Data { .. }) {
        None
    } else {
        diag::init()
    };
    // REQ-072: every run but `wait-idle` keeps `cli-running` for its whole life, but only the
    // installed CLI: the installer waits for that one alone (REQ-079).
    let _running = if portable::holds_cli_running(installed) {
        match idle::RunningMarker::for_current_user() {
            Ok(marker) => Some(marker),
            Err(e) => return fail(&e),
        }
    } else {
        None
    };
    match cli.command {
        Command::Bench(args) => json_result(bench::run(&args)),
        Command::Scan(args) => json_result(scan::run(&args)),
        Command::Plan(args) => plan_command(&args),
        Command::Clean(args) => clean_command(&args),
        Command::WaitIdle(_) => ExitCode::FAILURE,
        Command::Data { command } => data_command(&command),
        Command::Tasks { command } => {
            let scheduler = spacewise_scheduler::ComTaskScheduler::new();
            // The final path, as the app writes it in the tasks.
            let own_cli = std::env::current_exe().and_then(std::fs::canonicalize).ok();
            let data = services::system_data_env().ok();
            let owner = tasks::Owner::new(
                own_cli,
                data.as_ref()
                    .map(spacewise_cleaner::env::CleanEnv::data_root),
            );
            let out = &mut std::io::stdout();
            match portable::run_tasks(installed, &command, &scheduler, &owner, out) {
                Ok(()) => ExitCode::SUCCESS,
                Err(portable::TasksFail::Usage(m)) => usage(&m),
                Err(portable::TasksFail::Failed(e)) => fail(&e),
            }
        }
    }
}

/// A scheduled run (`--task <id>` on the command line) that clap refused leaves an `Invalid`
/// result for that task: with no console, the usage error on stderr would be lost (T23 B1).
fn record_usage_failure(message: &str) {
    // A portable copy off a fixed drive runs no scheduled task, so there is no result to leave
    // (REQ-079, REQ-100).
    if !services::is_installed() && !services::on_fixed_drive() {
        return;
    }
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let Some(task_id) = scheduled::task_id_in(&args) else {
        return;
    };
    let Ok(data) = services::system_data_env() else {
        return;
    };
    let store = spacewise_cleaner::scheduled_store::ScheduledStore::new(&data);
    // Best effort: the usage error still goes to stderr and the exit code is 2.
    let _ = scheduled::record_usage_failure(&store, task_id, message);
}

fn wait_idle(args: &idle::WaitIdleArgs) -> ExitCode {
    let probe = match idle::SystemProbe::for_current_user() {
        Ok(p) => p,
        Err(e) => return fail(&e),
    };
    let own_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return fail(&format!("cannot find this executable: {e}")),
    };
    let code = idle::wait_idle(
        &probe,
        &idle::SystemProcesses,
        &idle::SystemClock,
        &own_exe,
        args,
        &mut std::io::stdout(),
    );
    ExitCode::from(code)
}

fn data_command(command: &data::DataCommand) -> ExitCode {
    let env = match services::system_data_env() {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    let lock = match spacewise_cleaner::lock::CleanupLock::for_current_user() {
        Ok(lock) => lock,
        Err(e) => return fail(&e.to_string()),
    };
    match data::run(command, env.data_root(), &lock) {
        Ok(()) => ExitCode::SUCCESS,
        Err(data::DataFail::Usage(m)) => usage(&m),
        Err(data::DataFail::Failed(e)) => fail(&e),
    }
}

/// A scheduled run that could not be set up: its result file and toast, the only way to see it.
fn record_setup_failure(task_id: &str, error: &str) {
    let Ok(data) = services::system_data_env() else {
        return;
    };
    let language = spacewise_cleaner::language::Language::from_settings_or_system(
        &data.data_root().join("settings.json"),
    );
    let store = spacewise_cleaner::scheduled_store::ScheduledStore::new(&data);
    let _ =
        scheduled::record_setup_failure(&store, task_id, error, language, &notify::ToastNotifier);
}

fn plan_command(args: &plan::PlanArgs) -> ExitCode {
    let data = match services::system_data_env() {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    let env = match plan::RuleEnv::system(&data.data_root().join("settings.json")) {
        Ok(env) => env,
        Err(e) => return fail(&e),
    };
    json_result(services::with_runner(|runner| {
        plan::run(args, &env, Some(runner), data.data_root())
    }))
}

fn clean_command(args: &clean::CleanArgs) -> ExitCode {
    if let Some(id) = &args.task {
        // A scheduled run has no stdout: the result file and the toast are its output.
        return match services::with_system(|svc| scheduled::run_task(id, svc)) {
            Ok(result) => match result.outcome {
                spacewise_cleaner::scheduled_store::Outcome::Invalid
                | spacewise_cleaner::scheduled_store::Outcome::Failed => ExitCode::FAILURE,
                _ => ExitCode::SUCCESS,
            },
            Err(e) => {
                record_setup_failure(id, &e);
                fail(&e)
            }
        };
    }
    let Some(plan_id) = args.plan_id.as_deref() else {
        return usage("`clean` needs a plan id or `--task <id>`");
    };
    // Checked before anything is built: a path-like argument touches nothing.
    if !plan::is_plan_id(plan_id) {
        return usage(
            "`clean` takes the id of a plan saved by `plan` (32 hex digits) or `--task <id>`, never a path",
        );
    }
    match services::with_system(|svc| clean::run_plan(plan_id, args.dry_run, svc)) {
        Ok(Ok(output)) => json_result(Ok(output)),
        Ok(Err(clean::CleanFail::Usage(m))) => usage(&m),
        Ok(Err(clean::CleanFail::Busy)) => {
            let _ = writeln!(
                std::io::stderr(),
                "spacewise-cli: another cleanup is running; nothing was touched"
            );
            ExitCode::from(5)
        }
        Ok(Err(clean::CleanFail::Other(m))) | Err(m) => fail(&m),
    }
}

/// Prints a report as pretty JSON on stdout, or the error on stderr.
fn json_result<T: serde::Serialize>(result: Result<T, String>) -> ExitCode {
    match result {
        Ok(report) => match serde_json::to_string_pretty(&report) {
            Ok(json) => {
                // A closed stdout (no console, no pipe) must not turn into a panic.
                let _ = writeln!(std::io::stdout(), "{json}");
                ExitCode::SUCCESS
            }
            Err(e) => fail(&format!("cannot serialize report: {e}")),
        },
        Err(e) => fail(&e),
    }
}

fn usage(message: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "spacewise-cli: {message}");
    ExitCode::from(2)
}

fn fail(message: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "spacewise-cli: {message}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod task_action_tests {
    //! T23 B1: the action the Task Scheduler registers goes through the real `Cli` of clap and
    //! lands in `clean --task <id>`; a run refused by clap leaves a result for its task.
    #![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

    use std::path::Path;

    use clap::Parser;
    use spacewise_cleaner::env::CleanEnv;
    use spacewise_cleaner::scheduled_store::{Outcome, ScheduledStore};
    use spacewise_scheduler::{Schedule, TaskDefinition};

    use super::{Cli, Command, scheduled};

    const CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe";

    /// The command line Windows builds from the task: the program, then the argument line.
    fn argv(def: &TaskDefinition) -> Vec<String> {
        std::iter::once(def.command.to_string_lossy().into_owned())
            .chain(def.arguments.split_whitespace().map(str::to_owned))
            .collect()
    }

    #[test]
    fn the_registered_action_parses_as_clean_task() {
        for id in ["tarea-19a2b3c4d5e6f", "a", "x_y-Z9"] {
            let def =
                TaskDefinition::new(id, Path::new(CLI), Schedule::Daily { hour: 9, minute: 0 })
                    .unwrap();
            let cli = Cli::try_parse_from(argv(&def)).expect("the action must parse");
            match cli.command {
                Command::Clean(args) => {
                    assert_eq!(args.task.as_deref(), Some(id));
                    assert!(args.plan_id.is_none());
                    assert!(!args.dry_run);
                }
                other => panic!("the action ran {other:?} instead of `clean --task`"),
            }
        }
    }

    #[test]
    fn the_old_top_level_task_flag_is_a_usage_error() {
        let error = Cli::try_parse_from([CLI, "--task", "t1"]).expect_err("must not parse");
        assert!(error.use_stderr());
    }

    #[test]
    fn task_id_is_found_only_when_valid() {
        let args = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            scheduled::task_id_in(&args(&[CLI, "--task", "t1"])),
            Some("t1")
        );
        assert_eq!(
            scheduled::task_id_in(&args(&[CLI, "--task=t2"])),
            Some("t2")
        );
        assert_eq!(
            scheduled::task_id_in(&args(&[CLI, "--task", r"..\x"])),
            None
        );
        assert_eq!(scheduled::task_id_in(&args(&[CLI, "--task"])), None);
        assert_eq!(scheduled::task_id_in(&args(&[CLI, "clean", "0123"])), None);
    }

    #[test]
    fn a_usage_failure_leaves_an_invalid_result() {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduledStore::new(&CleanEnv::new(dir.path().join("Spacewise")));
        let error = Cli::try_parse_from([CLI, "--task", "t1"]).expect_err("usage error");
        scheduled::record_usage_failure(&store, "t1", &error.to_string()).unwrap();
        let result = store.latest_result("t1").unwrap().expect("a result");
        assert_eq!(result.outcome, Outcome::Invalid);
        let reason = result.reason.unwrap();
        assert!(
            reason.starts_with("usage error of spacewise-cli: "),
            "{reason}"
        );
        assert!(reason.contains("--task"), "{reason}");
    }
}
