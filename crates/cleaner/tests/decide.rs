//! T14: the decision right before each item (REQ-030, REQ-031, REQ-050), without touching the
//! disk. The protected list is checked with [`precheck`], which rejects before opening anything,
//! on paths built from a simulated environment (never the real profile).

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeSet;

use spacewise_cleaner::decide::{
    Decision, Order, Refusal, RejectReason, Requested, SkipReason, decide,
};
use spacewise_cleaner::revalidate::{Context, Expected, FileIdentity, VolumeProbe, precheck};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::{Method, Risk};
use spacewise_rules::normalize::{ShortNames, UpCase};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, PROTECTED_RULES, ProtectedSet, Rule};
use spacewise_scanner::volumes::VolumeClass;

/// REQ-050: the 14 rules of the seed that accept permanent delete (spec, revalidated count).
const PERMANENT: [&str; 14] = [
    "angular-cache",
    "d3d-shader-cache",
    "nvidia-dxcache",
    "wsl-crashes",
    "user-temp",
    "crashdumps",
    "thumbcache",
    "chrome-cache",
    "edge-cache",
    "vscode-cache",
    "chat-app-caches",
    "spotify-cache",
    "steam-shadercache",
    "node-modules-projects",
];

const ENV: &[(&str, &str)] = &[
    ("SystemRoot", r"C:\Windows"),
    ("SystemDrive", "C:"),
    ("ProgramFiles", r"C:\Program Files"),
    ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
    ("ProgramW6432", r"C:\Program Files"),
    ("ProgramData", r"C:\ProgramData"),
    ("USERPROFILE", r"C:\Users\usuario"),
    ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
    ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
    ("OneDrive", r"C:\Users\usuario\OneDrive"),
    ("OneDriveConsumer", r"C:\Users\usuario\OneDrive"),
    ("OneDriveCommercial", r"C:\Users\usuario\OneDrive - Empresa"),
];

struct Volumes(Option<VolumeClass>);

impl VolumeProbe for Volumes {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        self.0
    }
}

fn protected() -> ProtectedSet {
    ProtectedSet::build(
        &MapEnv::new(ENV),
        &FixedSyncRoots(vec![r"E:\SyncRoots\Proveedor".to_owned()]),
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
    )
}

fn ctx<'a>(set: &'a ProtectedSet, volumes: &'a Volumes) -> Context<'a> {
    Context {
        protected: set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes,
    }
}

const NO_ID: FileIdentity = FileIdentity {
    volume_serial: 0,
    file_id: 0,
};

fn expected<'a>(path: &'a str, root: &'a str) -> Expected<'a> {
    Expected {
        path,
        rule_root: root,
        identity: NO_ID,
        is_link: false,
    }
}

fn order(rule_id: &str, requested: Requested, confirmed: bool) -> Order<'_> {
    Order {
        rule_id,
        requested,
        permanent_confirmed: confirmed,
    }
}

