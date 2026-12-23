//! Cleanup commands (REQ-026, REQ-027, REQ-029, REQ-034, REQ-050, REQ-076, REQ-078).
//!
//! The UI names a stored plan and the ids of its candidates, nothing else: every path, rule,
//! hash and command comes from the plan the backend built from the scan tree, and whether a
//! delete is permanent is decided by the engine from the embedded seed. The two protective
//! confirmations (REQ-050, REQ-076) are native dialogs that Rust opens.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use spacewise_cleaner::command::{LaunchPlan, Preview, VerificationStatus, tool_name};
use spacewise_cleaner::dry_run::{CleanReport, CommandNotRun, ItemReport, ItemResult};
use spacewise_cleaner::engine::{
    CancelToken, Cleaner, ConfirmError, ConfirmRequest, DriveReading, EmptyBinError, ItemStart,
    RejectedRequest,
};
use spacewise_cleaner::kept_inside::{KeptInside, kept_in_other_folders};
use spacewise_cleaner::live::LiveUpdate;
use spacewise_cleaner::lock::{CleanupGuard, TryAcquire};
use spacewise_cleaner::manual::scan_bytes_at;
use spacewise_cleaner::oplog::{MAX_FILES, OpRecord};
use spacewise_cleaner::plan::{
    CleanupPlan, PlanBuilder, PlanError, PlanId, PlannedAction, PlannedItem,
};
use spacewise_cleaner::pnpm_store::{argv_for, missing};
use spacewise_cleaner::recycle_bin::BinRoot;
use spacewise_cleaner::revalidate::RemovableGrant;
use spacewise_cleaner::verify::approvals::ApprovalInfo;
use spacewise_cleaner::verify::hash::{hex, parse_hex};
use spacewise_rules::candidates::Candidate;
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::Rule;
use spacewise_rules::normalize::normalize;
use spacewise_rules::policy::Actionability;
use spacewise_rules::resolve::Resolver;
use spacewise_scanner::volumes::VolumeClass;
use std::cell::{Cell, RefCell};

use super::error::{IpcError, IpcResult};
use super::plan_files::PlanSource;
use super::scan::{Loaded, with_rule_resolver};
use super::validate;
use crate::cleanup::CleanupBackend;
use crate::cleanup::NoExecutor;
use crate::native_confirm;
use crate::state::{AppState, RunKind, Running};

/// Name the save dialog proposes.
const EXPORT_NAME: &str = "spacewise-operaciones.jsonl";
/// Largest log file read (the log rotates at 10 MB; a bigger file is not ours).
const MAX_LOG_FILE_BYTES: u64 = 12 * 1024 * 1024;

// ---- DTOs -------------------------------------------------------------------------------------

/// How a tool was verified, as the preview shows it (REQ-076).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewCommandDto {
    pub command_line: String,
    /// The same command for a person to paste in PowerShell (0.4.1): what «Copiar» copies.
    pub manual_line: String,
    /// Name of the tool (`pnpm`, `npm`...), for the sentences of the screen.
    pub tool: String,
    /// Path of the executable that would run.
    pub exe: String,
    /// `verified`, `unknown`, `untrusted`, `not_verified` or `blocked` (a configuration file would
    /// stop the launch: `reasons` names it).
    pub verification: &'static str,
    /// Why, for `unknown` and `untrusted`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The same reason as codes plus parameters, for the screen to translate.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<ReasonDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// One reason of a verification: a stable code and the values its sentence needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReasonDto {
    pub code: &'static str,
    pub params: std::collections::BTreeMap<&'static str, String>,
}

fn reasons_dto(reason: Option<&str>) -> Vec<ReasonDto> {
    reason
        .map(|r| {
            spacewise_cleaner::verify::reason::parse_reason(r)
                .into_iter()
                .map(|p| ReasonDto {
                    code: p.code,
                    params: p.params,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// One line of the preview (REQ-026): path, size and action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewItemDto {
    /// Id inside the plan: the one `run_cleanup` and `confirm_unknown_tool` accept.
    pub id: u32,
    /// Id of the candidate in `get_recommendations` it came from.
    pub candidate_id: u32,
    pub rule_id: String,
    pub path: String,
    pub size_on_disk: u64,
    /// `recycle` or `command`.
    pub action: &'static str,
    /// The seed offers permanent delete for it (REQ-050); never preselected.
    pub permanent_allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<PreviewCommandDto>,
}

/// A chosen candidate that stays out of the plan, with why. The rest of the plan is built and
/// the review opens anyway: one missing tool never blocks the others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewSkippedDto {
    /// Id of the candidate in `get_recommendations`.
    pub candidate_id: u32,
    pub rule_id: String,
    /// Stable reason: `tool_not_found`; `excluded_inside` or `protected_inside` (a tool would
    /// clean the folder whole, and something inside must stay); `missing` (no longer on the disk).
    pub reason: &'static str,
    /// Name of the tool of the rule (`pip`, `npm`...), for the sentence the screen shows; empty
    /// when the reason is not about the tool.
    pub tool: String,
}

/// A chosen candidate that does not run apart because it is inside the folder of another one of
/// the plan: if that one is not cleaned, neither is this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PreviewContainedDto {
    /// Id of the candidate in `get_recommendations`.
    pub candidate_id: u32,
    /// Id of the candidate of the plan whose folder holds it.
    pub inside: u32,
}

/// Answer of `build_preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewDto {
    pub plan_id: String,
    pub items: Vec<PreviewItemDto>,
    pub total_bytes: u64,
    /// Chosen candidates left out of the plan, each with its reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<PreviewSkippedDto>,
    /// Chosen candidates that go with the folder of another one, so they count once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub contained: Vec<PreviewContainedDto>,
}

/// What happened to one item of a cleanup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanItemDto {
    pub id: u32,
    pub rule_id: String,
    pub path: String,
    pub size_on_disk: u64,
    /// `recycle`, `permanent_delete` or `command`.
    pub action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_line: Option<String>,
    /// Stable result token (`recycled`, `freed`, `dry_run`, `skipped:...`, ...).
    pub result: String,
    /// The package changed after the check, found by a second pass once the command exited:
    /// the run is untrusted a posteriori (REQ-074).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub untrusted_after: Option<String>,
    /// Only for `contents_moved_to_recycle_bin`: entries sent to the Recycle Bin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_recycled: Option<u64>,
    /// Only for `contents_moved_to_recycle_bin`, when the scan could measure it: bytes sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_bytes: Option<u64>,
    /// Only for `contents_moved_to_recycle_bin`: protected entries and cloud files left in place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_kept: Option<u64>,
    /// Entries left behind: those the Recycle Bin did not take (`contents_moved_to_recycle_bin`)
    /// or could not be deleted (`partially_freed`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_failed: Option<u64>,
    /// Why a command did not run, as codes for the screen to translate.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<ReasonDto>,
    /// Why an item was skipped, refused or failed, as the log writes it (`InUse`, `win32=5`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// How much the free space of its drive grew while this item ran (0.4.1): the exact figure
    /// of a tool. Omitted when it could not be measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_freed: Option<u64>,
    /// It was sent to the Recycle Bin but Windows deleted it for good: it did not fit (0.4.1).
    pub bin_overflowed: bool,
}

