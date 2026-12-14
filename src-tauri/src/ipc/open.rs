//! Commands that open something with the shell (REQ-057, REQ-079). Neither takes a string from
//! the UI: `open_settings` takes the id of a candidate of the loaded scan and the backend reads
//! the `ms-settings:` page from the seed rule of that candidate; `open_releases_page` takes
//! nothing and opens the compiled URL; `open_in_explorer` takes a scan id and a node id and the
//! backend resolves the path from the tree of that scan.

use spacewise_rules::load::load_embedded;
use spacewise_scanner::tree::NodeId;

use super::error::{IpcError, IpcResult};
use super::scan::ScanSource;
use crate::data_dir::DataMode;
use crate::shell_open;
use crate::state::AppState;

/// `open_settings(candidate_id)`: opens the Windows Settings page of the candidate's rule.
///
/// # Errors
/// `Rejected` without a live scan (REQ-084) or when the candidate's rule has no Settings page,
/// `NotFound` for an unknown candidate and `Failed` when the shell fails.
pub fn open_settings(state: &AppState, candidate_id: u32) -> IpcResult<()> {
    // An action on a candidate: only over the live scan (REQ-084).
    let loaded = state.hub.current_live()?;
    let report = loaded.report();
    let candidate = report
        .candidates
        .get(candidate_id as usize)
        .ok_or_else(|| IpcError::not_found(format!("el candidato {candidate_id} no existe")))?;
    let rules =
        load_embedded().map_err(|e| IpcError::failed(format!("reglas no disponibles: {}", e.0)))?;
    let uri = rules
        .active()
        .find(|r| r.id == candidate.rule_id)
        .and_then(|r| r.settings_uri.as_deref())
        .ok_or_else(|| {
            IpcError::rejected("este candidato no tiene una página de Configuración asociada")
        })?;
    shell_open::open_settings_page(state.shell.as_ref(), uri).map_err(|error| {
        tracing::warn!(%error, "no se pudo abrir la Configuración de Windows");
        IpcError::failed("no se pudo abrir la Configuración de Windows")
    })
}

/// `open_releases_page`: opens the releases page in the default browser (portable build only,
/// REQ-079).
///
/// # Errors
/// `Rejected` in the installed build (it updates itself) and `Failed` when the shell fails.
pub fn open_releases_page(state: &AppState) -> IpcResult<()> {
    if state.data_dir.mode() != DataMode::Portable {
        return Err(IpcError::rejected(
            "la versión instalada se actualiza desde la propia aplicación",
        ));
    }
    shell_open::open_releases_page(state.shell.as_ref()).map_err(|error| {
        tracing::warn!(%error, "no se pudo abrir la página de versiones");
        IpcError::failed("no se pudo abrir la página de versiones")
    })
}

/// `open_recycle_bin`: opens the Recycle Bin in Windows Explorer, to restore from there (REQ-025 of
/// 0.4). No argument: the target is a constant of the program.
///
/// # Errors
/// `Failed` when the shell fails.
pub fn open_recycle_bin(state: &AppState) -> IpcResult<()> {
    shell_open::open_recycle_bin(state.shell.as_ref()).map_err(|error| {
        tracing::warn!(%error, "no se pudo abrir la Papelera");
        IpcError::failed("no se pudo abrir la Papelera")
    })
}

/// `open_cloud_storage(letter)`: opens the page where the provider of that cloud virtual drive says
/// what takes up the account's space (REQ-028 of 0.4). The page comes from a closed list of the
/// program; the UI only names the drive.
///
/// # Errors
/// `InvalidArgument`, `NotFound`, `Rejected` (not a cloud drive) and `Failed` when the shell fails.
pub fn open_cloud_storage(state: &AppState, letter: &str) -> IpcResult<()> {
    let (_, cloud) = super::read::cloud_volume(state, letter)?;
    shell_open::open_cloud_storage(state.shell.as_ref(), cloud).map_err(|error| {
        tracing::warn!(%error, "no se pudo abrir la página de almacenamiento de la nube");
        IpcError::failed("no se pudo abrir la página de almacenamiento")
    })
}

/// `open_in_explorer(scan_id, node_id)`: shows a folder or file of the scan in Windows Explorer,
/// selected in its parent folder (REQ-057: a command of our own, no `opener` plugin).
///
/// The UI sends ids, never a path: the backend resolves the path from the tree of the scan it
/// holds, so nothing outside that tree can be shown, and the result is checked again to be a plain
/// drive path before the shell is reached. It only reveals; it deletes and runs nothing.
///
/// # Errors
/// `NoScan` without a finished scan, `NotFound` for an old scan, a node that is not in its tree
/// or, in a saved scan, a path that no longer exists, `Rejected` for a path outside the plain
/// drive form and `Failed` when the shell fails.
pub fn open_in_explorer(state: &AppState, scan_id: u64, node_id: NodeId) -> IpcResult<()> {
    let loaded = state.hub.loaded(scan_id)?;
    if !loaded.tree.contains(node_id) {
        return Err(IpcError::not_found("el nodo no existe en este análisis"));
    }
    let path = loaded.tree.path(node_id);
    // A saved scan may be old (REQ-083): show only what still exists.
    if loaded.source == ScanSource::Saved && std::fs::symlink_metadata(&path).is_err() {
        return Err(IpcError::not_found("esa carpeta ya no existe"));
    }
    shell_open::reveal_scanned_path(state.shell.as_ref(), &path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::InvalidInput {
            return IpcError::rejected("esa ruta no se puede mostrar en el Explorador");
        }
        tracing::warn!(%error, "no se pudo abrir el Explorador de Windows");
        IpcError::failed("no se pudo abrir el Explorador de Windows")
    })
}
