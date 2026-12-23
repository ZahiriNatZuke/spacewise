//! Tool verification (REQ-073 to REQ-076, T40).
//!
//! [`Verifier`] implements [`ToolVerifier`] for the executor of T16. For every resolved tool it:
//! 1. opens the executable found on `PATH` with only `FILE_SHARE_READ`, resolves its final path
//!    with `GetFinalPathNameByHandleW` (a junction such as `C:\nvm4w\nodejs` is verified and
//!    launched by its target) and keeps the handle until the child exits;
//! 2. checks its Authenticode signature with `WinVerifyTrust` (revocation from the local cache
//!    only) against the expected publisher, or, when unsigned, its SHA-256 against the table;
//! 3. for `npm`/`pnpm`/`yarn`/`pip`, verifies the whole package file by file ([`package`]),
//!    including the corepack cache ([`corepack`]), and for a standalone `pnpm.exe` the `dist` it
//!    loads its code from;
//! 4. refuses folders the current user can write ([`acl`]);
//! 5. returns one of three states: `Verified`, `Unknown { reason }` (with the SHA-256 that a manual
//!    approval would cover) or `Untrusted { reason }`. Nothing but `Verified` is ever launched.

pub mod acl;
pub mod approvals;
pub mod corepack;
pub mod final_path;
pub mod hash;
pub mod known;
pub mod package;
pub mod publishers;
pub mod reason;

use std::fs::File;
use std::path::{Path, PathBuf};

use spacewise_rules::model::ToolId;

use crate::command::{LaunchForm, ResolvedTool, ToolOrigin};
pub use crate::command::{ToolVerifier, Verification, VerificationStatus};

use self::acl::WriteCheck;
use self::approvals::ApprovalStore;
use self::final_path::{HeldFile, open_final};
use self::hash::{Digest, hex, sha256_bytes, sha256_file};
use self::known::KnownTools;
use self::package::{
    PackageOrigin, PackageSpec, Standalone, recheck, verify_js_package, verify_pip,
    verify_standalone,
};
use self::publishers::{ExeExpectation, expectation, package_key};

/// Reason given when a valid signature of the expected publisher has unverifiable revocation.
pub const REASON_REVOCATION_UNCHECKED: &str =
    "revocation not checkable (revocación no comprobable)";

/// `TRUST_E_NOSIGNATURE`.
pub const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100_u32 as i32;
/// `TRUST_E_SUBJECT_FORM_UNKNOWN`.
pub const TRUST_E_SUBJECT_FORM_UNKNOWN: i32 = 0x800B_0003_u32 as i32;
/// `TRUST_E_PROVIDER_UNKNOWN`.
pub const TRUST_E_PROVIDER_UNKNOWN: i32 = 0x800B_0001_u32 as i32;
/// `TRUST_E_BAD_DIGEST`.
pub const TRUST_E_BAD_DIGEST: i32 = 0x8009_6010_u32 as i32;
/// `CERT_E_REVOCATION_FAILURE`.
pub const CERT_E_REVOCATION_FAILURE: i32 = 0x800B_010E_u32 as i32;
/// `CRYPT_E_REVOCATION_OFFLINE`.
pub const CRYPT_E_REVOCATION_OFFLINE: i32 = 0x8009_2013_u32 as i32;
/// `CRYPT_E_NO_REVOCATION_CHECK`.
pub const CRYPT_E_NO_REVOCATION_CHECK: i32 = 0x8009_2012_u32 as i32;

/// Internal three-state verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// «verificada».
    Verified,
    /// «versión desconocida».
    Unknown(String),
    /// «no confiable».
    Untrusted(String),
}

impl Verdict {
    fn rank(&self) -> u8 {
        match self {
            Self::Verified => 0,
            Self::Unknown(_) => 1,
            Self::Untrusted(_) => 2,
        }
    }

    /// The worse of two verdicts; reasons of the same rank are joined.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unknown(a), Self::Unknown(b)) => Self::Unknown(format!("{a}; {b}")),
            (Self::Untrusted(a), Self::Untrusted(b)) => Self::Untrusted(format!("{a}; {b}")),
            (a, b) => {
                if b.rank() > a.rank() {
                    b
                } else {
                    a
                }
            }
        }
    }

    /// As the executor's status.
    #[must_use]
    pub fn into_status(self) -> VerificationStatus {
        match self {
            Self::Verified => VerificationStatus::Verified,
            Self::Unknown(reason) => VerificationStatus::Unknown { reason },
            Self::Untrusted(reason) => VerificationStatus::Untrusted { reason },
        }
    }
}

