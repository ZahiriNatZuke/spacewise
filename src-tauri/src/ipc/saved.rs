//! Saved scans (REQ-082 to REQ-085): list them per drive, load one into the single tree slot,
//! measure and delete them. The UI names a drive letter, never a path: the file is found from the
//! serial of the volume mounted at that letter, and a file whose header names another letter or
//! another serial is not shown for it (a reformatted volume gets a new serial).

use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use spacewise_scanner::persist::{self, PersistError, SavedHeader};
use spacewise_scanner::view::CategoryBytes;
use spacewise_scanner::volumes::Volume;

use super::error::{ErrorCode, IpcError, IpcResult};
use super::scan::{self, Loaded, ScanSource};
use super::validate;
use super::zones;
use crate::state::AppState;

/// The saved scan of one drive, read from its header only (the tree stays on disk).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavedScanDto {
    pub letter: String,
    /// When the scan ended, in milliseconds since the Unix epoch.
    pub finished_at_ms: u64,
    pub elapsed_ms: u64,
    pub entries: u64,
    pub files: u64,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    /// Bytes per category of the files, in the order of the first eight segments of the bar.
    pub category_bytes: CategoryBytes,
    /// Capacity and free space of the volume when it was scanned.
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// Size of the saved file.
    pub file_bytes: u64,
    /// Bytes deleted or sent to the Recycle Bin on this drive after the scan.
    pub cleaned_bytes: u64,
    /// How many cleanups that was: a tool does not say how many bytes it freed.
    pub cleaned_items: u64,
}

impl SavedScanDto {
    fn new(
        header: &SavedHeader,
        file_bytes: u64,
        (cleaned_items, cleaned_bytes): (u64, u64),
    ) -> Self {
        let s = &header.summary;
        Self {
            letter: header.meta.letter.to_string(),
            finished_at_ms: header.meta.finished_at_ms,
            elapsed_ms: header.meta.elapsed_ms,
            entries: u64::from(s.nodes),
            files: u64::from(s.files),
            logical_bytes: s.logical,
            allocated_bytes: s.on_disk,
            category_bytes: CategoryBytes {
                logical: s.categories_logical,
                on_disk: s.categories_on_disk,
            },
            total_bytes: header.meta.capacity,
            free_bytes: header.meta.free_bytes,
            file_bytes,
            cleaned_bytes,
            cleaned_items,
        }
    }
}

/// Answer of `load_saved_scan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LoadedScanDto {
    /// Id for `get_node`, `get_recommendations` and `open_in_explorer`.
    pub scan_id: u64,
    /// Always `true` for a saved scan; `false` when the drive's live scan of this session was
    /// already in memory and is returned instead (same data, and it can still be cleaned).
    pub read_only: bool,
    pub finished_at_ms: u64,
    /// Read with administrator permissions.
    pub elevated: bool,
}

/// Answer of `get_saved_scans_size` and `delete_saved_scans`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SavedScansSizeDto {
    pub files: u64,
    pub bytes: u64,
}

/// The volume at `letter`, its serial and the path of its saved scan.
fn locate(state: &AppState, letter: char) -> IpcResult<(Volume, u64, std::path::PathBuf)> {
    let volume = state
        .platform
        .volumes()
        .into_iter()
        .find(|v| v.letter == letter)
        .ok_or_else(|| IpcError::not_found(format!("el disco {letter}: no está disponible")))?;
    let serial = state
        .platform
        .volume_serial(&volume)
        .ok_or_else(|| IpcError::not_found("no hay un análisis guardado de este disco"))?;
    let path = state.data_dir.scans_dir().join(persist::file_name(serial));
    Ok((volume, serial, path))
}

/// Logs and drops a saved scan that failed its checks; a newer format is left alone.
fn discard(path: &Path, error: &PersistError) {
    match error {
        PersistError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        PersistError::NewerVersion(_) => {
            tracing::info!(%error, "análisis guardado de una versión más nueva; se ignora");
        }
        PersistError::Invalid(_) => {
            tracing::warn!(%error, "análisis guardado no válido; se descarta");
            if let Err(e) = fs::remove_file(path) {
                tracing::warn!(error = %e, "no se pudo borrar el análisis guardado no válido");
            }
        }
        _ => tracing::warn!(%error, "no se pudo leer el análisis guardado"),
    }
}

/// The header of the saved scan of `volume` when it belongs to it (same serial and letter).
fn header_for(volume: &Volume, serial: u64, path: &Path) -> Option<SavedHeader> {
    match persist::read_header(path) {
        Ok(h) if h.meta.volume_serial == serial && h.meta.letter == volume.letter => Some(h),
        Ok(_) => None,
        Err(error) => {
            discard(path, &error);
            None
        }
    }
}

/// `list_saved_scans`: the saved scan of every mounted drive that has one (REQ-083).
#[must_use]
pub fn list_saved_scans(state: &AppState) -> Vec<SavedScanDto> {
    let dir = state.data_dir.scans_dir();
    let volumes = state.platform.volumes();
    volumes
        .iter()
        .filter_map(|volume| {
            let serial = state.platform.volume_serial(volume)?;
            let path = dir.join(persist::file_name(serial));
            let header = header_for(volume, serial, &path)?;
            let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let cleaned =
                super::cleaned::since(state, &volumes, volume.letter, header.meta.finished_at_ms);
            Some(SavedScanDto::new(&header, bytes, cleaned))
        })
        .collect()
}

