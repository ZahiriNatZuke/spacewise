//! The commands that need the elevated helper (REQ-092, REQ-093, REQ-094).
//!
//! The UI only names candidates of the loaded scan or a drive letter. Which rules run, what they
//! do and where comes from what is compiled into the helper. Every cleanup is confirmed in a
//! native dialog first, and then Windows shows its own prompt.

use std::sync::Arc;

use serde::Serialize;
use spacewise_cleaner::engine::CancelToken;
use spacewise_cleaner::lock::CleanupGuard;
use spacewise_cleaner::oplog::{OpAction, OpRecord};
use spacewise_helper::client::HelperError;
use spacewise_helper::protocol::{Outcome, RuleReport, Scope};
use spacewise_rules::elevated;
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::Risk;
use spacewise_rules::policy::Actionability;

use super::clean::{self, RunSlot};
use super::error::{IpcError, IpcResult};
use super::read::{self, ScanStarted};
use super::scan::{EventSink, ScanMethod};
use super::validate;
use crate::helper_client::ElevatedSession;
use crate::native_confirm::{self, ElevatedItem};
use crate::state::AppState;

/// The result of one rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ElevatedRuleResultDto {
    pub rule_id: String,
    /// `done`, `partial`, `nothing`, `in_use`, `failed` or `cancelled`.
    pub result: &'static str,
    pub freed_bytes: u64,
    pub deleted: u64,
    pub kept: u64,
    pub failed: u64,
    /// Win32 error or exit code of the first failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<i32>,
}

impl ElevatedRuleResultDto {
    fn new(rule_id: &str, result: &'static str, report: &RuleReport) -> Self {
        Self {
            rule_id: rule_id.to_owned(),
            result,
            freed_bytes: report.freed_bytes,
            deleted: report.deleted,
            kept: report.kept,
            failed: report.failed,
            error_code: report.code,
        }
    }
}

/// Answer of `run_elevated_rules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ElevatedReportDto {
    pub items: Vec<ElevatedRuleResultDto>,
    pub freed_bytes: u64,
}

const fn token(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Done => "done",
        Outcome::Partial => "partial",
        Outcome::Nothing => "nothing",
        Outcome::InUse => "in_use",
        Outcome::Failed => "failed",
    }
}

/// A rule of the order, with what the scan knows about it.
struct Chosen {
    rule_id: String,
    /// Where the scan found it first: for the operations log.
    path: String,
    bytes: u64,
}

/// `elevation_available`: the helper is installed.
#[must_use]
pub fn elevation_available(state: &AppState) -> bool {
    state.elevation.available()
}

fn open(state: &AppState, scope: &Scope) -> IpcResult<Box<dyn ElevatedSession>> {
    if !state.elevation.available() {
        return Err(IpcError::not_found(
            "falta el ayudante con permisos de administrador; reinstala Spacewise",
        ));
    }
    state.elevation.open(scope).map_err(|error| match error {
        HelperError::Declined => {
            IpcError::cancelled("no se concedió el permiso de administrador; no se hizo nada")
        }
        error => {
            tracing::warn!(%error, "el ayudante no arrancó");
            IpcError::failed("no se pudo iniciar el ayudante con permisos de administrador")
        }
    })
}

