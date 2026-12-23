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
use spacewise_rules::protected::{ProtectedSet, Tier};
use spacewise_scanner::categorize::Category;
use spacewise_scanner::prune::{PruneConfig, SMALL_LIST_MAX};
use spacewise_scanner::tree::NodeId;
use spacewise_scanner::view::{self, ExplorerView};
use spacewise_scanner::volumes::{self, CloudDrive, Volume, VolumeClass, VolumeMedia};
use spacewise_scanner::walk::ScanConfig;

use super::error::{IpcError, IpcResult};
use super::scan::{EventSink, HistoryTarget, ScanMethod, ScanRequest, ScanSource};
use super::validate;
use super::zones::ProtectedZoneDto;
use crate::state::AppState;

/// A drive the user can scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveDto {
    pub letter: String,
    pub root: String,
    /// `fixed`, `removable` or `network`.
    pub class: &'static str,
    /// A removable drive with an active Recycle Bin: its `seguro`/`revisar` file rules can act
    /// after a native confirmation that names the drive (REQ-098). Always false otherwise.
    pub recycle_bin: bool,
    /// The drive can be scanned: NTFS on fixed drives, any file system on a removable or network
    /// drive, never a cloud virtual drive (REQ-087, REQ-098, REQ-099).
    pub scannable: bool,
    /// Virtual drive of a cloud client (`google_drive`): listed, never scanned (REQ-087).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud: Option<&'static str>,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// Volume label («Windows», «Datos»); omitted when the volume has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// File system (`NTFS`, `exFAT`...); omitted when it cannot be read.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub filesystem: String,
    /// `nvme`, `ssd`, `hdd`, `removable`, `network` or `unknown`.
    pub media: &'static str,
}