fn expand(template: &str) -> String {
    let env = MapEnv::new(ENV);
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        let end = tail.find('%').unwrap();
        out.push_str(
            &spacewise_rules::protected::EnvSource::var(&env, &tail[..end])
                .unwrap_or_else(|| panic!("missing {}", &tail[..end])),
        );
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// A sample path inside every kind of entry of the compiled list.
fn samples() -> Vec<String> {
    let mut out = Vec::new();
    for entry in PROTECTED_RULES {
        match entry.rule {
            Rule::Tree(t) => {
                let base = expand(t);
                out.push(base.clone());
                out.push(format!(r"{base}\elemento\dentro.bin"));
            }
            Rule::AnyComponent(c) => out.push(format!(r"D:\trabajo\{c}\objeto")),
            Rule::AnyComponentPrefix(c) => out.push(format!(r"D:\trabajo\{c}local")),
            Rule::AnyPair(a, b) => out.push(format!(r"D:\juegos\{a}\{b}\juego")),
            Rule::DriveRootChild(c) => out.push(format!(r"F:\{c}\foto.jpg")),
            Rule::Glob { base, tails } => {
                let base = expand(base);
                for tail in tails {
                    out.push(format!(r"{base}\{}\x", tail.replace('*', "Perfil")));
                }
            }
            Rule::Except(_) => {}
        }
    }
    out.push(r"E:\SyncRoots\Proveedor\doc.txt".to_owned());
    out
}

/// REQ-030: every entry of the compiled list is refused by the engine, before any disk access,
/// even when the rule root covers it; the decision is `Rejected` for every rule and action.
#[test]
fn every_protected_path_is_rejected() {
    let set = protected();
    let vols = Volumes(Some(VolumeClass::Fixed));
    let c = ctx(&set, &vols);
    let paths = samples();
    assert!(paths.len() > 60, "list sampled: {}", paths.len());
    for path in &paths {
        let drive_root = &path[..3];
        let refusal = precheck(&c, &expected(path, drive_root)).expect_err(path);
        assert_eq!(refusal, Refusal::Reject(RejectReason::Protected), "{path}");
        for requested in [Requested::Recycle, Requested::PermanentDelete] {
            assert_eq!(
                decide(&order("user-temp", requested, true), Err(refusal)),
                Decision::Rejected(RejectReason::Protected),
                "{path}"
            );
        }
    }
}

/// REQ-031: the requested path is compared normalized like the list: `\\?\` prefix, case,
/// trailing dots and spaces, `/`, and 8.3 short names (when the volume has them); any `:` of an
/// alternate stream is rejected.
#[test]
fn normalized_variants_of_protected_paths_are_rejected() {
    let set = protected();
    let vols = Volumes(Some(VolumeClass::Fixed));
    let c = ctx(&set, &vols);
    let variants = [
        r"\\?\C:\Windows\System32\drivers",
        r"c:\windows\system32",
        r"C:\WINDOWS.\System32 ",
        "C:/Windows/System32",
        r"C:\Users\usuario\DOCUMENTS..\informe.docx",
        r"D:\proyecto\.GIT\config",
        r"D:\proyecto\.Env.local",
    ];
    for v in variants {
        assert_eq!(
            precheck(&c, &expected(v, r"C:\")).map(|_| ()),
            Err(Refusal::Reject(RejectReason::Protected)),
            "{v}"
        );
    }
    for ads in [
        r"C:\Users\usuario\AppData\Local\Temp\x.txt:oculto",
        r"C:\Users\usuario\AppData\Local\Temp\x.txt::$DATA",
        r"C:\Users\usuario\AppData\Local\Temp:flujo\x",
    ] {
        assert_eq!(
            precheck(&c, &expected(ads, r"C:\Users\usuario\AppData\Local\Temp")).map(|_| ()),
            Err(Refusal::Reject(RejectReason::InvalidPath)),
            "{ads}"
        );
    }
    // 8.3: only meaningful when the system volume keeps short names.
    if let Some(long) = SystemShortNames.expand("C:", "PROGRA~1") {
        let upper = SystemUpCase.upper(&long);
        assert!(upper.starts_with("PROGRAM FILES"), "{upper}");
        assert_eq!(
            precheck(&c, &expected(r"C:\PROGRA~1\Algo\cache", r"C:\")).map(|_| ()),
            Err(Refusal::Reject(RejectReason::Protected))
        );
    }
}

/// Paths that cannot be cleaned safely whatever the rule: relative, `..`, a drive root, UNC,
/// or not below the rule root.
#[test]
fn malformed_or_outside_paths_are_rejected() {
    let set = protected();
    let vols = Volumes(Some(VolumeClass::Fixed));
    let c = ctx(&set, &vols);
    let root = r"D:\datos\cache";
    for (path, want) in [
        (r"datos\cache\x", RejectReason::InvalidPath),
        (r"D:\datos\cache\..\..\otra", RejectReason::InvalidPath),
        (r"D:\datos\cache\.\x", RejectReason::InvalidPath),
        (r"D:\", RejectReason::InvalidPath),
        (r"\\servidor\recurso\cache\x", RejectReason::InvalidPath),
        (r"D:\datos\cache2\x", RejectReason::OutsideRoot),
        (r"D:\datos\x", RejectReason::OutsideRoot),
        (r"E:\datos\cache\x", RejectReason::OutsideRoot),
    ] {
        assert_eq!(
            precheck(&c, &expected(path, root)).map(|_| ()),
            Err(Refusal::Reject(want)),
            "{path}"
        );
    }
    assert!(precheck(&c, &expected(r"D:\datos\cache\x", root)).is_ok());
    assert!(precheck(&c, &expected(r"D:\datos\cache", root)).is_ok());
}

/// REQ-031 / REQ-001: on a volume of class removable (simulated) or of unknown class at the
/// time of cleaning nothing runs: `Rejected` before opening the item.
#[test]
fn removable_or_unknown_volume_is_rejected() {
    let set = protected();
    for (class, want) in [
        (Some(VolumeClass::Removable), RejectReason::RemovableVolume),
        (None, RejectReason::UnknownVolume),
    ] {
        let vols = Volumes(class);
        let c = ctx(&set, &vols);
        let refusal = precheck(&c, &expected(r"D:\datos\cache\x", r"D:\datos\cache"))
            .map(|_| ())
            .unwrap_err();
        assert_eq!(refusal, Refusal::Reject(want));
        assert_eq!(
            decide(&order("user-temp", Requested::Recycle, false), Err(refusal)),
            Decision::Rejected(want)
        );
    }
    // Even if a removable class reached the decision as "passed", the rule is informative there.
    for requested in [Requested::Recycle, Requested::PermanentDelete] {
        assert_eq!(
            decide(
                &order("user-temp", requested, true),
                Ok(VolumeClass::Removable)
            ),
            Decision::Rejected(RejectReason::RemovableVolume)
        );
    }
}

/// REQ-050: with the embedded seed, exactly the 14 listed rules accept `PermanentDelete`
/// (confirmed, fixed volume); `command` rules never do (not even `Recycle`: they do not delete
/// files); every other rule gets `Rejected` for a permanent order.
#[test]
fn permanent_delete_follows_the_embedded_seed() {
    let set = load_embedded().unwrap();
    let mut accepted = BTreeSet::new();
    for rule in set.active() {
        let d = decide(
            &order(&rule.id, Requested::PermanentDelete, true),
            Ok(VolumeClass::Fixed),
        );
        match d {
            Decision::PermanentDelete => {
                assert!(matches!(rule.method, Method::Delete | Method::Recycle));
                assert_eq!(rule.risk, Risk::Safe);
                assert!(rule.regenerates);
                accepted.insert(rule.id.clone());
            }
            Decision::Rejected(reason) => {
                if rule.method == Method::Command {
                    assert_eq!(reason, RejectReason::NotFileRule, "{}", rule.id);
                    assert_eq!(
                        decide(
                            &order(&rule.id, Requested::Recycle, false),
                            Ok(VolumeClass::Fixed)
                        ),
                        Decision::Rejected(RejectReason::NotFileRule)
                    );
                }
            }
            other => panic!("{}: {other:?}", rule.id),
        }
    }
    let want: BTreeSet<String> = PERMANENT.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(accepted, want);
}

/// REQ-050: a permanent order for a `revisar` rule is `Rejected` (never downgraded on its own to
/// the Recycle Bin), while the same rule may go to the Recycle Bin when that was the order.
#[test]
fn permanent_delete_for_review_rule_is_rejected() {
    let set = load_embedded().unwrap();
    let review: Vec<_> = set
        .active()
        .filter(|r| {
            r.risk == Risk::Review
                && matches!(r.method, Method::Delete | Method::Recycle)
                && !r.requires_admin
        })
        .collect();
    assert!(!review.is_empty());
    for rule in review {
        assert_eq!(
            decide(
                &order(&rule.id, Requested::PermanentDelete, true),
                Ok(VolumeClass::Fixed)
            ),
            Decision::Rejected(RejectReason::PermanentNotAllowed),
            "{}",
            rule.id
        );
        assert_eq!(
            decide(
                &order(&rule.id, Requested::Recycle, false),
                Ok(VolumeClass::Fixed)
            ),
            Decision::Recycle
        );
    }
}

/// REQ-050: without the native second confirmation nothing is deleted permanently, even for an
/// eligible rule; the order is rejected, not turned into a recycle.
#[test]
fn permanent_delete_needs_the_native_confirmation() {
    for id in PERMANENT {
        assert_eq!(
            decide(
                &order(id, Requested::PermanentDelete, false),
                Ok(VolumeClass::Fixed)
            ),
            Decision::Rejected(RejectReason::PermanentNotConfirmed),
            "{id}"
        );
        assert_eq!(
            decide(&order(id, Requested::Recycle, true), Ok(VolumeClass::Fixed)),
            Decision::Recycle
        );
    }
}

/// The decision uses the rule from the embedded seed only: an unknown id is rejected whatever
/// the order says, and every refusal of the revalidation keeps its kind.
#[test]
fn unknown_rule_and_refusals() {
    for requested in [Requested::Recycle, Requested::PermanentDelete] {
        assert_eq!(
            decide(&order("no-existe", requested, true), Ok(VolumeClass::Fixed)),
            Decision::Rejected(RejectReason::UnknownRule)
        );
    }
    let skips = [
        SkipReason::Vanished,
        SkipReason::InUse,
        SkipReason::Cloud,
        SkipReason::ReparseComponent,
        SkipReason::ReparseItem,
        SkipReason::IdentityChanged,
        SkipReason::OtherVolume,
        SkipReason::PathChanged,
    ];
    for s in skips {
        let d = decide(
            &order("user-temp", Requested::PermanentDelete, true),
            Err(Refusal::Skip(s)),
        );
        assert_eq!(d, Decision::Skip(s));
        assert!(!d.acts());
    }
}
