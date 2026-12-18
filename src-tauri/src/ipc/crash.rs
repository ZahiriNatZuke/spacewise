//! Crash report commands (REQ-012, REQ-013). The interface only sends a kind from a closed list
//! or an answer; it never sends the text of an error.

use super::error::IpcResult;
use crate::reports::model::UiKind;
use crate::reports::service::{Answer, CrashReportsDto, Plan};
use crate::settings::CrashReports;
use crate::state::AppState;

/// Name of the event sent when the pending list changes.
pub const CRASH_EVENT: &str = "crash://pending";

/// `get_crash_reports`.
#[must_use]
pub fn get_crash_reports(state: &AppState) -> CrashReportsDto {
    state.reports.dto(state)
}

/// `answer_crash_reports(answer, ids)`: the plan to run (off the main thread) and the new state.
pub fn answer_crash_reports(
    state: &AppState,
    answer: Answer,
    ids: &[String],
) -> (Plan, CrashReportsDto) {
    let plan = state.reports.answer(state, answer, ids);
    let dto = state.reports.dto(state);
    (plan, dto)
}

/// `set_crash_permission(permission)`.
#[must_use]
pub fn set_crash_permission(state: &AppState, permission: CrashReports) -> CrashReportsDto {
    state.reports.set_permission(state, permission);
    state.reports.dto(state)
}

/// `record_ui_crash(kind)`: writes the report. With «always» the sending is left to the caller.
///
/// # Errors
/// Never; a report that cannot be stored is not an error for the interface.
pub fn record_ui_crash(state: &AppState, kind: UiKind) -> IpcResult<Option<String>> {
    Ok(state.reports.recorder.record_ui(kind))
}
