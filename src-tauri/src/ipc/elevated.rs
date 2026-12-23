//! The commands that need the elevated helper (REQ-092, REQ-093, REQ-094).
//!
//! The UI only names candidates of the loaded scan or a drive letter. Which rules run, what they
//! do and where comes from what is compiled into the helper. Every cleanup is confirmed in a
//! native dialog first, and then Windows shows its own prompt.

use std::sync::Arc;

use serde::Serialize;
use spacewise_cleaner::engine::CancelToken;
use spacewise_cleaner::kept_inside::{KeptInside, excluded_in_pattern};
use spacewise_cleaner::lock::CleanupGuard;
use spacewise_cleaner::oplog::{OpAction, OpRecord};
use spacewise_helper::client::HelperError;
use spacewise_helper::protocol::{Outcome, RuleReport, Scope};
use spacewise_rules::elevated;
use spacewise_rules::load::load_embedded;
use spacewise_rules::matcher::find_matches;
use spacewise_rules::model::Risk;
use spacewise_rules::policy::Actionability;
use spacewise_scanner::tree::{NodeId, Tree};
use spacewise_scanner::volumes::VolumeClass;

use super::clean::{self, CleanupProgressEvent, GainDto, RunSlot};
use super::error::{IpcError, IpcResult};
use super::read::{self, ScanStarted};
use super::scan::{self, EventSink, ExclusionMatcher, Loaded, ScanMethod, require_live_scan};
use super::validate;
use crate::helper_client::{ElevatedSession, ElevationStatus};
use crate::native_confirm::{self, ElevatedItem};
use crate::state::{AppState, RunKind};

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
    /// What the helper says it deleted.
    pub freed_bytes: u64,
    /// What the drive won, measured like in a normal cleanup (REQ-010 of 0.4).
    pub gain: GainDto,
}

/// Result token of the line written before the helper is asked to run a rule. If the app dies
/// meanwhile the helper may go on alone, and this is the only trace: it says nothing was cleaned.
pub const RULE_STARTED: &str = "elevated_rule_started";

/// `plan_id` of the progress of an admin cleanup: it has no plan.
pub const ADMIN_PLAN_ID: &str = "admin";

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

/// `elevation_status`: whether administrator actions can be offered and, if not, why.
#[must_use]
pub fn elevation_status(state: &AppState) -> ElevationStatus {
    state.elevation.status()
}

