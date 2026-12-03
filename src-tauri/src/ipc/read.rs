//! Read-only commands: drives, scan, explorer and recommendations (REQ-001, REQ-005, REQ-013,
//! REQ-015, REQ-057). None of them takes a path from the UI.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use spacewise_rules::candidates::Candidate;
use spacewise_rules::load::{RuleSet, load_embedded};
use spacewise_rules::model::{Method, Risk, Rule};
use spacewise_rules::policy::{Actionability, InformativeReason};
use spacewise_rules::protected::ProtectedSet;
use spacewise_scanner::prune::PruneConfig;
use spacewise_scanner::tree::NodeId;
use spacewise_scanner::view::{self, ExplorerView};
use spacewise_scanner::volumes::{Volume, VolumeClass};
use spacewise_scanner::walk::ScanConfig;

use super::error::{IpcError, IpcResult};
use super::scan::{EventSink, ScanRequest};
use super::validate;
use crate::state::AppState;

/// A drive the user can scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveDto {
    pub letter: String,
    pub root: String,
    /// `fixed` or `removable`.
    pub class: &'static str,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

impl From<&Volume> for DriveDto {
    fn from(v: &Volume) -> Self {
        Self {
            letter: v.letter.to_string(),
            root: v.root.clone(),
            class: match v.class {
                VolumeClass::Fixed => "fixed",
                VolumeClass::Removable => "removable",
            },
            total_bytes: v.total_bytes,
            free_bytes: v.free_bytes,
        }
    }
}

/// Answer of `start_scan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ScanStarted {
    pub scan_id: u64,
}

/// How the app can act on a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ActionabilityDto {
    /// `executable`, `guide` or `informative`.
    pub kind: &'static str,
    /// Only for `informative`: `removable_volume`, `requires_admin` or `dangerous`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

impl From<Actionability> for ActionabilityDto {
    fn from(a: Actionability) -> Self {
        match a {
            Actionability::Executable => Self {
                kind: "executable",
                reason: None,
            },
            Actionability::Guide => Self {
                kind: "guide",
                reason: None,
            },
            Actionability::Informative(reason) => Self {
                kind: "informative",
                reason: Some(match reason {
                    InformativeReason::RemovableVolume => "removable_volume",
                    InformativeReason::RequiresAdmin => "requires_admin",
                    InformativeReason::Dangerous => "dangerous",
                }),
            },
        }
    }
}

/// One thing the rules propose to clean. `id` is the index in the full ordered list and is the
/// only handle later cleanup commands accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CandidateDto {
    pub id: u32,
    pub rule_id: String,
    /// Name of the rule in Spanish and English, from the rule definition (REQ-015).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_es: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_en: Option<String>,
    /// What the user loses by cleaning this up, in Spanish and English, from the rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loss_es: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loss_en: Option<String>,
    /// The rule has a Windows Settings page: the UI may show «Abrir Configuración» and call
    /// `open_settings(id)`. The page itself never leaves the backend.
    pub has_settings_action: bool,
    /// Only for `guide` candidates: the rule's `command` text to copy, never run (REQ-022).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_text: Option<String>,
    /// Only for `informative` candidates: the official action as text to copy (REQ-022).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official_action: Option<String>,
    pub node_id: NodeId,
    pub path: String,
    pub risk: Risk,
    pub method: Method,
    pub regenerates: bool,
    pub actionability: ActionabilityDto,
    pub preselected: bool,
    pub permanent_delete_allowed: bool,
    pub freeable_bytes: u64,
    pub logical_bytes: u64,
    pub files: u64,
    pub shared_files: u64,
    pub cloud_files: u64,
    pub unreadable_files: u64,
    pub from_tree_only: bool,
    /// The path is in a protected zone (REQ-018): the UI offers no action on it.
    pub protected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nested_in: Option<u32>,
}

impl CandidateDto {
    fn new(index: usize, c: &Candidate, protected: &ProtectedSet, rule: Option<&Rule>) -> Self {
        let command = rule.and_then(|r| r.command.clone());
        Self {
            id: u32::try_from(index).unwrap_or(u32::MAX),
            rule_id: c.rule_id.clone(),
            name_es: rule.map(|r| r.name_es.clone()),
            name_en: rule.map(|r| r.name_en.clone()),
            loss_es: rule.map(|r| r.loss_es.clone()),
            loss_en: rule.map(|r| r.loss_en.clone()),
            has_settings_action: rule.is_some_and(|r| r.settings_uri.is_some()),
            guide_text: command
                .clone()
                .filter(|_| matches!(c.actionability, Actionability::Guide)),
            official_action: command
                .filter(|_| matches!(c.actionability, Actionability::Informative(_))),
            node_id: c.node,
            path: c.path.clone(),
            risk: c.risk,
            method: c.method,
            regenerates: c.regenerates,
            actionability: c.actionability.into(),
            preselected: c.preselected,
            permanent_delete_allowed: c.permanent_delete_allowed,
            freeable_bytes: c.freeable_bytes(),
            logical_bytes: c.estimate.logical,
            files: c.estimate.files,
            shared_files: c.estimate.shared_files,
            cloud_files: c.estimate.cloud_files,
            unreadable_files: c.estimate.unreadable_files,
            from_tree_only: c.estimate.from_tree_only,
            protected: protected.is_protected(&c.path),
            nested_in: c.nested_in.and_then(|i| u32::try_from(i).ok()),
        }
    }
}

