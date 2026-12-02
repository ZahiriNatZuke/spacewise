//! Update commands (T24; REQ-046, REQ-048, REQ-052, REQ-058, REQ-079).
//!
//! `check_for_update` asks GitHub Releases (only when the switch in Settings is on) and says what
//! it found; `install_update` re-checks, asks in a native dialog opened by Rust and only then
//! downloads and installs. The request is made by Rust through `tauri-plugin-updater`: the WebView
//! never touches the network and gets no plugin permission (REQ-057). The portable build only
//! reports the new version with a compiled link to the releases page and never installs.
//!
//! The rules live in `updater.rs`; this module wires them to the settings, the dialog and the
//! plugin. The plugin sits behind [`UpdateBackend`] so the tests make no request.

use serde::Serialize;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::data_dir::DataMode;
use crate::ipc::error::{IpcError, IpcResult};
use crate::ipc::guard;
use crate::native_confirm::{NativeDialog, confirm_update};
use crate::state::AppState;
use crate::updater::{self, UpdateError, UpdateOffer, Version};

/// Longest wait for the manifest.
const CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// What a check found, for the UI. `Failed` is information, not a blocking error (REQ-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    /// The switch is off: no request was made.
    Disabled,
    UpToDate,
    Available,
    /// The check could not be done (network, bad manifest); the app goes on.
    Failed,
}

/// Result of `check_for_update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateInfoDto {
    pub status: UpdateStatus,
    /// Offered version, when there is one.
    pub version: Option<String>,
    pub notes: Option<String>,
    /// This copy is portable: it only warns, it never installs (REQ-079).
    pub portable: bool,
    /// Compiled link to the releases page; only in the portable build with an update available.
    pub releases_url: Option<String>,
    /// Short Spanish reason when `status` is `failed`.
    pub message: Option<String>,
}

impl UpdateInfoDto {
    fn of(status: UpdateStatus, portable: bool) -> Self {
        Self {
            status,
            version: None,
            notes: None,
            portable,
            releases_url: None,
            message: None,
        }
    }
}

/// Where updates come from. The real one is the updater plugin; tests use a double.
pub trait UpdateBackend {
    /// The newest release, already filtered by the rules of `updater.rs`.
    ///
    /// # Errors
    /// Network or manifest problems, as an `UpdateError`.
    fn check(&self, current: &Version) -> Result<Option<UpdateOffer>, UpdateError>;

    /// Downloads, verifies the signature and installs exactly `offer`.
    ///
    /// # Errors
    /// `Install` when the download, the signature check or the installation failed.
    fn install(&self, offer: &UpdateOffer, current: &Version) -> Result<(), UpdateError>;
}

/// The version of this build.
fn current_version() -> Result<Version, UpdateError> {
    Version::parse(env!("CARGO_PKG_VERSION"))
}

/// Check with the switch and the mode already read (REQ-048: off means the backend is not
/// touched).
pub fn check_impl(
    enabled: bool,
    portable: bool,
    current: &Version,
    backend: &dyn UpdateBackend,
) -> UpdateInfoDto {
    if !enabled {
        return UpdateInfoDto::of(UpdateStatus::Disabled, portable);
    }
    match backend.check(current) {
        Ok(None) => UpdateInfoDto::of(UpdateStatus::UpToDate, portable),
        Ok(Some(offer)) => UpdateInfoDto {
            version: Some(offer.version),
            notes: Some(offer.notes),
            releases_url: portable.then(|| updater::RELEASES_PAGE.to_owned()),
            ..UpdateInfoDto::of(UpdateStatus::Available, portable)
        },
        Err(error) => UpdateInfoDto {
            message: Some(error.to_string()),
            ..UpdateInfoDto::of(UpdateStatus::Failed, portable)
        },
    }
}

/// Install with the switch and the mode already read.
///
/// # Errors
/// `Rejected` (switch off, nothing to install), `UnsupportedInPortable`, `Cancelled` (the user
/// said no: nothing was downloaded) or `Failed`.
pub fn install_impl(
    enabled: bool,
    portable: bool,
    current: &Version,
    backend: &dyn UpdateBackend,
    dialog: &dyn NativeDialog,
) -> IpcResult<()> {
    if !enabled {
        return Err(IpcError::rejected(
            "las actualizaciones están apagadas en Ajustes",
        ));
    }
    if portable {
        return Err(IpcError::unsupported_in_portable_update());
    }
    let offer = backend
        .check(current)
        .map_err(|e| IpcError::failed(e.to_string()))?
        .ok_or_else(|| IpcError::rejected("no hay una versión nueva para instalar"))?;
    if !confirm_update(dialog, &offer.version, &offer.notes) {
        return Err(IpcError::cancelled("actualización cancelada"));
    }
    backend
        .install(&offer, current)
        .map_err(|e| IpcError::failed(e.to_string()))
}

