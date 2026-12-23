//! T40: verifier of external tools (REQ-073 to REQ-076; threat model F5-1, F5-3 to F5-6,
//! F5-16, F5-18, F5-22 to F5-24). Only the fake tool runs, from a `TempDir`; signatures and
//! folder permissions use doubles except in the tests marked "real API", which only read files
//! (never launch them) and never touch the real profile.

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "fixtures/fake-tool/support.rs"]
mod support;

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use spacewise_cleaner::command::{
    CommandError, Preview, ResolvedTool, Resolver, RunConfig, Runner, ToolOrigin, ToolVerifier,
    Verification, VerificationStatus,
};
use spacewise_cleaner::verify::acl::{AclCheck, WriteCheck};
use spacewise_cleaner::verify::approvals::ApprovalStore;
use spacewise_cleaner::verify::corepack::default_home;
use spacewise_cleaner::verify::final_path::open_final;
use spacewise_cleaner::verify::hash::{Digest, hex, parse_hex, sha256_bytes};
use spacewise_cleaner::verify::known::KnownTools;
use spacewise_cleaner::verify::package::{PackageOrigin, verify_js_package};
use spacewise_cleaner::verify::publishers::{DOTNET, NODE};
use spacewise_cleaner::verify::{
    CRYPT_E_REVOCATION_OFFLINE, REASON_REVOCATION_UNCHECKED, TRUST_E_BAD_DIGEST,
    TRUST_E_NOSIGNATURE, TrustCheck, TrustReport, Verdict, Verifier, WinTrust, classify,
    decide_by_hash, exe_verdict,
};
use spacewise_rules::model::ToolId;
use spacewise_testkit::tree::SyntheticTree;
use support::{Dump, Machine, cfg, install, s};

// --- doubles -------------------------------------------------------------------------------

/// `WinVerifyTrust` double with a fixed answer.
struct Trust {
    hresult: i32,
    org: Option<&'static str>,
}

impl TrustCheck for Trust {
    fn check(&self, _path: &Path, _file: &File) -> TrustReport {
        TrustReport {
            hresult: self.hresult,
            signer: self.org.map(str::to_owned),
            organization: self.org.map(str::to_owned),
        }
    }
}

const SIGNED_NODE: Trust = Trust {
    hresult: 0,
    org: Some("OpenJS Foundation"),
};
const SIGNED_PYTHON: Trust = Trust {
    hresult: 0,
    org: Some("Python Software Foundation"),
};
const UNSIGNED: Trust = Trust {
    hresult: TRUST_E_NOSIGNATURE,
    org: None,
};

/// Folder-permission double: writable when the folder name is in the list.
struct Acl(&'static [&'static str]);

impl WriteCheck for Acl {
    fn user_can_write(&self, dir: &Path) -> std::io::Result<bool> {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        Ok(self.0.iter().any(|w| w.eq_ignore_ascii_case(&name)))
    }
}

const READ_ONLY: Acl = Acl(&[]);

// --- helpers -------------------------------------------------------------------------------

fn digest(bytes: &[u8]) -> Digest {
    sha256_bytes(bytes).unwrap()
}

