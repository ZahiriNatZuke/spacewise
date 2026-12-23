//! Cloud storage commands (REQ-087, REQ-088): what each sync root keeps on the disk, the Google
//! Drive cache, and «Liberar espacio (se queda en la nube)». No command takes a path: the free-up
//! acts on the ids of a list the backend stored for the live scan.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::Serialize;
use spacewise_cleaner::dehydrate::{self, FileResult, FolderGroup, Outcome};
use spacewise_cleaner::engine;
use spacewise_cleaner::oplog::{OpAction, OpRecord};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::syncroots::{SyncRoot, is_within};

use super::clean::{RunSlot, with_mutex};
use super::error::{IpcError, IpcResult};
use super::scan::require_live_scan;
use super::validate;
use crate::native_confirm;
use crate::state::AppState;

/// Rule id the operations log shows for a free-up.
pub const FREE_UP_RULE: &str = "cloud-free-up";
/// Folders listed at most in one free-up list.
pub const MAX_GROUPS: usize = 500;
/// How long a free-up waits for the sync client to drop the local copies before it measures.
const SETTLE: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(500);

/// One sync root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncRootDto {
    pub id: u32,
    /// `onedrive`, `google_drive`, `dropbox`, `icloud`, `box` or `other`.
    pub provider: &'static str,
    /// Name the provider registered («OneDrive - Personal»).
    pub name: String,
    pub path: String,
    /// The folder could be walked: the sizes below are real.
    pub measured: bool,
    /// Bytes on the disk of the files whose content is local.
    pub local_bytes: u64,
    /// Logical bytes of the files that are only in the cloud.
    pub online_only_bytes: u64,
    /// Bytes on the disk of the files marked «Mantener siempre en este dispositivo».
    pub pinned_bytes: u64,
    pub files: u64,
    pub online_only_files: u64,
    /// The provider frees up space on request (REQ-088).
    pub can_free_up: bool,
}

/// The content cache of Google Drive for desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveFsDto {
    /// Letter of the drive the cache is on (`C`); empty when the path has none.
    pub drive: String,
    pub content_cache_bytes: u64,
    pub total_bytes: u64,
    pub accounts: u32,
}

/// Answer of `get_cloud_storage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CloudStorageDto {
    pub roots: Vec<SyncRootDto>,
    /// `None` when Google Drive for desktop is not installed for this user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drivefs: Option<DriveFsDto>,
}

/// One folder of the free-up list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FreeUpGroupDto {
    pub id: u32,
    /// Name of the sync root it belongs to.
    pub root: String,
    pub folder: String,
    pub bytes: u64,
    pub files: u32,
}

/// Answer of `get_free_up`: the folders whose files can be freed up, largest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FreeUpDto {
    pub scan_id: u64,
    pub groups: Vec<FreeUpGroupDto>,
    pub total_bytes: u64,
    pub total_files: u64,
    /// More folders than listed: the smallest were left out.
    pub truncated: bool,
}

/// Answer of `run_free_up`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FreeUpReportDto {
    /// Files whose local copy the sync client was asked to drop.
    pub requested: u32,
    /// Bytes on the disk of those files, as the list showed them.
    pub requested_bytes: u64,
    /// Bytes the disk has actually freed so far (allocation before and after).
    pub freed_bytes: u64,
    /// Requested files the sync client has not freed yet.
    pub pending: u32,
    /// Files left alone because they changed since the list (pinned, edited, moved).
    pub skipped: u32,
    pub failed: u32,
}

/// The free-up list stored for the live scan: the only source of paths for `run_free_up`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeUpPreview {
    pub scan_id: u64,
    /// `(root, group)` in the order of the ids.
    pub groups: Vec<(SyncRoot, FolderGroup)>,
}

fn root_dto(
    id: usize,
    root: &SyncRoot,
    usage: Option<spacewise_scanner::syncroots::Usage>,
) -> SyncRootDto {
    let u = usage.unwrap_or_default();
    SyncRootDto {
        id: u32::try_from(id).unwrap_or(u32::MAX),
        provider: root.provider.token(),
        name: root.display_name.clone(),
        path: root.path.clone(),
        measured: usage.is_some(),
        local_bytes: u.local_bytes,
        online_only_bytes: u.online_only_bytes,
        pinned_bytes: u.pinned_bytes,
        files: u.files,
        online_only_files: u.online_only_files,
        can_free_up: root.provider.supports_dehydration(),
    }
}