fn mode_and_switch(state: &AppState) -> (bool, bool) {
    let enabled = state.lock_settings().settings.updates_enabled;
    (enabled, state.data_dir.mode() == DataMode::Portable)
}

// ---- the real backend -------------------------------------------------------------------------

struct PluginBackend<R: Runtime>(AppHandle<R>);

impl<R: Runtime> PluginBackend<R> {
    fn fetch(&self) -> Result<Option<tauri_plugin_updater::Update>, UpdateError> {
        let updater = self
            .0
            .updater_builder()
            .timeout(CHECK_TIMEOUT)
            .build()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        tauri::async_runtime::block_on(updater.check())
            .map_err(|e| UpdateError::Network(e.to_string()))
    }
}

impl<R: Runtime> UpdateBackend for PluginBackend<R> {
    fn check(&self, current: &Version) -> Result<Option<UpdateOffer>, UpdateError> {
        match self.fetch()? {
            None => Ok(None),
            Some(update) => updater::offer_from_parts(
                current,
                &update.version,
                update.body.as_deref(),
                update.download_url.as_str(),
                &update.signature,
            ),
        }
    }

    fn install(&self, offer: &UpdateOffer, current: &Version) -> Result<(), UpdateError> {
        // Fetch again and install only what the user was shown; the plugin checks the signature
        // against the public key of `tauri.conf.json` before it runs the installer (REQ-046).
        let update = self
            .fetch()?
            .ok_or_else(|| UpdateError::Install("la versión ya no está disponible".to_owned()))?;
        let again = updater::offer_from_parts(
            current,
            &update.version,
            update.body.as_deref(),
            update.download_url.as_str(),
            &update.signature,
        )?;
        if again.as_ref() != Some(offer) {
            return Err(UpdateError::Install(
                "la versión cambió mientras se confirmaba".to_owned(),
            ));
        }
        tauri::async_runtime::block_on(update.download_and_install(|_, _| {}, || {}))
            .map_err(|e| UpdateError::Install(e.to_string()))
    }
}

// ---- commands ---------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn check_for_update<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> IpcResult<UpdateInfoDto> {
    guard::run(|| {
        let (enabled, portable) = mode_and_switch(&state);
        let current = current_version().map_err(|e| IpcError::failed(e.to_string()))?;
        Ok(check_impl(enabled, portable, &current, &PluginBackend(app)))
    })
}

