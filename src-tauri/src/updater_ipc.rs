//! Update commands (T24; REQ-046, REQ-048, REQ-052, REQ-058, REQ-079).
//!
//! `check_for_update` asks GitHub Releases (only when the switch in Settings is on) and says what
//! it found; `install_update` re-checks, asks in a native dialog opened by Rust and only then
//! downloads and installs. The request is made by Rust through `tauri-plugin-updater`: the WebView
//! never touches the network and gets no plugin permission (REQ-057). The portable build reports
//! the new version with a compiled link to the releases page; when the release carries a signed
//! portable zip it can also download it, verify it and stage it for the next start (REQ-101,
//! `portable_update.rs`). It never runs an installer.
//!
//! The rules live in `updater.rs`; this module wires them to the settings, the dialog and the
//! plugin. The plugin sits behind [`UpdateBackend`] so the tests make no request.

use std::sync::Arc;

use serde::Serialize;
use spacewise_cleaner::language::Language;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::data_dir::DataMode;
use crate::ipc::error::{IpcError, IpcResult};
use crate::native_confirm::{NativeDialog, confirm_update};
use crate::portable_update;
use crate::state::AppState;
use crate::updater::{self, UpdateError, UpdateOffer, Version};

/// Longest wait for the manifest.
/// Event with the progress of an update the person already accepted (REQ-029).
#[allow(dead_code)]
pub const UPDATE_PROGRESS_EVENT: &str = "update://progress";

/// What the update is doing.
// Emitted from REQ-029 on: remove the `allow` with the first use.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePhase {
    Downloading,
    Installing,
}

/// Payload of [`UPDATE_PROGRESS_EVENT`]. The first one is sent once the native confirmation was
/// accepted, so the window can show that the download is running.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UpdateProgressEvent {
    pub phase: UpdatePhase,
    /// Bytes downloaded so far.
    pub received: u64,
    /// Size of the package, when the server says it.
    pub total: Option<u64>,
}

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
    /// The portable build can download and stage this update itself: the release carries a
    /// signed portable zip (REQ-101).
    pub portable_package: bool,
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
            portable_package: false,
            message: None,
        }
    }
}

/// Where updates come from. The real one is the updater plugin; tests use a double.
#[allow(async_fn_in_trait)]
pub trait UpdateBackend {
    /// The newest release, already filtered by the rules of `updater.rs`.
    ///
    /// # Errors
    /// Network or manifest problems, as an `UpdateError`.
    async fn check(&self, current: &Version) -> Result<Option<UpdateOffer>, UpdateError>;

    /// Downloads, verifies the signature and installs exactly `offer`.
    ///
    /// # Errors
    /// `Install` when the download, the signature check or the installation failed.
    async fn install(&self, offer: &UpdateOffer, current: &Version) -> Result<(), UpdateError>;

    /// Like `check`, and whether the release carries a signed portable package (REQ-101).
    ///
    /// # Errors
    /// As `check`.
    async fn check_portable(
        &self,
        current: &Version,
    ) -> Result<Option<(UpdateOffer, bool)>, UpdateError>;

    /// Downloads the portable zip of exactly `offer`, verifies its signature with the embedded
    /// public key and stages its executables in `<portable>\update\` for the next start.
    ///
    /// # Errors
    /// `Install` when the download, the signature check or the staging failed.
    async fn stage_portable(
        &self,
        offer: &UpdateOffer,
        current: &Version,
    ) -> Result<(), UpdateError>;
}

/// The version of this build.
fn current_version() -> Result<Version, UpdateError> {
    Version::parse(env!("CARGO_PKG_VERSION"))
}