/// A rule that could not be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DisabledRuleDto {
    pub id: String,
    pub reason: String,
    /// Marker (`Projects`, `SteamLibrary`) whose missing folder disabled the rule: the UI offers
    /// «Elegir carpeta» for it (REQ-020).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
}

/// One page of the recommendations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecommendationsPage {
    pub scan_id: u64,
    pub total: u32,
    pub offset: u32,
    pub total_freeable_bytes: u64,
    pub items: Vec<CandidateDto>,
    /// Rules that were skipped (capped at 100).
    pub disabled: Vec<DisabledRuleDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules_note: Option<String>,
}

/// Cap of `disabled` in one page.
const MAX_DISABLED: usize = 100;

/// `list_drives`.
#[must_use]
pub fn list_drives(state: &AppState) -> Vec<DriveDto> {
    state
        .platform
        .volumes()
        .iter()
        .map(DriveDto::from)
        .collect()
}

/// `start_scan(letter)`.
///
/// # Errors
/// `InvalidArgument` for a bad letter, `NotFound` when no such drive is mounted, `Busy` when a
/// scan is running.
pub fn start_scan(
    state: &AppState,
    sink: Arc<dyn EventSink>,
    letter: &str,
) -> IpcResult<ScanStarted> {
    let letter = validate::drive_letter(letter)?;
    let volume = state
        .platform
        .volumes()
        .into_iter()
        .find(|v| v.letter == letter)
        .ok_or_else(|| IpcError::not_found(format!("la unidad {letter}: no está disponible")))?;
    let config = state.platform.scan_config(letter);
    start_scan_at(
        state,
        sink,
        PathBuf::from(&volume.root),
        volume.class,
        volume.total_bytes,
        config,
    )
}

/// Starts a scan of `root`. Not a command: the UI never reaches it; `start_scan` and the tests do.
///
/// # Errors
/// `Busy` or `Failed`, see [`super::scan::ScanHub::start`].
pub fn start_scan_at(
    state: &AppState,
    sink: Arc<dyn EventSink>,
    root: PathBuf,
    volume: VolumeClass,
    capacity: u64,
    config: ScanConfig,
) -> IpcResult<ScanStarted> {
    let settings = state.lock_settings().settings.clone();
    let scan_id = state.hub.start(
        Arc::clone(&state.platform),
        sink,
        ScanRequest {
            root,
            volume,
            capacity,
            config,
            settings,
        },
    )?;
    Ok(ScanStarted { scan_id })
}

/// `cancel_scan(scan_id)`.
///
/// # Errors
/// `NotFound` when `scan_id` is not the running scan.
pub fn cancel_scan(state: &AppState, scan_id: u64) -> IpcResult<()> {
    state.hub.cancel(scan_id)
}

/// `get_node(scan_id, node_id, depth?)`: the pruned subtree of a node (REQ-012, REQ-013).
///
/// # Errors
/// `NoScan`, `NotFound` (old scan or unknown node) or `InvalidArgument` (depth).
pub fn get_node(
    state: &AppState,
    scan_id: u64,
    node_id: NodeId,
    depth: Option<u32>,
) -> IpcResult<ExplorerView> {
    let depth = depth
        .map(|d| validate::in_range("depth", d, validate::MIN_DEPTH, validate::MAX_DEPTH))
        .transpose()?;
    let loaded = state.hub.loaded(scan_id)?;
    let mut prune = PruneConfig::for_capacity(loaded.capacity);
    if let Some(depth) = depth {
        prune.max_depth = depth;
    }
    let is_protected = |id: NodeId| loaded.protected.is_protected(&loaded.tree.path(id));
    view::explorer_with(&loaded.tree, node_id, &prune, &is_protected)
        .ok_or_else(|| IpcError::not_found("el nodo no existe en este análisis"))
}

/// `get_recommendations(scan_id, offset, limit)`: a page of candidates, largest first (REQ-015).
///
/// # Errors
/// `NoScan`, `NotFound` (old scan) or `InvalidArgument` (page bounds).
pub fn get_recommendations(
    state: &AppState,
    scan_id: u64,
    offset: u32,
    limit: u32,
) -> IpcResult<RecommendationsPage> {
    let limit = validate::in_range("limit", limit, 1, validate::MAX_PAGE_LIMIT)?;
    let offset = validate::in_range("offset", offset, 0, validate::MAX_PAGE_OFFSET)?;
    let loaded = state.hub.loaded(scan_id)?;
    let candidates = &loaded.report.candidates;
    let rules = load_embedded().ok();
    let by_id: HashMap<&str, &Rule> = rules
        .iter()
        .flat_map(RuleSet::active)
        .map(|r| (r.id.as_str(), r))
        .collect();
    let items = candidates
        .iter()
        .enumerate()
        .skip(offset as usize)
        .take(limit as usize)
        .map(|(i, c)| {
            CandidateDto::new(
                i,
                c,
                &loaded.protected,
                by_id.get(c.rule_id.as_str()).copied(),
            )
        })
        .collect();
    Ok(RecommendationsPage {
        scan_id,
        total: u32::try_from(candidates.len()).unwrap_or(u32::MAX),
        offset,
        total_freeable_bytes: loaded.report.total_freeable_bytes(),
        items,
        disabled: loaded
            .report
            .disabled
            .iter()
            .take(MAX_DISABLED)
            .map(|d| DisabledRuleDto {
                id: d.id.clone(),
                reason: d.reason.clone(),
                marker: d.marker.clone(),
            })
            .collect(),
        rules_note: loaded.rules_note.clone(),
    })
}
