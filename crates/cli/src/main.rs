//! `spacewise-cli`: headless entry point for the Spacewise engine.
//!
//! Built with the `windows` subsystem so a scheduled run never opens a console window
//! (REQ-067). From a terminal, `ffi::attach_parent_console` re-attaches the parent console.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod bench;
mod ffi;
mod notify;
mod scan;
mod tasks;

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
    /// Scheduled task management.
    Tasks {
        #[command(subcommand)]
        command: tasks::TasksCommand,
    },
}

fn main() -> ExitCode {
    ffi::attach_parent_console();
    let cli = Cli::parse();
    match cli.command {
        Command::Bench(args) => json_result(bench::run(&args)),
        Command::Scan(args) => json_result(scan::run(&args)),
        Command::Tasks { command } => {
            let scheduler = spacewise_scheduler::ComTaskScheduler::new();
            match tasks::run(&command, &scheduler, &mut std::io::stdout()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(&e),
            }
        }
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

fn fail(message: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "spacewise-cli: {message}");
    ExitCode::FAILURE
}