/// Event: an item of the running cleanup starts (REQ-009 of 0.4).
pub const CLEANUP_PROGRESS_EVENT: &str = "cleanup://progress";

/// Payload of [`CLEANUP_PROGRESS_EVENT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanupProgressEvent {
    pub plan_id: String,
    /// Items already finished: the one that starts is number `done + 1`.
    pub done: u32,
    pub total: u32,
    /// Id inside the plan of the item that starts.
    pub id: u32,
    pub rule_id: String,
    /// The item that just finished, with its result and exact figure (0.4.1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<CleanItemDto>,
}

/// Event: what the tool of the running item prints (0.4.2).
pub const CLEANUP_OUTPUT_EVENT: &str = "cleanup://output";

/// Payload of [`CLEANUP_OUTPUT_EVENT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanupOutputEvent {
    pub plan_id: String,
    /// Id inside the plan of the item whose tool runs.
    pub id: u32,
    /// Its last lines, oldest first, without control characters: the whole tail each time. It is
    /// the text of another program: shown as untrusted, never logged.
    pub lines: Vec<String>,
    /// How much the free space of its drive grew since the tool started; omitted when it could
    /// not be measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freed: Option<u64>,
}

/// A tool the person stopped counts as having freed something from here on: below it, the change
/// in free space is the noise of the other programs.
const STOPPED_FREED_MIN: u64 = 1024 * 1024;

/// Whether the tool of `item` was stopped half way and had already freed space (0.4.2).
fn stopped_after_freeing(item: &ItemReport) -> bool {
    matches!(
        item.result,
        ItemResult::CommandNotRun {
            reason: CommandNotRun::Cancelled,
            ..
        }
    ) && item.disk_freed.is_some_and(|b| b >= STOPPED_FREED_MIN)
}

/// What the drive won, measured on it before and after (REQ-010 of 0.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GainDto {
    /// - `none`: nothing was deleted for good, so nothing was won (all to the Recycle Bin, a
    ///   simulation, or nothing ran);
    /// - `measured`: `bytes` is how much the free space of the drive grew;
    /// - `estimated`: it could not be measured; `bytes` is the size of what was deleted for good;
    /// - `unknown`: it could not be measured, and what was freed has no known size (a tool, or a
    ///   folder deleted only in part).
    pub kind: &'static str,
    pub bytes: u64,
    /// It could not be measured, and something freed more than `bytes` says: a tool, or a folder
    /// deleted only in part.
    pub incomplete: bool,
}

impl GainDto {
    const NONE: Self = Self {
        kind: "none",
        bytes: 0,
        incomplete: false,
    };

    /// `deleted`: bytes deleted for good, when something was. `unsized_too`: something else freed
    /// space and its size is not known.
    pub(super) fn of(
        before: Option<u64>,
        after: Option<u64>,
        deleted: Option<u64>,
        unsized_too: bool,
    ) -> Self {
        if deleted.is_none() && !unsized_too {
            return Self::NONE;
        }
        if let Some(bytes) = before.zip(after).and_then(|(b, a)| a.checked_sub(b)) {
            return Self {
                kind: "measured",
                bytes,
                incomplete: false,
            };
        }
        Self {
            kind: if deleted.is_some() {
                "estimated"
            } else {
                "unknown"
            },
            bytes: deleted.unwrap_or(0),
            incomplete: unsized_too,
        }
    }
}

/// The drive of the items at `ids`, when all of them are on the same one.
fn single_drive(plan: &CleanupPlan, ids: &[u32]) -> Option<char> {
    let mut found = None;
    for id in ids {
        let path = &plan.items.get(*id as usize)?.path;
        let letter = path
            .strip_prefix(r"\\?\")
            .unwrap_or(path)
            .chars()
            .next()?
            .to_ascii_uppercase();
        if *found.get_or_insert(letter) != letter {
            return None;
        }
    }
    found
}

/// Report of `dry_run` and `run_cleanup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanReportDto {
    pub plan_id: String,
    pub dry_run: bool,
    pub items: Vec<CleanItemDto>,
    pub cancelled: bool,
    pub lock_was_abandoned: bool,
    pub log_errors: u32,
    /// Bytes really freed (permanent deletes).
    pub freed_bytes: u64,
    /// Bytes now in the Recycle Bin: not free until the bin is emptied (REQ-029).
    pub moved_to_recycle_bin_bytes: u64,
    pub gain: GainDto,
}

/// Answer of `get_recycle_bin`: what the Recycle Bin of a drive holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RecycleBinDto {
    pub bytes: u64,
    pub items: u64,
    /// Most the bin holds, in bytes (0.4.1): past it Windows deletes for good, without asking.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacity: Option<u64>,
}

/// Answer of `empty_recycle_bin`: what left the bin, and what the drive won.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EmptiedBinDto {
    pub bytes: u64,
    pub items: u64,
    pub gain: GainDto,
}

/// Answer of `export_oplog`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ExportDto {
    /// `false` when the user cancelled the save dialog: nothing was written.
    pub exported: bool,
    pub lines: u64,
}

fn action_token(action: PlannedAction) -> &'static str {
    match action {
        PlannedAction::Recycle => "recycle",
        PlannedAction::PermanentDelete => "permanent_delete",
        PlannedAction::Command => "command",
    }
}

fn verification_dto(status: &VerificationStatus) -> (&'static str, Option<String>) {
    match status {
        VerificationStatus::NotVerified => ("not_verified", None),
        VerificationStatus::Verified => ("verified", None),
        VerificationStatus::Unknown { reason } => ("unknown", Some(reason.clone())),
        VerificationStatus::Untrusted { reason } => ("untrusted", Some(reason.clone())),
    }
}

/// The reasons of a command stopped by a configuration file or by the verifier's text.
fn not_run_reasons(result: &ItemResult) -> Vec<ReasonDto> {
    match result {
        ItemResult::CommandNotRun {
            reason: CommandNotRun::Blocked,
            detail,
        } => reasons_dto(Some(detail.strip_prefix("skipped: ").unwrap_or(detail))),
        _ => Vec::new(),
    }
}

fn clean_report_dto(report: &CleanReport, gain: GainDto) -> CleanReportDto {
    CleanReportDto {
        plan_id: report.plan_id.to_string(),
        dry_run: report.dry_run,
        items: report.items.iter().map(clean_item_dto).collect(),
        cancelled: report.cancelled,
        lock_was_abandoned: report.lock_was_abandoned,
        log_errors: report.log_errors,
        freed_bytes: report.freed_bytes(),
        moved_to_recycle_bin_bytes: report.moved_to_recycle_bin_bytes(),
        gain,
    }
}

