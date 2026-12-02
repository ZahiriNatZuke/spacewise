//! T10 (Windows part): the real `UpCase`, `ShortNames` and `SyncRootSource` implementations.
//! Read-only against the machine; the only writes are inside a unique temp directory.
#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Command;

use spacewise_rules::ffi::system::{
    RegistrySyncRoots, SystemShortNames, SystemUpCase, sync_root_providers,
};
use spacewise_rules::normalize::{ShortNames, UnicodeUpCase, UpCase, normalize};
use spacewise_rules::protected::{ProtectedSet, SyncRootSource};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p =
            std::env::temp_dir().join(format!("spacewise-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).expect("create temp dir");
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn system_upcase_folds_ascii_and_accents() {
    let up = SystemUpCase;
    assert_eq!(up.upper("Windows"), "WINDOWS");
    assert_eq!(up.upper("ñandú-é"), "ÑANDÚ-É");
    assert_eq!(up.upper(""), "");
}

#[test]
fn system_upcase_keeps_length_and_matches_unicode_on_common_text() {
    for s in ["Program Files", "AppData", "Música", "ÄÖÜ straße", "файл"] {
        let sys = SystemUpCase.upper(s);
        assert_eq!(sys.encode_utf16().count(), s.encode_utf16().count(), "{s}");
        if !s.contains('ß') {
            assert_eq!(sys, UnicodeUpCase.upper(s), "{s}");
        }
    }
}

#[test]
fn short_names_ignore_missing_and_plain_components() {
    let sn = SystemShortNames;
    assert_eq!(sn.expand(r"C:\", "ThisDoesNotExist~1"), None);
    assert_eq!(sn.expand(r"C:\NOPE\NOPE", "X~1"), None);
}

#[test]
fn short_name_expands_to_long_name_in_temp_dir() {
    let tmp = TempDir::new("short");
    let long_name = "A Very Long Directory Name For Short Test";
    let long_path = tmp.0.join(long_name);
    std::fs::create_dir_all(&long_path).expect("create long dir");

    // Ask the shell for the short path; do not use unsafe in tests.
    let out = Command::new("cmd")
        .args(["/c", "for", "%I", "in"])
        .arg(format!("(\"{}\")", long_path.display()))
        .args(["do", "@echo", "%~sI"])
        .output()
        .expect("run cmd");
    let short_full = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let Some(short_component) = short_full.rsplit('\\').next().filter(|c| c.contains('~')) else {
        // 8.3 name generation is off on this volume: nothing to expand, test not applicable.
        eprintln!("skipped: 8.3 short names are disabled on the temp volume");
        return;
    };
    let parent = tmp.0.display().to_string();
    let got = SystemShortNames.expand(&parent, short_component);
    assert_eq!(got.as_deref(), Some(long_name));

    // And through the full normalizer, with a trailing dot and lowercase spelling.
    let spelled = format!(
        "{}\\{}.",
        parent.to_lowercase(),
        short_component.to_lowercase()
    );
    let n = normalize(&spelled, &SystemUpCase, &SystemShortNames).expect("normalize");
    let want = normalize(
        &long_path.display().to_string(),
        &SystemUpCase,
        &SystemShortNames,
    )
    .expect("normalize long");
    assert_eq!(n, want);
}

#[test]
fn registry_sync_roots_are_readable_and_well_formed() {
    // Whatever is registered on this machine (possibly nothing), the read must not fail and
    // every root must be an absolute path that normalizes.
    let roots = RegistrySyncRoots.sync_roots();
    for r in &roots {
        assert!(
            normalize(r, &SystemUpCase, &SystemShortNames).is_ok(),
            "sync root does not normalize"
        );
    }
    let again = RegistrySyncRoots.sync_roots();
    assert_eq!(roots, again, "stable between reads");
    eprintln!(
        "sync providers on this machine: {:?}",
        sync_root_providers()
    );
}

#[test]
fn build_system_uses_real_implementations_and_protects_system_dirs() {
    let set = ProtectedSet::build_system();
    let windir = std::env::var("SystemRoot").expect("SystemRoot");
    assert!(set.is_protected(&format!(r"{windir}\System32\drivers")));
    assert!(set.is_protected(&format!(r"{}\SYSTEM32", windir.to_lowercase())));
    // A registered sync root (if any) is part of the set.
    for r in RegistrySyncRoots.sync_roots() {
        assert!(set.is_protected(&r), "registered sync root not protected");
    }
}

#[test]
fn short_name_of_program_files_expands_when_the_system_volume_has_8dot3() {
    let drive = std::env::var("SystemDrive").expect("SystemDrive");
    let got = SystemShortNames.expand(&format!(r"{drive}\"), "PROGRA~1");
    match got {
        Some(long) => assert!(long.eq_ignore_ascii_case("Program Files"), "got {long}"),
        None => eprintln!("skipped: PROGRA~1 does not resolve on the system volume"),
    }
}
