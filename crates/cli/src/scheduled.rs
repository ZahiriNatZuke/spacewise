//! `spacewise-cli clean --task <id>`: one unattended scheduled run (REQ-067 to REQ-069, REQ-078).
//!
//! Order: read the validated definition, take the cleanup mutex **without waiting** (busy: record
//! "saltada: otra limpieza en curso", save the result, notify, touch nothing else), and only
//! then read `history.json`, scan, apply the unattended policy and confirm. Nothing is written
//! to stdout: the result goes to `scheduled\results\` and the summary to the notifier.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use spacewise_cleaner::dry_run::ItemResult;
use spacewise_cleaner::engine::{CancelToken, Cleaner, ConfirmError, ConfirmRequest};
use spacewise_cleaner::language::Language;
use spacewise_cleaner::lock::{CleanupGuard, TryAcquire};
use spacewise_cleaner::manual::scan_bytes_at;
use spacewise_cleaner::oplog::{OpRecord, utc_now};
use spacewise_cleaner::scheduled_store::{
    Outcome, RuleBytes, ScheduledStore, ScheduledTask, StoreError, TaskMode, TaskResult,
    is_valid_task_id,
};
use spacewise_cleaner::unattended::{
    APPROVAL_MARGIN_MIN_BYTES, APPROVAL_MARGIN_PERCENT, History, approval_brake, select,
    within_approved,
};
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::Risk;
use spacewise_rules::normalize::{ShortNames, UpCase};

use crate::clean::done_bytes;
use crate::notify::{human_bytes, summary};
use crate::plan::{build_items, scan_target};
use crate::services::Services;

/// Reason recorded when the mutex is taken (REQ-078).
pub const BUSY_REASON: &str = "saltada: otra limpieza en curso";

/// Reason of a «clean» task saved before approved sets existed (0.2.x, early 0.3.0): it cleans
/// nothing until the user saves it again from the app, which records what they approve.
#[must_use]
pub fn needs_approval_reason(lang: Language) -> String {
    match lang {
        Language::Es => "no se limpió nada: esta tarea se creó con una versión anterior y no guarda lo que aprobaste. Ábrela en Ajustes, revisa la vista previa y guárdala de nuevo.".to_owned(),
        Language::En => "nothing was cleaned: this task was created by an earlier version and does not record what you approved. Open it in Settings, check the preview and save it again.".to_owned(),
    }
}

fn outside_message(lang: Language, rule_id: &str, items: u64, bytes: u64) -> String {
    match lang {
        Language::Es => format!(
            "Regla `{rule_id}`: quedó sin tocar lo que estaba fuera de lo que aprobaste al guardar la tarea (elementos: {items}, {}).",
            human_bytes(bytes)
        ),
        Language::En => format!(
            "Rule `{rule_id}`: what was outside what you approved when saving the task was left untouched (items: {items}, {}).",
            human_bytes(bytes).replace(',', ".")
        ),
    }
}

fn approval_brake_reason(lang: Language, planned: u64, approved: u64) -> String {
    let margin = human_bytes(APPROVAL_MARGIN_MIN_BYTES);
    match lang {
        Language::Es => format!(
            "frenada: iba a mover {} y aprobaste {} (margen: {APPROVAL_MARGIN_PERCENT} % o {margin}, lo mayor). No se movió nada; si es lo esperado, guarda la tarea de nuevo desde Ajustes.",
            human_bytes(planned),
            human_bytes(approved)
        ),
        Language::En => format!(
            "braked: it was going to move {} and you approved {} (margin: {APPROVAL_MARGIN_PERCENT} % or {}, whichever is larger). Nothing was moved; if this is expected, save the task again from Settings.",
            human_bytes(planned).replace(',', "."),
            human_bytes(approved).replace(',', "."),
            margin.replace(',', ".")
        ),
    }
}