fn clean_item_dto(i: &ItemReport) -> CleanItemDto {
    let (untrusted_after, contents) = match &i.result {
        ItemResult::CommandRan {
            untrusted_after, ..
        } => (untrusted_after.clone(), None),
        ItemResult::ContentsMovedToRecycleBin {
            recycled,
            kept,
            failed,
            ..
        } => (None, Some((*recycled, *kept, *failed))),
        _ => (None, None),
    };
    let left = match &i.result {
        ItemResult::PartiallyFreed { failed, .. } => Some(*failed),
        _ => contents.map(|c| c.2),
    };
    CleanItemDto {
        id: i.candidate_id,
        rule_id: i.rule_id.clone(),
        path: i.path.clone(),
        size_on_disk: i.size_on_disk,
        action: action_token(i.action),
        command_line: i.command_line.clone(),
        result: i.result.token(),
        untrusted_after,
        contents_recycled: contents.map(|c| c.0),
        // A permanent delete that left entries in place on purpose (recent, protected, cloud) says
        // how many, like the Recycle Bin path does.
        contents_kept: match &i.result {
            ItemResult::Freed { kept, .. } if *kept > 0 => Some(*kept),
            _ => contents.map(|c| c.1),
        },
        contents_failed: left,
        contents_bytes: i.measured_bytes,
        reasons: not_run_reasons(&i.result),
        detail: match &i.result {
            ItemResult::Skipped(_)
            | ItemResult::Rejected(_)
            | ItemResult::Failed(_)
            | ItemResult::NotRecycled(_) => i.result.detail(),
            _ => None,
        },
        disk_freed: i.disk_freed,
        bin_overflowed: i.bin_overflowed(),
    }
}

// ---- helpers ----------------------------------------------------------------------------------

fn rejected_message(reason: &RejectedRequest) -> String {
    match reason {
        RejectedRequest::UnknownPlan => "ese plan no existe o ya se ejecutó".to_owned(),
        RejectedRequest::UnknownCandidate(id) => format!("el candidato {id} no está en el plan"),
        RejectedRequest::PermanentNotSelected(id) => {
            format!("el candidato {id} está en borrado definitivo pero no está elegido")
        }
        RejectedRequest::PermanentNotOffered(id) => {
            format!("el candidato {id} no admite borrado definitivo")
        }
        RejectedRequest::PermanentInUnattended => {
            "una limpieza desatendida nunca borra de forma definitiva".to_owned()
        }
        RejectedRequest::EmptySelection => "no se eligió ningún candidato".to_owned(),
    }
}

fn confirm_error(error: ConfirmError) -> IpcError {
    match error {
        ConfirmError::Rejected(reason) => IpcError::rejected(rejected_message(&reason)),
        ConfirmError::Busy => IpcError::busy("hay otra limpieza en curso"),
        ConfirmError::Lock(error) => IpcError::failed(error.to_string()),
    }
}

pub(super) fn plan_id_arg(value: &str) -> IpcResult<PlanId> {
    let text = validate::text("plan_id", value, validate::MAX_PLAN_ID_CHARS)?;
    Ok(PlanId::from_ui(text))
}

pub(super) fn stored_plan(state: &AppState, plan_id: &PlanId) -> IpcResult<CleanupPlan> {
    state
        .plans
        .get(plan_id)
        .ok_or_else(|| IpcError::rejected(rejected_message(&RejectedRequest::UnknownPlan)))
}

