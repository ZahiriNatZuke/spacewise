//! `spacewise-cli clean <plan_id>` and `clean --task <id>` (REQ-066, REQ-068).
//!
//! `clean` never takes a path: it takes the id of a plan saved by `plan`, or the id of a
//! scheduled task. An argument that is not a plan id is a usage error and nothing is touched.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use serde::Serialize;
use spacewise_cleaner::dry_run::{CleanReport, ItemReport, ItemResult};
use spacewise_cleaner::engine::{CancelToken, Cleaner, ConfirmError, ConfirmRequest};
use spacewise_cleaner::manual::scan_bytes_at;
use spacewise_rules::normalize::{ShortNames, UpCase};
use spacewise_scanner::tree::{ROOT, Tree};

use crate::plan::{LoadError, delete_plan, is_plan_id, load_plan, scan_target};
use crate::services::Services;

/// Arguments of `clean`.
#[derive(Debug, Args)]
pub struct CleanArgs {
    /// Id of a plan saved by `plan` (32 hex digits). Never a path.
    #[arg(required_unless_present = "task", conflicts_with = "task")]
    pub plan_id: Option<String>,
    /// Run a scheduled task by id (what the Task Scheduler launches). No output on stdout.
    #[arg(long, conflicts_with = "dry_run")]
    pub task: Option<String>,
    /// Report what would happen and change nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// Why `clean` did not run.
#[derive(Debug)]
pub enum CleanFail {
    /// Wrong use of the command line (exit code 2). Nothing was touched.
    Usage(String),
    /// Another cleanup is running (exit code 5). Nothing was touched.
    Busy,
    /// Any other failure (exit code 1).
    Other(String),
}

/// One line of the output.
#[derive(Debug, Serialize)]
pub struct CleanItemOutput {
    /// Index in the plan.
    pub id: u32,
    /// Rule.
    pub rule_id: String,
    /// Path.
    pub path: String,
    /// Bytes on disk the plan showed.
    pub size_on_disk: u64,
    /// Result token (`moved_to_recycle_bin`, `skipped`, `dry_run`...).
    pub result: String,
}

/// Output of `clean <plan_id>`.
#[derive(Debug, Serialize)]
pub struct CleanOutput {
    /// The plan that ran.
    pub plan_id: String,
    /// Nothing was touched.
    pub dry_run: bool,
    /// One entry per item.
    pub items: Vec<CleanItemOutput>,
    /// Bytes moved to the Recycle Bin (not free until it is emptied).
    pub moved_to_recycle_bin_bytes: u64,
    /// Folder of the operations log, with one line per item.
    pub log_dir: String,
    /// Warnings.
    pub warnings: Vec<String>,
}

pub(crate) fn output_items(report: &CleanReport) -> Vec<CleanItemOutput> {
    report
        .items
        .iter()
        .map(|i| CleanItemOutput {
            id: i.candidate_id,
            rule_id: i.rule_id.clone(),
            path: i.path.clone(),
            size_on_disk: i.size_on_disk,
            result: i.result.token(),
        })
        .collect()
}

/// Bytes of `item` that left their place: moved to the bin, freed, or a command that ran.
pub(crate) fn done_bytes(item: &ItemReport) -> u64 {
    match item.result {
        ItemResult::MovedToRecycleBin { .. } | ItemResult::ContentsMovedToRecycleBin { .. } => {
            item.sent_bytes()
        }
        ItemResult::Freed { .. } => item.size_on_disk,
        ItemResult::CommandRan {
            exit_code: Some(0),
            timed_out: false,
            ..
        } => item.size_on_disk,
        _ => 0,
    }
}

/// Runs a saved plan.
///
/// # Errors
/// [`CleanFail`].
pub fn run_plan(
    plan_id: &str,
    dry_run: bool,
    svc: &Services<'_>,
) -> Result<CleanOutput, CleanFail> {
    if !is_plan_id(plan_id) {
        return Err(CleanFail::Usage(
            "`clean` takes the id of a plan saved by `plan` (32 hex digits) or `--task <id>`, never a path"
                .to_owned(),
        ));
    }
    let built =
        load_plan(svc.data.data_root(), plan_id, svc.runner, svc.rules).map_err(|e| match e {
            LoadError::NotAnId => CleanFail::Usage("not a plan id".to_owned()),
            LoadError::Unknown => CleanFail::Other(format!("no saved plan with id {plan_id}")),
            LoadError::Bad(m) => CleanFail::Other(m),
        })?;
    let cleaner = Cleaner::new(svc.lock, svc.log, svc.executor);
    let ids: Vec<u32> = built.items.iter().map(|i| i.id).collect();
    if ids.is_empty() {
        return Err(CleanFail::Other(
            "the plan has no items left to run".to_owned(),
        ));
    }
    // A stored plan has no scan: each folder is scanned now, so that one that goes only in part
    // counts what went and not all of it.
    let before: BTreeMap<u32, Tree> = built
        .items
        .iter()
        .filter(|i| !dry_run && i.command.is_none() && Path::new(&i.path).is_dir())
        .filter_map(|i| Some((i.id, scan_target(&i.path).ok()?.tree)))
        .collect();
    let (upcase, short) = ((svc.rules.upcase)(), (svc.rules.short_names)());
    let sizer = |id: u32, sent: &[PathBuf]| {
        let names: (&dyn UpCase, &dyn ShortNames) = (upcase.as_ref(), short.as_ref());
        Some(scan_bytes_at(names, before.get(&id)?, ROOT, sent))
    };
    let engine_id = cleaner.plans.insert(built.items);
    let request = ConfirmRequest {
        plan_id: engine_id.as_str(),
        candidate_ids: &ids,
        permanent_ids: &[],
        permanent_confirmed: false,
        dry_run,
        // The CLI has no one to approve an unknown tool and never deletes for good.
        unattended: true,
    };
    let report = cleaner
        .confirm_observed(
            &request,
            &CancelToken::new(),
            None,
            Some(&sizer),
            None,
            None,
        )
        .map_err(|e| match e {
            ConfirmError::Busy => CleanFail::Busy,
            ConfirmError::Lock(e) => CleanFail::Other(e.to_string()),
            ConfirmError::Rejected(r) => {
                CleanFail::Other(format!("the engine refused the order: {r:?}"))
            }
        })?;
    if !dry_run {
        delete_plan(svc.data.data_root(), plan_id);
    }
    let mut warnings = built.warnings;
    if report.log_errors > 0 {
        warnings.push(format!(
            "{} log line(s) could not be written",
            report.log_errors
        ));
    }
    Ok(CleanOutput {
        plan_id: plan_id.to_owned(),
        dry_run,
        moved_to_recycle_bin_bytes: report.moved_to_recycle_bin_bytes(),
        log_dir: svc.log.dir().to_string_lossy().into_owned(),
        items: output_items(&report),
        warnings,
    })
}