/// Runs the task, saves its result and notifies. Always returns the result.
#[must_use]
pub fn run_task(task_id: &str, svc: &Services<'_>) -> TaskResult {
    let started = utc_now();
    let store = ScheduledStore::new(svc.data);
    let task = match store.load_task(task_id) {
        Ok(t) => t,
        Err(e) => {
            let outcome = match e {
                StoreError::Io(_) => Outcome::Failed,
                _ => Outcome::Invalid,
            };
            let mut r = TaskResult::new(task_id, &started, TaskMode::ScanOnly, outcome);
            r.reason = Some(e.to_string());
            return finish(&store, svc, r);
        }
    };
    let mut result = TaskResult::new(&task.id, &started, task.mode, Outcome::Failed);
    result.log_ref = Some(svc.log.dir().to_string_lossy().into_owned());

    let guard = match svc.lock.try_acquire() {
        Ok(TryAcquire::Acquired(g)) => g,
        Ok(TryAcquire::Busy) => {
            result.outcome = Outcome::Skipped;
            result.reason = Some(BUSY_REASON.to_owned());
            return finish(&store, svc, result);
        }
        Err(e) => {
            result.reason = Some(e.to_string());
            return finish(&store, svc, result);
        }
    };
    if guard.was_abandoned() {
        result.lock_was_abandoned = true;
        note(
            svc,
            &guard,
            "mutex_abandoned",
            None,
            "the previous cleanup died without releasing the mutex",
        );
    }
    if let Err(reason) = execute(&task, svc, &store, &guard, &mut result) {
        result.outcome = Outcome::Failed;
        result.reason = Some(reason);
    }
    drop(guard);
    finish(&store, svc, result)
}

/// The task id of a `--task <id>` / `--task=<id>` argument, when it is a valid id. Used only when
/// the command line could not be parsed, to leave a trace for that task (T23 B1).
#[must_use]
pub fn task_id_in(args: &[String]) -> Option<&str> {
    args.windows(2)
        .find(|pair| pair[0] == "--task")
        .map(|pair| pair[1].as_str())
        .or_else(|| args.iter().find_map(|a| a.strip_prefix("--task=")))
        .filter(|id| is_valid_task_id(id))
}

/// A scheduled run that died on its command line (before [`run_task`]): saves an `Invalid` result
/// with the usage error, so the app shows why the task did nothing (T23 B1). The CLI runs with
/// no console when the Task Scheduler launches it, so stderr alone would be lost.
///
/// # Errors
/// The result file cannot be written.
pub fn record_usage_failure(
    store: &ScheduledStore,
    task_id: &str,
    message: &str,
) -> Result<(), StoreError> {
    let mut result = TaskResult::new(task_id, &utc_now(), TaskMode::ScanOnly, Outcome::Invalid);
    let first_line = message.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    result.reason = Some(format!(
        "usage error of spacewise-cli: {}",
        first_line.trim()
    ));
    store.write_result(&result).map(|_| ())
}

fn finish(store: &ScheduledStore, svc: &Services<'_>, mut result: TaskResult) -> TaskResult {
    if let Err(e) = store.write_result(&result) {
        result
            .warnings
            .push(format!("the result file could not be saved: {e}"));
    }
    let (title, body) = summary(&result, svc.language);
    svc.notifier.notify(&title, &body);
    result
}

fn note(
    svc: &Services<'_>,
    guard: &CleanupGuard<'_>,
    kind: &str,
    rule: Option<&str>,
    detail: &str,
) {
    let mut record = OpRecord::note(kind, Some(detail.to_owned()));
    if let Some(rule) = rule {
        rule.clone_into(&mut record.rule_id);
    }
    let _ = svc.log.append(guard, &record);
}