/// `run_elevated_rules(scan_id, candidate_ids)`: runs the rules of these candidates with admin.
/// The unit is the rule: two candidates of one rule are one action.
///
/// # Errors
/// `InvalidArgument`, `NoScan`, `NotFound`, `Rejected` (a candidate that does not run this way),
/// `Busy` (another cleanup), `Cancelled` (the dialog or the UAC prompt) or `Failed`.
pub fn run_elevated_rules(
    state: &AppState,
    scan_id: u64,
    candidate_ids: &[u32],
) -> IpcResult<ElevatedReportDto> {
    let ids = validate::id_list("candidate_ids", candidate_ids, validate::MAX_PREVIEW_IDS)?;
    if ids.is_empty() {
        return Err(IpcError::invalid("no se eligió ningún candidato"));
    }
    let chosen = chosen_rules(state, scan_id, ids)?;
    if clean::get_cleanup_busy(state)? {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    if !native_confirm::confirm_elevated(
        state.dialog.as_ref(),
        state.lock_settings().settings.language,
        &dialog_items(&chosen)?,
    ) {
        return Err(IpcError::cancelled(
            "se canceló la confirmación; no se hizo nada",
        ));
    }
    let cancel = CancelToken::new();
    let _slot = RunSlot::take(state, &cancel)?;
    clean::with_mutex(state, |guard| {
        let scope = Scope::rules(chosen.iter().map(|c| c.rule_id.clone()));
        let mut session = open(state, &scope)?;
        let mut items = Vec::with_capacity(chosen.len());
        let mut lost = false;
        for rule in &chosen {
            let item = if lost {
                // Nobody can say whether a lost helper is still working: nothing else is asked.
                let report = RuleReport::new(Outcome::Failed);
                ElevatedRuleResultDto::new(&rule.rule_id, "failed", &report)
            } else if cancel.is_cancelled() {
                let report = RuleReport::new(Outcome::Nothing);
                ElevatedRuleResultDto::new(&rule.rule_id, "cancelled", &report)
            } else {
                let report = session.run_rule(&rule.rule_id).unwrap_or_else(|error| {
                    tracing::warn!(%error, rule = %rule.rule_id, "el ayudante no respondió");
                    lost = true;
                    RuleReport::new(Outcome::Failed)
                });
                ElevatedRuleResultDto::new(&rule.rule_id, token(report.outcome), &report)
            };
            log(state, guard, rule, &item);
            items.push(item);
        }
        Ok(ElevatedReportDto {
            freed_bytes: items
                .iter()
                .fold(0, |sum, i| u64::saturating_add(sum, i.freed_bytes)),
            items,
        })
    })
}

/// The rules of the candidates, each once, in the order of the list.
fn chosen_rules(state: &AppState, scan_id: u64, ids: &[u32]) -> IpcResult<Vec<Chosen>> {
    let loaded = state.hub.loaded(scan_id)?;
    let mut chosen: Vec<Chosen> = Vec::new();
    for id in ids {
        let c = loaded
            .report
            .candidates
            .get(*id as usize)
            .ok_or_else(|| IpcError::rejected("el candidato no existe en este análisis"))?;
        if c.actionability != Actionability::Elevated || elevated::action(&c.rule_id).is_none() {
            return Err(IpcError::rejected(
                "ese candidato no se limpia con permisos de administrador",
            ));
        }
        let bytes = c.freeable_bytes();
        match chosen.iter_mut().find(|r| r.rule_id == c.rule_id) {
            Some(r) => r.bytes = r.bytes.saturating_add(bytes),
            None => chosen.push(Chosen {
                rule_id: c.rule_id.clone(),
                path: c.path.clone(),
                bytes,
            }),
        }
    }
    Ok(chosen)
}

fn dialog_items(chosen: &[Chosen]) -> IpcResult<Vec<ElevatedItem>> {
    let rules = load_embedded().map_err(|e| IpcError::failed(e.0))?;
    chosen
        .iter()
        .map(|c| {
            let rule = rules
                .active()
                .find(|r| r.id == c.rule_id)
                .ok_or_else(|| IpcError::rejected("la regla no existe"))?;
            Ok(ElevatedItem {
                name_es: rule.name_es.clone(),
                name_en: rule.name_en.clone(),
                warning: (rule.risk == Risk::Dangerous)
                    .then(|| (rule.loss_es.clone(), rule.loss_en.clone())),
                bytes: c.bytes,
            })
        })
        .collect()
}

fn log(state: &AppState, guard: &CleanupGuard<'_>, rule: &Chosen, item: &ElevatedRuleResultDto) {
    let deletes =
        elevated::action(&rule.rule_id).is_some_and(elevated::ElevatedAction::deletes_files);
    let record = OpRecord {
        rule_id: rule.rule_id.clone(),
        path: rule.path.clone(),
        size: item.freed_bytes,
        action: if deletes {
            OpAction::PermanentDelete
        } else {
            OpAction::Command
        },
        result: item.result.to_owned(),
        dry_run: false,
        detail: Some(format!(
            "elevated helper: {} deleted, {} kept, {} failed, code {:?}",
            item.deleted, item.kept, item.failed, item.error_code
        )),
        sha256: None,
        approved_by_user: false,
        expert: false,
    };
    if let Err(error) = state.backend.oplog().append(guard, &record) {
        tracing::warn!(%error, "no se pudo anotar la acción con permisos de administrador");
    }
}

/// `start_scan_elevated(letter)`: like `start_scan`, reading the MFT (or only what changed, when
/// there is a saved scan to start from) through the helper.
///
/// # Errors
/// Those of `start_scan`, and `Cancelled` when the user says no to the UAC prompt.
pub fn start_scan_elevated(
    state: &AppState,
    sink: Arc<dyn EventSink>,
    letter: &str,
) -> IpcResult<ScanStarted> {
    let target = read::scan_target(state, letter)?;
    // Before the prompt: the answer would be wasted. `start` checks again.
    state.hub.while_idle(|| Ok(()))?;
    let session = open(state, &Scope::scan(target.letter()))?;
    read::start_scan_of(state, sink, target, ScanMethod::Elevated(session))
}
