//! Update check and offer (REQ-046, REQ-048, REQ-052, REQ-058).
//!
//! This module holds the rules that can be tested without a network: which URLs are accepted,
//! which versions are offered, when a request is made at all and how failures are reported. The
//! real transport (`tauri-plugin-updater`) and the real confirmation dialog implement the traits
//! below when T24 is wired into the app; tests use doubles, so no test touches the network.
//!
//! Rules:
//! - the manifest endpoint is a fixed HTTPS URL on `github.com`;
//! - every URL that comes from the manifest must be HTTPS on a GitHub domain (REQ-058);
//! - a version equal to or older than the installed one is never offered (no downgrade);
//! - nothing is downloaded or installed without the user's confirmation (REQ-052);
//! - with updates switched off no request is made (REQ-048);
//! - a network failure is reported as an outcome, never as a blocking error (REQ-052).
#![allow(
    dead_code,
    reason = "the traits and `run` are the tested model; the app uses `offer_from_parts` and the plugin"
)]

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Deserialize;

/// Manifest endpoint: a fixed constant, with no headers or identifiers of the machine.
pub const ENDPOINT: &str =
    "https://github.com/ZahiriNatZuke/spacewise/releases/latest/download/latest.json";
/// Releases page the portable build opens in the browser (a compiled constant, REQ-079).
pub const RELEASES_PAGE: &str = "https://github.com/ZahiriNatZuke/spacewise/releases";
/// Platform key of the only supported target (REQ-053).
pub const PLATFORM_KEY: &str = "windows-x86_64";
/// Hosts a manifest or package URL may point to.
const ALLOWED_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
/// Largest manifest that is parsed.
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// Why an update was not offered. None of these is shown as a blocking error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateError {
    #[error("la dirección no es HTTPS: {0}")]
    NotHttps(String),
    #[error("la dirección apunta a un dominio no permitido: {0}")]
    HostNotAllowed(String),
    #[error("la dirección no es válida: {0}")]
    BadUrl(String),
    #[error("la versión «{0}» no es válida")]
    BadVersion(String),
    #[error("el manifiesto no es válido: {0}")]
    BadManifest(String),
    #[error("el manifiesto pesa {0} bytes y el máximo es {MAX_MANIFEST_BYTES}")]
    ManifestTooLarge(usize),
    #[error("no hay paquete para {0}")]
    NoPackage(String),
    #[error("no se pudo consultar: {0}")]
    Network(String),
    #[error("la instalación falló: {0}")]
    Install(String),
}

/// Accepts only `https://` URLs whose host is exactly one of the allowed GitHub domains.
///
/// # Errors
/// `NotHttps` for any other scheme, `HostNotAllowed` for another host (or one hidden behind
/// user info or an odd port), `BadUrl` for a URL that cannot be read.
pub fn validate_url(url: &str) -> Result<(), UpdateError> {
    let Some(rest) = strip_prefix_ci(url, "https://") else {
        return Err(UpdateError::NotHttps(url.to_owned()));
    };
    if rest.is_empty()
        || rest
            .bytes()
            .any(|b| b.is_ascii_control() || b == b' ' || b == b'\\')
    {
        return Err(UpdateError::BadUrl(url.to_owned()));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err(UpdateError::HostNotAllowed(url.to_owned()));
    }
    let host = match authority.rsplit_once(':') {
        Some((host, "443")) => host,
        Some(_) => return Err(UpdateError::HostNotAllowed(url.to_owned())),
        None => authority,
    };
    if ALLOWED_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        Ok(())
    } else {
        Err(UpdateError::HostNotAllowed(url.to_owned()))
    }
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// A semantic version without build metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<String>,
}

impl Version {
    /// Parses `1.2.3`, `v1.2.3` and `1.2.3-rc.1` (build metadata after `+` is ignored).
    ///
    /// # Errors
    /// `BadVersion` when the text is not `major.minor.patch` with optional pre-release.
    pub fn parse(text: &str) -> Result<Self, UpdateError> {
        let bad = || UpdateError::BadVersion(text.chars().take(64).collect());
        let trimmed = text.strip_prefix('v').unwrap_or(text);
        let core = trimmed.split('+').next().unwrap_or("");
        let (nums, pre) = match core.split_once('-') {
            Some((nums, pre)) => (nums, Some(pre)),
            None => (core, None),
        };
        let mut parts = nums.split('.');
        let mut next = || -> Result<u64, UpdateError> {
            let part = parts.next().ok_or_else(bad)?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            part.parse().map_err(|_| bad())
        };
        let (major, minor, patch) = (next()?, next()?, next()?);
        if parts.next().is_some() {
            return Err(bad());
        }
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => {
                let ids: Vec<String> = pre.split('.').map(str::to_owned).collect();
                let ok = ids.iter().all(|id| {
                    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                });
                if !ok {
                    return Err(bad());
                }
                ids
            }
        };
        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let core =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        if core != Ordering::Equal {
            return core;
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => cmp_pre(&self.pre, &other.pre),
        }
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cmp_pre(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(nx), Ok(ny)) => nx.cmp(&ny),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

#[derive(Debug, Deserialize)]
struct RawPlatform {
    url: String,
    signature: String,
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    platforms: BTreeMap<String, RawPlatform>,
}

/// An update that passed every check and may be offered to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub version: String,
    pub notes: String,
    pub package_url: String,
    pub signature: String,
}