/// Runs `body` with an engine over the backend's parts and the shared plans.
fn with_cleaner<T>(state: &AppState, body: impl FnOnce(&Cleaner<'_>) -> T) -> IpcResult<T> {
    with_cleaner_on(state, None, body)
}

/// [`with_cleaner`], with the removable drive the user confirmed by name, when there is one.
fn with_cleaner_on<T>(
    state: &AppState,
    grant: Option<RemovableGrant>,
    body: impl FnOnce(&Cleaner<'_>) -> T,
) -> IpcResult<T> {
    let lock = state.backend.lock().map_err(IpcError::failed)?;
    let mut body = Some(body);
    let mut out = None;
    let mut run = |executor: &dyn spacewise_cleaner::engine::Executor| {
        if let Some(body) = body.take() {
            let cleaner = Cleaner::with_plans(
                lock,
                state.backend.oplog(),
                executor,
                Arc::clone(&state.plans),
            );
            out = Some(body(&cleaner));
        }
    };
    match grant {
        Some(grant) => state.backend.with_removable_executor(grant, &mut run),
        None => state.backend.with_executor(&mut run),
    }
    .map_err(IpcError::failed)?;
    out.ok_or_else(IpcError::internal)
}

/// Takes the cleanup mutex without waiting and runs `body`; `Busy` when another cleanup holds it.
/// An abandoned mutex is taken and noted in the log (REQ-078).
pub(super) fn with_mutex<T>(
    state: &AppState,
    body: impl FnOnce(&CleanupGuard<'_>) -> IpcResult<T>,
) -> IpcResult<T> {
    with_backend_mutex(state.backend.as_ref(), body)
}

/// [`with_mutex`] without the rest of the state, for a thread of its own (an update holds it from
/// the download to the installer).
pub(crate) fn with_backend_mutex<T>(
    backend: &dyn CleanupBackend,
    body: impl FnOnce(&CleanupGuard<'_>) -> IpcResult<T>,
) -> IpcResult<T> {
    let lock = backend.lock().map_err(IpcError::failed)?;
    match lock
        .try_acquire()
        .map_err(|e| IpcError::failed(e.to_string()))?
    {
        TryAcquire::Busy => Err(IpcError::busy("hay otra limpieza en curso")),
        TryAcquire::Acquired(guard) => {
            if guard.was_abandoned() {
                let note = OpRecord::note(
                    "mutex_abandoned",
                    Some("the previous cleanup died without releasing the mutex".to_owned()),
                );
                if let Err(error) = backend.oplog().append(&guard, &note) {
                    tracing::warn!(%error, "no se pudo anotar el mutex abandonado");
                }
            }
            body(&guard)
        }
    }
}

/// Whether a cleanup is running, here or in another process (REQ-078).
pub(crate) fn is_busy(state: &AppState) -> IpcResult<bool> {
    if state.lock_cleanup_run().is_some() {
        return Ok(true);
    }
    match with_mutex(state, |_| Ok(())) {
        Ok(()) => Ok(false),
        Err(e) if e.code == super::error::ErrorCode::Busy => Ok(true),
        Err(e) => Err(e),
    }
}

/// Marks a cleanup as running in this process until dropped.
pub(crate) struct RunSlot<'a> {
    state: &'a AppState,
}

impl<'a> RunSlot<'a> {
    pub(super) fn take(state: &'a AppState, token: &CancelToken) -> IpcResult<Self> {
        Self::take_as(state, RunKind::Cleanup, token)
    }

    /// [`RunSlot::take`] for another kind of work: closing the window treats each one its way.
    pub(crate) fn take_as(
        state: &'a AppState,
        kind: RunKind,
        token: &CancelToken,
    ) -> IpcResult<Self> {
        let mut slot = state.lock_cleanup_run();
        if slot.is_some() {
            return Err(IpcError::busy("hay otra limpieza en curso"));
        }
        *slot = Some(Running {
            kind,
            cancel: token.clone(),
        });
        Ok(Self { state })
    }
}

impl Drop for RunSlot<'_> {
    fn drop(&mut self) {
        *self.state.lock_cleanup_run() = None;
    }
}

// ---- build_preview ----------------------------------------------------------------------------

/// Root of the rule pattern that matches `path`: what the engine revalidates the item against.
fn rule_root(
    resolver: &Resolver<'_>,
    rule: &Rule,
    path: &str,
    rule_env: &crate::platform::RuleEnv,
) -> Option<String> {
    let upcase = (rule_env.upcase)();
    let short = (rule_env.short_names)();
    let normalized = normalize(path, upcase.as_ref(), short.as_ref()).ok()?;
    rule.path_patterns.iter().find_map(|pattern| {
        let matcher = resolver.resolve(pattern).ok()?;
        matcher
            .is_match(&normalized)
            .then(|| matcher.root().as_str().to_owned())
    })
}

/// Whether nothing is at `path` any more. Asked with the `\\?\` prefix, which has no limit of 260
/// characters; anything that cannot be told is not "gone".
pub(super) fn is_gone(path: &str) -> bool {
    let long = if path.as_bytes().get(1) == Some(&b':') {
        format!(r"\\?\{path}")
    } else {
        path.to_owned()
    };
    matches!(std::fs::symlink_metadata(long), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// Why a candidate does not enter a plan, before looking for its tool: it is no longer on the
/// disk, or a tool would empty its folder whole although something inside must stay (the tool
/// knows nothing of exclusions nor of protected entries). For a tool, `protected_entries` are only
/// places: a protected name that a package brings (`.git`, `.env`) is the content of the tool.
pub(super) fn left_out_reason(candidate: &Candidate, rule: &Rule) -> Option<&'static str> {
    if is_gone(&candidate.path) {
        return Some("missing");
    }
    // Without a tool, the engine goes entry by entry and leaves those in place.
    rule.program?;
    if !candidate.excluded_entries.is_empty() {
        Some("excluded_inside")
    } else if candidate.protected_entries.is_empty() {
        None
    } else {
        Some("protected_inside")
    }
}

fn plan_error(error: &PlanError) -> IpcError {
    match error {
        PlanError::Identity(_) => IpcError::failed(
            "no se pudo leer un elemento de la vista previa (¿ya no existe o está en la nube?)",
        ),
        _ => IpcError::rejected(format!("candidato no admitido en un plan: {error}")),
    }
}

/// `build_preview(scan_id, candidate_ids)`: stores a plan built from the scan tree and returns
/// its id with the listing the user confirms (REQ-026). Nothing on disk changes.
///
/// # Errors
/// `InvalidArgument` (empty, repeated or too many ids), `Rejected` (not the live scan, REQ-084),
/// `NotFound` (unknown candidate), `Rejected` (not executable), `Failed`. A candidate that is no
/// longer there, whose tool is missing or whose tool would clean something that must stay is not
/// an error: it is left out and listed in `skipped`. One inside the folder of
/// another one of the plan is listed in `contained` and counts once (REQ-031 of 0.4).
pub fn build_preview(
    state: &AppState,
    scan_id: u64,
    candidate_ids: &[u32],
) -> IpcResult<PreviewDto> {
    let ids = validate::id_list("candidate_ids", candidate_ids, validate::MAX_PREVIEW_IDS)?;
    if ids.is_empty() {
        return Err(IpcError::invalid("no se eligió ningún candidato"));
    }
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(IpcError::invalid("hay candidatos repetidos"));
    }
    // REQ-084: only the live scan of this session can originate a cleanup.
    let loaded: Arc<Loaded> = super::scan::require_live_scan(state, scan_id)?;
    // Read before the list and the exclusions: a plan built while they change is not stored.
    let generation = state.plans.generation();
    let report = loaded.report();
    // REQ-097: a candidate under an exclusion saved after the scan leaves the preview.
    let patterns = state.lock_settings().settings.exclusions.clone();
    let excluded = loaded.exclusion_env.matcher(&patterns);
    let ids: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|&id| {
            excluded.is_empty()
                || report
                    .candidates
                    .get(id as usize)
                    .is_none_or(|c| !excluded.is_excluded(&c.path))
        })
        .collect();
    if ids.is_empty() {
        return Err(IpcError::rejected(
            "los candidatos elegidos están en rutas excluidas",
        ));
    }
    let ids = ids.as_slice();
    let rules =
        load_embedded().map_err(|e| IpcError::failed(format!("reglas no disponibles: {}", e.0)))?;

    let mut builder = PlanBuilder::new();
    // Candidate id of each item the builder takes, in order: a skipped candidate adds none.
    let mut planned: Vec<u32> = Vec::with_capacity(ids.len());
    let mut skipped: Vec<PreviewSkippedDto> = Vec::new();
    let mut contained: Vec<PreviewContainedDto> = Vec::new();
    let mut source: Option<PlanSource> = None;
    // Commands a configuration file would stop now: shown as blocked, with the reason.
    let mut blocked: BTreeMap<u32, String> = BTreeMap::new();
    let outcome = with_rule_resolver(
        state.platform.as_ref(),
        &loaded.settings,
        |resolver, rule_env| -> IpcResult<()> {
            // First what can enter: a tool that is not here neither runs nor holds anything.
            let mut entering: BTreeMap<usize, (u32, &Rule, Option<LaunchPlan>)> = BTreeMap::new();
            let mut order: Vec<usize> = Vec::with_capacity(ids.len());
            for &id in ids {
                let candidate = report
                    .candidates
                    .get(id as usize)
                    .ok_or_else(|| IpcError::not_found(format!("el candidato {id} no existe")))?;
                if candidate.actionability != Actionability::Executable {
                    return Err(IpcError::rejected(format!(
                        "el candidato {id} no se puede limpiar desde la app"
                    )));
                }
                let rule = rules
                    .active()
                    .find(|r| r.id == candidate.rule_id)
                    .ok_or_else(|| IpcError::rejected("la regla del candidato no está activa"))?;
                let reason = left_out_reason(candidate, rule).or_else(|| {
                    // The scan says what the folder of the candidate holds; the other folders of
                    // its tool are read now. The engine reads them all again before the launch.
                    rule.program?;
                    let kept = kept_in_other_folders(
                        &rule_env.protected,
                        excluded.set(),
                        (
                            (rule_env.upcase)().as_ref(),
                            (rule_env.short_names)().as_ref(),
                        ),
                        rule_env.env.as_ref(),
                        &rule.id,
                        &|| false,
                    )?;
                    match kept {
                        KeptInside::Excluded => Some("excluded_inside"),
                        KeptInside::Protected => Some("protected_inside"),
                        KeptInside::Unreadable => None,
                    }
                });
                if let Some(reason) = reason {
                    tracing::info!(rule = %rule.id, reason, "regla saltada en la vista previa");
                    skipped.push(PreviewSkippedDto {
                        candidate_id: id,
                        rule_id: rule.id.clone(),
                        reason,
                        tool: String::new(),
                    });
                    continue;
                }
                let launch = if let Some(tool) = rule.program {
                    let argv = argv_for(rule, &candidate.path);
                    let preview = state
                        .backend
                        .preview_command(tool_name(tool), &argv)
                        .map_err(|e| IpcError::rejected(e.to_string()))?;
                    match preview {
                        Preview::Ready(launch) => Some(launch),
                        // The tool is not on this computer: this rule is left out, with its reason,
                        // and the rest of the review still opens.
                        Preview::Guide(reason) => {
                            tracing::info!(rule = %rule.id, reason = %reason.0, "regla saltada en la vista previa");
                            skipped.push(PreviewSkippedDto {
                                candidate_id: id,
                                rule_id: rule.id.clone(),
                                reason: "tool_not_found",
                                tool: missing(tool, &argv)
                                    .unwrap_or_else(|| tool_name(tool).to_owned()),
                            });
                            continue;
                        }
                    }
                } else {
                    None
                };
                entering.insert(id as usize, (id, rule, launch));
                order.push(id as usize);
            }
            let layout = report.plan_layout(&order);
            let candidates: Vec<&Candidate> = layout
                .run
                .iter()
                .filter_map(|&i| report.candidates.get(i))
                .collect();
            let (files, sizes) = PlanSource::new(
                scan_id,
                &loaded.tree,
                rule_env.links.as_ref(),
                layout.estimate_inputs(&report.candidates),
                &candidates,
            );
            source = Some(files);
            for (&index, size) in layout.run.iter().zip(sizes) {
                let (Some(candidate), Some((id, rule, launch))) =
                    (report.candidates.get(index), entering.get(&index))
                else {
                    return Err(IpcError::internal());
                };
                let item = if let Some(launch) = launch {
                    if let Some(b) = &launch.blocked {
                        blocked.insert(*id, b.to_string());
                    }
                    builder.add_command(candidate, launch)
                } else {
                    let root =
                        rule_root(resolver, rule, &candidate.path, rule_env).ok_or_else(|| {
                            IpcError::rejected("la ruta del candidato no cuadra con su regla")
                        })?;
                    builder.add_file_probing(candidate, &root)
                }
                .map_err(|e| plan_error(&e))?;
                builder.set_size(item, size.on_disk);
                planned.push(*id);
            }
            let id_of = |index: usize| entering.get(&index).map(|(id, ..)| *id);
            contained = layout
                .contained
                .iter()
                .filter_map(|&(inner, outer)| {
                    Some(PreviewContainedDto {
                        candidate_id: id_of(inner)?,
                        inside: id_of(outer)?,
                    })
                })
                .collect();
            Ok(())
        },
    );
    outcome?;

    let mut items = builder.build();
    // REQ-050: what goes inside another cleanup keeps its own limit. If its rule does not offer
    // permanent delete, the folder that holds it only goes to the Recycle Bin.
    for (item, id) in items.iter_mut().zip(&planned) {
        item.permanent_allowed &= !contained.iter().any(|c| {
            c.inside == *id
                && report
                    .candidates
                    .get(c.candidate_id as usize)
                    .is_none_or(|inner| !inner.permanent_delete_allowed)
        });
    }
    let dto_items: Vec<PreviewItemDto> = items
        .iter()
        .zip(&planned)
        .map(|(item, &candidate_id)| PreviewItemDto {
            id: item.id,
            candidate_id,
            rule_id: item.rule_id.clone(),
            path: item.path.clone(),
            size_on_disk: item.size_on_disk,
            action: action_token(item.default_action()),
            permanent_allowed: item.permanent_allowed,
            command: item.command.as_ref().map(|c| {
                let (verification, reason) = match blocked.get(&candidate_id) {
                    Some(reason) => ("blocked", Some(reason.clone())),
                    None => verification_dto(&c.verification),
                };
                PreviewCommandDto {
                    command_line: c.command_line.clone(),
                    manual_line: c.manual_line.clone(),
                    tool: c.program.clone(),
                    exe: c.exe.clone(),
                    verification,
                    reasons: reasons_dto(reason.as_deref()),
                    reason,
                    sha256: c.sha256.clone(),
                }
            }),
        })
        .collect();
    let total_bytes = dto_items.iter().map(|i| i.size_on_disk).sum();
    // Every chosen candidate was skipped: the review still opens to say why, but there is no
    // plan to store and nothing can be confirmed (an empty id names no plan).
    let plan_id = if items.is_empty() {
        String::new()
    } else {
        let id = state
            .plans
            .insert_if_current(generation, items)
            .ok_or_else(|| {
                IpcError::rejected("las carpetas excluidas cambiaron mientras se preparaba")
            })?;
        if let Some(source) = source {
            state.plan_files.remember(id.clone(), source);
        }
        id.to_string()
    };
    Ok(PreviewDto {
        plan_id,
        items: dto_items,
        total_bytes,
        skipped,
        contained,
    })
}

// ---- dry_run, run_cleanup, cancel -------------------------------------------------------------

/// `dry_run(plan_id)`: the same report as a real run over every item of the plan that can run,
/// touching and launching nothing; the plan stays stored for the real run (REQ-027).
///
/// # Errors
/// `Rejected` (unknown plan), `Busy`, `Failed`.
pub fn dry_run(state: &AppState, plan_id: &str) -> IpcResult<CleanReportDto> {
    let id = plan_id_arg(plan_id)?;
    let plan = stored_plan(state, &id)?;
    let all: Vec<u32> = plan
        .items
        .iter()
        .filter(|i| i.command.as_ref().is_none_or(|c| !c.blocked))
        .map(|i| i.id)
        .collect();
    let cancel = CancelToken::new();
    let report = with_cleaner(state, |cleaner| {
        cleaner.confirm(
            &ConfirmRequest {
                plan_id: id.as_str(),
                candidate_ids: &all,
                permanent_ids: &[],
                permanent_confirmed: false,
                dry_run: true,
                unattended: false,
            },
            &cancel,
        )
    })?
    .map_err(confirm_error)?;
    Ok(clean_report_dto(&report, GainDto::NONE))
}

/// [`run_cleanup_notify`] without the progress.
#[cfg(test)]
pub fn run_cleanup(
    state: &AppState,
    plan_id: &str,
    candidate_ids: &[u32],
    permanent_ids: &[u32],
) -> IpcResult<CleanReportDto> {
    run_cleanup_notify(
        state,
        plan_id,
        candidate_ids,
        permanent_ids,
        &|_| {},
        &|_| {},
    )
}

/// `run_cleanup(plan_id, candidate_ids, permanent_ids)`: runs the chosen candidates of a stored
/// plan. With a non-empty `permanent_ids` it opens the native second confirmation of REQ-050
/// first (number and size from the plan); without the ticked box and the primary button nothing
/// runs. The permanent flag reaches the engine only after that dialog. `progress` hears each item
/// before it starts and `output` what its tool prints; the free space of the drive is read before
/// and after the run.
///
/// # Errors
/// `InvalidArgument` (sizes), `Rejected` (the order does not match the plan), `Busy` (another
/// cleanup holds the mutex, REQ-078), `Cancelled` (the dialog was cancelled), `Failed`.
pub fn run_cleanup_notify(
    state: &AppState,
    plan_id: &str,
    candidate_ids: &[u32],
    permanent_ids: &[u32],
    progress: &dyn Fn(&CleanupProgressEvent),
    output: &dyn Fn(&CleanupOutputEvent),
) -> IpcResult<CleanReportDto> {
    let id = plan_id_arg(plan_id)?;
    let chosen_ids = validate::id_list("candidate_ids", candidate_ids, validate::MAX_PREVIEW_IDS)?;
    let permanent = validate::id_list("permanent_ids", permanent_ids, validate::MAX_PREVIEW_IDS)?;
    if chosen_ids.is_empty() {
        return Err(IpcError::invalid("no se eligió ningún candidato"));
    }
    // A run in progress has already consumed its plan: say "busy", not "unknown plan".
    if state.lock_cleanup_run().is_some() {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    let plan = stored_plan(state, &id)?;

    let mut permanent_confirmed = false;
    if !permanent.is_empty() {
        let (count, bytes) = check_permanent(&plan, chosen_ids, permanent)?;
        // The dialog is not shown while another cleanup runs: the answer would be wasted.
        if is_busy(state)? {
            return Err(IpcError::busy("hay otra limpieza en curso"));
        }
        if !native_confirm::confirm_permanent_delete(
            state.dialog.as_ref(),
            state.lock_settings().settings.language,
            count,
            bytes,
        ) {
            return Err(IpcError::cancelled(
                "se canceló la confirmación del borrado definitivo; no se borró nada",
            ));
        }
        permanent_confirmed = true;
    }

    // A removable drive is cleaned only after a native confirmation that names it, and only
    // while it is still the drive of the preview (REQ-098).
    let grant = removable_grant(state, &plan, chosen_ids)?;

    let cancel = CancelToken::new();
    let _slot = RunSlot::take(state, &cancel)?;
    let drive = single_drive(&plan, chosen_ids);
    let free = || drive.and_then(|letter| state.platform.free_bytes(letter));
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let observer = |start: &ItemStart<'_>| {
        progress(&CleanupProgressEvent {
            plan_id: id.as_str().to_owned(),
            done: count(start.done),
            total: count(start.total),
            id: start.item.id,
            rule_id: start.item.rule_id.clone(),
            finished: start.previous.map(clean_item_dto),
        });
    };
    // Free space of the drive of the tool that runs, read when it started.
    let base = Cell::new((None, None));
    let live = |item: &PlannedItem, update: &LiveUpdate<'_>| {
        let free = drive_of(&item.path).and_then(|letter| state.platform.free_bytes(letter));
        if base.get().0 != Some(item.id) {
            base.set((Some(item.id), free));
        }
        output(&CleanupOutputEvent {
            plan_id: id.as_str().to_owned(),
            id: item.id,
            lines: update.lines.to_vec(),
            freed: free
                .zip(base.get().1)
                .map(|(now, then)| now.saturating_sub(then)),
        });
    };
    // Free space and Recycle Bin of each item's own drive, read right before and right after it
    // (0.4.1). The bin of each drive is looked up once.
    let roots = RefCell::new(std::collections::HashMap::new());
    let meter = |path: &str| {
        let letter = drive_of(path)?;
        let free = state.platform.free_bytes(letter)?;
        let bin = roots
            .borrow_mut()
            .entry(letter)
            .or_insert_with(|| {
                bin_root(state, &letter.to_string())
                    .ok()
                    .flatten()
                    .map(|(root, _)| root)
            })
            .as_ref()
            .and_then(|root| state.backend.recycle_bin().query(root).ok())
            .map(|info| info.bytes);
        Some(DriveReading { free, bin })
    };
    // A folder in use goes in part: what went is measured with the scan of the plan, if it is
    // still the live one (REQ-010).
    let origin = state.plan_files.origin(state, &id);
    let sizer = |item: u32, sent: &[PathBuf]| {
        let (loaded, node_of) = origin.as_ref()?;
        let node = node_of(item)?;
        Some(scan_bytes_at(
            (&SystemUpCase, &SystemShortNames),
            &loaded.tree,
            node,
            sent,
        ))
    };
    let before = free();
    let report = with_cleaner_on(state, grant, |cleaner| {
        cleaner.confirm_observed(
            &ConfirmRequest {
                plan_id: id.as_str(),
                candidate_ids: chosen_ids,
                permanent_ids: permanent,
                permanent_confirmed,
                dry_run: false,
                unattended: false,
            },
            &cancel,
            Some(&observer),
            Some(&sizer),
            Some(&meter),
            Some(&live),
        )
    })?
    .map_err(confirm_error)?;
    let ran = |matches: fn(&ItemResult) -> bool| report.items.iter().any(|i| matches(&i.result));
    let deleted = ran(|r| matches!(r, ItemResult::Freed { .. }));
    let unsized_too = ran(|r| {
        matches!(
            r,
            ItemResult::CommandRan { .. } | ItemResult::PartiallyFreed { .. }
        )
    }) || report.items.iter().any(stopped_after_freeing);
    let gain = GainDto::of(
        before,
        free(),
        deleted.then(|| report.freed_bytes()),
        unsized_too,
    );
    Ok(clean_report_dto(&report, gain))
}