/// Raw `WinVerifyTrust` outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustReport {
    /// `HRESULT` (0 = trusted).
    pub hresult: i32,
    /// Leaf signer simple display name (CN).
    pub signer: Option<String>,
    /// Leaf signer organization (O): the publisher compared with the expected one; the CN is
    /// used only when the certificate has no O (`dotnet.exe` is signed with CN `.NET`,
    /// O `Microsoft Corporation`).
    pub organization: Option<String>,
}

/// Authenticode check (a double in tests).
pub trait TrustCheck {
    /// Checks the signature of the open `file` whose final path is `path`.
    fn check(&self, path: &Path, file: &File) -> TrustReport;
}

/// The real check with `WinVerifyTrust`.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinTrust;

impl TrustCheck for WinTrust {
    #[cfg(windows)]
    fn check(&self, path: &Path, file: &File) -> TrustReport {
        let r = crate::ffi::trust::verify_file(path, file);
        TrustReport {
            hresult: r.hresult,
            signer: r.signer,
            organization: r.organization,
        }
    }

    #[cfg(not(windows))]
    fn check(&self, _path: &Path, _file: &File) -> TrustReport {
        TrustReport {
            hresult: TRUST_E_PROVIDER_UNKNOWN,
            signer: None,
            organization: None,
        }
    }
}

/// Classified signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustClass {
    /// Valid signature, revocation checked.
    Signed(String),
    /// Valid signature whose revocation could not be checked from the cache.
    RevocationUnchecked(String),
    /// No embedded signature.
    Unsigned,
    /// Broken, untrusted, revoked or otherwise invalid signature.
    Invalid(String),
}

/// Classifies a `WinVerifyTrust` result.
#[must_use]
pub fn classify(report: &TrustReport) -> TrustClass {
    let signer = report
        .organization
        .clone()
        .filter(|o| !o.is_empty())
        .or_else(|| report.signer.clone())
        .unwrap_or_default();
    match report.hresult {
        0 if !signer.is_empty() => TrustClass::Signed(signer),
        0 => TrustClass::Invalid(reason::make("signature_unreadable", &[])),
        CERT_E_REVOCATION_FAILURE | CRYPT_E_REVOCATION_OFFLINE | CRYPT_E_NO_REVOCATION_CHECK
            if !signer.is_empty() =>
        {
            TrustClass::RevocationUnchecked(signer)
        }
        TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => {
            TrustClass::Unsigned
        }
        TRUST_E_BAD_DIGEST => TrustClass::Invalid(reason::make("signature_modified", &[])),
        hr => TrustClass::Invalid(reason::make(
            "signature_invalid",
            &[("code", &format!("{:08X}", hr.cast_unsigned()))],
        )),
    }
}

fn file_name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Decides an unsigned (or unexpectedly signed) executable by its SHA-256 (REQ-073).
/// `claimed_version`, when known, must have exactly this hash for `exe_name`.
#[must_use]
pub fn decide_by_hash(
    table: &KnownTools,
    key: &str,
    exe_name: &str,
    digest: &Digest,
    claimed_version: Option<&str>,
) -> Verdict {
    if let Some(v) = claimed_version
        && let Some(p) = table.get(key, v)
    {
        let same = p
            .files
            .iter()
            .find(|(path, _)| file_name_of(path).eq_ignore_ascii_case(exe_name))
            .is_some_and(|(_, d)| d == digest);
        return if same {
            Verdict::Verified
        } else {
            Verdict::Untrusted(reason::make(
                "hash_of_other_version",
                &[("exe", exe_name), ("key", key), ("version", v)],
            ))
        };
    }
    let mut other = None;
    for (version, p) in table.versions(key) {
        for (path, d) in &p.files {
            if d == digest {
                if file_name_of(path).eq_ignore_ascii_case(exe_name) {
                    if claimed_version.is_none() {
                        return Verdict::Verified;
                    }
                    other = Some(format!("{key} {version}"));
                } else {
                    other = Some(format!("`{path}` of {key} {version}"));
                }
            }
        }
    }
    match other {
        Some(o) => Verdict::Untrusted(reason::make(
            "hash_of_other",
            &[("exe", exe_name), ("other", &o)],
        )),
        None => Verdict::Unknown(reason::make(
            "hash_not_in_table",
            &[("exe", exe_name), ("sha256", &hex(digest))],
        )),
    }
}