/// `get_cloud_storage`: every registered sync root measured by its attributes (no file is
/// opened, nothing downloads) and the Google Drive cache. Read-only; it may take a few seconds.
#[must_use]
pub fn get_cloud_storage(state: &AppState) -> CloudStorageDto {
    let cancel = CancelToken::new();
    let roots = state.cloud.sync_roots();
    let roots = roots
        .iter()
        .enumerate()
        .map(|(i, r)| root_dto(i, r, state.cloud.measure(r, &cancel)))
        .collect();
    let drivefs = state.cloud.drivefs(&cancel).map(|c| DriveFsDto {
        drive: scan_drive(&c.path.to_string_lossy())
            .map(String::from)
            .unwrap_or_default(),
        content_cache_bytes: c.content_cache_bytes,
        total_bytes: c.total_bytes,
        accounts: c.accounts,
    });
    CloudStorageDto { roots, drivefs }
}

/// The drive of the scanned root (`C`), uppercase.
fn scan_drive(root_path: &str) -> Option<char> {
    let text = root_path.trim_start_matches(r"\\?\");
    let mut chars = text.chars();
    let letter = chars.next()?;
    (letter.is_ascii_alphabetic() && chars.next() == Some(':')).then(|| letter.to_ascii_uppercase())
}

/// `get_free_up(scan_id)`: the files of the scanned drive's sync roots that can be freed up,
/// grouped by folder. Needs the live scan: a saved or older one is refused. The list is stored
/// for `run_free_up`; nothing on disk changes.
///
/// # Errors
/// `Rejected` (not the live scan of this session: a saved, older or missing one, REQ-084), `Failed`.
pub fn get_free_up(state: &AppState, scan_id: u64) -> IpcResult<FreeUpDto> {
    // REQ-084: only the live scan of this session; a saved scan is read-only.
    let loaded = require_live_scan(state, scan_id)?;
    let drive = scan_drive(&loaded.tree.path(0))
        .ok_or_else(|| IpcError::rejected("el análisis no es de un disco con letra"))?;
    let cancel = CancelToken::new();
    let mut groups: Vec<(SyncRoot, FolderGroup)> = Vec::new();
    for root in state.cloud.sync_roots() {
        if !root.provider.supports_dehydration() || scan_drive(&root.path) != Some(drive) {
            continue;
        }
        let candidates = match state.cloud.candidates(&root, &cancel) {
            Ok(c) => c,
            Err(error) => {
                tracing::warn!(%error, "no se pudo recorrer una carpeta en la nube");
                continue;
            }
        };
        for group in dehydrate::group_by_folder(candidates) {
            groups.push((root.clone(), group));
        }
    }
    groups.sort_by(|a, b| {
        b.1.bytes
            .cmp(&a.1.bytes)
            .then_with(|| a.1.folder.cmp(&b.1.folder))
    });
    let truncated = groups.len() > MAX_GROUPS;
    groups.truncate(MAX_GROUPS);
    let dto = FreeUpDto {
        scan_id,
        groups: groups
            .iter()
            .enumerate()
            .map(|(i, (root, g))| FreeUpGroupDto {
                id: u32::try_from(i).unwrap_or(u32::MAX),
                root: root.display_name.clone(),
                folder: g.folder.clone(),
                bytes: g.bytes,
                files: u32::try_from(g.files.len()).unwrap_or(u32::MAX),
            })
            .collect(),
        total_bytes: groups
            .iter()
            .map(|(_, g)| g.bytes)
            .fold(0u64, u64::saturating_add),
        total_files: groups.iter().map(|(_, g)| g.files.len() as u64).sum(),
        truncated,
    };
    *state.lock_free_up() = Some(FreeUpPreview { scan_id, groups });
    Ok(dto)
}

/// The name the dialog shows: the first registered name, else «OneDrive» (the only provider
/// that frees up on request).
fn provider_name(roots: &[&SyncRoot]) -> String {
    roots
        .iter()
        .map(|r| r.display_name.trim())
        .find(|n| !n.is_empty())
        .map_or_else(|| "OneDrive".to_owned(), str::to_owned)
}

/// `run_free_up(scan_id, group_ids)`: after the native confirmation, asks the sync client to drop
/// the local copy of the files of the chosen folders (attributes only: nothing is opened or
/// deleted, REQ-088), logs each file, then measures what the disk actually freed.
///
/// # Errors
/// `InvalidArgument` (ids), `Rejected` (not the live scan of this session: a saved, older or missing one, REQ-084), `Rejected` (no stored list
/// for that scan, unknown id), `Cancelled` (the dialog), `Busy` (a cleanup runs), `Failed`.
pub fn run_free_up(
    state: &AppState,
    scan_id: u64,
    group_ids: &[u32],
) -> IpcResult<FreeUpReportDto> {
    let ids = validate::id_list("group_ids", group_ids, MAX_GROUPS)?;
    if ids.is_empty() {
        return Err(IpcError::invalid("no se eligió ninguna carpeta"));
    }
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(IpcError::invalid("hay carpetas repetidas"));
    }
    // The live scan still has to be the one of the list.
    require_live_scan(state, scan_id)?;
    let preview = state
        .lock_free_up()
        .clone()
        .filter(|p| p.scan_id == scan_id)
        .ok_or_else(|| {
            IpcError::rejected("no hay una lista para liberar espacio de ese análisis")
        })?;
    let mut chosen: Vec<&(SyncRoot, FolderGroup)> = Vec::with_capacity(ids.len());
    for id in ids {
        chosen.push(
            preview.groups.get(*id as usize).ok_or_else(|| {
                IpcError::rejected(format!("la carpeta {id} no está en la lista"))
            })?,
        );
    }
    let files: u64 = chosen.iter().map(|(_, g)| g.files.len() as u64).sum();
    let bytes = chosen
        .iter()
        .map(|(_, g)| g.bytes)
        .fold(0u64, u64::saturating_add);
    if state.lock_cleanup_run().is_some() {
        return Err(IpcError::busy("hay otra limpieza en curso"));
    }
    let roots: Vec<&SyncRoot> = chosen.iter().map(|(r, _)| r).collect();
    let provider = provider_name(&roots);
    if !native_confirm::confirm_free_up(
        state.dialog.as_ref(),
        state.lock_settings().settings.language,
        &provider,
        files,
        bytes,
    ) {
        return Err(IpcError::cancelled(
            "se canceló la confirmación; no se liberó nada",
        ));
    }
    let cancel = engine::CancelToken::new();
    let _slot = RunSlot::take(state, &cancel)?;
    with_mutex(state, |guard| {
        let fs = state.cloud.placeholders();
        let mut results: Vec<FileResult> = Vec::new();
        for (root, group) in &chosen {
            // One by one, so stopping does not wait for the whole folder.
            for file in &group.files {
                if cancel.is_cancelled() {
                    break;
                }
                if is_within(&file.path, &root.path) {
                    results.extend(dehydrate::free_up(
                        fs.as_ref(),
                        Path::new(&root.path),
                        std::slice::from_ref(file),
                    ));
                }
            }
        }
        // The sync client drops the local copies on its own; give it a moment before measuring.
        let start = Instant::now();
        let dehydrate::Progress {
            freed_bytes: freed,
            pending,
        } = loop {
            let now = dehydrate::measure(fs.as_ref(), &results);
            if cancel.is_cancelled() || now.pending == 0 || start.elapsed() >= SETTLE {
                break now;
            }
            std::thread::sleep(POLL);
        };
        for r in &results {
            let record = OpRecord {
                rule_id: FREE_UP_RULE.to_owned(),
                path: r.path.clone(),
                size: r.bytes,
                action: OpAction::Dehydrate,
                // `skipped:<why>` like the cleanup results, so the history reads the reason.
                result: match &r.outcome {
                    Outcome::Skipped(why) => format!("skipped:{why}"),
                    other => other.token().to_owned(),
                },
                dry_run: false,
                detail: match &r.outcome {
                    Outcome::Failed(e) => Some(e.clone()),
                    _ => None,
                },
                sha256: None,
                approved_by_user: false,
                expert: false,
            };
            if let Err(error) = state.backend.oplog().append(guard, &record) {
                tracing::warn!(%error, "no se pudo anotar una liberación de espacio");
            }
        }
        let note = OpRecord::note(
            "cloud_free_up_measured",
            Some(format!("freed_bytes={freed} pending={pending}")),
        );
        if let Err(error) = state.backend.oplog().append(guard, &note) {
            tracing::warn!(%error, "no se pudo anotar lo liberado");
        }
        let count = |f: fn(&Outcome) -> bool| {
            u32::try_from(results.iter().filter(|r| f(&r.outcome)).count()).unwrap_or(u32::MAX)
        };
        Ok(FreeUpReportDto {
            requested: count(|o| *o == Outcome::Requested),
            requested_bytes: results
                .iter()
                .filter(|r| r.outcome == Outcome::Requested)
                .map(|r| r.bytes)
                .fold(0u64, u64::saturating_add),
            freed_bytes: freed,
            pending: u32::try_from(pending).unwrap_or(u32::MAX),
            skipped: count(|o| matches!(o, Outcome::Skipped(_))),
            failed: count(|o| matches!(o, Outcome::Failed(_))),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drive_of_a_scan_root() {
        assert_eq!(scan_drive(r"C:\"), Some('C'));
        assert_eq!(scan_drive(r"\\?\d:\"), Some('D'));
        assert_eq!(scan_drive(r"\\server\share"), None);
        assert_eq!(scan_drive(""), None);
    }
}