impl From<&Volume> for DriveDto {
    fn from(v: &Volume) -> Self {
        Self {
            letter: v.letter.to_string(),
            root: v.root.clone(),
            class: match v.class {
                VolumeClass::Fixed => "fixed",
                VolumeClass::Removable | VolumeClass::RemovableWithBin => "removable",
                VolumeClass::Network => "network",
            },
            recycle_bin: v.class == VolumeClass::RemovableWithBin,
            scannable: volumes::scannable(v.class, &v.filesystem, v.cloud),
            cloud: v.cloud.map(|c| match c {
                CloudDrive::GoogleDrive => "google_drive",
            }),
            total_bytes: v.total_bytes,
            free_bytes: v.free_bytes,
            label: v.label.clone(),
            filesystem: v.filesystem.clone(),
            media: match v.media {
                VolumeMedia::Nvme => "nvme",
                VolumeMedia::Ssd => "ssd",
                VolumeMedia::Hdd => "hdd",
                VolumeMedia::Removable => "removable",
                VolumeMedia::Network => "network",
                VolumeMedia::Unknown => "unknown",
            },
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
    /// `executable`, `guide`, `informative` or `elevated` (it runs through the helper, after a
    /// native confirmation and the UAC prompt; it never enters a cleanup plan).
    pub kind: &'static str,
    /// Only for `informative`: `removable_volume`, `network_volume`, `requires_admin` or
    /// `dangerous`.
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
            Actionability::Elevated => Self {
                kind: "elevated",
                reason: None,
            },
            Actionability::Informative(reason) => Self {
                kind: "informative",
                reason: Some(match reason {
                    InformativeReason::RemovableVolume => "removable_volume",
                    InformativeReason::NetworkVolume => "network_volume",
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
    /// One short sentence about what the rule is («Paquetes de Python descargados por uv»), from
    /// the rule definition; omitted when the rule has none or is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desc_es: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desc_en: Option<String>,
    /// Category of the folder in the scanned tree, the colour of the bar segment it belongs to.
    pub category: Category,
    /// The rule has a Windows Settings page: the UI may show «Abrir Configuración» and call
    /// `open_settings(id)`. The page itself never leaves the backend.
    pub has_settings_action: bool,
    /// Only for `guide` candidates: the rule's `command` text to copy, never run (REQ-022).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_text: Option<String>,
    /// What the person does by hand, as plain text never offered to copy (0.4.1). Only for
    /// `guide`, `informative` and `elevated` candidates, like `guide_text`/`official_action`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps_es: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps_en: Option<String>,
    /// Only for `informative` and `elevated` candidates: the official action as text to copy (REQ-022).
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
    fn new(
        index: usize,
        c: &Candidate,
        protected: &ProtectedSet,
        rule: Option<&Rule>,
        category: Category,
    ) -> Self {
        let command = rule.and_then(|r| r.command.clone());
        let by_hand = !matches!(c.actionability, Actionability::Executable);
        let steps = |pick: fn(&Rule) -> Option<String>| rule.and_then(pick).filter(|_| by_hand);
        Self {
            id: u32::try_from(index).unwrap_or(u32::MAX),
            rule_id: c.rule_id.clone(),
            name_es: rule.map(|r| r.name_es.clone()),
            name_en: rule.map(|r| r.name_en.clone()),
            loss_es: rule.map(|r| r.loss_es.clone()),
            loss_en: rule.map(|r| r.loss_en.clone()),
            desc_es: rule.and_then(|r| r.desc_es.clone()),
            desc_en: rule.and_then(|r| r.desc_en.clone()),
            category,
            has_settings_action: rule.is_some_and(|r| r.settings_uri.is_some()),
            steps_es: steps(|r| r.steps_es.clone()),
            steps_en: steps(|r| r.steps_en.clone()),
            guide_text: command
                .clone()
                .filter(|_| matches!(c.actionability, Actionability::Guide)),
            official_action: command.filter(|_| {
                matches!(
                    c.actionability,
                    Actionability::Informative(_) | Actionability::Elevated
                )
            }),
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
            // The helper has its own list, with the exact exception of the rule (REQ-093).
            protected: c.actionability != Actionability::Elevated
                && protected.is_protected(&c.path),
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
    /// Protected folders of the tree with their size, largest first (measured, never actionable).
    pub protected_zones: Vec<ProtectedZoneDto>,
    /// Rules that were skipped (capped at 100).
    pub disabled: Vec<DisabledRuleDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules_note: Option<String>,
    /// Only for a saved scan (REQ-083): the recommendations are estimates from the scan that
    /// ended at this time (ms since the Unix epoch) and cannot be acted on (REQ-084).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_from_ms: Option<u64>,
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
    let target = scan_target(state, letter)?;
    start_scan_of(state, sink, target, ScanMethod::Walk)
}

/// A drive that can be scanned.
pub struct ScanTarget {
    letter: char,
    root: PathBuf,
    class: VolumeClass,
    /// File system name; empty when it cannot be read.
    filesystem: String,
    capacity: u64,
    free_bytes: u64,
    /// Names the saved scan (REQ-082); `None` when it cannot be read.
    volume_serial: Option<u64>,
}

impl ScanTarget {
    /// Its drive letter.
    #[must_use]
    pub const fn letter(&self) -> char {
        self.letter
    }

    /// The kind of drive.
    #[must_use]
    pub const fn class(&self) -> VolumeClass {
        self.class
    }

    /// The drive has an MFT the elevated helper can read (NTFS, or a file system that could not
    /// be read): a USB stick in exFAT or FAT32 is only walked.
    #[must_use]
    pub fn has_mft(&self) -> bool {
        volumes::has_mft(&self.filesystem)
    }
}

/// Checks the letter of a scan order.
///
/// # Errors
/// `InvalidArgument` for a bad letter, `NotFound` when no such drive is mounted, `Rejected`
/// for a cloud drive or a fixed drive that is not NTFS.
pub fn scan_target(state: &AppState, letter: &str) -> IpcResult<ScanTarget> {
    let letter = validate::drive_letter(letter)?;
    let volume = state
        .platform
        .volumes()
        .into_iter()
        .find(|v| v.letter == letter)
        .ok_or_else(|| IpcError::not_found(format!("el disco {letter}: no está disponible")))?;
    // A cloud virtual drive is never scanned to clean it (REQ-087): it has its own order,
    // `start_cloud_scan`, that only makes a map.
    if volume.cloud.is_some() {
        return Err(IpcError::rejected(format!(
            "el disco {letter}: es un disco en la nube; Spacewise no lo analiza"
        )));
    }
    // Only NTFS is scanned on a fixed drive; a removable or network drive is walked whatever its
    // file system (REQ-098, REQ-099). Scanning only reads: a removable drive that is not NTFS
    // with an active Recycle Bin stays `Removable`, whose candidates are all informative. A file
    // system that cannot be read is let through: the scan itself reports what it cannot do.
    if !volumes::scannable(volume.class, &volume.filesystem, volume.cloud) {
        return Err(IpcError::rejected(format!(
            "el disco {letter}: tiene formato {}; Spacewise solo analiza discos NTFS",
            volume.filesystem
        )));
    }
    Ok(ScanTarget {
        letter,
        root: PathBuf::from(&volume.root),
        class: volume.class,
        capacity: volume.total_bytes,
        free_bytes: volume.free_bytes,
        volume_serial: state.platform.volume_serial(&volume),
        filesystem: volume.filesystem,
    })
}

/// Starts the scan of a checked drive. The completed scan is saved in the data folder (REQ-082)
/// and its digest is appended to that drive's history (REQ-086).
///
/// # Errors
/// `Busy` or `Failed`, see [`super::scan::ScanHub::start`].
pub fn start_scan_of(
    state: &AppState,
    sink: Arc<dyn EventSink>,
    target: ScanTarget,
    method: ScanMethod,
) -> IpcResult<ScanStarted> {
    let scan_id = state.hub.start(
        Arc::clone(&state.platform),
        sink,
        ScanRequest {
            root: target.root,
            letter: Some(target.letter),
            method,
            volume: target.class,
            capacity: target.capacity,
            free_bytes: target.free_bytes,
            volume_serial: target.volume_serial,
            scans_dir: Some(state.data_dir.scans_dir()),
            config: state.platform.scan_config(target.letter),
            settings: state.lock_settings().settings.clone(),
            history: Some(HistoryTarget {
                file: state
                    .data_dir
                    .history_dir()
                    .join(format!("{}.json", target.letter)),
                used: target.capacity.saturating_sub(target.free_bytes),
            }),
        },
    )?;
    Ok(ScanStarted { scan_id })
}

/// `start_cloud_scan(letter)`: a map of a cloud virtual drive, with the names and sizes its folder
/// lists give (REQ-029 of 0.4). No file is opened, so the client downloads nothing; links are not
/// resolved either. The map has no candidates, is not saved, does not enter the history, and the
/// scan in memory stays. Progress, cancel and end are those of `start_scan`.
///
/// # Errors
/// `InvalidArgument` for a bad letter, `NotFound` when no such drive is mounted, `Rejected` when
/// it is not a cloud virtual drive, `Busy` or `Failed`.
pub fn start_cloud_scan(
    state: &AppState,
    sink: Arc<dyn EventSink>,
    letter: &str,
) -> IpcResult<ScanStarted> {
    let (volume, _) = cloud_volume(state, letter)?;
    let scan_id = state.hub.start(
        Arc::clone(&state.platform),
        sink,
        ScanRequest {
            root: PathBuf::from(&volume.root),
            letter: Some(volume.letter),
            method: ScanMethod::Cloud,
            volume: volume.class,
            capacity: volume.total_bytes,
            free_bytes: volume.free_bytes,
            volume_serial: None,
            scans_dir: None,
            config: ScanConfig {
                resolve_reparse_targets: false,
                ..state.platform.scan_config(volume.letter)
            },
            settings: state.lock_settings().settings.clone(),
            history: None,
        },
    )?;
    Ok(ScanStarted { scan_id })
}

/// The cloud virtual drive at `letter`.
///
/// # Errors
/// `InvalidArgument`, `NotFound` or `Rejected` (an ordinary drive).
pub(super) fn cloud_volume(state: &AppState, letter: &str) -> IpcResult<(Volume, CloudDrive)> {
    let letter = validate::drive_letter(letter)?;
    let volume = state
        .platform
        .volumes()
        .into_iter()
        .find(|v| v.letter == letter)
        .ok_or_else(|| IpcError::not_found(format!("el disco {letter}: no está disponible")))?;
    let cloud = volume.cloud.ok_or_else(|| {
        IpcError::rejected(format!("el disco {letter}: no es un disco en la nube"))
    })?;
    Ok((volume, cloud))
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
#[cfg(test)]
pub fn get_node(
    state: &AppState,
    scan_id: u64,
    node_id: NodeId,
    depth: Option<u32>,
) -> IpcResult<ExplorerView> {
    get_node_view(state, scan_id, node_id, depth, false)
}

/// Like [`get_node`]; with `small`, the children are the ones the pruning groups (largest first,
/// up to `SMALL_LIST_MAX`), each as a leaf, so the UI can list and open them. That list has no
/// levels: its `depth` is ignored.
///
/// # Errors
/// The same as [`get_node`].
pub fn get_node_view(
    state: &AppState,
    scan_id: u64,
    node_id: NodeId,
    depth: Option<u32>,
    small: bool,
) -> IpcResult<ExplorerView> {
    let depth = depth
        .filter(|_| !small)
        .map(|d| validate::in_range("depth", d, validate::MIN_DEPTH, validate::MAX_DEPTH))
        .transpose()?;
    let loaded = state.hub.loaded(scan_id)?;
    let mut prune = PruneConfig::for_capacity(loaded.capacity);
    if let Some(depth) = depth {
        prune.max_depth = depth;
    }
    // REQ-097: the marks follow the exclusions saved now, not the ones of the scan.
    let patterns = state.lock_settings().settings.exclusions.clone();
    let excluded = loaded.exclusion_env.matcher(&patterns);
    // REQ-018, REQ-089: lock, tier and «holds a System root» per node. Only hints for the UI;
    // every order checks again in the backend.
    let mark = |id: NodeId| {
        let path = loaded.tree.path(id);
        let tier = loaded.protected.tier_of(&path);
        view::NodeMark {
            protected: tier.is_some(),
            excluded: !excluded.is_empty() && excluded.is_excluded(&path),
            tier: tier.map(Tier::token),
            contains_system: tier.is_none() && loaded.protected.covers_tier(&path, Tier::System),
        }
    };
    let view = if small {
        view::small_marked(&loaded.tree, node_id, &prune, SMALL_LIST_MAX, &mark)
    } else {
        view::explorer_marked(&loaded.tree, node_id, &prune, &mark)
    };
    view.ok_or_else(|| IpcError::not_found("el nodo no existe en este análisis"))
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
    let (report, rules_note) = loaded.report_and_note();
    let candidates = &report.candidates;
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
                loaded.tree.category(c.node),
            )
        })
        .collect();
    Ok(RecommendationsPage {
        scan_id,
        total: u32::try_from(candidates.len()).unwrap_or(u32::MAX),
        offset,
        total_freeable_bytes: report.total_freeable_bytes(),
        items,
        protected_zones: loaded.zones.clone(),
        disabled: report
            .disabled
            .iter()
            .take(MAX_DISABLED)
            .map(|d| DisabledRuleDto {
                id: d.id.clone(),
                reason: d.reason.clone(),
                marker: d.marker.clone(),
            })
            .collect(),
        rules_note,
        estimated_from_ms: (loaded.source == ScanSource::Saved).then_some(loaded.finished_at_ms),
    })
}