/// The drive letter of a path of a plan.
fn drive_of(path: &str) -> Option<char> {
    path.chars()
        .next()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_uppercase())
}

/// The drive of the chosen file items when it is removable: asks the native confirmation that
/// names it and returns the grant for that drive with the volume serial the preview read
/// (REQ-098). `None` when every item is on a fixed drive. A removable drive without an active
/// Recycle Bin, or a plan spread over several removable drives, is refused before any dialog.
fn removable_grant(
    state: &AppState,
    plan: &CleanupPlan,
    chosen_ids: &[u32],
) -> IpcResult<Option<RemovableGrant>> {
    let volumes = state.platform.volumes();
    let mut grant: Option<RemovableGrant> = None;
    let (mut count, mut bytes) = (0_u64, 0_u64);
    for id in chosen_ids {
        let Some(item) = plan.items.get(*id as usize) else {
            continue;
        };
        let Some(identity) = item.identity else {
            continue;
        };
        let Some(letter) = item.path.chars().next().map(|c| c.to_ascii_uppercase()) else {
            continue;
        };
        let Some(volume) = volumes.iter().find(|v| v.letter == letter) else {
            continue;
        };
        if !volume.class.is_removable() {
            continue;
        }
        if volume.class != VolumeClass::RemovableWithBin {
            return Err(IpcError::rejected(format!(
                "el disco {letter}: es extraíble y no tiene una Papelera activa; no se limpia"
            )));
        }
        let this = RemovableGrant {
            letter,
            volume_serial: identity.volume_serial,
        };
        match grant {
            None => grant = Some(this),
            Some(g) if g == this => {}
            Some(_) => {
                return Err(IpcError::rejected(
                    "los elementos están en más de un disco extraíble",
                ));
            }
        }
        count += 1;
        bytes = bytes.saturating_add(item.size_on_disk);
    }
    let Some(grant) = grant else {
        return Ok(None);
    };
    if is_busy(state)? {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    let label = volumes
        .iter()
        .find(|v| v.letter == grant.letter)
        .map(|v| v.label.clone())
        .unwrap_or_default();
    if !native_confirm::confirm_removable_cleanup(
        state.dialog.as_ref(),
        state.lock_settings().settings.language,
        grant.letter,
        &label,
        count,
        bytes,
    ) {
        return Err(IpcError::cancelled(format!(
            "se canceló la confirmación del disco {}:; no se limpió nada",
            grant.letter
        )));
    }
    Ok(Some(grant))
}

/// The checks of the engine, ahead of the dialog so a bad order never shows one. Returns the
/// number of permanent items and their size, both from the stored plan.
fn check_permanent(
    plan: &CleanupPlan,
    chosen_ids: &[u32],
    permanent: &[u32],
) -> IpcResult<(u64, u64)> {
    let chosen: BTreeSet<u32> = chosen_ids.iter().copied().collect();
    for id in &chosen {
        if plan.items.get(*id as usize).is_none() {
            return Err(IpcError::rejected(rejected_message(
                &RejectedRequest::UnknownCandidate(*id),
            )));
        }
    }
    let permanent: BTreeSet<u32> = permanent.iter().copied().collect();
    let mut bytes = 0_u64;
    for id in &permanent {
        if !chosen.contains(id) {
            return Err(IpcError::rejected(rejected_message(
                &RejectedRequest::PermanentNotSelected(*id),
            )));
        }
        match plan.items.get(*id as usize) {
            Some(item) if item.permanent_allowed => {
                bytes = bytes.saturating_add(item.size_on_disk);
            }
            _ => {
                return Err(IpcError::rejected(rejected_message(
                    &RejectedRequest::PermanentNotOffered(*id),
                )));
            }
        }
    }
    Ok((permanent.len() as u64, bytes))
}

/// `cancel_cleanup`: the item in progress finishes, the rest does not start.
///
/// # Errors
/// `NotFound` when no cleanup runs in this process.
pub fn cancel_cleanup(state: &AppState) -> IpcResult<()> {
    match state.lock_cleanup_run().as_ref() {
        Some(running) => {
            running.cancel.cancel();
            Ok(())
        }
        None => Err(IpcError::not_found("no hay una limpieza en curso")),
    }
}

/// `get_cleanup_busy`: another cleanup (this app or `spacewise-cli`) holds the mutex (REQ-078).
///
/// # Errors
/// `Failed` when the mutex cannot be used.
pub fn get_cleanup_busy(state: &AppState) -> IpcResult<bool> {
    is_busy(state)
}

// ---- confirm_unknown_tool ---------------------------------------------------------------------

/// `confirm_unknown_tool(plan_id, tool_id)`: `tool_id` is the id of a command item of the plan.
/// The path, the hash and the reason come from the stored plan; the native dialog opens with
/// «Cancelar» as default and the approval is saved, bound to that hash, only if the user accepts
/// (REQ-076).
///
/// # Errors
/// `Rejected` (unknown plan or tool, or the tool does not ask for approval), `Cancelled` (the
/// dialog was cancelled: nothing is saved), `Failed`.
pub fn confirm_unknown_tool(state: &AppState, plan_id: &str, tool_id: u32) -> IpcResult<()> {
    let id = plan_id_arg(plan_id)?;
    let plan = stored_plan(state, &id)?;
    let command = plan
        .items
        .get(tool_id as usize)
        .and_then(|item| item.command.as_ref())
        .ok_or_else(|| IpcError::rejected("esa herramienta no está en el plan"))?;
    let VerificationStatus::Unknown { reason } = &command.verification else {
        return Err(IpcError::rejected(
            "esa herramienta no pide una aprobación manual",
        ));
    };
    let (Some(sha256), Some(digest)) = (
        command.sha256.as_deref(),
        command.sha256.as_deref().and_then(parse_hex),
    ) else {
        return Err(IpcError::rejected("esa herramienta no tiene un SHA-256"));
    };
    let language = state.lock_settings().settings.language;
    if !native_confirm::confirm_unknown_tool(
        state.dialog.as_ref(),
        language,
        &command.exe,
        sha256,
        reason,
    ) {
        return Err(IpcError::cancelled(
            "se canceló la aprobación; la herramienta no se aprobó",
        ));
    }
    state
        .backend
        .approvals()
        .approve(
            &digest,
            Some(ApprovalInfo {
                path: command.exe.clone(),
                approved_at_ms: super::cleaned::now_ms(),
            }),
        )
        .map_err(|e| IpcError::failed(format!("no se pudo guardar la aprobación: {e}")))
}

/// A tool the user allowed, as Settings lists it (REQ-013 of 0.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovedToolDto {
    /// Names the permission: the one `revoke_approved_tool` accepts.
    pub id: String,
    /// Where the tool was when it was allowed; absent for permissions given before the 0.4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// When, in milliseconds since the Unix epoch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_at_ms: Option<u64>,
}