/// Verdict for an executable given its signature class.
#[must_use]
pub fn exe_verdict(
    class: &TrustClass,
    expect: ExeExpectation,
    table: &KnownTools,
    exe_name: &str,
    digest: Option<&Digest>,
) -> Verdict {
    match (expect, class) {
        (_, TrustClass::Invalid(r)) => Verdict::Untrusted(r.clone()),
        (ExeExpectation::Publisher(list), TrustClass::Signed(s)) if list.contains(&s.as_str()) => {
            Verdict::Verified
        }
        (ExeExpectation::Publisher(list), TrustClass::RevocationUnchecked(s))
            if list.contains(&s.as_str()) =>
        {
            Verdict::Unknown(REASON_REVOCATION_UNCHECKED.into())
        }
        (
            ExeExpectation::Publisher(list),
            TrustClass::Signed(s) | TrustClass::RevocationUnchecked(s),
        ) => Verdict::Untrusted(reason::make(
            "publisher_mismatch",
            &[("publisher", s), ("expected", &list.join("` / `"))],
        )),
        (ExeExpectation::Publisher(_), TrustClass::Unsigned) => {
            Verdict::Unknown(reason::make("not_signed", &[("exe", exe_name)]))
        }
        (ExeExpectation::Table(key), c) => {
            let Some(d) = digest else {
                return Verdict::Unknown(reason::make("hash_unavailable", &[("exe", exe_name)]));
            };
            match (decide_by_hash(table, key, exe_name, d, None), c) {
                (
                    Verdict::Unknown(_),
                    TrustClass::Signed(s) | TrustClass::RevocationUnchecked(s),
                ) => Verdict::Unknown(reason::make(
                    "unexpected_publisher",
                    &[("exe", exe_name), ("publisher", s)],
                )),
                (v, _) => v,
            }
        }
        (ExeExpectation::LocalBuild, _) => {
            Verdict::Unknown(reason::make("local_build", &[("exe", exe_name)]))
        }
    }
}

/// The verifier of T40.
pub struct Verifier<'a> {
    table: &'a KnownTools,
    trust: &'a dyn TrustCheck,
    acl: &'a dyn WriteCheck,
    approvals: Option<&'a ApprovalStore>,
}

/// What the verifier keeps open until the child exits.
struct Hold {
    _exe: Option<File>,
    _package: Vec<File>,
}

impl<'a> Verifier<'a> {
    /// Verifier over `table`, with signature and folder-permission checks.
    #[must_use]
    pub fn new(table: &'a KnownTools, trust: &'a dyn TrustCheck, acl: &'a dyn WriteCheck) -> Self {
        Self {
            table,
            trust,
            acl,
            approvals: None,
        }
    }

    /// Manual mode: a «versión desconocida» whose hash was approved in the native dialog counts as
    /// verified. Unattended callers never pass a store.
    #[must_use]
    pub fn with_approvals(mut self, store: &'a ApprovalStore) -> Self {
        self.approvals = Some(store);
        self
    }

    fn writable_dirs(&self, tool: &ResolvedTool, final_dir: &Path) -> Verdict {
        let mut dirs: Vec<PathBuf> = vec![final_dir.to_path_buf()];
        match (tool.form, tool.tool) {
            (LaunchForm::PythonPip, _) => {
                dirs.push(final_dir.join("Lib"));
                dirs.push(final_dir.join("DLLs"));
            }
            (_, ToolId::Dotnet) => dirs.push(final_dir.join("sdk")),
            _ => {}
        }
        let mut v = Verdict::Verified;
        for (i, d) in dirs.iter().enumerate() {
            if i > 0 && !d.is_dir() {
                continue;
            }
            v = v.and(match self.acl.user_can_write(d) {
                Ok(false) => Verdict::Verified,
                Ok(true) => Verdict::Unknown(reason::make(
                    "folder_writable",
                    &[("path", &d.display().to_string())],
                )),
                Err(e) => Verdict::Unknown(reason::make(
                    "cannot_read_permissions",
                    &[
                        ("path", &d.display().to_string()),
                        ("error", &e.to_string()),
                    ],
                )),
            });
        }
        v
    }