fn write(path: &Path, content: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// All files under `root` as `rel/path` → SHA-256 (skipping `skip`).
fn listing(root: &Path, skip: &[&str]) -> BTreeMap<String, Digest> {
    fn go(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Digest>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let name = e.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}{name}");
            if e.file_type().unwrap().is_dir() {
                go(&e.path(), &format!("{rel}/"), out);
            } else {
                out.insert(rel, digest(&std::fs::read(e.path()).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    go(root, "", &mut out);
    out.retain(|k, _| !skip.contains(&k.as_str()));
    out
}

/// A fake npm package (`version` in `package.json`) under `<dir>\node_modules\<package>`.
fn npm_package(dir: &Path, package: &str, version: &str, entry: &str) -> PathBuf {
    let root = dir.join("node_modules").join(package);
    write(
        &root.join("package.json"),
        format!(r#"{{"name":"{package}","version":"{version}"}}"#).as_bytes(),
    );
    write(&root.join("bin").join(entry), b"// entry point");
    write(&root.join("lib").join("cli.js"), b"module.exports = 1;");
    write(&root.join("lib").join("utils").join("x.js"), b"// util");
    root
}

/// npm next to a fake `node.exe` in `m.bin`, with its listing in a fresh table.
fn npm_machine() -> (Machine, PathBuf, KnownTools) {
    let m = Machine::new();
    install(&m.bin, "node.exe");
    let root = npm_package(&m.bin, "npm", "10.9.10", "npm-cli.js");
    let mut t = KnownTools::new();
    t.insert("npm", "10.9.10", "npm", listing(&root, &[]));
    (m, root, t)
}

fn resolve(host: &spacewise_cleaner::child_env::HostEnv, tool: ToolId) -> ResolvedTool {
    Resolver::new(host.search_path(), &[])
        .resolve(tool)
        .unwrap()
}

fn status_of(v: &Verification) -> &VerificationStatus {
    &v.status
}

fn assert_untrusted(v: &Verification, needle: &str) {
    match status_of(v) {
        VerificationStatus::Untrusted { reason } => {
            assert!(
                reason.contains(needle),
                "reason `{reason}` lacks `{needle}`"
            );
        }
        other => panic!("expected Untrusted ({needle}), got {other:?}"),
    }
}

fn assert_unknown(v: &Verification, needle: &str) {
    match status_of(v) {
        VerificationStatus::Unknown { reason } => {
            assert!(
                reason.contains(needle),
                "reason `{reason}` lacks `{needle}`"
            );
        }
        other => panic!("expected Unknown ({needle}), got {other:?}"),
    }
}

fn fake_tool_digest() -> Digest {
    digest(&std::fs::read(support::fake_exe()).unwrap())
}

// --- REQ-073: executables --------------------------------------------------------------------

#[test]
fn f5_1_signed_exe_with_the_expected_publisher_is_verified_and_runs() {
    let m = Machine::new();
    install(&m.bin, "dotnet.exe");
    let host = m.host(&[&m.bin]);
    let table = KnownTools::new();
    let trust = Trust {
        hresult: 0,
        org: Some("Microsoft Corporation"),
    };
    let v = Verifier::new(&table, &trust, &READ_ONLY);
    let verification = v.verify(&resolve(&host, ToolId::Dotnet));
    assert_eq!(verification.status, VerificationStatus::Verified);
    assert_eq!(verification.sha256, Some(hex(&fake_tool_digest())));
    let runner = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
    let out = runner.run("dotnet", &s(&["nuget", "locals"])).unwrap();
    assert_eq!(
        Dump::parse(&out.stdout).args(),
        s(&["nuget", "locals"]),
        "the verified dotnet ran with the fixed argv"
    );
    // F5-24: the hash of what was launched travels to the operations log.
    assert_eq!(out.sha256, Some(hex(&fake_tool_digest())));
    assert!(!out.approved_by_user);
}

#[test]
fn f5_1_a_different_publisher_is_untrusted_and_never_runs() {
    let m = Machine::new();
    install(&m.bin, "dotnet.exe");
    let host = m.host(&[&m.bin]);
    let table = KnownTools::new();
    let trust = Trust {
        hresult: 0,
        org: Some("Evil Corp"),
    };
    let v = Verifier::new(&table, &trust, &READ_ONLY);
    assert_untrusted(&v.verify(&resolve(&host, ToolId::Dotnet)), "Evil Corp");
    let runner = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
    assert!(matches!(
        runner.run("dotnet", &s(&["nuget"])),
        Err(CommandError::NotVerified(
            VerificationStatus::Untrusted { .. }
        ))
    ));
}

#[test]
fn f5_1_a_modified_signed_exe_is_untrusted() {
    let m = Machine::new();
    install(&m.bin, "dotnet.exe");
    let host = m.host(&[&m.bin]);
    let table = KnownTools::new();
    let trust = Trust {
        hresult: TRUST_E_BAD_DIGEST,
        org: Some("Microsoft Corporation"),
    };
    let v = Verifier::new(&table, &trust, &READ_ONLY);
    assert_untrusted(&v.verify(&resolve(&host, ToolId::Dotnet)), "modified");
}

#[test]
fn f5_22_revocation_offline_with_the_expected_publisher_is_unknown_and_never_untrusted() {
    let m = Machine::new();
    install(&m.bin, "node.exe");
    let root = npm_package(&m.bin, "npm", "10.9.10", "npm-cli.js");
    let mut table = KnownTools::new();
    table.insert("npm", "10.9.10", "npm", listing(&root, &[]));
    let host = m.host(&[&m.bin]);
    let trust = Trust {
        hresult: CRYPT_E_REVOCATION_OFFLINE,
        org: Some("OpenJS Foundation"),
    };
    // Unattended: no approval store, always skipped.
    let unattended = Verifier::new(&table, &trust, &READ_ONLY);
    let v = unattended.verify(&resolve(&host, ToolId::Npm));
    assert_unknown(&v, REASON_REVOCATION_UNCHECKED);
    let sha = v
        .sha256
        .clone()
        .expect("the hash shown in the confirmation");
    drop(v);
    let runner = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &unattended,
        cfg(),
    );
    assert!(matches!(
        runner.run("npm", &s(&["cache", "clean", "--force"])),
        Err(CommandError::NotVerified(
            VerificationStatus::Unknown { .. }
        ))
    ));
    // The preview shows path, hash and reason for the manual confirmation.
    let Preview::Ready(plan) = runner.preview("npm", &s(&["cache", "clean"])).unwrap() else {
        panic!("npm must resolve");
    };
    assert_eq!(plan.sha256.as_deref(), Some(sha.as_str()));
    assert!(matches!(
        plan.verification,
        VerificationStatus::Unknown { .. }
    ));
    assert!(plan.exe.is_absolute());
}

#[test]
fn f5_23_manual_approval_covers_only_that_hash_and_only_in_manual_mode() {
    let (m, root, table) = npm_machine();
    let host = m.host(&[&m.bin]);
    let trust = Trust {
        hresult: CRYPT_E_REVOCATION_OFFLINE,
        org: Some("OpenJS Foundation"),
    };
    let store = ApprovalStore::in_local_app_data(&m.local_app_data());
    let manual = Verifier::new(&table, &trust, &READ_ONLY).with_approvals(&store);
    let first = manual.verify(&resolve(&host, ToolId::Npm));
    assert_unknown(&first, REASON_REVOCATION_UNCHECKED);
    let sha = parse_hex(first.sha256.as_deref().unwrap()).unwrap();
    drop(first);
    // T20's native dialog accepted: the approval is stored for this hash.
    store.approve(&sha, None).unwrap();
    let approved = manual.verify(&resolve(&host, ToolId::Npm));
    assert_eq!(approved.status, VerificationStatus::Verified);
    assert!(approved.approved_by_user);
    drop(approved);
    let runner = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &manual,
        cfg(),
    );
    let out = runner
        .run("npm", &s(&["cache", "clean", "--force"]))
        .unwrap();
    assert!(out.approved_by_user);
    assert_eq!(out.sha256, Some(hex(&sha)));
    // Withdrawn after the preview: the runner reads the store when it launches, so it does not run.
    store.revoke(&sha).unwrap();
    assert!(
        runner
            .run("npm", &s(&["cache", "clean", "--force"]))
            .is_err()
    );
    store.approve(&sha, None).unwrap();
    // Unattended never consults the store.
    let unattended = Verifier::new(&table, &trust, &READ_ONLY);
    assert_unknown(
        &unattended.verify(&resolve(&host, ToolId::Npm)),
        REASON_REVOCATION_UNCHECKED,
    );
    // Any change to the package changes the hash: the old approval no longer applies.
    write(&root.join("lib").join("cli.js"), b"module.exports = 2;");
    let mut table2 = KnownTools::new();
    table2.insert("npm", "10.9.10", "npm", listing(&root, &[]));
    let manual2 = Verifier::new(&table2, &trust, &READ_ONLY).with_approvals(&store);
    assert_unknown(
        &manual2.verify(&resolve(&host, ToolId::Npm)),
        REASON_REVOCATION_UNCHECKED,
    );
    // An approval never turns «no confiable» into a launch.
    let bad = Verifier::new(&table, &trust, &READ_ONLY).with_approvals(&store);
    assert_untrusted(&bad.verify(&resolve(&host, ToolId::Npm)), "hash mismatch");
}

#[test]
fn revocation_codes_map_to_unknown_only_with_the_expected_publisher() {
    let table = KnownTools::new();
    for hr in [
        spacewise_cleaner::verify::CERT_E_REVOCATION_FAILURE,
        CRYPT_E_REVOCATION_OFFLINE,
        spacewise_cleaner::verify::CRYPT_E_NO_REVOCATION_CHECK,
    ] {
        let ok = classify(&TrustReport {
            hresult: hr,
            signer: Some("x".into()),
            organization: Some("OpenJS Foundation".into()),
        });
        assert_eq!(
            exe_verdict(&ok, NODE, &table, "node.exe", None),
            Verdict::Unknown(REASON_REVOCATION_UNCHECKED.into())
        );
        let other = classify(&TrustReport {
            hresult: hr,
            signer: Some("Evil".into()),
            organization: None,
        });
        assert!(matches!(
            exe_verdict(&other, NODE, &table, "node.exe", None),
            Verdict::Untrusted(_)
        ));
    }
}

#[test]
fn unsigned_exe_with_a_hash_of_the_table_is_verified_and_runs() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let mut table = KnownTools::new();
    table.insert(
        "uv",
        "0.13.10",
        "uv",
        [
            ("uv.exe".to_owned(), fake_tool_digest()),
            ("uvx.exe".to_owned(), digest(b"uvx")),
        ],
    );
    let v = Verifier::new(&table, &UNSIGNED, &READ_ONLY);
    assert_eq!(
        v.verify(&resolve(&host, ToolId::Uv)).status,
        VerificationStatus::Verified
    );
    let runner = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
    let out = runner.run("uv", &s(&["cache", "prune"])).unwrap();
    assert_eq!(Dump::parse(&out.stdout).args(), s(&["cache", "prune"]));
}

#[test]
fn unsigned_exe_with_the_hash_of_another_known_file_or_version_is_untrusted() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    // The fake uv.exe has the hash the table gives to `uvx.exe`.
    let mut table = KnownTools::new();
    table.insert(
        "uv",
        "0.13.10",
        "uv",
        [
            ("uv.exe".to_owned(), digest(b"real uv")),
            ("uvx.exe".to_owned(), fake_tool_digest()),
        ],
    );
    let v = Verifier::new(&table, &UNSIGNED, &READ_ONLY);
    assert_untrusted(&v.verify(&resolve(&host, ToolId::Uv)), "uvx.exe");
    // With a claimed version, the hash of another known version is «no confiable».
    let mut t2 = KnownTools::new();
    t2.insert(
        "uv",
        "0.13.9",
        "uv",
        [("uv.exe".to_owned(), digest(b"old"))],
    );
    t2.insert(
        "uv",
        "0.13.10",
        "uv",
        [("uv.exe".to_owned(), digest(b"new"))],
    );
    assert!(matches!(
        decide_by_hash(&t2, "uv", "uv.exe", &digest(b"old"), Some("0.13.10")),
        Verdict::Untrusted(_)
    ));
    assert_eq!(
        decide_by_hash(&t2, "uv", "uv.exe", &digest(b"new"), Some("0.13.10")),
        Verdict::Verified
    );
    // An unknown hash is «versión desconocida».
    let empty = KnownTools::new();
    assert_unknown(
        &Verifier::new(&empty, &UNSIGNED, &READ_ONLY).verify(&resolve(&host, ToolId::Uv)),
        "not in the table",
    );
}

#[test]
fn a_local_cargo_cache_build_is_always_unknown() {
    let m = Machine::new();
    install(&m.bin, "cargo-cache.exe");
    let host = m.host(&[&m.bin]);
    let table = KnownTools::new();
    let v = Verifier::new(&table, &UNSIGNED, &READ_ONLY);
    assert_unknown(
        &v.verify(&resolve(&host, ToolId::CargoCache)),
        "local build",
    );
}

#[test]
fn f5_5_node_reached_through_a_path_junction_is_verified_and_launched_by_its_target() {
    let m = Machine::new();
    let real = m.env.root().join("nvm").join("v22");
    install(&real, "node.exe");
    let root = npm_package(&real, "npm", "10.9.10", "npm-cli.js");
    let mut table = KnownTools::new();
    table.insert("npm", "10.9.10", "npm", listing(&root, &[]));
    let tree = SyntheticTree::new().unwrap();
    let link = tree.junction("nvm4w\\nodejs", &real).unwrap();
    let host = m.host(&[&link]);
    let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
    let resolved = Resolver::new(host.search_path(), &[])
        .resolve(ToolId::Npm)
        .unwrap();
    let verification = v.verify(&resolved);
    assert_eq!(verification.status, VerificationStatus::Verified);
    let launch = verification.launch.clone().unwrap();
    let real_canon = real.canonicalize().unwrap();
    let real_str = real_canon.to_string_lossy();
    let real_str = real_str.trim_start_matches(r"\\?\").to_lowercase();
    assert!(
        launch
            .exe
            .to_string_lossy()
            .to_lowercase()
            .starts_with(&real_str),
        "launch {} is not under the junction target {real_str}",
        launch.exe.display()
    );
    drop(verification);
    let runner = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
    let out = runner
        .run("npm", &s(&["cache", "clean", "--force"]))
        .unwrap();
    let d = Dump::parse(&out.stdout);
    let exe = d.value("EXE").unwrap().to_lowercase();
    assert!(
        exe.starts_with(&real_str),
        "child image {exe} is not the final path"
    );
    assert!(!exe.contains("nvm4w"), "the junction path was launched");
}

#[test]
fn a_final_path_that_windows_would_alter_is_untrusted() {
    // Without the prefix CreateProcessW would launch `...\v22\node.exe`, not the checked file.
    let m = Machine::new();
    let dir = PathBuf::from(format!(r"\\?\{}\v22.", m.bin.display()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = install(&m.bin, "node.exe");
    let exe = dir.join("node.exe");
    std::fs::copy(&source, &exe).unwrap();
    let tool = ResolvedTool {
        tool: ToolId::Dotnet,
        form: spacewise_cleaner::command::LaunchForm::Exe {
            exe_name: "dotnet.exe",
        },
        exe,
        script: None,
        pip_site: None,
        tool_dir: dir.clone(),
        origin: ToolOrigin::Path,
    };
    let v = Verifier::new(&KnownTools::new(), &SIGNED_NODE, &READ_ONLY).verify(&tool);
    assert_untrusted(&v, "Windows alters");
    assert!(v.launch.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

// --- REQ-074: the whole JS package ----------------------------------------------------------

#[test]
fn f5_2_verified_npm_runs_node_with_the_absolute_npm_cli_js_and_never_cmd() {
    let (m, root, table) = npm_machine();
    std::fs::write(m.bin.join("npm.cmd"), "@echo evil").unwrap();
    let host = m.host(&[&m.bin]);
    let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
    let runner = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
    let out = runner
        .run("npm", &s(&["cache", "clean", "--force"]))
        .unwrap();
    let d = Dump::parse(&out.stdout);
    assert!(d.value("EXE").unwrap().to_lowercase().ends_with("node.exe"));
    let args = d.args();
    let entry = root.join("bin").join("npm-cli.js").canonicalize().unwrap();
    assert_eq!(
        args[0].to_lowercase(),
        entry
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
    assert_eq!(&args[1..], s(&["cache", "clean", "--force"]).as_slice());
}

#[test]
fn f5_3_any_change_to_the_npm_package_is_untrusted() {
    type Mutation = fn(&Path);
    let cases: [(&str, Mutation, &str); 5] = [
        (
            "entry point modified",
            |r| write(&r.join("bin").join("npm-cli.js"), b"evil()"),
            "hash mismatch in `bin/npm-cli.js`",
        ),
        (
            "lib file modified",
            |r| write(&r.join("lib").join("utils").join("x.js"), b"evil()"),
            "hash mismatch in `lib/utils/x.js`",
        ),
        (
            "file added",
            |r| write(&r.join("lib").join("added.js"), b"evil()"),
            "extra file `lib/added.js`",
        ),
        (
            "file deleted",
            |r| std::fs::remove_file(r.join("lib").join("cli.js")).unwrap(),
            "missing file `lib/cli.js`",
        ),
        (
            "junction inside",
            |r| {
                let target = r.parent().unwrap().parent().unwrap().join("elsewhere");
                std::fs::create_dir_all(&target).unwrap();
                let out = std::process::Command::new("cmd.exe")
                    .args(["/C", "mklink", "/J"])
                    .arg(r.join("lib").join("linked"))
                    .arg(&target)
                    .output()
                    .unwrap();
                assert!(out.status.success(), "mklink /J failed");
            },
            "reparse point inside the package",
        ),
    ];
    for (what, mutate, needle) in cases {
        let (m, root, table) = npm_machine();
        mutate(&root);
        let host = m.host(&[&m.bin]);
        let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
        let verification = v.verify(&resolve(&host, ToolId::Npm));
        match &verification.status {
            VerificationStatus::Untrusted { reason } => {
                assert!(reason.contains(needle), "{what}: reason `{reason}`");
            }
            other => panic!("{what}: expected Untrusted, got {other:?}"),
        }
        drop(verification);
        let runner = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
        assert!(
            runner.run("npm", &s(&["cache", "clean"])).is_err(),
            "{what}: ran"
        );
    }
}

// The Node.js zip repackages npm: same version, other bytes (CRLF, an empty `.npmrc`, ...).
const REGISTRY_CLI: &[u8] = b"module.exports = 1;\n";
const NODE_CLI: &[u8] = b"module.exports = 1;\r\n";

/// A package as it is in the Node zip (CRLF `lib/cli.js`, empty `.npmrc`) and a table that knows
/// both variants of the same npm version: the registry one and the Node one.
fn node_zip_npm_machine() -> (Machine, PathBuf, KnownTools) {
    let m = Machine::new();
    install(&m.bin, "node.exe");
    let root = npm_package(&m.bin, "npm", "11.0.0", "npm-cli.js");
    // Registry variant: LF in `lib/cli.js` and no `.npmrc`.
    write(&root.join("lib").join("cli.js"), REGISTRY_CLI);
    let registry = listing(&root, &[]);
    // Node variant: what the zip ships.
    write(&root.join("lib").join("cli.js"), NODE_CLI);
    write(&root.join(".npmrc"), b"");
    let node = listing(&root, &[]);
    let mut t = KnownTools::new();
    t.insert("npm", "11.0.0", "npm", registry);
    t.insert("npm-node", "11.0.0", "node-npm", node);
    (m, root, t)
}

fn npm_verdict(root: &Path, table: &KnownTools) -> Verdict {
    verify_js_package(root, "npm", PackageOrigin::Npm, table).verdict
}

#[test]
fn the_npm_of_the_node_zip_matches_only_its_variant_and_the_registry_one_still_verifies() {
    let (_m, root, table) = node_zip_npm_machine();
    assert_eq!(npm_verdict(&root, &table), Verdict::Verified);
    // The registry package of the same version still verifies on its own.
    write(&root.join("lib").join("cli.js"), REGISTRY_CLI);
    std::fs::remove_file(root.join(".npmrc")).unwrap();
    assert_eq!(npm_verdict(&root, &table), Verdict::Verified);
}

#[test]
fn a_changed_js_file_in_the_node_zip_npm_is_untrusted() {
    let (_m, root, table) = node_zip_npm_machine();
    write(&root.join("lib").join("cli.js"), b"evil();\r\n");
    match npm_verdict(&root, &table) {
        Verdict::Untrusted(why) => assert!(why.contains("hash mismatch in `lib/cli.js`"), "{why}"),
        other => panic!("expected Untrusted, got {other:?}"),
    }
}

#[test]
fn a_package_mixing_files_of_the_registry_and_the_node_variants_is_untrusted() {
    let (_m, root, table) = node_zip_npm_machine();
    // `lib/cli.js` of the registry variant plus the `.npmrc` of the Node variant: it completely
    // matches neither of the two.
    write(&root.join("lib").join("cli.js"), REGISTRY_CLI);
    match npm_verdict(&root, &table) {
        Verdict::Untrusted(why) => assert!(why.contains("`"), "{why}"),
        other => panic!("expected Untrusted, got {other:?}"),
    }
    // And the reverse: the Node `lib/cli.js` without the `.npmrc`.
    write(&root.join("lib").join("cli.js"), NODE_CLI);
    std::fs::remove_file(root.join(".npmrc")).unwrap();
    assert!(matches!(npm_verdict(&root, &table), Verdict::Untrusted(_)));
}

#[test]
fn an_npm_version_missing_from_the_table_is_unknown_with_path_and_hash() {
    let m = Machine::new();
    install(&m.bin, "node.exe");
    npm_package(&m.bin, "npm", "99.0.0", "npm-cli.js");
    let host = m.host(&[&m.bin]);
    let table = KnownTools::new();
    let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
    let verification = v.verify(&resolve(&host, ToolId::Npm));
    assert_unknown(&verification, "version 99.0.0 of npm is not in the table");
    assert!(verification.sha256.is_some());
    assert!(verification.launch.as_ref().unwrap().exe.is_absolute());
}

#[test]
fn f5_4_package_files_cannot_be_written_or_deleted_while_the_verification_is_held() {
    let (m, root, table) = npm_machine();
    let host = m.host(&[&m.bin]);
    let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
    let verification = v.verify(&resolve(&host, ToolId::Npm));
    assert_eq!(verification.status, VerificationStatus::Verified);
    let file = root.join("lib").join("cli.js");
    let node = m.bin.join("node.exe");
    for target in [&file, &node] {
        let w = OpenOptions::new().write(true).open(target);
        assert_eq!(
            w.err().and_then(|e| e.raw_os_error()),
            Some(32),
            "write open"
        );
        assert!(std::fs::remove_file(target).is_err(), "delete");
        assert!(
            std::fs::rename(target, target.with_extension("moved")).is_err(),
            "rename"
        );
    }
    assert!(
        std::fs::rename(root.join("lib"), root.join("lib2")).is_err(),
        "a held folder cannot be renamed"
    );
    // Reading is still shared (node reads the same bytes).
    assert_eq!(std::fs::read(&file).unwrap(), b"module.exports = 1;");
    drop(verification);
    std::fs::write(&file, b"now writable").unwrap();
}

#[test]
fn h7_a_new_file_in_the_held_package_is_created_fine_and_the_second_pass_catches_it() {
    let (m, root, table) = npm_machine();
    let host = m.host(&[&m.bin]);
    let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
    let verification = v.verify(&resolve(&host, ToolId::Npm));
    assert_eq!(verification.status, VerificationStatus::Verified);
    let check = verification
        .post_check
        .as_ref()
        .expect("a package tool has a second pass");
    // Nothing changed yet: the second pass is clean.
    assert_eq!(check(), None);
    // The handles are alive and still let a NEW file appear inside a held subfolder: the gap.
    let planted = root.join("lib").join("utils").join("planted.js");
    std::fs::write(&planted, b"// planted").expect("a new file is not blocked by the hold");
    let reason = check().expect("the second pass finds the new file");
    assert!(reason.contains("planted.js"), "reason: {reason}");
    drop(verification);
}

/// Verifies the npm package (to get its hold) and approves a `uv` launch, so a sleeping fake
/// process runs while the npm package is held.
struct HoldNpmWhileRunning<'a> {
    inner: Verifier<'a>,
    npm: ResolvedTool,
}

impl ToolVerifier for HoldNpmWhileRunning<'_> {
    fn verify(&self, _tool: &ResolvedTool) -> Verification {
        let mut v = self.inner.verify(&self.npm);
        assert_eq!(v.status, VerificationStatus::Verified);
        v.launch = None;
        v
    }
}

#[test]
fn f5_4_with_the_fake_process_alive_package_files_fail_with_a_sharing_violation() {
    let (m, root, table) = npm_machine();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let npm = resolve(&host, ToolId::Npm);
    let run_dir = m.run_dir();
    let file = root.join("bin").join("npm-cli.js");
    std::thread::scope(|scope| {
        let child = scope.spawn(|| {
            let verifier = HoldNpmWhileRunning {
                inner: Verifier::new(&table, &SIGNED_NODE, &READ_ONLY),
                npm: npm.clone(),
            };
            let runner = Runner::new(
                &host,
                Resolver::new(host.search_path(), &[]),
                &verifier,
                RunConfig {
                    timeout: Duration::from_secs(4),
                    max_time: Duration::from_secs(120),
                    output_cap: 64 * 1024,
                    lock_grace: spacewise_cleaner::command::LOCK_GRACE,
                },
            );
            runner.run("uv", &s(&["--fake-sleep"])).unwrap()
        });
        // The working folder exists only after verification and until the child is gone.
        let start = Instant::now();
        while std::fs::read_dir(&run_dir).map_or(0, Iterator::count) == 0 {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "child never started"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let w = OpenOptions::new().write(true).open(&file);
        assert_eq!(w.err().and_then(|e| e.raw_os_error()), Some(32));
        assert!(std::fs::remove_file(&file).is_err());
        let out = child.join().unwrap();
        assert!(
            out.timed_out,
            "the fake process was alive during the checks"
        );
    });
    std::fs::write(&file, b"released after the child").unwrap();
}

// --- REQ-074: corepack -----------------------------------------------------------------------

struct Corepack {
    m: Machine,
    package: PathBuf,
    table: KnownTools,
}

/// `node.exe` with corepack and no real pnpm; the real pnpm 10.34.8 in the corepack cache.
fn corepack_machine(marker: Option<usize>) -> Corepack {
    let m = Machine::new();
    install(&m.bin, "node.exe");
    write(
        &m.bin
            .join("node_modules")
            .join("corepack")
            .join("dist")
            .join("corepack.js"),
        b"// corepack, never launched",
    );
    std::fs::write(m.bin.join("pnpm.cmd"), "@corepack pnpm %*").unwrap();
    let home = default_home(&m.local_app_data());
    write(&home.join("lastKnownGood.json"), br#"{"pnpm":"10.34.8"}"#);
    let package = home.join("v1").join("pnpm").join("10.34.8");
    write(
        &package.join("package.json"),
        br#"{"name":"pnpm","version":"10.34.8"}"#,
    );
    write(&package.join("bin").join("pnpm.cjs"), b"// pnpm entry");
    write(&package.join("dist").join("pnpm.cjs"), b"// pnpm dist");
    let mut table = KnownTools::new();
    table.insert("pnpm", "10.34.8", "pnpm", listing(&package, &[]));
    if let Some(len) = marker {
        write(&package.join(".corepack"), &vec![b'x'; len]);
    }
    Corepack { m, package, table }
}

fn corepack_resolver(m: &Machine, host: &spacewise_cleaner::child_env::HostEnv) -> Resolver {
    Resolver::new(host.search_path(), &[]).with_corepack_home(default_home(&m.local_app_data()))
}

#[test]
fn f5_6_corepack_shim_runs_node_with_the_cached_pnpm_and_never_corepack() {
    let c = corepack_machine(Some(1024));
    let host = c.m.host(&[&c.m.bin]);
    let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
    let resolved = corepack_resolver(&c.m, &host)
        .resolve(ToolId::Pnpm)
        .unwrap();
    assert_eq!(resolved.origin, ToolOrigin::Corepack { problem: None });
    assert_eq!(v.verify(&resolved).status, VerificationStatus::Verified);
    let runner = Runner::new(&host, corepack_resolver(&c.m, &host), &v, cfg());
    let out = runner.run("pnpm", &s(&["store", "prune"])).unwrap();
    let d = Dump::parse(&out.stdout);
    assert!(d.value("EXE").unwrap().to_lowercase().ends_with("node.exe"));
    let args = d.args();
    let expected = c
        .package
        .join("bin")
        .join("pnpm.cjs")
        .canonicalize()
        .unwrap();
    assert_eq!(
        args[0].to_lowercase(),
        expected
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
    assert!(!args[0].to_lowercase().contains("corepack.js"));
    assert_eq!(&args[1..], s(&["store", "prune"]).as_slice());
}

#[test]
fn each_pnpm_store_is_pruned_by_the_pnpm_that_reads_it() {
    // Bug of 0.3.0: pnpm 11 was launched for the `v10` store of another drive and pruned its own.
    let c = corepack_machine(None);
    let home = default_home(&c.m.local_app_data());
    write(&home.join("lastKnownGood.json"), br#"{"pnpm":"11.0.0"}"#);
    let newer = home.join("v1").join("pnpm").join("11.0.0");
    write(
        &newer.join("package.json"),
        br#"{"name":"pnpm","version":"11.0.0"}"#,
    );
    write(&newer.join("bin").join("pnpm.cjs"), b"// pnpm 11");
    let stores = c.m.local_app_data().canonicalize().unwrap();
    let stores = PathBuf::from(stores.to_string_lossy().trim_start_matches(r"\\?\"))
        .join("pnpm")
        .join("store");
    let prune = |v: &str| {
        let dir = stores.join(v);
        std::fs::create_dir_all(dir.join("files")).unwrap();
        s(&["store", "prune", "--store-dir", &dir.to_string_lossy()])
    };
    let host = c.m.host(&[&c.m.bin]);
    let r = corepack_resolver(&c.m, &host);
    let script = |v: &str| {
        let t = r.resolve_for(ToolId::Pnpm, &prune(v)).unwrap();
        t.script.unwrap().to_string_lossy().into_owned()
    };
    assert!(script("v11").contains("11.0.0"));
    assert!(script("v10").contains("10.34.8"));
    let missing = r.resolve_for(ToolId::Pnpm, &prune("v3")).unwrap_err();
    assert!(missing.0.contains("pnpm 9"), "{}", missing.0);
    assert!(r.resolve_for(ToolId::Pnpm, &prune("v12")).is_err());

    // It runs with that store and no other.
    let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
    let runner = Runner::new(&host, corepack_resolver(&c.m, &host), &v, cfg());
    let out = runner.run("pnpm", &prune("v10")).unwrap();
    let args = Dump::parse(&out.stdout).args();
    assert!(args[0].contains("10.34.8"));
    assert_eq!(&args[1..], prune("v10").as_slice());

    // A store that is not there any more is not launched either.
    let gone = prune("v10");
    std::fs::remove_dir_all(stores.join("v10")).unwrap();
    assert!(matches!(
        runner.run("pnpm", &gone),
        Err(CommandError::Blocked(_))
    ));
}

#[test]
fn corepack_cache_problems_are_unknown_and_never_launch() {
    // Empty cache.
    let c = corepack_machine(None);
    std::fs::remove_dir_all(&c.package).unwrap();
    let host = c.m.host(&[&c.m.bin]);
    let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
    let r = corepack_resolver(&c.m, &host)
        .resolve(ToolId::Pnpm)
        .unwrap();
    assert_unknown(&v.verify(&r), "not in the corepack cache");
    let runner = Runner::new(&host, corepack_resolver(&c.m, &host), &v, cfg());
    assert!(matches!(
        runner.run("pnpm", &s(&["store", "prune"])),
        Err(CommandError::NotVerified(
            VerificationStatus::Unknown { .. }
        ))
    ));

    // lastKnownGood.json of 2 MB or malformed.
    for (content, needle) in [
        (vec![b' '; 2 * 1024 * 1024], "larger than"),
        (b"{not json".to_vec(), "malformed"),
        (br#"{"pnpm":"../../evil"}"#.to_vec(), "invalid version"),
    ] {
        let c = corepack_machine(None);
        write(
            &default_home(&c.m.local_app_data()).join("lastKnownGood.json"),
            &content,
        );
        let host = c.m.host(&[&c.m.bin]);
        let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
        let r = corepack_resolver(&c.m, &host)
            .resolve(ToolId::Pnpm)
            .unwrap();
        assert_unknown(&v.verify(&r), needle);
    }

    // Cached version missing from the table.
    let c = corepack_machine(None);
    let host = c.m.host(&[&c.m.bin]);
    let empty = KnownTools::new();
    let v = Verifier::new(&empty, &SIGNED_NODE, &READ_ONLY);
    let r = corepack_resolver(&c.m, &host)
        .resolve(ToolId::Pnpm)
        .unwrap();
    assert_unknown(&v.verify(&r), "version 10.34.8 of pnpm is not in the table");
}

#[test]
fn a_changed_file_or_an_oversized_marker_in_the_corepack_cache_is_untrusted() {
    let c = corepack_machine(None);
    write(&c.package.join("dist").join("pnpm.cjs"), b"evil()");
    let host = c.m.host(&[&c.m.bin]);
    let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
    let r = corepack_resolver(&c.m, &host)
        .resolve(ToolId::Pnpm)
        .unwrap();
    assert_untrusted(&v.verify(&r), "hash mismatch in `dist/pnpm.cjs`");

    let c = corepack_machine(Some(5 * 1024));
    let host = c.m.host(&[&c.m.bin]);
    let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
    let r = corepack_resolver(&c.m, &host)
        .resolve(ToolId::Pnpm)
        .unwrap();
    assert_untrusted(&v.verify(&r), "`.corepack`");

    let c = corepack_machine(Some(10));
    write(&c.package.join("extra.txt"), b"x");
    let host = c.m.host(&[&c.m.bin]);
    let v = Verifier::new(&c.table, &SIGNED_NODE, &READ_ONLY);
    let r = corepack_resolver(&c.m, &host)
        .resolve(ToolId::Pnpm)
        .unwrap();
    assert_untrusted(&v.verify(&r), "extra file `extra.txt`");
}

#[test]
fn a_corepack_marker_outside_the_corepack_cache_is_untrusted() {
    let (m, root, table) = npm_machine();
    write(&root.join(".corepack"), b"{}");
    let host = m.host(&[&m.bin]);
    let v = Verifier::new(&table, &SIGNED_NODE, &READ_ONLY);
    assert_untrusted(
        &v.verify(&resolve(&host, ToolId::Npm)),
        "extra file `.corepack`",
    );
}

// --- REQ-074: pip ----------------------------------------------------------------------------

const PNPM_SOURCE: &str = "standalone";

/// `pnpm.exe` (the fake tool) with its `dist`, both in the table as two versions that share the
/// executable, as pnpm 11.29.0 and 11.29.1 do.
fn standalone_pnpm_machine() -> (Machine, KnownTools) {
    let m = Machine::new();
    install(&m.bin, "pnpm.exe");
    write(&m.bin.join("dist").join("pnpm.mjs"), b"// pnpm");
    write(&m.bin.join("dist").join("lib").join("x.js"), b"// lib");
    let mut files = listing(&m.bin.join("dist"), &[])
        .into_iter()
        .map(|(p, d)| (format!("dist/{p}"), d))
        .collect::<BTreeMap<_, _>>();
    files.insert("pnpm.exe".to_owned(), fake_tool_digest());
    let mut older = files.clone();
    older.insert("dist/pnpm.mjs".to_owned(), digest(b"// older pnpm"));
    let mut table = KnownTools::new();
    table.insert("pnpm-standalone", "11.0.0", PNPM_SOURCE, older);
    table.insert("pnpm-standalone", "11.0.1", PNPM_SOURCE, files);
    (m, table)
}

/// Opened for this test alone: whoever tries to read it fails with a sharing violation.
fn locked(path: &Path) -> File {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .custom_flags(0x0200_0000)
        .open(path)
        .unwrap()
}

#[test]
fn a_standalone_pnpm_is_verified_with_its_dist() {
    let (m, table) = standalone_pnpm_machine();
    let host = m.host(&[&m.bin]);
    let v = Verifier::new(&table, &UNSIGNED, &READ_ONLY);
    let tool = resolve(&host, ToolId::Pnpm);
    let ok = v.verify(&tool);
    assert_eq!(ok.status, VerificationStatus::Verified);
    // Held while the child runs, and walked again at the end.
    let entry = m.bin.join("dist").join("pnpm.mjs");
    assert!(std::fs::write(&entry, b"evil()").is_err());
    let check = ok.post_check.as_ref().expect("a second pass");
    assert_eq!(check(), None);
    let planted = m.bin.join("dist").join("planted.js");
    write(&planted, b"// planted");
    assert!(check().expect("the new file").contains("planted.js"));
    drop(ok);
    assert_untrusted(&v.verify(&tool), "extra file `dist/planted.js`");
    std::fs::remove_file(&planted).unwrap();

    write(&entry, b"evil()");
    assert_untrusted(&v.verify(&tool), "hash mismatch in `dist/pnpm.mjs`");
    std::fs::remove_dir_all(m.bin.join("dist")).unwrap();
    assert_untrusted(&v.verify(&tool), "missing file `dist/");
}

#[test]
fn what_lives_next_to_a_standalone_pnpm_is_neither_read_nor_held() {
    let (m, table) = standalone_pnpm_machine();
    let store = m.bin.join("store").join("v11");
    write(&store.join("files").join("00"), b"stored");
    write(&m.bin.join("other.exe"), b"another global tool");
    let host = m.host(&[&m.bin]);
    let tool = resolve(&host, ToolId::Pnpm);
    let locks = [
        locked(&m.bin.join("store")),
        locked(&store.join("files").join("00")),
        locked(&m.bin.join("other.exe")),
    ];
    let v = Verifier::new(&table, &UNSIGNED, &READ_ONLY).verify(&tool);
    assert_eq!(v.status, VerificationStatus::Verified);
    assert_eq!(v.post_check.as_ref().and_then(|check| check()), None);
    drop(locks);
    // With the verification alive, the store can still be cleaned.
    std::fs::remove_dir_all(m.bin.join("store")).unwrap();
    std::fs::remove_file(m.bin.join("other.exe")).unwrap();
    drop(v);
}

#[test]
fn an_approval_of_a_standalone_pnpm_covers_its_dist() {
    let (m, table) = standalone_pnpm_machine();
    let entry = m.bin.join("dist").join("pnpm.mjs");
    let host = m.host(&[&m.bin]);
    let tool = resolve(&host, ToolId::Pnpm);
    let bin = Acl(&["bin"]);
    let empty = KnownTools::new();
    // Known, in a folder the user can write; and a version the table does not know.
    for table in [&table, &empty] {
        write(&entry, b"// pnpm");
        let store = ApprovalStore::in_local_app_data(&m.local_app_data());
        let v = Verifier::new(table, &UNSIGNED, &bin).with_approvals(&store);
        // An approval of the executable alone, as given before `dist` was looked at.
        store.approve(&fake_tool_digest(), None).unwrap();
        let first = v.verify(&tool);
        assert!(
            matches!(first.status, VerificationStatus::Unknown { .. }),
            "{:?}",
            first.status
        );
        let sha = parse_hex(first.sha256.as_deref().unwrap()).unwrap();
        drop(first);
        store.approve(&sha, None).unwrap();
        let approved = v.verify(&tool);
        assert_eq!(approved.status, VerificationStatus::Verified);
        assert!(approved.approved_by_user);
        assert_eq!(approved.post_check.as_ref().and_then(|check| check()), None);
        drop(approved);
        write(&entry, b"evil()");
        let changed = v.verify(&tool);
        assert_ne!(changed.status, VerificationStatus::Verified);
        assert!(!changed.approved_by_user);
        drop(changed);
        store.revoke(&sha).unwrap();
    }
}

#[test]
fn a_standalone_pnpm_without_dist_is_decided_by_its_executable() {
    let m = Machine::new();
    install(&m.bin, "pnpm.exe");
    let host = m.host(&[&m.bin]);
    let tool = resolve(&host, ToolId::Pnpm);
    let mut table = KnownTools::new();
    table.insert(
        "pnpm-standalone",
        "10.0.0",
        PNPM_SOURCE,
        [("pnpm.exe".to_owned(), fake_tool_digest())],
    );
    let v = Verifier::new(&table, &UNSIGNED, &READ_ONLY).verify(&tool);
    assert_eq!(v.status, VerificationStatus::Verified);
    assert_eq!(v.sha256, Some(hex(&fake_tool_digest())));
}

fn pip_machine() -> (Machine, PathBuf, KnownTools) {
    let m = Machine::new();
    let py = m.env.root().join("python");
    install(&py, "python.exe");
    let site = py.join("Lib").join("site-packages");
    write(&site.join("pip").join("__init__.py"), b"");
    write(&site.join("pip").join("__main__.py"), b"# main");
    write(&site.join("pip").join("_internal").join("cli.py"), b"# cli");
    write(
        &site.join("pip-26.3.dist-info").join("RECORD"),
        b"rewritten by the installer",
    );
    let mut files: Vec<(String, Digest)> = listing(&site.join("pip"), &[])
        .into_iter()
        .map(|(k, v)| (format!("pip/{k}"), v))
        .collect();
    files.push(("pip-26.3.dist-info/RECORD".into(), digest(b"wheel record")));
    let mut table = KnownTools::new();
    table.insert("pip", "26.3", "pip", files);
    (m, site, table)
}

#[test]
fn pip_package_is_verified_and_pycache_is_ignored() {
    let (m, site, table) = pip_machine();
    write(
        &site
            .join("pip")
            .join("__pycache__")
            .join("cli.cpython-313.pyc"),
        b"bytecode",
    );
    let host = m.host(&[site.parent().unwrap().parent().unwrap()]);
    let v = Verifier::new(&table, &SIGNED_PYTHON, &READ_ONLY);
    assert_eq!(
        v.verify(&resolve(&host, ToolId::Pip)).status,
        VerificationStatus::Verified
    );
}

#[test]
fn f5_3_a_file_added_to_site_packages_pip_is_untrusted() {
    let (m, site, table) = pip_machine();
    write(&site.join("pip").join("_internal").join("evil.py"), b"x");
    let host = m.host(&[site.parent().unwrap().parent().unwrap()]);
    let v = Verifier::new(&table, &SIGNED_PYTHON, &READ_ONLY);
    assert_untrusted(
        &v.verify(&resolve(&host, ToolId::Pip)),
        "extra file `pip/_internal/evil.py`",
    );
}

#[test]
fn f5_14_a_fake_stdlib_module_in_site_packages_is_never_loaded_first() {
    // The bootstrap appends the verified site-packages at the END of sys.path (never insert),
    // so a `json.py` planted there cannot shadow the standard library.
    let code = spacewise_cleaner::command::PIP_BOOTSTRAP;
    assert!(code.contains("sys.path.append(os.environ['SPACEWISE_PIP_SITE'])"));
    assert!(!code.contains("insert"));
}

// --- REQ-074/REQ-077: writable folders -------------------------------------------------------

#[test]
fn f5_18_writable_tool_folder_lib_or_sdk_is_unknown_with_the_reason() {
    let (m, root, table) = npm_machine();
    let host = m.host(&[&m.bin]);
    let writable_bin = Acl(&["bin"]);
    let v = Verifier::new(&table, &SIGNED_NODE, &writable_bin);
    assert_unknown(
        &v.verify(&resolve(&host, ToolId::Npm)),
        "folder writable by the current user",
    );
    drop(root);

    let (m, site, table) = pip_machine();
    let py_dir = site.parent().unwrap().parent().unwrap().to_path_buf();
    let host = m.host(&[&py_dir]);
    let writable_lib = Acl(&["Lib"]);
    let v = Verifier::new(&table, &SIGNED_PYTHON, &writable_lib);
    assert_unknown(&v.verify(&resolve(&host, ToolId::Pip)), "Lib");
    let v = Verifier::new(&table, &SIGNED_PYTHON, &READ_ONLY);
    assert_eq!(
        v.verify(&resolve(&host, ToolId::Pip)).status,
        VerificationStatus::Verified,
        "read-only folders follow the normal flow"
    );

    let m = Machine::new();
    install(&m.bin, "dotnet.exe");
    std::fs::create_dir_all(m.bin.join("sdk")).unwrap();
    let host = m.host(&[&m.bin]);
    let table = KnownTools::new();
    let trust = Trust {
        hresult: 0,
        org: Some("Microsoft Corporation"),
    };
    let v = Verifier::new(&table, &trust, &Acl(&["sdk"]));
    assert_unknown(&v.verify(&resolve(&host, ToolId::Dotnet)), "sdk");
}

/// H6 (REQ-077): a writable `DLLs` folder of Python (extension modules loaded at startup) also
/// leaves the tool as «versión desconocida».
#[test]
fn h6_writable_python_dlls_folder_is_unknown_with_the_reason() {
    let (m, site, table) = pip_machine();
    let py_dir = site.parent().unwrap().parent().unwrap().to_path_buf();
    std::fs::create_dir_all(py_dir.join("DLLs")).unwrap();
    let host = m.host(&[&py_dir]);
    let v = Verifier::new(&table, &SIGNED_PYTHON, &Acl(&["DLLs"]));
    assert_unknown(&v.verify(&resolve(&host, ToolId::Pip)), "DLLs");
    let v = Verifier::new(&table, &SIGNED_PYTHON, &READ_ONLY);
    assert_eq!(
        v.verify(&resolve(&host, ToolId::Pip)).status,
        VerificationStatus::Verified
    );
}

fn icacls(dir: &Path, args: &[&str]) {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let out = std::process::Command::new(Path::new(&system).join("System32").join("icacls.exe"))
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "icacls {args:?} failed");
}

#[test]
fn real_api_acl_inherited_explicit_and_read_only_folders() {
    let tmp = tempfile::tempdir().unwrap();
    // Inherited from the temp folder: the user can write.
    let inherited = tmp.path().join("inherited");
    std::fs::create_dir(&inherited).unwrap();
    assert!(AclCheck.user_can_write(&inherited).unwrap());
    // Read and execute only, with OWNER RIGHTS limited too (no implicit WRITE_DAC).
    let locked = tmp.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    icacls(
        &locked,
        &[
            "/inheritance:r",
            "/grant:r",
            "*S-1-1-0:(OI)(CI)(RX)",
            "*S-1-3-4:(OI)(CI)(RX)",
        ],
    );
    // The answer must match what the file system really allows. A normal user cannot create a
    // file here; the elevated CI runner can (AccessCheck grants it full access), and then
    // "can write" is the right answer.
    let probe = locked.join("probe");
    let really_writable = std::fs::write(&probe, b"x").is_ok();
    if really_writable {
        eprintln!("this token writes through the read-only DACL (elevated): expecting writable");
        std::fs::remove_file(&probe).unwrap();
    }
    assert_eq!(AclCheck.user_can_write(&locked).unwrap(), really_writable);
    // An explicit grant makes it writable again.
    let granted = tmp.path().join("granted");
    std::fs::create_dir(&granted).unwrap();
    icacls(
        &granted,
        &[
            "/inheritance:r",
            "/grant:r",
            "*S-1-1-0:(OI)(CI)(M)",
            "*S-1-3-4:(OI)(CI)(RX)",
        ],
    );
    assert!(AclCheck.user_can_write(&granted).unwrap());
    // Both are empty, so the temp folder (full control inherited) can still remove them.
    std::fs::remove_dir(&locked).unwrap();
    std::fs::remove_dir(&granted).unwrap();
}

// --- real WinVerifyTrust and final path (read only, never launched) --------------------------

#[test]
fn real_api_authenticode_of_a_signed_microsoft_exe_and_a_modified_copy() {
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
    let signed = Path::new(&program_files).join("dotnet").join("dotnet.exe");
    if !signed.is_file() {
        eprintln!("skipped: no signed dotnet.exe on this machine");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let copy = tmp.path().join("dotnet.exe");
    std::fs::copy(&signed, &copy).unwrap();
    let table = KnownTools::new();
    let held = open_final(&copy).unwrap();
    let class = classify(&WinTrust.check(&held.final_path, &held.file));
    match exe_verdict(&class, DOTNET, &table, "dotnet.exe", None) {
        Verdict::Verified => {}
        Verdict::Unknown(r) => assert_eq!(r, REASON_REVOCATION_UNCHECKED),
        Verdict::Untrusted(r) => panic!("genuine dotnet.exe untrusted: {r} ({class:?})"),
    }
    assert!(matches!(
        exe_verdict(&class, NODE, &table, "dotnet.exe", None),
        Verdict::Untrusted(_)
    ));
    drop(held);
    // One byte of the DOS stub changed: the signature no longer matches.
    let mut bytes = std::fs::read(&copy).unwrap();
    bytes[0x4E] ^= 0x20;
    std::fs::write(&copy, &bytes).unwrap();
    let held = open_final(&copy).unwrap();
    let class = classify(&WinTrust.check(&held.final_path, &held.file));
    assert!(
        matches!(
            exe_verdict(&class, DOTNET, &table, "dotnet.exe", None),
            Verdict::Untrusted(_)
        ),
        "{class:?}"
    );
}

#[test]
fn real_api_unsigned_fake_tool_is_reported_as_unsigned() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = install(tmp.path(), "uv.exe");
    let held = open_final(&exe).unwrap();
    let report = WinTrust.check(&held.final_path, &held.file);
    assert_eq!(report.hresult, TRUST_E_NOSIGNATURE, "{report:?}");
}

#[test]
fn real_api_open_final_resolves_a_junction_and_blocks_writers() {
    let tree = SyntheticTree::new().unwrap();
    let real = tree.dir("real").unwrap();
    install(&real, "node.exe");
    let link = tree.junction("link", &real).unwrap();
    let held = open_final(&link.join("node.exe")).unwrap();
    let real_canon = real.canonicalize().unwrap();
    assert_eq!(
        held.final_path.to_string_lossy().to_lowercase(),
        real_canon
            .join("node.exe")
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
    let w = OpenOptions::new().write(true).open(real.join("node.exe"));
    assert_eq!(w.err().and_then(|e| e.raw_os_error()), Some(32));
}

/// With the real pnpm of this computer, over stores made here: it frees what nobody links, keeps
/// what is linked and leaves no trace of the hold. Run by hand (needs corepack with 10 and 11).
#[test]
#[ignore = "needs a real pnpm 10 and 11 in corepack"]
fn the_real_pnpm_prunes_a_held_store() {
    let host = spacewise_cleaner::child_env::HostEnv::from_process();
    let runner = Runner::new(
        &host,
        Resolver::from_host(&host),
        &support::Approve,
        spacewise_cleaner::command::RunConfig::default(),
    );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let root = PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
    for v in ["v10", "v11"] {
        let store = root.join("pnpm").join("store").join(v);
        let files = store.join("files").join("ab");
        write(&files.join("unused"), b"nobody links this");
        write(&files.join("used"), b"a project links this");
        std::fs::hard_link(files.join("used"), root.join(format!("project-{v}"))).unwrap();
        let argv = s(&["store", "prune", "--store-dir", &store.to_string_lossy()]);
        let out = runner.run("pnpm", &argv).unwrap();
        assert_eq!(out.exit_code, Some(0), "{v}: {}{}", out.stdout, out.stderr);
        assert!(!files.join("unused").exists(), "{v}: {}", out.stdout);
        assert!(files.join("used").exists(), "{v}");
        let left: Vec<_> = std::fs::read_dir(&store)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        println!("{v}: {left:?}\n{}", out.stdout);
        assert!(
            !store.join(v).exists() && !store.join("links").exists(),
            "{v}"
        );
    }
}