/// Check with the switch and the mode already read (REQ-048: off means the backend is not
/// touched).
pub async fn check_impl<B: UpdateBackend>(
    enabled: bool,
    portable: bool,
    current: &Version,
    backend: &B,
) -> UpdateInfoDto {
    if !enabled {
        return UpdateInfoDto::of(UpdateStatus::Disabled, portable);
    }
    let found = if portable {
        backend.check_portable(current).await
    } else {
        backend
            .check(current)
            .await
            .map(|offer| offer.map(|offer| (offer, false)))
    };
    match found {
        Ok(None) => UpdateInfoDto::of(UpdateStatus::UpToDate, portable),
        Ok(Some((offer, package))) => UpdateInfoDto {
            version: Some(offer.version),
            notes: Some(offer.notes),
            releases_url: portable.then(|| updater::RELEASES_PAGE.to_owned()),
            portable_package: portable && package,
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
/// `Rejected` (switch off, nothing to install), `UnsupportedInPortable` (a portable copy and a
/// release without a signed portable zip), `Cancelled` (the user said no: nothing was
/// downloaded) or `Failed`.
pub async fn install_impl<B: UpdateBackend>(
    enabled: bool,
    portable: bool,
    current: &Version,
    backend: &B,
    dialog: Arc<dyn NativeDialog>,
    language: Language,
) -> IpcResult<()> {
    if !enabled {
        return Err(IpcError::rejected(
            "las actualizaciones están apagadas en Ajustes",
        ));
    }
    let found = if portable {
        backend.check_portable(current).await
    } else {
        backend
            .check(current)
            .await
            .map(|offer| offer.map(|offer| (offer, false)))
    };
    let (offer, package) = found
        .map_err(|e| IpcError::failed(e.to_string()))?
        .ok_or_else(|| IpcError::rejected("no hay una versión nueva para instalar"))?;
    if portable && !package {
        return Err(IpcError::unsupported_in_portable_update());
    }
    // The native dialog blocks its thread until the user answers: not on the async workers.
    let (version, notes) = (offer.version.clone(), offer.notes.clone());
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        confirm_update(dialog.as_ref(), language, &version, &notes)
    })
    .await
    .unwrap_or(false);
    if !confirmed {
        return Err(IpcError::cancelled("actualización cancelada"));
    }
    if portable {
        return backend
            .stage_portable(&offer, current)
            .await
            .map_err(|e| IpcError::failed(e.to_string()));
    }
    backend
        .install(&offer, current)
        .await
        .map_err(|e| IpcError::failed(e.to_string()))
}

fn mode_and_switch(state: &AppState) -> (bool, bool) {
    let enabled = state.lock_settings().settings.updates_enabled;
    (enabled, state.data_dir.mode() == DataMode::Portable)
}

// ---- the real backend -------------------------------------------------------------------------

struct PluginBackend<R: Runtime>(AppHandle<R>);

impl<R: Runtime> PluginBackend<R> {
    async fn fetch(&self) -> Result<Option<tauri_plugin_updater::Update>, UpdateError> {
        let updater = self
            .0
            .updater_builder()
            .timeout(CHECK_TIMEOUT)
            .build()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        updater
            .check()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))
    }
}

impl<R: Runtime> PluginBackend<R> {
    /// Fetches again and returns the update only when it is still exactly `offer`.
    async fn fetch_same(
        &self,
        offer: &UpdateOffer,
        current: &Version,
    ) -> Result<tauri_plugin_updater::Update, UpdateError> {
        let update = self
            .fetch()
            .await?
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
        Ok(update)
    }
}

