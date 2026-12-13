//! `get_scan_history`: the digests kept after each completed scan, per drive (REQ-086).
//!
//! The files are read back as untrusted input: `spacewise_scanner::digest::read_history`
//! validates sizes, counts and names before anything reaches the UI. A file that fails that
//! check is reported as unreadable and is replaced by the next scan of that drive.

use std::fs;
use std::path::Path;

use serde::Serialize;
use spacewise_scanner::digest::{self, Digest, FolderDelta};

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
}

impl From<FolderDelta> for FolderDeltaDto {
    fn from(d: FolderDelta) -> Self {
        Self {
            path: d.path,
            before: d.before,
            after: d.after,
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
    Ok(read_dir(&state.data_dir.history_dir()))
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
        points,
        growth,
        unreadable: false,
    }
}
