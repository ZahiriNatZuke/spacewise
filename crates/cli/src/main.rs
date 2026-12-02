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
mod ffi;
mod idle;
mod notify;
mod plan;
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
}

fn main() -> ExitCode {
    // Before anything else loads a DLL, and before `AttachConsole` (REQ-070).
    let hardening = ffi::harden_dll_search();
    ffi::attach_parent_console();
    if let Err(e) = hardening {
        return fail(&format!("cannot restrict the DLL search path: {e}"));
    }
    let cli = Cli::parse();
    if let Command::WaitIdle(args) = &cli.command {
        return wait_idle(args);
    }
    // REQ-072: every run but `wait-idle` keeps `cli-running` for its whole life.
    let _running = match idle::RunningMarker::for_current_user() {
        Ok(marker) => marker,
        Err(e) => return fail(&e),
    };
    match cli.command {
        Command::Bench(args) => json_result(bench::run(&args)),
        Command::Scan(args) => json_result(scan::run(&args)),
        Command::Plan(args) => plan_command(&args),
        Command::Clean(args) => clean_command(&args),
        Command::WaitIdle(_) => ExitCode::FAILURE,
        Command::Tasks { command } => {
            let scheduler = spacewise_scheduler::ComTaskScheduler::new();
            match tasks::run(&command, &scheduler, &mut std::io::stdout()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(&e),
            }
        }
    }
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

fn plan_command(args: &plan::PlanArgs) -> ExitCode {
    let data = match services::system_data_env() {
        Ok(d) => d,
        Err(e) => return fail(&e),
    };
    let env = plan::RuleEnv::system();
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
            Err(e) => fail(&e),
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