/// Parses a manifest and returns an offer only when it is newer than `current` and every URL it
/// carries is HTTPS on a GitHub domain.
///
/// # Errors
/// Any `UpdateError`; `Ok(None)` means the installed version is up to date (or newer).
pub fn evaluate_manifest(
    bytes: &[u8],
    current: &Version,
) -> Result<Option<UpdateOffer>, UpdateError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge(bytes.len()));
    }
    let raw: RawManifest =
        serde_json::from_slice(bytes).map_err(|e| UpdateError::BadManifest(e.to_string()))?;
    let offered = Version::parse(&raw.version)?;
    if offered <= *current {
        return Ok(None);
    }
    let platform = raw
        .platforms
        .get(PLATFORM_KEY)
        .ok_or_else(|| UpdateError::NoPackage(PLATFORM_KEY.to_owned()))?;
    validate_url(&platform.url)?;
    if platform.signature.trim().is_empty() {
        return Err(UpdateError::BadManifest(
            "falta la firma del paquete".to_owned(),
        ));
    }
    Ok(Some(UpdateOffer {
        version: raw.version,
        notes: raw.notes,
        package_url: platform.url.clone(),
        signature: platform.signature.clone(),
    }))
}

/// Applies the same rules as [`evaluate_manifest`] to a release the updater plugin already
/// parsed: never an equal or older version, HTTPS on a GitHub domain, a signature present. The
/// plugin verifies the signature itself before installing (REQ-046); this is the second fence.
///
/// # Errors
/// Any `UpdateError`; `Ok(None)` means the installed version is up to date (or newer).
pub fn offer_from_parts(
    current: &Version,
    version: &str,
    notes: Option<&str>,
    package_url: &str,
    signature: &str,
) -> Result<Option<UpdateOffer>, UpdateError> {
    if Version::parse(version)? <= *current {
        return Ok(None);
    }
    validate_url(package_url)?;
    if signature.trim().is_empty() {
        return Err(UpdateError::BadManifest(
            "falta la firma del paquete".to_owned(),
        ));
    }
    Ok(Some(UpdateOffer {
        version: version.to_owned(),
        notes: notes.unwrap_or_default().to_owned(),
        package_url: package_url.to_owned(),
        signature: signature.to_owned(),
    }))
}

/// Fetches the manifest. The real one is the updater plugin; tests use a double.
pub trait Transport {
    /// # Errors
    /// `Network` when the manifest could not be fetched.
    fn fetch_manifest(&self, url: &str) -> Result<Vec<u8>, UpdateError>;
}

/// Asks the user before anything is downloaded.
pub trait Prompt {
    fn confirm_install(&self, offer: &UpdateOffer) -> bool;
}

/// Downloads, verifies the signature and installs. The real one is the updater plugin, which
/// refuses a package whose signature does not match the public key (REQ-046).
pub trait Installer {
    /// # Errors
    /// `Install` when the download, the signature check or the installation failed.
    fn download_and_install(&self, offer: &UpdateOffer) -> Result<(), UpdateError>;
}

/// What a check did, for the UI to show. `Failed` is informational, never a blocking error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    /// Updates are switched off: no request was made.
    Disabled,
    UpToDate,
    Available(UpdateOffer),
    Failed(UpdateError),
}

/// What the whole flow did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    Disabled,
    UpToDate,
    /// The user said no: nothing was downloaded.
    Declined(UpdateOffer),
    Installed(UpdateOffer),
    Failed(UpdateError),
}