/// `list_approved_tools`: the tools the user allowed.
///
/// # Errors
/// `Failed`: the list is there and cannot be read. It is never shown as empty.
pub fn list_approved_tools(state: &AppState) -> IpcResult<Vec<ApprovedToolDto>> {
    let list = state
        .backend
        .approvals()
        .list()
        .map_err(|e| IpcError::failed(format!("no se pudieron leer los permisos: {e}")))?;
    Ok(list
        .into_iter()
        .map(|approval| {
            let (path, approved_at_ms) = approval
                .info
                .map_or((None, None), |i| (Some(i.path), Some(i.approved_at_ms)));
            ApprovedToolDto {
                id: hex(&approval.digest),
                path,
                approved_at_ms,
            }
        })
        .collect())
}

/// `revoke_approved_tool(approval_id)`: withdraws a permission of the list. It can only take
/// permissions away, so it needs no native confirmation. A stored plan does not keep it: the
/// permission is read again when the tool is launched.
///
/// # Errors
/// `InvalidArgument` (not an id of the list), `NotFound` (already withdrawn), `Failed` (the list
/// cannot be read or written; it stays as it was).
pub fn revoke_approved_tool(state: &AppState, approval_id: &str) -> IpcResult<()> {
    let text = validate::text("approval_id", approval_id, 64)?;
    let digest =
        parse_hex(text).ok_or_else(|| IpcError::invalid("ese permiso no es un identificador"))?;
    match state.backend.approvals().revoke(&digest) {
        Ok(true) => Ok(()),
        Ok(false) => Err(IpcError::not_found("ese permiso ya no está")),
        Err(e) => Err(IpcError::failed(format!(
            "no se pudo retirar el permiso: {e}"
        ))),
    }
}