impl<R: Runtime> UpdateBackend for PluginBackend<R> {
    async fn check(&self, current: &Version) -> Result<Option<UpdateOffer>, UpdateError> {
        match self.fetch().await? {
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

    async fn install(&self, offer: &UpdateOffer, current: &Version) -> Result<(), UpdateError> {
        // Fetch again and install only what the user was shown; the plugin checks the signature
        // against the public key of `tauri.conf.json` before it runs the installer (REQ-046).
        let update = self.fetch_same(offer, current).await?;
        update
            .download_and_install(|_, _| {}, || {})
            .await
            .map_err(|e| UpdateError::Install(e.to_string()))
    }

    async fn check_portable(
        &self,
        current: &Version,
    ) -> Result<Option<(UpdateOffer, bool)>, UpdateError> {
        match self.fetch().await? {
            None => Ok(None),
            Some(update) => Ok(updater::offer_from_parts(
                current,
                &update.version,
                update.body.as_deref(),
                update.download_url.as_str(),
                &update.signature,
            )?
            .map(|offer| {
                let package = portable_update::portable_package(&update.raw_json).is_some();
                (offer, package)
            })),
        }
    }

    async fn stage_portable(
        &self,
        offer: &UpdateOffer,
        current: &Version,
    ) -> Result<(), UpdateError> {
        let install = |e: &dyn std::fmt::Display| UpdateError::Install(e.to_string());
        let mut update = self.fetch_same(offer, current).await?;
        let (url, signature) = portable_update::portable_package(&update.raw_json)
            .ok_or_else(|| UpdateError::NoPackage("portable".to_owned()))?;
        // The plugin downloads the zip and checks it against the key of `tauri.conf.json`, the
        // same network path and key as the installer (REQ-046).
        update.download_url = tauri::Url::parse(&url).map_err(|e| install(&e))?;
        update.signature.clone_from(&signature);
        let bytes = update
            .download(|_, _| {}, || {})
            .await
            .map_err(|e| install(&e))?;
        let key = portable_update::embedded_pubkey()
            .ok_or_else(|| UpdateError::Install("falta la clave pública".to_owned()))?;
        let version = offer.version.clone();
        tauri::async_runtime::spawn_blocking(move || {
            // Checked again here, also against the name of the zip and the version (F8-8).
            portable_update::verify_package(&bytes, &signature, &key, &version)?;
            let exe_dir = portable_update::exe_dir().ok_or_else(|| {
                portable_update::PortableUpdateError::Io("sin carpeta".to_owned())
            })?;
            portable_update::stage(&bytes, &exe_dir, &version)
        })
        .await
        .map_err(|e| install(&e))?
        .map_err(|e| install(&e))
    }
}

// ---- commands ---------------------------------------------------------------------------------

/// Runs `work` on its own task: a panic inside comes back as a typed error and the app goes on
/// (REQ-061; the IPC fence of `guard.rs` cannot wrap a future).
async fn fenced<T: Send + 'static>(
    work: impl std::future::Future<Output = IpcResult<T>> + Send + 'static,
) -> IpcResult<T> {
    match tauri::async_runtime::spawn(work).await {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(%error, "un comando IPC hizo panic");
            Err(IpcError::internal())
        }
    }
}

#[tauri::command]
pub async fn check_for_update<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> IpcResult<UpdateInfoDto> {
    let (enabled, portable) = mode_and_switch(&state);
    fenced(async move {
        let current = current_version().map_err(|e| IpcError::failed(e.to_string()))?;
        Ok(check_impl(enabled, portable, &current, &PluginBackend(app)).await)
    })
    .await
}

