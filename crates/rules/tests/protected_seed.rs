//! Fixes how the compiled protected list (T10) treats every pattern of the real seed once its
//! markers exist (REQ-018, REQ-030, REQ-050): the rules with permanent deletion resolve active,
//! every other blocked pattern is blocked for a listed reason, and the sensitive zones stay
//! protected item by item. Injected environment and fake file system only; the real profile is
//! never read.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeSet, HashMap};

use spacewise_rules::detect::Probe;
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::{Method, Risk};
use spacewise_rules::normalize::normalize_basic;
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_rules::resolve::{DisabledReason, MarkerSettings, Resolver, RootProblem};

#[derive(Default)]
struct FakeProbe {
    dirs: BTreeSet<String>,
    files: HashMap<String, String>,
}

fn key(path: &str) -> String {
    normalize_basic(path).map_or_else(|_| path.to_owned(), |p| p.as_str().to_owned())
}

impl Probe for FakeProbe {
    fn dir_exists(&self, path: &str) -> bool {
        self.dirs.contains(&key(path))
    }

    fn read_text(&self, path: &str, max: usize) -> Option<String> {
        self.files
            .get(&key(path))
            .filter(|t| t.len() <= max)
            .cloned()
    }

    fn fixed_drives(&self) -> Vec<char> {
        vec!['C', 'D']
    }
}

const ENV: &[(&str, &str)] = &[
    ("USERPROFILE", r"C:\Users\usuario"),
    ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
    ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
    ("TEMP", r"C:\Users\usuario\AppData\Local\Temp"),
    ("SystemRoot", r"C:\Windows"),
    ("SystemDrive", "C:"),
    ("ProgramData", r"C:\ProgramData"),
    ("ProgramFiles", r"C:\Program Files"),
    ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
    ("ProgramW6432", r"C:\Program Files"),
    ("OneDrive", r"C:\Users\usuario\OneDrive"),
];

const SYNC_ROOT: &str = r"E:\Sync\Team";

const STEAM_VDF: &str = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";