#[tauri::command(async)]
pub fn install_update<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> IpcResult<()> {
    guard::run(|| {
        let (enabled, portable) = mode_and_switch(&state);
        let current = current_version().map_err(|e| IpcError::failed(e.to_string()))?;
        install_impl(
            enabled,
            portable,
            &current,
            &PluginBackend(app),
            state.dialog.as_ref(),
        )
    })
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::ipc::error::ErrorCode;
    use crate::native_confirm::DialogAnswer;
    use crate::native_confirm::testing::ScriptedDialog;

    struct Fake {
        reply: Result<Option<UpdateOffer>, UpdateError>,
        checks: Cell<u32>,
        installed: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(reply: Result<Option<UpdateOffer>, UpdateError>) -> Self {
            Self {
                reply,
                checks: Cell::new(0),
                installed: RefCell::default(),
            }
        }

        fn offering(version: &str) -> Self {
            Self::new(Ok(Some(offer(version))))
        }
    }

    impl UpdateBackend for Fake {
        fn check(&self, _current: &Version) -> Result<Option<UpdateOffer>, UpdateError> {
            self.checks.set(self.checks.get() + 1);
            self.reply.clone()
        }

        fn install(&self, offer: &UpdateOffer, _current: &Version) -> Result<(), UpdateError> {
            self.installed.borrow_mut().push(offer.version.clone());
            Ok(())
        }
    }

    fn offer(version: &str) -> UpdateOffer {
        UpdateOffer {
            version: version.to_owned(),
            notes: "novedades".to_owned(),
            package_url: "https://github.com/x/y/releases/download/v/app.exe".to_owned(),
            signature: "firma".to_owned(),
        }
    }

    fn current() -> Version {
        Version::parse("0.1.0").unwrap()
    }

    fn yes() -> ScriptedDialog {
        ScriptedDialog::new(vec![DialogAnswer {
            primary: true,
            checked: false,
        }])
    }

    // REQ-048 / REQ-052: with the switch off the backend is never touched.
    #[test]
    fn switch_off_makes_no_request() {
        let backend = Fake::offering("9.9.9");
        let info = check_impl(false, false, &current(), &backend);
        assert_eq!(info.status, UpdateStatus::Disabled);
        assert_eq!(backend.checks.get(), 0);

        let dialog = yes();
        let error = install_impl(false, false, &current(), &backend, &dialog).unwrap_err();
        assert_eq!(error.code, ErrorCode::Rejected);
        assert_eq!(backend.checks.get(), 0);
        assert_eq!(dialog.count(), 0);
    }

    #[test]
    fn a_new_version_is_reported_without_installing() {
        let backend = Fake::offering("0.2.0");
        let info = check_impl(true, false, &current(), &backend);
        assert_eq!(info.status, UpdateStatus::Available);
        assert_eq!(info.version.as_deref(), Some("0.2.0"));
        assert_eq!(info.releases_url, None);
        assert!(backend.installed.borrow().is_empty());
    }

    #[test]
    fn up_to_date_and_network_failure_are_not_errors() {
        let up = Fake::new(Ok(None));
        assert_eq!(
            check_impl(true, false, &current(), &up).status,
            UpdateStatus::UpToDate
        );
        let down = Fake::new(Err(UpdateError::Network("sin red".to_owned())));
        let info = check_impl(true, false, &current(), &down);
        assert_eq!(info.status, UpdateStatus::Failed);
        assert!(info.message.is_some_and(|m| m.contains("sin red")));
    }

    // REQ-079: the portable build warns with the compiled link and never installs.
    #[test]
    fn portable_only_warns_with_the_compiled_link() {
        let backend = Fake::offering("0.2.0");
        let info = check_impl(true, true, &current(), &backend);
        assert_eq!(info.status, UpdateStatus::Available);
        assert!(info.portable);
        assert_eq!(info.releases_url.as_deref(), Some(updater::RELEASES_PAGE));

        let dialog = yes();
        let error = install_impl(true, true, &current(), &backend, &dialog).unwrap_err();
        assert_eq!(error.code, ErrorCode::UnsupportedInPortable);
        assert_eq!(dialog.count(), 0);
        assert!(backend.installed.borrow().is_empty());
    }

    // REQ-052: the user is asked first; «Cancelar» downloads nothing.
    #[test]
    fn install_asks_first_and_cancel_downloads_nothing() {
        let backend = Fake::offering("0.2.0");
        let no = ScriptedDialog::new(vec![DialogAnswer::CANCELLED]);
        let error = install_impl(true, false, &current(), &backend, &no).unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(no.count(), 1);
        assert!(backend.installed.borrow().is_empty());

        let ok = yes();
        install_impl(true, false, &current(), &backend, &ok).expect("install");
        assert_eq!(ok.count(), 1);
        assert_eq!(*backend.installed.borrow(), vec!["0.2.0".to_owned()]);
    }

    #[test]
    fn nothing_to_install_is_rejected_without_a_dialog() {
        let backend = Fake::new(Ok(None));
        let dialog = yes();
        let error = install_impl(true, false, &current(), &backend, &dialog).unwrap_err();
        assert_eq!(error.code, ErrorCode::Rejected);
        assert_eq!(dialog.count(), 0);
    }

    // REQ-058: the rules of the plugin result (no downgrade, GitHub HTTPS only).
    #[test]
    fn plugin_results_follow_the_rules() {
        let cur = current();
        let ok = "https://github.com/x/y/releases/download/v/app.exe";
        assert_eq!(
            updater::offer_from_parts(&cur, "0.1.0", None, ok, "s"),
            Ok(None)
        );
        assert_eq!(
            updater::offer_from_parts(&cur, "0.0.9", None, ok, "s"),
            Ok(None)
        );
        assert!(matches!(
            updater::offer_from_parts(&cur, "0.2.0", None, "http://github.com/a.exe", "s"),
            Err(UpdateError::NotHttps(_))
        ));
        assert!(matches!(
            updater::offer_from_parts(&cur, "0.2.0", None, "https://evil.example/a.exe", "s"),
            Err(UpdateError::HostNotAllowed(_))
        ));
        assert!(matches!(
            updater::offer_from_parts(&cur, "0.2.0", None, ok, "  "),
            Err(UpdateError::BadManifest(_))
        ));
        assert!(
            updater::offer_from_parts(&cur, "0.2.0", Some("n"), ok, "s")
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn the_build_version_parses() {
        assert!(current_version().is_ok());
    }
}