/// `load_saved_scan(letter)`: reads the saved scan of a drive into the single tree slot
/// (REQ-041, REQ-083). The tree in memory is set aside (0.4.2); its own saved file is untouched. The
/// recommendations are computed on the loaded tree with the current settings, as estimates.
/// When the drive's scan of this session is already in memory, that one is returned.
///
/// # Errors
/// `InvalidArgument` (letter), `NotFound` (no drive, no saved scan, or a saved scan that failed
/// its checks and was discarded), `Busy` (a scan or another load is running), `Failed` (I/O).
pub fn load_saved_scan(state: &AppState, letter: &str) -> IpcResult<LoadedScanDto> {
    let letter = validate::drive_letter(letter)?;
    let (volume, serial, path) = locate(state, letter)?;
    let header = header_for(&volume, serial, &path)
        .ok_or_else(|| IpcError::not_found("no hay un análisis guardado de este disco"))?;
    let finished = header.meta.finished_at_ms;
    let same = |l: &Loaded| {
        l.volume_serial == Some(serial) && l.letter == Some(letter) && l.finished_at_ms == finished
    };
    let loaded = state.hub.load_saved(same, |scan_id| {
        let started = std::time::Instant::now();
        let (header, tree) = persist::load(&path).map_err(|error| {
            discard(&path, &error);
            match error {
                PersistError::Io(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    IpcError::failed(format!("no se pudo leer el análisis guardado: {e}"))
                }
                _ => IpcError::not_found("no hay un análisis guardado válido de este disco"),
            }
        })?;
        tracing::info!(
            nodes = tree.len(),
            ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "análisis guardado cargado"
        );
        let settings = state.lock_settings().settings.clone();
        let rule_env = state.platform.rule_env();
        let never = || false;
        let report = scan::build_report(
            &rule_env,
            &tree,
            header.meta.volume_class,
            &settings,
            &never,
            &|_| {},
        );
        let zones = zones::measure(&tree, &rule_env.protected);
        let exclusion_env = scan::ExclusionEnv::from_rule_env(&rule_env);
        Ok(Loaded {
            exclusion_env,
            scan_id,
            source: ScanSource::Saved,
            letter: Some(letter),
            volume_serial: Some(serial),
            finished_at_ms: header.meta.finished_at_ms,
            elevated: header.meta.elevated,
            tree,
            capacity: header.meta.capacity,
            protected: rule_env.protected,
            report,
            zones,
            settings,
            // Explored only: a rescan reads the journal position from the file itself.
            journal: None,
        })
    })?;
    // REQ-097: a list saved in Settings while the file was being read counts too. The saved scan
    // stays read-only: only its estimates follow the exclusions.
    state
        .hub
        .apply_latest_exclusions(&loaded, state.platform.as_ref());
    Ok(dto(&loaded))
}

fn dto(loaded: &Arc<Loaded>) -> LoadedScanDto {
    LoadedScanDto {
        scan_id: loaded.scan_id,
        read_only: loaded.source == ScanSource::Saved,
        finished_at_ms: loaded.finished_at_ms,
        elevated: loaded.elevated,
    }
}

/// Regular files directly in `dir` (links are never followed or counted).
fn files_in(dir: &Path) -> Vec<(std::path::PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let meta = fs::symlink_metadata(e.path()).ok()?;
            meta.is_file().then(|| (e.path(), meta.len()))
        })
        .collect()
}

fn is_link(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            m.file_attributes() & 0x400 != 0 || m.is_symlink()
        }
        #[cfg(not(windows))]
        {
            m.is_symlink()
        }
    })
}

/// `get_saved_scans_size`: what the saved scans take on disk (REQ-085).
#[must_use]
pub fn get_saved_scans_size(state: &AppState) -> SavedScansSizeDto {
    let dir = state.data_dir.scans_dir();
    if is_link(&dir) {
        return SavedScansSizeDto { files: 0, bytes: 0 };
    }
    let files = files_in(&dir);
    SavedScansSizeDto {
        files: files.len() as u64,
        bytes: files.iter().map(|(_, b)| b).sum(),
    }
}

/// `delete_saved_scans`: deletes every saved scan (REQ-085) and drops a saved scan from memory.
/// A live scan of this session stays in memory. Returns what was deleted.
///
/// # Errors
/// `Busy` while a scan runs, a saved scan is being read or a finished scan is still being saved,
/// `Failed` when a file cannot be deleted (the rest are still deleted).
pub fn delete_saved_scans(state: &AppState) -> IpcResult<SavedScansSizeDto> {
    let dir = state.data_dir.scans_dir();
    let outcome = state.hub.while_idle_and_saved(|| {
        if is_link(&dir) {
            return Err(IpcError::failed(
                "la carpeta de escaneos es un punto de reanálisis",
            ));
        }
        let mut deleted = SavedScansSizeDto { files: 0, bytes: 0 };
        let mut failed = 0u64;
        for (path, bytes) in files_in(&dir) {
            match fs::remove_file(&path) {
                Ok(()) => {
                    deleted.files += 1;
                    deleted.bytes += bytes;
                }
                Err(error) => {
                    failed += 1;
                    tracing::warn!(%error, "no se pudo borrar un análisis guardado");
                }
            }
        }
        if failed > 0 {
            return Err(IpcError::failed(format!(
                "no se pudieron borrar {failed} escaneos guardados"
            )));
        }
        Ok(deleted)
    });
    if outcome
        .as_ref()
        .map_or_else(|e| e.code != ErrorCode::Busy, |_| true)
    {
        state.hub.forget_saved();
    }
    outcome
}