/// A machine where every marker exists: projects on `D:\Projects`, a `D:` drive and Steam with
/// an extra library on `D:\SteamLibrary`.
fn machine() -> FakeProbe {
    let mut probe = FakeProbe::default();
    for d in [
        r"D:\",
        r"D:\Projects",
        r"D:\SteamLibrary",
        r"C:\Program Files (x86)\Steam",
    ] {
        probe.dirs.insert(key(d));
    }
    probe.files.insert(
        key(r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf"),
        STEAM_VDF.to_owned(),
    );
    probe
}

fn protected_set() -> ProtectedSet {
    ProtectedSet::build_basic(
        &MapEnv::new(ENV),
        &FixedSyncRoots(vec![SYNC_ROOT.to_owned()]),
    )
}

/// `(rule id, pattern, result)` for every pattern of the embedded seed.
fn resolve_seed() -> Vec<(String, String, Result<(), DisabledReason>)> {
    let env = MapEnv::new(ENV);
    let protected = protected_set();
    let probe = machine();
    let resolver = Resolver::new(&env, &protected, &probe, &MarkerSettings::new());
    let set = load_embedded().unwrap();
    assert_eq!(set.disabled().count(), 0);
    let mut out = Vec::new();
    for rule in set.active() {
        for pattern in &rule.path_patterns {
            // `{Drive}` becomes one pattern per fixed drive (C: and D: here).
            for p in resolver.expand_drives(pattern) {
                let result = resolver.resolve(&p).map(|_| ());
                out.push((rule.id.clone(), p, result));
            }
        }
    }
    out
}

/// The 14 rules that may offer permanent deletion (REQ-050).
const PERMANENT_RULES: &[&str] = &[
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

/// Every pattern of the seed that stays blocked, with the problem and the reason from the list
/// of zones that are always protected. Any pattern not listed here must resolve active.
const BLOCKED: &[(&str, &str, RootProblem, &str)] = &[
    (
        "wsl-distro-vhdx",
        r"%LOCALAPPDATA%\Packages\*\LocalState\ext4.vhdx",
        RootProblem::AncestorOfProtected,
        "LocalState de apps de la Tienda y paquete de WhatsApp bajo Packages",
    ),
    (
        "windows-temp",
        r"%SystemRoot%\Temp",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "windows-update-cache",
        r"%SystemRoot%\SoftwareDistribution\Download",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "delivery-optimization",
        r"%SystemRoot%\ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "kernel-dumps",
        r"%SystemRoot%\MEMORY.DMP",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "kernel-dumps",
        r"%SystemRoot%\Minidump",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "kernel-dumps",
        r"%SystemRoot%\LiveKernelReports",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "windows-logs",
        r"%SystemRoot%\Logs",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "prefetch",
        r"%SystemRoot%\Prefetch",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "messaging-media",
        r"%LOCALAPPDATA%\Packages\5319275A.WhatsAppDesktop_*",
        RootProblem::AncestorOfProtected,
        "sesión y chats de WhatsApp",
    ),
    (
        "messaging-media",
        r"%APPDATA%\Telegram Desktop\tdata",
        RootProblem::InsideProtected,
        "sesión y chats de Telegram",
    ),
    (
        "package-cache",
        r"%ProgramData%\Package Cache",
        RootProblem::InsideProtected,
        "desinstaladores (ProgramData\\Package Cache)",
    ),
    (
        "recycle-bin",
        r"C:\$Recycle.Bin",
        RootProblem::InsideProtected,
        "$Recycle.Bin",
    ),
    (
        "recycle-bin",
        r"C:\$RECYCLE.BIN",
        RootProblem::InsideProtected,
        "$Recycle.Bin",
    ),
    (
        "recycle-bin",
        r"D:\$RECYCLE.BIN",
        RootProblem::InsideProtected,
        "$Recycle.Bin",
    ),
    (
        "pagefile",
        r"C:\pagefile.sys",
        RootProblem::InsideProtected,
        "pagefile.sys",
    ),
    (
        "hiberfil",
        r"C:\hiberfil.sys",
        RootProblem::InsideProtected,
        "hiberfil.sys",
    ),
    (
        "winsxs",
        r"%SystemRoot%\WinSxS",
        RootProblem::InsideProtected,
        "%SystemRoot%",
    ),
    (
        "downloads-installers",
        r"%USERPROFILE%\Downloads",
        RootProblem::InsideProtected,
        "Descargas (solo mostrar)",
    ),
];

#[test]
fn permanent_rule_list_matches_the_seed() {
    let set = load_embedded().unwrap();
    // Rules that need admin (windows-temp, wer-reports, kernel-dumps) are phase 2 and are not
    // actionable in the MVP, so they are not part of the list.
    let from_seed: BTreeSet<&str> = set
        .active()
        .filter(|r| {
            matches!(r.method, Method::Delete | Method::Recycle)
                && r.risk == Risk::Safe
                && r.regenerates
                && !r.requires_admin
        })
        .map(|r| r.id.as_str())
        .collect();
    let expected: BTreeSet<&str> = PERMANENT_RULES.iter().copied().collect();
    assert_eq!(from_seed, expected);
}

#[test]
fn permanent_deletion_rules_resolve_active_when_markers_exist() {
    let resolved = resolve_seed();
    for id in PERMANENT_RULES {
        let patterns: Vec<_> = resolved.iter().filter(|(r, _, _)| r == id).collect();
        assert!(!patterns.is_empty(), "rule {id} missing from the seed");
        for (_, p, r) in patterns {
            assert!(r.is_ok(), "{id} `{p}` is blocked: {r:?}");
        }
    }
}

#[test]
fn every_blocked_pattern_has_a_listed_reason() {
    let resolved = resolve_seed();
    for (id, p, r) in &resolved {
        let expected = BLOCKED.iter().find(|(bid, bp, _, _)| bid == id && bp == p);
        match (expected, r) {
            (None, Ok(())) => {}
            (None, Err(e)) => panic!("{id} `{p}` is blocked without a listed reason: {e:?}"),
            (Some((_, _, problem, why)), Err(DisabledReason::UnsafeRoot(got))) => {
                assert_eq!(got, problem, "{id} `{p}` ({why})");
            }
            (Some((_, _, _, why)), other) => {
                panic!("{id} `{p}` should be blocked ({why}), got {other:?}")
            }
        }
    }
    // Every entry of the table still exists in the seed.
    for (id, p, _, _) in BLOCKED {
        assert!(
            resolved.iter().any(|(rid, rp, _)| rid == id && rp == p),
            "stale entry {id} `{p}`"
        );
    }
}

#[test]
fn sensitive_zones_stay_protected() {
    let s = protected_set();
    let local = r"C:\Users\usuario\AppData\Local";
    let mut paths: Vec<String> = Vec::new();
    for browser in [r"Google\Chrome", r"Microsoft\Edge"] {
        let ud = format!(r"{local}\{browser}\User Data");
        paths.push(format!(r"{ud}\Local State"));
        for profile in ["Default", "Profile 1"] {
            for entry in [
                "Cookies",
                "Cookies-journal",
                r"Network\Cookies",
                "Login Data",
                "Login Data For Account",
                "History",
                "Visited Links",
                "Top Sites",
                "Favicons",
                "Web Data",
                r"Local Storage\leveldb\000003.log",
                r"Session Storage\x",
                r"IndexedDB\https_site_0.indexeddb.leveldb",
                r"Sessions\Session_1",
                "Bookmarks",
                "Preferences",
                "Secure Preferences",
                r"Extensions\abc\1.0\manifest.json",
                r"Local Extension Settings\abc",
                r"Service Worker\Database\x",
                r"Storage\ext",
            ] {
                paths.push(format!(r"{ud}\{profile}\{entry}"));
            }
        }
    }
    for app in ["MSTeams_8wekyb3d8bbwe", "Some.App_123abc"] {
        for state in [
            "LocalState",
            "RoamingState",
            "Settings",
            "AC",
            "SystemAppData",
        ] {
            paths.push(format!(r"{local}\Packages\{app}\{state}\file"));
        }
    }
    for p in [
        // The whole WhatsApp package, caches included.
        r"C:\Users\usuario\AppData\Local\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm\LocalCache\x",
        r"C:\Users\usuario\AppData\Local\Packages\5319275A.WhatsAppDesktop_otherhash\TempState\x",
        r"C:\Users\usuario\AppData\Roaming\Telegram Desktop\tdata\key_datas",
        // Program Files, except the exact cache paths of the seed.
        r"C:\Program Files\App\app.exe",
        r"C:\Program Files (x86)\Steam\steam.exe",
        r"C:\Program Files (x86)\Steam\config\loginusers.vdf",
        r"C:\Program Files (x86)\Steam\steamapps\common\Game\game.exe",
        r"C:\Program Files (x86)\Steam\steamapps\appmanifest_1.acf",
        r"C:\Program Files (x86)\Steam\steamapps\shadercache\.git\x",
        r"C:\Program Files (x86)\Steam\steamapps\shadercache\secrets\x",
        r"D:\SteamLibrary\steamapps\common\Game\game.exe",
        r"C:\ProgramData\Package Cache\{guid}\setup.exe",
        // System.
        r"C:\Windows\Temp\x.tmp",
        r"C:\Windows\WinSxS\x",
        r"C:\Windows\SoftwareDistribution\Download\x",
        r"C:\$Recycle.Bin\S-1-5-21\x",
        r"D:\$RECYCLE.BIN\x",
        r"C:\System Volume Information\x",
        r"C:\pagefile.sys",
        r"C:\hiberfil.sys",
        r"C:\swapfile.sys",
        // Personal folders (show only).
        r"C:\Users\usuario\Documents\a.docx",
        r"C:\Users\usuario\Desktop\a.txt",
        r"C:\Users\usuario\Pictures\a.jpg",
        r"C:\Users\usuario\Downloads\setup.exe",
        r"D:\Pictures\a.jpg",
        // Credentials and history anywhere.
        r"D:\Projects\app\.git\HEAD",
        r"D:\Projects\app\node_modules\pkg\.git\HEAD",
        r"C:\Users\usuario\.ssh\id_ed25519",
        r"D:\Projects\app\secrets\key.pem",
        r"D:\Projects\app\.env.local",
        // Sync roots and cloud folders.
        r"E:\Sync\Team\doc.docx",
        r"C:\Users\usuario\OneDrive\doc.docx",
    ] {
        paths.push(p.to_owned());
    }
    for p in &paths {
        assert!(s.is_protected(p), "not protected: {p}");
        assert!(s.is_protected(&p.to_lowercase()), "not protected: {p}");
    }
}

#[test]
fn cache_folders_next_to_sensitive_data_are_not_protected() {
    let s = protected_set();
    for p in [
        r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Default\Cache\Cache_Data\f_000001",
        r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Profile 1\Code Cache\js\x",
        r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Default\GPUCache\data_0",
        r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Default\Service Worker\CacheStorage\x",
        r"C:\Users\usuario\AppData\Local\Microsoft\Edge\User Data\Default\Cache\Cache_Data\f_000001",
        r"C:\Users\usuario\AppData\Local\Microsoft\Edge\User Data\Default\Code Cache\wasm\x",
        r"C:\Users\usuario\AppData\Local\Packages\MSTeams_8wekyb3d8bbwe\LocalCache\x",
        r"C:\Users\usuario\AppData\Local\Packages\Some.App_123abc\TempState\x",
        r"C:\Program Files (x86)\Steam\steamapps\shadercache\730\x.bin",
        r"C:\Program Files (x86)\Steam\steamapps\downloading\730\x",
        r"D:\SteamLibrary\steamapps\shadercache\730\x.bin",
    ] {
        assert!(!s.is_protected(p), "wrongly protected: {p}");
    }
    // Glob entries are checked per item; they do not turn the profile store into an ancestor
    // of protected data. The WhatsApp package root does make `Packages` one.
    assert!(!s.covers_protected(r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data"));
    assert!(s.covers_protected(r"C:\Users\usuario\AppData\Local\Packages"));
    // The carve-out is exact: its parent and siblings stay protected.
    assert!(s.is_protected(r"C:\Program Files (x86)\Steam\steamapps"));
    assert!(s.is_protected(r"C:\Program Files (x86)\Steam\steamapps\shadercachex"));
}