#[tauri::command]
pub async fn install_update<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
) -> IpcResult<()> {
    let (enabled, portable) = mode_and_switch(&state);
    let dialog = Arc::clone(&state.dialog);
    let language = state.lock_settings().settings.language;
    fenced(async move {
        let current = current_version().map_err(|e| IpcError::failed(e.to_string()))?;
        install_impl(
            enabled,
            portable,
            &current,
            &PluginBackend(app),
            dialog,
            language,
        )
        .await
    })
    .await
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
        /// The release carries a signed portable zip.
        package: bool,
        staged: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(reply: Result<Option<UpdateOffer>, UpdateError>) -> Self {
            Self {
                reply,
                checks: Cell::new(0),
                installed: RefCell::default(),
                package: false,
                staged: RefCell::default(),
            }
        }

        fn offering(version: &str) -> Self {
            Self::new(Ok(Some(offer(version))))
        }
    }

    impl UpdateBackend for Fake {
        async fn check(&self, _current: &Version) -> Result<Option<UpdateOffer>, UpdateError> {
            self.checks.set(self.checks.get() + 1);
            self.reply.clone()
        }

        async fn install(
            &self,
            offer: &UpdateOffer,
            _current: &Version,
        ) -> Result<(), UpdateError> {
            self.installed.borrow_mut().push(offer.version.clone());
            Ok(())
        }

        async fn check_portable(
            &self,
            current: &Version,
        ) -> Result<Option<(UpdateOffer, bool)>, UpdateError> {
            Ok(self.check(current).await?.map(|o| (o, self.package)))
        }

        async fn stage_portable(
            &self,
            offer: &UpdateOffer,
            _current: &Version,
        ) -> Result<(), UpdateError> {
            self.staged.borrow_mut().push(offer.version.clone());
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

    fn yes() -> Arc<ScriptedDialog> {
        Arc::new(ScriptedDialog::new(vec![DialogAnswer {
            primary: true,
            checked: false,
        }]))
    }

    /// Runs the future inside the app's tokio runtime, like a real async command does.
    fn run<T>(future: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(future)
    }

    fn as_dialog(dialog: &Arc<ScriptedDialog>) -> Arc<dyn NativeDialog> {
        Arc::clone(dialog) as Arc<dyn NativeDialog>
    }

    // REQ-048 / REQ-052: with the switch off the backend is never touched.
    #[test]
    fn switch_off_makes_no_request() {
        let backend = Fake::offering("9.9.9");
        let info = run(check_impl(false, false, &current(), &backend));
        assert_eq!(info.status, UpdateStatus::Disabled);
        assert_eq!(backend.checks.get(), 0);

        let dialog = yes();
        let error = run(install_impl(
            false,
            false,
            &current(),
            &backend,
            as_dialog(&dialog),
            Language::Es,
        ))
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::Rejected);
        assert_eq!(backend.checks.get(), 0);
        assert_eq!(dialog.count(), 0);
    }

    #[test]
    fn a_new_version_is_reported_without_installing() {
        let backend = Fake::offering("0.2.0");
        let info = run(check_impl(true, false, &current(), &backend));
        assert_eq!(info.status, UpdateStatus::Available);
        assert_eq!(info.version.as_deref(), Some("0.2.0"));
        assert_eq!(info.releases_url, None);
        assert!(backend.installed.borrow().is_empty());
    }

    #[test]
    fn up_to_date_and_network_failure_are_not_errors() {
        let up = Fake::new(Ok(None));
        assert_eq!(
            run(check_impl(true, false, &current(), &up)).status,
            UpdateStatus::UpToDate
        );
        let down = Fake::new(Err(UpdateError::Network("sin red".to_owned())));
        let info = run(check_impl(true, false, &current(), &down));
        assert_eq!(info.status, UpdateStatus::Failed);
        assert!(info.message.is_some_and(|m| m.contains("sin red")));
    }

    // REQ-079: without a signed portable zip in the release the portable build only warns with
    // the compiled link and never installs.
    #[test]
    fn portable_only_warns_with_the_compiled_link() {
        let backend = Fake::offering("0.2.0");
        let info = run(check_impl(true, true, &current(), &backend));
        assert_eq!(info.status, UpdateStatus::Available);
        assert!(info.portable);
        assert!(!info.portable_package);
        assert_eq!(info.releases_url.as_deref(), Some(updater::RELEASES_PAGE));

        let dialog = yes();
        let error = run(install_impl(
            true,
            true,
            &current(),
            &backend,
            as_dialog(&dialog),
            Language::Es,
        ))
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::UnsupportedInPortable);
        assert_eq!(dialog.count(), 0);
        assert!(backend.installed.borrow().is_empty());
        assert!(backend.staged.borrow().is_empty());
    }

    // REQ-101: with a signed portable zip the portable build asks, then only stages it; it never
    // runs the installer. «Cancelar» downloads nothing.
    #[test]
    fn req101_portable_stages_the_zip_after_confirmation() {
        let backend = Fake {
            package: true,
            ..Fake::offering("0.2.0")
        };
        let info = run(check_impl(true, true, &current(), &backend));
        assert!(info.portable_package);

        let no = Arc::new(ScriptedDialog::new(vec![DialogAnswer::CANCELLED]));
        let error = run(install_impl(
            true,
            true,
            &current(),
            &backend,
            as_dialog(&no),
            Language::Es,
        ))
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert!(backend.staged.borrow().is_empty());

        let ok = yes();
        run(install_impl(
            true,
            true,
            &current(),
            &backend,
            as_dialog(&ok),
            Language::Es,
        ))
        .expect("stage");
        assert_eq!(*backend.staged.borrow(), vec!["0.2.0".to_owned()]);
        assert!(backend.installed.borrow().is_empty());

        // The installed build never sees the portable flag.
        assert!(!run(check_impl(true, false, &current(), &backend)).portable_package);
    }

    // REQ-052: the user is asked first; «Cancelar» downloads nothing.
    #[test]
    fn install_asks_first_and_cancel_downloads_nothing() {
        let backend = Fake::offering("0.2.0");
        let no = Arc::new(ScriptedDialog::new(vec![DialogAnswer::CANCELLED]));
        let error = run(install_impl(
            true,
            false,
            &current(),
            &backend,
            as_dialog(&no),
            Language::Es,
        ))
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(no.count(), 1);
        assert!(backend.installed.borrow().is_empty());

        let ok = yes();
        run(install_impl(
            true,
            false,
            &current(),
            &backend,
            as_dialog(&ok),
            Language::Es,
        ))
        .expect("install");
        assert_eq!(ok.count(), 1);
        assert_eq!(*backend.installed.borrow(), vec!["0.2.0".to_owned()]);
    }

    #[test]
    fn nothing_to_install_is_rejected_without_a_dialog() {
        let backend = Fake::new(Ok(None));
        let dialog = yes();
        let error = run(install_impl(
            true,
            false,
            &current(),
            &backend,
            as_dialog(&dialog),
            Language::Es,
        ))
        .unwrap_err();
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

    // Security review T23 A1: the real path must not start a runtime inside the runtime. The
    // mock app has no updater endpoint, so the plugin fails fast without any network request.
    #[test]
    fn the_real_backend_does_not_panic_inside_the_runtime() {
        // The real public key, and an endpoint on a closed local port: the request is refused
        // at once and nothing leaves the machine.
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".to_owned(),
            serde_json::json!({
                "pubkey": conf["plugins"]["updater"]["pubkey"],
                "endpoints": ["https://127.0.0.1:1/latest.json"],
            }),
        );
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .expect("mock app");
        let backend = PluginBackend(app.handle().clone());
        let outcome = run(async {
            tauri::async_runtime::spawn(async move { backend.check(&current()).await })
                .await
                .expect("the task must not panic")
        });
        assert!(outcome.is_err(), "no endpoint configured: {outcome:?}");

        let backend = PluginBackend(app.handle().clone());
        let info = run(check_impl(true, false, &current(), &backend));
        assert_eq!(info.status, UpdateStatus::Failed);
    }

    #[test]
    fn a_panic_in_the_work_is_an_internal_error() {
        let result: IpcResult<u8> = run(fenced(async { panic!("boom") }));
        assert_eq!(result.unwrap_err().code, ErrorCode::Internal);
    }

    // No `block_on` in the production code of this module (it panics inside tokio).
    #[test]
    fn production_code_never_blocks_on_a_future() {
        let source = include_str!("updater_ipc.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains("block_on("));
    }
}
