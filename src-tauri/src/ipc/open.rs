//! Commands that open something with the shell (REQ-057, REQ-079). Neither takes a string from
//! the UI: `open_settings` takes the id of a candidate of the loaded scan and the backend reads
//! the `ms-settings:` page from the seed rule of that candidate; `open_releases_page` takes
//! nothing and opens the compiled URL.

use spacewise_rules::load::load_embedded;

use super::error::{IpcError, IpcResult};
use crate::data_dir::DataMode;
use crate::shell_open;
use crate::state::AppState;

/// `open_settings(candidate_id)`: opens the Windows Settings page of the candidate's rule.
///
/// # Errors
/// `NoScan` without a finished scan, `NotFound` for an unknown candidate, `Rejected` when its rule
/// has no Settings page (or the rules are not available) and `Failed` when the shell fails.
pub fn open_settings(state: &AppState, candidate_id: u32) -> IpcResult<()> {
    let loaded = state.hub.current()?;
    let candidate = loaded
        .report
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