// ---- Recycle Bin ------------------------------------------------------------------------------

/// The bin of a listed local drive with its label; `None` when it has none of its own.
fn bin_root(state: &AppState, letter: &str) -> IpcResult<Option<(BinRoot, String)>> {
    let letter = validate::drive_letter(letter)?;
    let volumes = state.platform.volumes();
    let Some(volume) = volumes.iter().find(|v| v.letter == letter) else {
        return Ok(None);
    };
    let serial = state.backend.recycle_bin().serial(letter);
    Ok(serial
        .and_then(|serial| BinRoot::of(volume, serial))
        .map(|root| (root, volume.label.clone())))
}

/// `get_recycle_bin(letter)`: size of the Recycle Bin of a drive; `None` when the drive has none
/// or it cannot be read, so the screen never shows a false 0.
///
/// # Errors
/// `InvalidArgument` (not a drive letter).
pub fn get_recycle_bin(state: &AppState, letter: &str) -> IpcResult<Option<RecycleBinDto>> {
    Ok(bin_root(state, letter)?.and_then(|(root, _)| {
        let bin = state.backend.recycle_bin();
        let info = bin.query(&root).ok()?;
        Some(RecycleBinDto {
            bytes: info.bytes,
            items: info.items,
            capacity: bin.capacity(&root),
        })
    }))
}