/// Checks for a newer version. With `enabled == false` it returns before touching `transport`.
pub fn check(enabled: bool, current: &Version, transport: &dyn Transport) -> CheckOutcome {
    if !enabled {
        return CheckOutcome::Disabled;
    }
    match transport
        .fetch_manifest(ENDPOINT)
        .and_then(|bytes| evaluate_manifest(&bytes, current))
    {
        Ok(Some(offer)) => CheckOutcome::Available(offer),
        Ok(None) => CheckOutcome::UpToDate,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Check, ask and, only if the user agrees, install.
pub fn run(
    enabled: bool,
    current: &Version,
    transport: &dyn Transport,
    prompt: &dyn Prompt,
    installer: &dyn Installer,
) -> UpdateOutcome {
    match check(enabled, current, transport) {
        CheckOutcome::Disabled => UpdateOutcome::Disabled,
        CheckOutcome::UpToDate => UpdateOutcome::UpToDate,
        CheckOutcome::Failed(error) => UpdateOutcome::Failed(error),
        CheckOutcome::Available(offer) => {
            if !prompt.confirm_install(&offer) {
                return UpdateOutcome::Declined(offer);
            }
            match installer.download_and_install(&offer) {
                Ok(()) => UpdateOutcome::Installed(offer),
                Err(error) => UpdateOutcome::Failed(error),
            }
        }
    }
}

/// The updater plugin, registered in `main.rs`. The commands are in `updater_ipc.rs`. It reads
/// the endpoint and the public key from `tauri.conf.json` (`plugins.updater`).
#[must_use]
pub fn updater_plugin<R: tauri::Runtime>()
-> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new().build()
}

/// The process plugin, registered in `main.rs` (no permission in the capability: the UI cannot use it).
#[must_use]
pub fn process_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_process::init()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    struct FakeTransport {
        reply: Result<Vec<u8>, UpdateError>,
        requests: RefCell<Vec<String>>,
    }

    impl FakeTransport {
        fn ok(body: &str) -> Self {
            Self {
                reply: Ok(body.as_bytes().to_vec()),
                requests: RefCell::default(),
            }
        }
    }

    impl Transport for FakeTransport {
        fn fetch_manifest(&self, url: &str) -> Result<Vec<u8>, UpdateError> {
            self.requests.borrow_mut().push(url.to_owned());
            self.reply.clone()
        }
    }

    struct FakePrompt {
        answer: bool,
        asked: Cell<u32>,
    }

    impl Prompt for FakePrompt {
        fn confirm_install(&self, _: &UpdateOffer) -> bool {
            self.asked.set(self.asked.get() + 1);
            self.answer
        }
    }

    struct FakeInstaller {
        calls: Cell<u32>,
        fail: bool,
    }

    impl Installer for FakeInstaller {
        fn download_and_install(&self, _: &UpdateOffer) -> Result<(), UpdateError> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                Err(UpdateError::Install("firma no válida".to_owned()))
            } else {
                Ok(())
            }
        }
    }

    fn manifest(version: &str, url: &str) -> String {
        format!(
            r#"{{"version":"{version}","notes":"n","platforms":{{"windows-x86_64":{{"url":"{url}","signature":"c2ln"}}}}}}"#
        )
    }

    const GOOD_URL: &str =
        "https://github.com/ZahiriNatZuke/spacewise/releases/download/v0.2.0/app.exe";

    fn v(text: &str) -> Version {
        Version::parse(text).expect("version")
    }

    struct Run {
        outcome: UpdateOutcome,
        transport: FakeTransport,
        prompt: FakePrompt,
        installer: FakeInstaller,
    }

    fn flow(body: &str, enabled: bool, answer: bool) -> Run {
        let transport = FakeTransport::ok(body);
        let prompt = FakePrompt {
            answer,
            asked: Cell::new(0),
        };
        let installer = FakeInstaller {
            calls: Cell::new(0),
            fail: false,
        };
        let outcome = run(enabled, &v("0.1.0"), &transport, &prompt, &installer);
        Run {
            outcome,
            transport,
            prompt,
            installer,
        }
    }

    #[test]
    fn req052_asks_before_installing_and_installs_on_yes() {
        let r = flow(&manifest("0.2.0", GOOD_URL), true, true);
        assert!(matches!(r.outcome, UpdateOutcome::Installed(_)));
        assert_eq!(r.prompt.asked.get(), 1);
        assert_eq!(r.installer.calls.get(), 1);
    }

    #[test]
    fn req052_declined_downloads_nothing() {
        let r = flow(&manifest("0.2.0", GOOD_URL), true, false);
        assert!(matches!(r.outcome, UpdateOutcome::Declined(_)));
        assert_eq!(r.prompt.asked.get(), 1);
        assert_eq!(r.installer.calls.get(), 0);
    }

    #[test]
    fn req052_req048_switched_off_makes_zero_requests() {
        let r = flow(&manifest("0.2.0", GOOD_URL), false, true);
        assert_eq!(r.outcome, UpdateOutcome::Disabled);
        assert!(r.transport.requests.borrow().is_empty());
        assert_eq!((r.prompt.asked.get(), r.installer.calls.get()), (0, 0));
    }

    #[test]
    fn req048_request_goes_only_to_the_fixed_endpoint() {
        let r = flow(&manifest("0.1.0", GOOD_URL), true, true);
        assert_eq!(*r.transport.requests.borrow(), vec![ENDPOINT.to_owned()]);
        assert!(validate_url(ENDPOINT).is_ok());
        assert!(validate_url(RELEASES_PAGE).is_ok());
    }

    #[test]
    fn req052_network_failure_is_not_blocking() {
        let transport = FakeTransport {
            reply: Err(UpdateError::Network("sin conexión".to_owned())),
            requests: RefCell::default(),
        };
        let prompt = FakePrompt {
            answer: true,
            asked: Cell::new(0),
        };
        let installer = FakeInstaller {
            calls: Cell::new(0),
            fail: false,
        };
        let outcome = run(true, &v("0.1.0"), &transport, &prompt, &installer);
        assert!(matches!(
            outcome,
            UpdateOutcome::Failed(UpdateError::Network(_))
        ));
        assert_eq!((prompt.asked.get(), installer.calls.get()), (0, 0));
    }

    #[test]
    fn req058_older_or_equal_version_is_not_offered() {
        for old in ["0.1.0", "0.0.9", "v0.1.0", "0.1.0-rc.1"] {
            let r = flow(&manifest(old, GOOD_URL), true, true);
            assert_eq!(r.outcome, UpdateOutcome::UpToDate, "{old}");
            assert_eq!(r.prompt.asked.get(), 0);
        }
    }

    #[test]
    fn req058_http_or_foreign_domain_is_rejected() {
        for bad in [
            "http://github.com/x/app.exe",
            "https://evil.example/app.exe",
            "https://github.com.evil.example/app.exe",
            "https://github.com@evil.example/app.exe",
            "https://evil.example/github.com/app.exe",
            "https://github.com:8443/app.exe",
            "ftp://github.com/app.exe",
            "https://",
        ] {
            let r = flow(&manifest("0.2.0", bad), true, true);
            assert!(matches!(r.outcome, UpdateOutcome::Failed(_)), "{bad}");
            assert_eq!((r.prompt.asked.get(), r.installer.calls.get()), (0, 0));
        }
        for good in [
            GOOD_URL,
            "HTTPS://GitHub.com/x",
            "https://objects.githubusercontent.com/a?b=1",
            "https://release-assets.githubusercontent.com/a",
            "https://github.com:443/a",
        ] {
            assert!(validate_url(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn req046_failed_install_is_reported_not_swallowed() {
        let transport = FakeTransport::ok(&manifest("0.2.0", GOOD_URL));
        let prompt = FakePrompt {
            answer: true,
            asked: Cell::new(0),
        };
        let installer = FakeInstaller {
            calls: Cell::new(0),
            fail: true,
        };
        let outcome = run(true, &v("0.1.0"), &transport, &prompt, &installer);
        assert!(matches!(
            outcome,
            UpdateOutcome::Failed(UpdateError::Install(_))
        ));
    }

    #[test]
    fn manifest_without_signature_or_platform_or_oversized_is_rejected() {
        let current = v("0.1.0");
        let no_sig = manifest("0.2.0", GOOD_URL).replace("c2ln", " ");
        assert!(matches!(
            evaluate_manifest(no_sig.as_bytes(), &current),
            Err(UpdateError::BadManifest(_))
        ));
        let no_platform = r#"{"version":"0.2.0","platforms":{}}"#;
        assert!(matches!(
            evaluate_manifest(no_platform.as_bytes(), &current),
            Err(UpdateError::NoPackage(_))
        ));
        let big = vec![b' '; MAX_MANIFEST_BYTES + 1];
        assert!(matches!(
            evaluate_manifest(&big, &current),
            Err(UpdateError::ManifestTooLarge(_))
        ));
        assert!(matches!(
            evaluate_manifest(b"no json", &current),
            Err(UpdateError::BadManifest(_))
        ));
        assert!(matches!(
            evaluate_manifest(manifest("x.y", GOOD_URL).as_bytes(), &current),
            Err(UpdateError::BadVersion(_))
        ));
    }

    #[test]
    fn version_ordering_follows_semver() {
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.1") > v("1.0.0-beta.9"));
        assert_eq!(v("1.2.3+build5"), v("1.2.3"));
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "a.b.c",
            "1.2.-3",
            "1.2.3-",
            "1.2.3-a..b",
        ] {
            assert!(Version::parse(bad).is_err(), "{bad}");
        }
    }
}