    fn check_exe(&self, tool: &ResolvedTool) -> (Verdict, Option<HeldFile>, Option<Digest>) {
        let held = match open_final(&tool.exe) {
            Ok(h) => h,
            Err(e) => {
                return (
                    Verdict::Untrusted(reason::make(
                        "cannot_hold_exe",
                        &[
                            ("path", &tool.exe.display().to_string()),
                            ("error", &e.to_string()),
                        ],
                    )),
                    None,
                    None,
                );
            }
        };
        if crate::win_names::is_altered_by_windows(&held.final_path) {
            return (
                Verdict::Untrusted(reason::make(
                    "name_altered",
                    &[("path", &held.final_path.display().to_string())],
                )),
                None,
                None,
            );
        }
        let digest = sha256_file(&held.file).ok();
        let exe_name = file_name(&held.final_path);
        let class = classify(&self.trust.check(&held.final_path, &held.file));
        let v = exe_verdict(
            &class,
            expectation(tool.tool, tool.form),
            self.table,
            &exe_name,
            digest.as_ref(),
        );
        (v, Some(held), digest)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn package_root(script: &Path) -> Option<PathBuf> {
    // `<root>\bin\<entry>`.
    script.parent()?.parent().map(Path::to_path_buf)
}

impl ToolVerifier for Verifier<'_> {
    fn verify(&self, tool: &ResolvedTool) -> Verification {
        let (exe_v, held, exe_digest) = self.check_exe(tool);
        let Some(held) = held else {
            return Verification::of(exe_v.into_status());
        };
        let final_dir = held
            .final_path
            .parent()
            .map_or_else(|| held.final_path.clone(), Path::to_path_buf);
        let mut verdict = exe_v;
        if !matches!(verdict, Verdict::Untrusted(_)) {
            verdict = verdict.and(self.writable_dirs(tool, &final_dir));
        }
        let mut package_hold = Vec::new();
        let mut package_spec = None;
        let mut list_digest = None;
        match (tool.form, package_key(tool.tool)) {
            (LaunchForm::NodeScript { .. }, Some(key)) => {
                let origin = match &tool.origin {
                    ToolOrigin::Corepack { .. } => PackageOrigin::Corepack,
                    ToolOrigin::Path => PackageOrigin::Npm,
                };
                match (&tool.script, &tool.origin) {
                    (None, ToolOrigin::Corepack { problem }) => {
                        verdict = verdict.and(Verdict::Unknown(
                            problem
                                .clone()
                                .unwrap_or_else(|| reason::make("corepack_not_found", &[])),
                        ));
                    }
                    (None, ToolOrigin::Path) => {
                        verdict = verdict.and(Verdict::Untrusted(reason::make("no_js_entry", &[])));
                    }
                    (Some(script), _) => match package_root(script) {
                        None => {
                            verdict = verdict
                                .and(Verdict::Untrusted(reason::make("no_package_folder", &[])));
                        }
                        Some(root) => {
                            let r = verify_js_package(&root, key, origin, self.table);
                            package_spec = Some(PackageSpec::Js {
                                root: root.clone(),
                                key: key.to_owned(),
                                origin,
                            });
                            verdict = verdict.and(r.verdict);
                            list_digest = r.list_digest;
                            package_hold = r.hold;
                        }
                    },
                }
            }
            (LaunchForm::PythonPip, _) => match &tool.pip_site {
                Some(site) => {
                    let r = verify_pip(site, self.table);
                    package_spec = Some(PackageSpec::Pip(site.clone()));
                    verdict = verdict.and(r.verdict);
                    list_digest = r.list_digest;
                    package_hold = r.hold;
                }
                None => {
                    verdict = verdict.and(Verdict::Untrusted(reason::make("no_site_packages", &[])))
                }
            },
            (LaunchForm::Exe { .. }, _) => {
                if let (false, ToolId::Pnpm, ExeExpectation::Table(key), Some(exe_digest)) = (
                    matches!(verdict, Verdict::Untrusted(_)),
                    tool.tool,
                    expectation(tool.tool, tool.form),
                    exe_digest,
                ) {
                    let exe = Standalone {
                        dir: final_dir.clone(),
                        exe_name: file_name(&held.final_path),
                        exe_digest,
                        key: key.to_owned(),
                    };
                    if let Some(r) = verify_standalone(&exe, self.table) {
                        package_spec = Some(PackageSpec::Standalone(exe));
                        verdict = verdict.and(r.verdict);
                        list_digest = r.list_digest;
                        package_hold = r.hold;
                    }
                }
            }
            _ => {}
        }
        // The hash shown and approved: the executable's, or for packages (and an executable with
        // its `dist`) the SHA-256 of
        // `exe\t<sha256 of the exe>\npackage\t<sha256 of the canonical list>\n`.
        let digest = match (tool.form, exe_digest, list_digest) {
            (LaunchForm::Exe { .. }, d, None) if package_spec.is_none() => d,
            (_, Some(e), Some(l)) => {
                sha256_bytes(format!("exe\t{}\npackage\t{}\n", hex(&e), hex(&l)).as_bytes()).ok()
            }
            _ => None,
        };
        let mut approved = false;
        if let (Verdict::Unknown(_), Some(store), Some(d)) = (&verdict, self.approvals, &digest)
            && store.is_approved(d)
        {
            verdict = Verdict::Verified;
            approved = true;
        }
        let launch = ResolvedTool {
            exe: held.final_path.clone(),
            tool_dir: final_dir,
            ..tool.clone()
        };
        let mut v = Verification::of(verdict.into_status());
        v.sha256 = digest.as_ref().map(hex);
        v.launch = Some(launch);
        v.approved_by_user = approved;
        if let Some(spec) = package_spec {
            let table = self.table.clone();
            let first = list_digest;
            v.post_check = Some(Box::new(move || recheck(&spec, &table, first)));
        }
        v.hold = Some(Box::new(Hold {
            _exe: Some(held.file),
            _package: package_hold,
        }));
        v
    }
}
