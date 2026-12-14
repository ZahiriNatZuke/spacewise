//! `get_scan_history`: the digests kept after each completed scan, per drive (REQ-086).
//!
//! The files are read back as untrusted input: `spacewise_scanner::digest::read_history`
//! validates sizes, counts and names before anything reaches the UI. A file that fails that
//! check is reported as unreadable and is replaced by the next scan of that drive.

use std::fs;
use std::path::Path;

use serde::Serialize;
use spacewise_scanner::digest::{self, Digest, FolderDelta};
use spacewise_scanner::tree::{NodeId, ROOT, Tree};

use super::error::IpcResult;
use crate::state::AppState;

/// Folders listed per direction in the growth of the latest scan.
pub const GROWTH_LIMIT: usize = 10;

/// One completed scan of a drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryPointDto {
    /// When the scan ended, in milliseconds since the Unix epoch.
    pub taken_at_ms: u64,
    pub capacity: u64,
    pub used: u64,
    /// Bytes on disk per category, in the order of the volume bar.
    pub categories: [u64; 8],
}

/// A folder (relative to the drive root) that changed between the two latest scans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderDeltaDto {
    pub path: String,
    pub before: u64,
    pub after: u64,
    /// That folder in the scan in memory ([`VolumeHistoryDto::scan_id`]), if it is still there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nodes: Option<Vec<NodeId>>,
}

impl From<FolderDelta> for FolderDeltaDto {
    fn from(d: FolderDelta) -> Self {
        Self {
            path: d.path,
            before: d.before,
            after: d.after,
            nodes: None,
        }
    }
}

/// What grew and shrank most in the latest scan against the one before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrowthDto {
    pub from_ms: u64,
    pub to_ms: u64,
    pub grew: Vec<FolderDeltaDto>,
    pub shrank: Vec<FolderDeltaDto>,
}

/// History of one drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VolumeHistoryDto {
    /// Drive letter, upper case.
    pub letter: String,
    /// The scan in memory, when it is of this drive: the one the `nodes` of each folder are of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan_id: Option<u64>,
    /// Oldest first.
    pub points: Vec<HistoryPointDto>,
    /// `None` with fewer than two scans.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub growth: Option<GrowthDto>,
    /// The file exists but did not pass validation; the next scan starts it again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unreadable: bool,
}

/// Answer of `get_scan_history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanHistoryDto {
    /// Drives with a history file, by letter.
    pub volumes: Vec<VolumeHistoryDto>,
}

/// `get_scan_history()`.
///
/// # Errors
/// None today: a missing folder is an empty history and a bad file is marked `unreadable`.
pub fn get_scan_history(state: &AppState) -> IpcResult<ScanHistoryDto> {
    let mut history = read_dir(&state.data_dir.history_dir());
    if let Some(loaded) = state.hub.in_memory() {
        let letter = loaded.letter.map(|l| l.to_ascii_uppercase().to_string());
        for volume in &mut history.volumes {
            if Some(&volume.letter) == letter.as_ref() {
                link(volume, loaded.scan_id, &loaded.tree);
            }
        }
    }
    Ok(history)
}

/// Says where the folders that changed are in the tree, so the window can open them in the map
/// without sending a path.
fn link(volume: &mut VolumeHistoryDto, scan_id: u64, tree: &Tree) {
    volume.scan_id = Some(scan_id);
    let Some(growth) = &mut volume.growth else {
        return;
    };
    for folder in growth.grew.iter_mut().chain(&mut growth.shrank) {
        folder.nodes = folders_to(tree, &folder.path);
    }
}

/// The folders from the root of the scan down to `path`, which is relative to it. The digest took
/// its names from a tree of this drive, so they compare as they are.
pub(super) fn folders_to(tree: &Tree, path: &str) -> Option<Vec<NodeId>> {
    let mut parent = ROOT;
    path.split('\\')
        .map(|name| {
            parent = tree
                .children(parent)
                .find(|&child| tree.is_dir(child) && tree.name_lossy(child) == name)?;
            Some(parent)
        })
        .collect()
}

/// Reads every `<LETTER>.json` in `dir`. Other names are ignored.
#[must_use]
pub fn read_dir(dir: &Path) -> ScanHistoryDto {
    let mut volumes = Vec::new();
    for letter in 'A'..='Z' {
        let file = dir.join(format!("{letter}.json"));
        // `symlink_metadata`: a link is never followed out of the data folder.
        match fs::symlink_metadata(&file) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                volumes.push(unreadable(letter));
                continue;
            }
            Err(_) => continue,
        }
        match digest::read_history(&file) {
            Ok(digests) if digests.is_empty() => {}
            Ok(digests) => volumes.push(volume(letter, &digests)),
            Err(error) => {
                tracing::warn!("historial de {letter}: no válido: {error}");
                volumes.push(unreadable(letter));
            }
        }
    }
    ScanHistoryDto { volumes }
}

fn unreadable(letter: char) -> VolumeHistoryDto {
    VolumeHistoryDto {
        letter: letter.to_string(),
        scan_id: None,
        points: Vec::new(),
        growth: None,
        unreadable: true,
    }
}

fn volume(letter: char, digests: &[Digest]) -> VolumeHistoryDto {
    let points = digests
        .iter()
        .map(|d| HistoryPointDto {
            taken_at_ms: d.taken_at_ms,
            capacity: d.capacity,
            used: d.used,
            categories: d.categories,
        })
        .collect();
    let growth = match digests {
        [.., previous, current] => {
            let g = digest::diff(previous, current, GROWTH_LIMIT);
            Some(GrowthDto {
                from_ms: previous.taken_at_ms,
                to_ms: current.taken_at_ms,
                grew: g.grew.into_iter().map(FolderDeltaDto::from).collect(),
                shrank: g.shrank.into_iter().map(FolderDeltaDto::from).collect(),
            })
        }
        _ => None,
    };
    VolumeHistoryDto {
        letter: letter.to_string(),
        scan_id: None,
        points,
        growth,
        unreadable: false,
    }
}