fn open(state: &AppState, scope: &Scope) -> IpcResult<Box<dyn ElevatedSession>> {
    match state.elevation.status() {
        ElevationStatus::Ready => {}
        ElevationStatus::Missing => {
            return Err(IpcError::not_found(
                "falta el ayudante con permisos de administrador; reinstala Spacewise",
            ));
        }
        ElevationStatus::OpenFolder => {
            return Err(IpcError::rejected(
                "otras cuentas de este equipo pueden escribir en la carpeta de Spacewise; desde ahí no se piden permisos de administrador",
            ));
        }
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
/// The unit is the rule: the helper cleans all of it, so every candidate of the rule must be in
/// the order. What the person left out would be deleted too, without the Recycle Bin.
///
/// # Errors
/// `InvalidArgument`, `NoScan`, `NotFound`, `Rejected` (a candidate that does not run this way),
/// `Busy` (another cleanup), `Cancelled` (the dialog or the UAC prompt) or `Failed`.
pub fn run_elevated_rules(
    state: &AppState,
    scan_id: u64,
    candidate_ids: &[u32],
    progress: &dyn Fn(&CleanupProgressEvent),
) -> IpcResult<ElevatedReportDto> {
    let ids = validate::id_list("candidate_ids", candidate_ids, validate::MAX_PREVIEW_IDS)?;
    if ids.is_empty() {
        return Err(IpcError::invalid("no se eligió ningún candidato"));
    }
    let (loaded, chosen) = chosen_rules(state, scan_id, ids)?;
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
    let _slot = RunSlot::take_as(state, RunKind::Elevated, &cancel)?;
    let drive = single_drive(&chosen);
    let free = || drive.and_then(|letter| state.platform.free_bytes(letter));
    clean::with_mutex(state, |guard| {
        let scope = Scope::rules(chosen.iter().map(|c| c.rule_id.clone()));
        // Again, with the mutex held and right before asking Windows: the dialog may have been open
        // for a while.
        refuse_excluded_on_disk(state, &loaded, &chosen)?;
        let mut session = open(state, &scope)?;
        // And once more: the prompt of Windows waits for as long as the person takes.
        refuse_excluded_on_disk(state, &loaded, &chosen)?;
        let mut items = Vec::with_capacity(chosen.len());
        let mut lost = false;
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let before = free();
        for (at, rule) in chosen.iter().enumerate() {
            if !lost && !cancel.is_cancelled() {
                progress(&CleanupProgressEvent {
                    plan_id: ADMIN_PLAN_ID.to_owned(),
                    done: count(at),
                    total: count(chosen.len()),
                    id: count(at),
                    rule_id: rule.rule_id.clone(),
                    finished: None,
                });
            }
            let item = if lost {
                // Nobody can say whether a lost helper is still working: nothing else is asked.
                let report = RuleReport::new(Outcome::Failed);
                ElevatedRuleResultDto::new(&rule.rule_id, "failed", &report)
            } else if cancel.is_cancelled() {
                let report = RuleReport::new(Outcome::Nothing);
                ElevatedRuleResultDto::new(&rule.rule_id, "cancelled", &report)
            } else if at > 0
                && let Err(error) =
                    refuse_excluded_on_disk(state, &loaded, std::slice::from_ref(rule))
            {
                // The rules before it may have taken a while. Those are done: only this one stops.
                tracing::warn!(%error, rule = %rule.rule_id, "regla de administrador no ejecutada");
                let report = RuleReport::new(Outcome::Failed);
                ElevatedRuleResultDto::new(&rule.rule_id, "failed", &report)
            } else {
                log_start(state, guard, rule);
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
        let freed_bytes = items
            .iter()
            .fold(0, |sum, i| u64::saturating_add(sum, i.freed_bytes));
        // Windows tools do not always say how much they freed, and one that failed or stopped
        // answering may have freed something first.
        let unsized_too = items
            .iter()
            .any(|i| i.freed_bytes == 0 && matches!(i.result, "done" | "partial" | "failed"));
        Ok(ElevatedReportDto {
            freed_bytes,
            gain: GainDto::of(
                before,
                free(),
                (freed_bytes > 0).then_some(freed_bytes),
                unsized_too,
            ),
            items,
        })
    })
}

/// The rules of the candidates, each once, in the order of the list. Only the live scan of this
/// session can originate them (REQ-084).
fn chosen_rules(
    state: &AppState,
    scan_id: u64,
    ids: &[u32],
) -> IpcResult<(Arc<Loaded>, Vec<Chosen>)> {
    let loaded = require_live_scan(state, scan_id)?;
    let report = loaded.report();
    let mut chosen: Vec<Chosen> = Vec::new();
    for id in ids {
        let c = report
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
    let left_out = report.candidates.iter().enumerate().any(|(at, c)| {
        c.actionability == Actionability::Elevated
            && chosen.iter().any(|r| r.rule_id == c.rule_id)
            && !ids.iter().any(|id| *id as usize == at)
    });
    if left_out {
        return Err(IpcError::rejected(
            "una limpieza de administrador va entera: falta alguna de sus carpetas",
        ));
    }
    refuse_excluded_rules(state, &loaded, &chosen)?;
    refuse_excluded_on_disk(state, &loaded, &chosen)?;
    Ok((loaded, chosen))
}

/// The drive of the rules, when all of them are on the same one.
fn single_drive(chosen: &[Chosen]) -> Option<char> {
    let letter = |c: &Chosen| c.path.chars().next().map(|l| l.to_ascii_uppercase());
    let first = letter(chosen.first()?)?;
    chosen
        .iter()
        .all(|c| letter(c) == Some(first))
        .then_some(first)
}

/// REQ-097: the helper runs a whole rule from what is compiled into it and takes no paths, so it
/// cannot clean around an exclusion. A rule is refused, before the dialog, when anything it
/// would reach in the scanned tree is excluded or lies inside an exclusion.
fn refuse_excluded_rules(state: &AppState, loaded: &Loaded, chosen: &[Chosen]) -> IpcResult<()> {
    let patterns = state.lock_settings().settings.exclusions.clone();
    let excluded = loaded.exclusion_env.matcher(&patterns);
    if excluded.is_empty() {
        return Ok(());
    }
    let rules = load_embedded().map_err(|e| IpcError::failed(e.0))?;
    let touched = scan::with_rule_resolver(
        state.platform.as_ref(),
        &loaded.settings,
        |resolver, rule_env| {
            let upcase = (rule_env.upcase)();
            chosen.iter().find_map(|c| {
                let rule = rules.active().find(|r| r.id == c.rule_id)?;
                let reaches = excluded.is_excluded(&c.path)
                    || rule
                        .path_patterns
                        .iter()
                        .flat_map(|p| resolver.expand_drives(p))
                        .filter_map(|pattern| resolver.resolve_display_only(&pattern).ok())
                        .flat_map(|m| find_matches(&loaded.tree, &m, upcase.as_ref()))
                        .any(|node| holds_excluded(&loaded.tree, node, &excluded));
                reaches.then(|| rule.name_es.clone())
            })
        },
    );
    match touched {
        Some(name) => Err(IpcError::rejected(format!(
            "«{name}» limpiaría rutas que excluiste en Ajustes; no se ejecuta"
        ))),
        None => Ok(()),
    }
}

/// [`refuse_excluded_rules`] over the folders as they are on the disk now: the scan in memory does
/// not know what was created since, and the helper deletes for good. A folder this user cannot read
/// refuses the rule only when an exclusion could match something in it.
fn refuse_excluded_on_disk(state: &AppState, loaded: &Loaded, chosen: &[Chosen]) -> IpcResult<()> {
    let patterns = state.lock_settings().settings.exclusions.clone();
    let excluded = loaded.exclusion_env.matcher(&patterns);
    if excluded.is_empty() {
        return Ok(());
    }
    let rules = load_embedded().map_err(|e| IpcError::failed(e.0))?;
    let kept = scan::with_rule_resolver(
        state.platform.as_ref(),
        &loaded.settings,
        |resolver, rule_env| {
            let (upcase, short) = ((rule_env.upcase)(), (rule_env.short_names)());
            chosen.iter().find_map(|c| {
                let rule = rules.active().find(|r| r.id == c.rule_id)?;
                rule.path_patterns
                    .iter()
                    .flat_map(|p| resolver.expand_drives(p))
                    .filter_map(|pattern| resolver.resolve_display_only(&pattern).ok())
                    .find_map(|m| {
                        excluded_in_pattern(excluded.set(), upcase.as_ref(), short.as_ref(), &m)
                    })
                    .map(|why| (rule.name_es.clone(), why))
            })
        },
    );
    match kept {
        None => Ok(()),
        Some((name, KeptInside::Unreadable)) => Err(IpcError::rejected(format!(
            "no se pudo comprobar si «{name}» limpiaría rutas que excluiste en Ajustes; no se ejecuta"
        ))),
        Some((name, _)) => Err(IpcError::rejected(format!(
            "«{name}» limpiaría rutas que excluiste en Ajustes; no se ejecuta"
        ))),
    }
}

/// Whether `node` or anything below it is excluded.
fn holds_excluded(tree: &Tree, node: NodeId, excluded: &ExclusionMatcher) -> bool {
    let mut pending = vec![node];
    while let Some(id) = pending.pop() {
        if excluded.is_excluded(&tree.path(id)) {
            return true;
        }
        if tree.is_dir(id) {
            pending.extend(tree.children(id));
        }
    }
    false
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
                id: rule.id.clone(),
                name_es: rule.name_es.clone(),
                name_en: rule.name_en.clone(),
                warning: (rule.risk == Risk::Dangerous)
                    .then(|| (rule.loss_es.clone(), rule.loss_en.clone())),
                bytes: c.bytes,
            })
        })
        .collect()
}

fn log_start(state: &AppState, guard: &CleanupGuard<'_>, rule: &Chosen) {
    let record = OpRecord {
        rule_id: rule.rule_id.clone(),
        path: rule.path.clone(),
        ..OpRecord::note(RULE_STARTED, None)
    };
    if let Err(error) = state.backend.oplog().append(guard, &record) {
        tracing::warn!(%error, "no se pudo anotar el inicio de una regla de administrador");
    }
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
/// Those of `start_scan`, `Rejected` for a network drive or one that is not NTFS, and
/// `Cancelled` when the user says no to the UAC prompt.
pub fn start_scan_elevated(
    state: &AppState,
    sink: Arc<dyn EventSink>,
    letter: &str,
) -> IpcResult<ScanStarted> {
    let target = read::scan_target(state, letter)?;
    // A network drive has no MFT to read: it is only walked (REQ-099).
    if target.class() == VolumeClass::Network {
        return Err(IpcError::rejected(format!(
            "el disco {}: es de red; se analiza sin permisos de administrador",
            target.letter()
        )));
    }
    // A USB stick in exFAT or FAT32 has no MFT either: the normal scan reads it.
    if !target.has_mft() {
        return Err(IpcError::rejected(format!(
            "el disco {}: no es NTFS; se analiza sin permisos de administrador",
            target.letter()
        )));
    }
    // Before the prompt: the answer would be wasted. `start` checks again.
    state.hub.while_idle(|| Ok(()))?;
    let session = open(state, &Scope::scan(target.letter()))?;
    read::start_scan_of(state, sink, target, ScanMethod::Elevated(session))
}