/// `empty_recycle_bin(letter)`: the bin of that drive and no other, as its own step with its own
/// native confirmation, which names the drive (REQ-029; REQ-012 of 0.4). The serial of the drive
/// is read before asking and checked again with the cleanup mutex held, and the bin must hold no
/// more than the dialog said.
///
/// # Errors
/// `InvalidArgument` (not a drive letter), `Rejected` (no bin of its own, the letter passed to
/// another disk or the bin grew meanwhile), `Busy`, `Cancelled` (dialog), `Failed`.
pub fn empty_recycle_bin(state: &AppState, letter: &str) -> IpcResult<EmptiedBinDto> {
    let (root, label) = bin_root(state, letter)?
        .ok_or_else(|| IpcError::rejected("ese disco no tiene una Papelera propia"))?;
    if is_busy(state)? {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    let bin = state.backend.recycle_bin();
    let shown = bin
        .query(&root)
        .map_err(|e| IpcError::failed(format!("no se pudo leer la Papelera: {e}")))?;
    if !native_confirm::confirm_empty_bin(
        state.dialog.as_ref(),
        state.lock_settings().settings.language,
        root.letter(),
        &label,
        shown.items,
        shown.bytes,
    ) {
        return Err(IpcError::cancelled(
            "se canceló la confirmación; la Papelera no se vació",
        ));
    }
    // Closing the window asks and waits: Windows cannot be told to stop half way.
    let _slot = RunSlot::take(state, &CancelToken::new())?;
    let lock = state.backend.lock().map_err(IpcError::failed)?;
    let cleaner = Cleaner::with_plans(
        lock,
        state.backend.oplog(),
        &NoExecutor,
        Arc::clone(&state.plans),
    );
    let free = || state.platform.free_bytes(root.letter());
    let before = free();
    match cleaner.empty_recycle_bin(bin, &root, Some(shown)) {
        Ok(done) => Ok(EmptiedBinDto {
            bytes: done.bytes,
            items: done.items,
            gain: GainDto::of(
                before,
                free(),
                (done.items > 0).then_some(done.bytes),
                false,
            ),
        }),
        Err(EmptyBinError::DriveChanged) => Err(IpcError::rejected(format!(
            "el disco {}: ya no es el mismo; no se borró nada",
            root.letter()
        ))),
        Err(EmptyBinError::Grew) => Err(IpcError::rejected(
            "la Papelera cambió desde la pregunta; no se borró nada",
        )),
        Err(EmptyBinError::Busy) => Err(IpcError::busy("hay otra limpieza en curso")),
        Err(EmptyBinError::NotConfirmed) => Err(IpcError::internal()),
        Err(EmptyBinError::Lock(e)) => Err(IpcError::failed(e.to_string())),
        Err(EmptyBinError::Failed(code)) => Err(IpcError::failed(format!(
            "Windows no pudo vaciar la Papelera (0x{code:08X})"
        ))),
    }
}

// ---- operations log ---------------------------------------------------------------------------

/// The text of a log file. A line cut in the middle of a letter (a full disk) does not hide the
/// rest: its bytes are replaced, and its reader skips it because it is not JSON.
pub(super) fn read_log_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_LOG_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// `export_oplog`: no arguments. Rust opens the native «Guardar como» and writes the log, oldest
/// first, where the user picks; nothing about the destination travels over the IPC (REQ-034).
///
/// # Errors
/// `Busy`, `InvalidArgument` (the user picked the log folder itself), `Failed`.
pub fn export_oplog(state: &AppState) -> IpcResult<ExportDto> {
    let language = state.lock_settings().settings.language;
    let chosen = state
        .save
        .choose(EXPORT_NAME, language)
        .map_err(|e| IpcError::failed(format!("no se pudo abrir «Guardar como»: {e}")))?;
    let Some(target) = chosen else {
        return Ok(ExportDto {
            exported: false,
            lines: 0,
        });
    };
    let log = state.backend.oplog();
    if let Some(parent) = target.parent()
        && same_path(parent, log.dir())
    {
        return Err(IpcError::invalid(
            "no se puede exportar dentro de la carpeta del propio registro",
        ));
    }
    with_mutex(state, |_guard| {
        let mut out = File::create(&target)
            .map_err(|e| IpcError::failed(format!("no se pudo crear el archivo: {e}")))?;
        let mut lines = 0_u64;
        for n in (0..MAX_FILES).rev() {
            let Some(text) = read_log_file(&log.file_path(n)) else {
                continue;
            };
            lines += text.lines().filter(|l| !l.trim().is_empty()).count() as u64;
            out.write_all(text.as_bytes())
                .map_err(|e| IpcError::failed(format!("no se pudo escribir: {e}")))?;
        }
        out.flush()
            .map_err(|e| IpcError::failed(format!("no se pudo escribir: {e}")))?;
        Ok(ExportDto {
            exported: true,
            lines,
        })
    })
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

#[cfg(test)]
mod item_dto_tests {
    use super::*;

    fn report_of(results: Vec<ItemResult>) -> CleanReport {
        let items = results
            .into_iter()
            .enumerate()
            .map(|(i, result)| ItemReport {
                candidate_id: u32::try_from(i).unwrap_or(0),
                rule_id: "r".to_owned(),
                path: r"C:\Users\user\x".to_owned(),
                size_on_disk: 10,
                action: PlannedAction::Command,
                command_line: None,
                result,
                measured_bytes: None,
                disk_freed: None,
                bin_grew: None,
            })
            .collect();
        CleanReport {
            plan_id: PlanId::from_ui("p"),
            dry_run: false,
            items,
            cancelled: false,
            lock_was_abandoned: false,
            log_errors: 0,
        }
    }

    // REQ-074: the late untrusted flag and the recycle counts are fields of their own.
    #[test]
    fn req074_untrusted_after_and_recycle_counts_are_their_own_fields() {
        let report = report_of(vec![
            ItemResult::CommandRan {
                exit_code: Some(0),
                timed_out: false,
                sha256: None,
                approved_by_user: false,
                untrusted_after: Some("hash changed".to_owned()),
            },
            ItemResult::ContentsMovedToRecycleBin {
                recycled: 4,
                kept: 2,
                failed: 1,
                sent_paths: Vec::new(),
                kept_paths: Vec::new(),
                failed_paths: Vec::new(),
            },
            ItemResult::DryRun,
        ]);
        let dto = clean_report_dto(&report, GainDto::NONE);
        assert_eq!(
            dto.items[0].untrusted_after.as_deref(),
            Some("hash changed")
        );
        assert_eq!(dto.items[0].contents_recycled, None);
        assert_eq!(dto.items[1].result, "contents_moved_to_recycle_bin");
        assert_eq!(
            (
                dto.items[1].contents_recycled,
                dto.items[1].contents_kept,
                dto.items[1].contents_failed
            ),
            (Some(4), Some(2), Some(1))
        );
        assert!(dto.items[2].untrusted_after.is_none() && dto.items[2].contents_failed.is_none());
    }
}