fn execute(
    task: &ScheduledTask,
    svc: &Services<'_>,
    store: &ScheduledStore,
    guard: &CleanupGuard<'_>,
    result: &mut TaskResult,
) -> Result<(), String> {
    // A «clean» task acts only on what the user approved; without an approved set (a task of
    // an earlier version) it cleans nothing and says how to fix it. Checked before the scan.
    let approved = if task.mode == TaskMode::Clean {
        match store.load_approved(task).map_err(|e| e.to_string())? {
            Some(set) => Some(set),
            None => {
                result.outcome = Outcome::Skipped;
                result.reason = Some(needs_approval_reason(svc.language));
                note(
                    svc,
                    guard,
                    "unattended_skip",
                    None,
                    "the task has no approved set: nothing was cleaned",
                );
                return Ok(());
            }
        }
    } else {
        None
    };

    let (mut history, warning) = History::load(&store.history_path(), guard);
    result.warnings.extend(warning);

    let scanned = scan_target(&task.target)?;
    // A scan-only task with no rules means every safe rule (the UI asks for rules only in clean
    // mode); an empty set would filter everything out and report 0 B. A clean task with no
    // rules stays empty: it never runs a rule the user did not choose (REQ-068).
    let only: BTreeSet<String> = task.rules.iter().cloned().collect();
    let filter = (task.mode != TaskMode::ScanOnly || !only.is_empty()).then_some(&only);
    let built = build_items(&scanned, svc.rules, svc.runner, filter)?;
    result.warnings.extend(built.warnings.iter().cloned());

    let Some(approved) = approved else {
        let mut per_rule = BTreeMap::<String, u64>::new();
        for item in &built.items {
            *per_rule.entry(item.rule_id.clone()).or_default() += item.size_on_disk;
        }
        result.found_bytes = per_rule.values().sum();
        result.rules = per_rule
            .into_iter()
            .map(|(rule_id, bytes)| RuleBytes { rule_id, bytes })
            .collect();
        result.outcome = Outcome::Scanned;
        return Ok(());
    };

    // Only the items the user saw in the preview; anything new or elsewhere is reported.
    let (inside, outside) = within_approved(&built.items, &approved);
    for left in &outside {
        let message = outside_message(svc.language, &left.rule_id, left.items, left.bytes);
        note(svc, guard, "unattended_skip", Some(&left.rule_id), &message);
        result.warnings.push(message);
        result.items_skipped += left.items;
    }

    let seed = load_embedded().map_err(|e| format!("embedded rules: {e}"))?;
    let is_safe = |rule_id: &str| {
        seed.active()
            .any(|r| r.id == rule_id && r.risk == Risk::Safe)
    };
    let selection = select(task, &inside, &history, &is_safe);
    for skipped in &selection.skipped {
        note(
            svc,
            guard,
            "unattended_skip",
            Some(&skipped.rule_id),
            &skipped.message,
        );
        result.warnings.push(skipped.message.clone());
    }
    result.braked = selection.braked();
    result.found_bytes = selection.per_rule.values().sum();
    result.rules = selection
        .per_rule
        .iter()
        .map(|(rule_id, bytes)| RuleBytes {
            rule_id: rule_id.clone(),
            bytes: *bytes,
        })
        .collect();
    result.items_skipped += selection.skipped.len() as u64;

    // The approval brake: more than the approved total plus max(10 %, 256 MiB) stops the whole
    // run before anything moves.
    if let Some(brake) = approval_brake(&selection, &approved) {
        let reason = approval_brake_reason(svc.language, brake.planned, brake.approved);
        note(svc, guard, "unattended_skip", None, &reason);
        result.outcome = Outcome::Skipped;
        result.reason = Some(reason);
        result.braked.extend(brake.rules);
        return Ok(());
    }
    result.outcome = Outcome::Cleaned;
    if selection.chosen.is_empty() {
        return Ok(());
    }

    let cleaner = Cleaner::new(svc.lock, svc.log, svc.executor);
    // A folder in use goes in part: what went is measured with the scan of this run.
    let (upcase, short) = ((svc.rules.upcase)(), (svc.rules.short_names)());
    let sizer = |id: u32, sent: &[PathBuf]| {
        let names: (&dyn UpCase, &dyn ShortNames) = (upcase.as_ref(), short.as_ref());
        Some(scan_bytes_at(
            names,
            &scanned.tree,
            *built.nodes.get(&id)?,
            sent,
        ))
    };
    let plan_id = cleaner.plans.insert(built.items);
    let request = ConfirmRequest {
        plan_id: plan_id.as_str(),
        candidate_ids: &selection.chosen,
        permanent_ids: &[],
        permanent_confirmed: false,
        dry_run: false,
        // REQ-068: no permanent delete and no manual approval of a tool, ever.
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
            ConfirmError::Busy => BUSY_REASON.to_owned(),
            ConfirmError::Lock(e) => e.to_string(),
            ConfirmError::Rejected(r) => format!("the engine refused the order: {r:?}"),
        })?;

    result.items_total = report.items.len() as u64;
    result.moved_to_recycle_bin_bytes = report.moved_to_recycle_bin_bytes();
    let mut moved_per_rule = BTreeMap::<String, u64>::new();
    for item in &report.items {
        let done = matches!(
            item.result,
            ItemResult::MovedToRecycleBin { .. }
                | ItemResult::ContentsMovedToRecycleBin { .. }
                | ItemResult::Freed { .. }
                | ItemResult::PartiallyFreed { .. }
                | ItemResult::CommandRan { .. }
        );
        if done {
            result.items_done += 1;
        } else {
            result.items_skipped += 1;
        }
        let bytes = done_bytes(item);
        if bytes > 0 {
            *moved_per_rule.entry(item.rule_id.clone()).or_default() += bytes;
        }
    }
    for (rule_id, bytes) in moved_per_rule {
        history.record(&rule_id, bytes);
    }
    if let Err(e) = history.save(&store.history_path(), guard) {
        result
            .warnings
            .push(format!("history.json could not be saved: {e}"));
    }
    if report.log_errors > 0 {
        result.warnings.push(format!(
            "{} log line(s) could not be written",
            report.log_errors
        ));
    }
    Ok(())
}
