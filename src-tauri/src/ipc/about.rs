//! «Acerca de» and the appearance (REQ-009, REQ-010, REQ-011, REQ-017). Nothing here takes a
//! string from the interface: links are picked by name from a closed list.

use serde::Serialize;

use super::error::{IpcError, IpcResult};
use crate::appearance::{self, AppearanceDto};
use crate::data_dir::DataMode;
use crate::shell_open::{self, Link};
use crate::state::AppState;

/// What «Acerca de» shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AboutDto {
    pub version: String,
    pub install: &'static str,
    pub windows_build: u32,
    pub arch: &'static str,
}

/// `get_appearance`.
#[must_use]
pub fn get_appearance(state: &AppState) -> AppearanceDto {
    appearance::current(state)
}

/// `get_about`.
#[must_use]
pub fn get_about(state: &AppState) -> AboutDto {
    AboutDto {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        install: if state.data_dir.mode() == DataMode::Portable {
            "portable"
        } else {
            "installed"
        },
        windows_build: state.facts.windows_build(),
        arch: match crate::reports::model::Arch::current() {
            crate::reports::model::Arch::X86_64 => "x86_64",
            crate::reports::model::Arch::Aarch64 => "aarch64",
            crate::reports::model::Arch::X86 => "x86",
        },
    }
}

/// `open_link(link)`.
///
/// # Errors
/// `Failed` when the shell cannot open it.
pub fn open_link(state: &AppState, link: Link) -> IpcResult<()> {
    shell_open::open_link(
        state.shell.as_ref(),
        link,
        env!("CARGO_PKG_VERSION"),
        state.facts.windows_build(),
    )
    .map_err(|error| {
        tracing::warn!(%error, "no se pudo abrir el enlace");
        IpcError::failed("no se pudo abrir el enlace")
    })
}
