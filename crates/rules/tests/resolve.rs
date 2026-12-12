//! T12: variable and marker resolution, pattern semantics and root validation (REQ-020).
//! Everything runs against an injected environment and a fake file system.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeSet, HashMap};

use spacewise_rules::detect::{Probe, RealProbe, detect_markers};
use spacewise_rules::normalize::normalize_basic;
use spacewise_rules::pattern::Marker;
use spacewise_rules::protected::{EnvSource, FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_rules::resolve::{
    DisabledReason, MarkerSettings, MarkerSource, Resolver, RootProblem,
};
use spacewise_testkit::env::TestEnv;

const STEAM_VDF: &str = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";

#[derive(Default)]
struct FakeProbe {
    dirs: BTreeSet<String>,
    files: HashMap<String, String>,
    exes: BTreeSet<String>,
    drives: Vec<char>,
    registry_steam: Option<String>,
}

impl FakeProbe {
    fn key(path: &str) -> String {
        normalize_basic(path).map_or_else(|_| path.to_owned(), |p| p.as_str().to_owned())
    }

    fn with_dirs(dirs: &[&str]) -> Self {
        let mut p = Self::default();
        for d in dirs {
            p.dirs.insert(Self::key(d));
        }
        p
    }

    fn exe(mut self, path: &str) -> Self {
        self.exes.insert(Self::key(path));
        self
    }

    fn drives(mut self, letters: &[char]) -> Self {
        self.drives = letters.to_vec();
        self
    }

    fn registry(mut self, steam: &str) -> Self {
        self.registry_steam = Some(steam.to_owned());
        self
    }

    fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(Self::key(path), text.to_owned());
        self
    }
}

impl Probe for FakeProbe {
    fn dir_exists(&self, path: &str) -> bool {
        self.dirs.contains(&Self::key(path))
    }

    fn read_text(&self, path: &str, max: usize) -> Option<String> {
        self.files
            .get(&Self::key(path))
            .filter(|t| t.len() <= max)
            .cloned()
    }

    fn file_exists(&self, path: &str) -> bool {
        self.files.contains_key(&Self::key(path)) || self.exes.contains(&Self::key(path))
    }

    fn list_dirs(&self, path: &str, max: usize) -> Vec<String> {
        let parent = Self::key(path);
        let parent = parent.trim_end_matches('\\');
        self.dirs
            .iter()
            .filter_map(|d| d.strip_prefix(parent)?.strip_prefix('\\'))
            .filter(|rest| !rest.is_empty() && !rest.contains('\\'))
            .take(max)
            .map(str::to_owned)
            .collect()
    }

    fn fixed_drives(&self) -> Vec<char> {
        self.drives.clone()
    }

    fn steam_registry_path(&self) -> Option<String> {
        self.registry_steam.clone()
    }
}

const BASE_ENV: &[(&str, &str)] = &[
    ("USERPROFILE", r"C:\Users\usuario"),
    ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
    ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
    ("TEMP", r"C:\Users\usuario\AppData\Local\Temp"),
    ("SystemRoot", r"C:\Windows"),
    ("SystemDrive", "C:"),
    ("ProgramData", r"C:\ProgramData"),
    ("ProgramFiles", r"C:\Program Files"),
    ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
];

fn env_with(overrides: &[(&str, &str)]) -> MapEnv {
    let mut pairs: Vec<(&str, &str)> = BASE_ENV
        .iter()
        .filter(|(k, _)| !overrides.iter().any(|(o, _)| o.eq_ignore_ascii_case(k)))
        .copied()
        .collect();
    pairs.extend_from_slice(overrides);
    MapEnv::new(&pairs)
}

fn protected(env: &MapEnv) -> ProtectedSet {
    ProtectedSet::build_basic(env, &FixedSyncRoots::default())
}

fn machine() -> FakeProbe {
    FakeProbe::with_dirs(&[
        r"C:\Users\usuario",
        r"D:\",
        r"D:\Projects",
        r"D:\SteamLibrary",
        r"C:\Program Files (x86)\Steam",
    ])
    .file(
        r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf",
        STEAM_VDF,
    )
}

fn marker_status(r: &Resolver<'_>, m: Marker) -> Result<(), DisabledReason> {
    r.markers()
        .into_iter()
        .find(|i| i.marker == m)
        .unwrap()
        .status
}

#[test]
fn steam_library_detected_from_vdf_and_expanded() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine();
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let info = r
        .markers()
        .into_iter()
        .find(|i| i.marker == Marker::SteamLibrary)
        .unwrap();
    assert_eq!(info.source, Some(MarkerSource::Detected));
    assert_eq!(info.value.as_deref(), Some(r"D:\SteamLibrary"));
    let m = r.resolve(r"{SteamLibrary}\steamapps\downloading").unwrap();
    assert_eq!(m.root().as_str(), r"D:\STEAMLIBRARY\STEAMAPPS\DOWNLOADING");
    assert!(m.rest().is_empty());
}

#[test]
fn without_steam_the_marker_is_unresolved_and_the_rule_is_off() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"D:\"]);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let err = r.resolve(r"{SteamLibrary}\clips").unwrap_err();
    assert_eq!(err, DisabledReason::UnresolvedMarker(Marker::SteamLibrary));
    assert!(err.explain().contains("{SteamLibrary}"));
    assert!(err.how_to_enable().contains("Elegir carpeta"));
}

#[test]
fn configured_value_wins_over_detected() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine().tap_dirs(&[r"E:\Juegos\Steam"]);
    let mut settings = MarkerSettings::new();
    settings.set(Marker::SteamLibrary, r"E:\Juegos\Steam\");
    let r = Resolver::new(&env, &set, &probe, &settings);
    let info = r
        .markers()
        .into_iter()
        .find(|i| i.marker == Marker::SteamLibrary)
        .unwrap();
    assert_eq!(info.source, Some(MarkerSource::Configured));
    let m = r.resolve(r"{SteamLibrary}\clips").unwrap();
    assert_eq!(m.root().as_str(), r"E:\JUEGOS\STEAM\CLIPS");

    // A blank configured value falls back to the detected one.
    settings.set(Marker::SteamLibrary, "  ");
    let r = Resolver::new(&env, &set, &probe, &settings);
    assert_eq!(
        r.resolve(r"{SteamLibrary}\clips").unwrap().root().as_str(),
        r"D:\STEAMLIBRARY\CLIPS"
    );
}

#[test]
fn configured_marker_can_be_added_when_nothing_is_detected() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"F:\Work"]);
    assert!(
        Resolver::new(&env, &set, &probe, &MarkerSettings::new())
            .resolve(r"{Projects}\*\dist")
            .is_err()
    );
    let mut settings = MarkerSettings::new();
    settings.set(Marker::Projects, r"F:\Work");
    let r = Resolver::new(&env, &set, &probe, &settings);
    let m = r.resolve(r"{Projects}\*\dist").unwrap();
    assert_eq!(m.root().as_str(), r"F:\WORK");
    assert_eq!(m.rest().len(), 2);
}

#[test]
fn detected_path_that_no_longer_exists_disables_the_rule() {
    let env = env_with(&[]);
    let set = protected(&env);
    let vdf = STEAM_VDF.replace("D:\\\\SteamLibrary", "E:\\\\Gone");
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"C:\Program Files (x86)\Steam"]).file(
        r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf",
        &vdf,
    );
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let err = r
        .resolve(r"{SteamLibrary}\steamapps\shadercache")
        .unwrap_err();
    assert!(
        matches!(&err, DisabledReason::MarkerPathMissing { marker: Marker::SteamLibrary, path } if path == r"E:\Gone"),
        "{err:?}"
    );
    assert!(err.explain().contains("ya no existe"));
    assert!(err.how_to_enable().contains("Elegir carpeta"));
}

#[test]
fn empty_or_missing_variable_disables_the_rule_and_never_widens_it() {
    for env in [
        env_with(&[("LOCALAPPDATA", "")]),
        env_with(&[("LOCALAPPDATA", "  \\ ")]),
    ] {
        let set = protected(&env);
        let probe = machine();
        let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
        assert_eq!(
            r.resolve(r"%LOCALAPPDATA%\uv\cache").unwrap_err(),
            DisabledReason::UnresolvedVariable("LOCALAPPDATA".to_owned())
        );
        assert_eq!(
            r.resolve(r"%LOCALAPPDATA%").unwrap_err(),
            DisabledReason::UnresolvedVariable("LOCALAPPDATA".to_owned())
        );
    }
    let env = MapEnv::new(&[("USERPROFILE", r"C:\Users\usuario")]);
    let set = protected(&env);
    let probe = machine();
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let err = r.resolve(r"%TEMP%\wsl-crashes").unwrap_err();
    assert_eq!(err, DisabledReason::UnresolvedVariable("TEMP".to_owned()));
    assert!(err.how_to_enable().contains("TEMP"));
}

#[test]
fn unsafe_marker_values_disable_their_rules() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine().tap_dirs(&[r"C:\", r"C:\Users", r"C:\Users\usuario\AppData\Local"]);
    let cases: &[(Marker, &str, &str)] = &[
        (Marker::Projects, r"C:\", r"{Projects}\*\node_modules"),
        (Marker::Projects, r"C:\Users", r"{Projects}\*\node_modules"),
        (
            Marker::Projects,
            r"C:\Users\usuario",
            r"{Projects}\llms\models",
        ),
        (Marker::Projects, r"C:\Windows", r"{Projects}\*\dist"),
    ];
    for (marker, value, pattern) in cases {
        let mut settings = MarkerSettings::new();
        settings.set(*marker, value);
        let r = Resolver::new(&env, &set, &probe, &settings);
        let err = r.resolve(pattern).unwrap_err();
        assert!(
            matches!(err, DisabledReason::UnsafeMarker { .. }),
            "{marker:?}={value}: {err:?}"
        );
    }
    // The exact reasons for the three headline cases.
    let reason = |marker, value: &str| {
        let mut settings = MarkerSettings::new();
        settings.set(marker, value);
        marker_status(&Resolver::new(&env, &set, &probe, &settings), marker).unwrap_err()
    };
    assert_eq!(
        reason(Marker::Projects, r"C:\"),
        DisabledReason::UnsafeMarker {
            marker: Marker::Projects,
            problem: RootProblem::DriveRoot
        }
    );
    assert_eq!(
        reason(Marker::Projects, r"C:\Users"),
        DisabledReason::UnsafeMarker {
            marker: Marker::Projects,
            problem: RootProblem::ProfileOrParent
        }
    );
    assert_eq!(
        reason(Marker::Projects, r"C:\Windows"),
        DisabledReason::UnsafeMarker {
            marker: Marker::Projects,
            problem: RootProblem::InsideProtected
        }
    );
}

#[test]
fn marker_that_is_an_ancestor_of_a_protected_path_is_rejected() {
    let env = env_with(&[]);
    let set = protected(&env);
    // `%USERPROFILE%\Documents` is protected, so its parent chain up to the profile is covered;
    // use a folder that contains a protected tree without being the profile or its parent.
    let probe = FakeProbe::with_dirs(&[r"C:\ProgramData", r"C:\ProgramData\Microsoft"]);
    let mut settings = MarkerSettings::new();
    settings.set(Marker::Projects, r"C:\ProgramData\Microsoft");
    let r = Resolver::new(&env, &set, &probe, &settings);
    assert_eq!(
        marker_status(&r, Marker::Projects).unwrap_err(),
        DisabledReason::UnsafeMarker {
            marker: Marker::Projects,
            problem: RootProblem::AncestorOfProtected
        }
    );
}

#[test]
fn pattern_roots_must_be_absolute_deep_safe_and_outside_protected_paths() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine();
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let root_problem = |p: &str| match r.resolve(p).unwrap_err() {
        DisabledReason::UnsafeRoot(problem) => problem,
        other => panic!("{p}: {other:?}"),
    };
    assert!(matches!(root_problem(r"cache\*"), RootProblem::Invalid(_)));
    assert!(matches!(root_problem(r"*\cache"), RootProblem::Invalid(_)));
    assert_eq!(root_problem(r"C:\*"), RootProblem::DriveRoot);
    assert_eq!(root_problem(r"C:\"), RootProblem::DriveRoot);
    assert_eq!(
        root_problem(r"C:\Users\usuario\*"),
        RootProblem::ProfileOrParent
    );
    assert_eq!(root_problem(r"%USERPROFILE%"), RootProblem::ProfileOrParent);
    assert_eq!(
        root_problem(r"%USERPROFILE%\*"),
        RootProblem::ProfileOrParent
    );
    assert_eq!(
        root_problem(r"%SystemRoot%\Temp"),
        RootProblem::InsideProtected
    );
    assert_eq!(
        root_problem(r"C:\Program Files\*"),
        RootProblem::InsideProtected
    );
    assert_eq!(
        root_problem(r"C:\ProgramData\Microsoft\*\Foo"),
        RootProblem::AncestorOfProtected
    );
    let ok = r.resolve(r"%LOCALAPPDATA%\uv\cache").unwrap();
    assert_eq!(
        ok.root().as_str(),
        r"C:\USERS\USUARIO\APPDATA\LOCAL\UV\CACHE"
    );
}

#[test]
fn pattern_syntax_outside_the_language_is_rejected() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine();
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    for bad in [
        r"%LOCALAPPDATA%\**\cache",
        r"%LOCALAPPDATA%\a?b",
        r"%LOCALAPPDATA%\{a,b}\cache",
        r"%LOCALAPPDATA%\..\x",
        r"%LOCALAPPDATA%\x\*\..\y",
        r"%LOCALAPPDATA%\%",
    ] {
        assert!(
            matches!(r.resolve(bad), Err(DisabledReason::InvalidPattern(_))),
            "{bad}"
        );
    }
}

#[test]
fn matcher_star_stays_in_one_component_and_wsl_braces_are_literal() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine();
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let n = |p: &str| normalize_basic(p).unwrap();

    let chrome = r
        .resolve(r"%LOCALAPPDATA%\Vendor\User Data\*\Cache")
        .unwrap();
    assert!(chrome.is_match(&n(
        r"C:\Users\usuario\AppData\Local\Vendor\User Data\Default\Cache"
    )));
    assert!(chrome.is_match(&n(
        r"c:/users/USUARIO/appdata/local/vendor/user data/Profile 1/cache"
    )));
    assert!(!chrome.is_match(&n(
        r"C:\Users\usuario\AppData\Local\Vendor\User Data\A\B\Cache"
    )));
    assert!(!chrome.is_match(&n(r"C:\Users\usuario\AppData\Local\Vendor\User Data\Cache")));
    assert!(chrome.is_within(&n(
        r"C:\Users\usuario\AppData\Local\Vendor\User Data\Default\Cache\f_1"
    )));

    let thumb = r
        .resolve(r"%LOCALAPPDATA%\Microsoft\Windows\Explorer\thumbcache_*.db")
        .unwrap();
    assert!(thumb.is_match(&n(
        r"C:\Users\usuario\AppData\Local\Microsoft\Windows\Explorer\thumbcache_256.db"
    )));
    assert!(!thumb.is_match(&n(
        r"C:\Users\usuario\AppData\Local\Microsoft\Windows\Explorer\x\thumbcache_256.db"
    )));

    // `{*}` is not a marker: the braces are literal characters around a wildcard.
    let wsl = r.resolve(r"%LOCALAPPDATA%\wsl\{*}\ext4.vhdx").unwrap();
    assert_eq!(wsl.root().as_str(), r"C:\USERS\USUARIO\APPDATA\LOCAL\WSL");
    assert!(wsl.is_match(&n(
        r"C:\Users\usuario\AppData\Local\wsl\{a1b2-c3}\ext4.vhdx"
    )));
    assert!(!wsl.is_match(&n(r"C:\Users\usuario\AppData\Local\wsl\a1b2-c3\ext4.vhdx")));
    assert!(!wsl.is_match(&n(r"C:\Users\usuario\AppData\Local\wsl\{a}\{b}\ext4.vhdx")));
}

#[test]
fn seed_patterns_resolve_or_explain_why_not() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine().tap_dirs(&[r"C:\Users\usuario\Projects"]);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let seed: serde_json::Value =
        serde_json::from_str(include_str!("../../../docs/rules/disk-rules-seed.json")).unwrap();
    let (mut enabled, mut disabled) = (0usize, 0usize);
    for rule in seed.as_array().unwrap() {
        for pattern in rule["path_patterns"].as_array().unwrap() {
            let pattern = pattern.as_str().unwrap();
            for pattern in r.expand_drives(pattern) {
                let pattern = pattern.as_str();
                match r.resolve(pattern) {
                    Ok(_) => enabled += 1,
                    Err(reason) => {
                        // Every disabled pattern carries a Spanish reason and a way to enable it.
                        assert!(!reason.explain().is_empty() && !reason.how_to_enable().is_empty());
                        assert!(
                            !matches!(reason, DisabledReason::InvalidPattern(_)),
                            "{pattern}: {reason:?}"
                        );
                        disabled += 1;
                    }
                }
            }
        }
    }
    println!("seed patterns: {enabled} enabled, {disabled} disabled");
    assert!(enabled > 0);
    for ok in [
        r"%LOCALAPPDATA%\uv\cache",
        r"%LOCALAPPDATA%\npm-cache",
        r"%APPDATA%\Code\Cache",
        r"%USERPROFILE%\.cargo\registry",
        r"{Projects}\*\node_modules",
        r"D:\.pnpm-store\v*",
        r"{SteamLibrary}\steamapps\downloading",
    ] {
        assert!(r.resolve(ok).is_ok(), "{ok}: {:?}", r.resolve(ok).err());
    }
}

#[test]
fn detection_with_the_real_file_system_reads_the_vdf_inside_the_fake_machine() {
    let mut env = TestEnv::new();
    let machine = env.root().join("machine");
    let steam = machine.join("Steam");
    let lib = machine.join("Library");
    std::fs::create_dir_all(steam.join("steamapps")).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    let escaped = |p: &std::path::Path| p.to_string_lossy().replace('\\', "\\\\");
    let vdf = format!(
        "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
        escaped(&steam),
        escaped(&lib)
    );
    std::fs::write(steam.join("steamapps").join("libraryfolders.vdf"), vdf).unwrap();
    env.set("ProgramFiles(x86)", machine.to_string_lossy().into_owned());
    // The vdf is looked up under `<ProgramFiles(x86)>\Steam`, which is exactly `steam`.
    let pairs: Vec<(String, String)> = env
        .vars()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let refs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let map_env = MapEnv::new(&refs);
    assert!(map_env.var("USERPROFILE").is_some());
    // The real registry of the machine running the test must not decide the result.
    struct NoRegistry;
    impl Probe for NoRegistry {
        fn dir_exists(&self, path: &str) -> bool {
            RealProbe.dir_exists(path)
        }
        fn read_text(&self, path: &str, max: usize) -> Option<String> {
            RealProbe.read_text(path, max)
        }
        fn file_exists(&self, path: &str) -> bool {
            RealProbe.file_exists(path)
        }
    }
    let detected = detect_markers(&map_env, &NoRegistry);
    assert_eq!(
        detected.get(&Marker::SteamLibrary).map(String::as_str),
        Some(lib.to_string_lossy().as_ref())
    );
}

trait TapDirs {
    fn tap_dirs(self, dirs: &[&str]) -> Self;
}

impl TapDirs for FakeProbe {
    fn tap_dirs(mut self, dirs: &[&str]) -> Self {
        for d in dirs {
            self.dirs.insert(Self::key(d));
        }
        self
    }
}

#[test]
fn steam_default_library_inside_program_files_keeps_only_cache_roots() {
    // `{SteamLibrary}` may sit inside the protected `Program Files (x86)`; only the final
    // root of each pattern decides, so the carved-out cache stays active and `common` does not.
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine();
    let mut settings = MarkerSettings::new();
    settings.set(Marker::SteamLibrary, r"C:\Program Files (x86)\Steam");
    let r = Resolver::new(&env, &set, &probe, &settings);
    assert!(r.resolve(r"{SteamLibrary}\steamapps\shadercache").is_ok());
    assert!(r.resolve(r"{SteamLibrary}\steamapps\common").is_err());
    assert!(r.resolve(r"{SteamLibrary}\config").is_err());
}

// ---- {Drive}: one pattern per fixed drive, never a drive root ----

fn installed(r: &Resolver<'_>, m: Marker) -> bool {
    r.marker_installed(m)
}

#[test]
fn drive_prefix_expands_to_every_fixed_drive_and_nothing_else() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine().drives(&['C', 'D', 'E']);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert_eq!(
        r.expand_drives(r"{Drive}\.pnpm-store\v*"),
        vec![
            r"C:\.pnpm-store\v*".to_owned(),
            r"D:\.pnpm-store\v*".to_owned(),
            r"E:\.pnpm-store\v*".to_owned()
        ]
    );
    // Not a prefix: the text stays as it is (and fails to resolve, as a literal brace).
    assert_eq!(
        r.expand_drives(r"C:\x\{Drive}\y"),
        vec![r"C:\x\{Drive}\y".to_owned()]
    );
    // The old marker is gone: it is a literal now and never resolves.
    assert!(r.resolve(r"{DriveD}\.pnpm-store\v*").is_err());
    assert_eq!(Marker::from_name("DriveD"), None);
}

#[test]
fn drive_prefix_with_nothing_after_it_never_yields_a_drive_root() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine().drives(&['C', 'D']);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    // `{Drive}` alone, `{Drive}\` and `{Drive}\*` would widen the root to a whole drive.
    for pattern in [r"{Drive}", r"{Drive}\", r"{Drive}\*"] {
        for expanded in r.expand_drives(pattern) {
            assert!(
                r.resolve(&expanded).is_err(),
                "{pattern} -> {expanded} resolved to a drive root"
            );
        }
    }
}

#[test]
fn drive_expansion_keeps_protected_paths_protected() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = machine().drives(&['C', 'D']);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    // A rule on `{Drive}\Windows` expands to C:\Windows, which is protected: it never resolves.
    let windows = r.expand_drives(r"{Drive}\Windows\Temp");
    assert!(windows.iter().any(|p| p == r"C:\Windows\Temp"));
    assert!(r.resolve(r"C:\Windows\Temp").is_err());
    // Without fixed drives the prefix stays literal and the pattern is off.
    let no_drives = FakeProbe::with_dirs(&[r"C:\Users\usuario"]);
    let r = Resolver::new(&env, &set, &no_drives, &MarkerSettings::new());
    assert!(
        r.resolve(&r.expand_drives(r"{Drive}\.pnpm-store\v*")[0])
            .is_err()
    );
}

// ---- marker installed or not: steam ----

#[test]
fn steam_not_installed_is_not_reported_as_missing() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario"]);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(!installed(&r, Marker::SteamLibrary));
}

#[test]
fn steam_installed_without_a_library_is_reported() {
    let env = env_with(&[]);
    let set = protected(&env);
    // steam.exe is there but there is no libraryfolders.vdf: the library cannot be resolved.
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"C:\Program Files (x86)\Steam"])
        .exe(r"C:\Program Files (x86)\Steam\steam.exe");
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(installed(&r, Marker::SteamLibrary));
    assert_eq!(
        r.resolve(r"{SteamLibrary}\steamapps\downloading")
            .unwrap_err(),
        DisabledReason::UnresolvedMarker(Marker::SteamLibrary)
    );
    // The registry key alone also says it is installed.
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario"]).registry(r"e:\games\steam");
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(installed(&r, Marker::SteamLibrary));
}

#[test]
fn steam_resolved_from_the_registry_folder() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"E:\Steam", r"F:\Lib"])
        .registry(r"E:\Steam")
        .file(
            r"E:\Steam\steamapps\libraryfolders.vdf",
            "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"E:\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"F:\\\\Lib\"\n\t}\n}\n",
        );
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(installed(&r, Marker::SteamLibrary));
    assert_eq!(
        r.resolve(r"{SteamLibrary}\steamapps\downloading")
            .unwrap()
            .root()
            .as_str(),
        r"F:\LIB\STEAMAPPS\DOWNLOADING"
    );
}

#[test]
fn a_configured_marker_counts_as_installed() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"F:\Lib"]);
    let mut settings = MarkerSettings::new();
    settings.set(Marker::SteamLibrary, r"F:\Lib");
    let r = Resolver::new(&env, &set, &probe, &settings);
    assert!(installed(&r, Marker::SteamLibrary));
}

// ---- marker installed or not: projects ----

#[test]
fn no_dev_tools_means_projects_is_not_reported() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"C:\Users\usuario\Documents"]);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(!installed(&r, Marker::Projects));
}

#[test]
fn dev_tools_without_a_projects_folder_are_reported() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[r"C:\Users\usuario", r"C:\Users\usuario\.cargo"]);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(installed(&r, Marker::Projects));
    assert_eq!(
        r.resolve(r"{Projects}\*\node_modules").unwrap_err(),
        DisabledReason::UnresolvedMarker(Marker::Projects)
    );
}

#[test]
fn projects_folder_is_found_by_its_contents() {
    let env = env_with(&[]);
    let set = protected(&env);
    // `D:\code` is not a usual name, but it holds a folder with `.git`.
    let probe = FakeProbe::with_dirs(&[
        r"C:\Users\usuario",
        r"D:\",
        r"D:\code",
        r"D:\code\app",
        r"D:\code\app\.git",
        r"D:\Music",
    ])
    .drives(&['C', 'D']);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(installed(&r, Marker::Projects));
    let info = r
        .markers()
        .into_iter()
        .find(|i| i.marker == Marker::Projects)
        .unwrap();
    assert!(
        info.value
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case(r"D:\code"))
    );
    assert!(info.status.is_ok());
    // The profile and a drive root are never picked as the projects folder.
    let probe = FakeProbe::with_dirs(&[
        r"C:\Users\usuario",
        r"C:\Users\usuario\app",
        r"C:\Users\usuario\app\.git",
    ])
    .drives(&['C']);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let info = r
        .markers()
        .into_iter()
        .find(|i| i.marker == Marker::Projects)
        .unwrap();
    assert_ne!(info.value.as_deref(), Some(r"C:\Users\usuario"));
    assert_ne!(info.value.as_deref(), Some(r"C:"));
}

#[test]
fn projects_detection_reads_a_bounded_number_of_folders() {
    // A drive with far more folders than the bound is not read to the end.
    let env = env_with(&[]);
    let set = protected(&env);
    let mut dirs: Vec<String> = vec![r"C:\Users\usuario".to_owned(), r"D:\".to_owned()];
    for i in 0..500 {
        dirs.push(format!(r"D:\folder{i:03}"));
    }
    let refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    let probe = FakeProbe::with_dirs(&refs).drives(&['C', 'D']);
    let r = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    assert!(!installed(&r, Marker::Projects));
}

/// Scheduled-run scope: the CLI reads the marker values the user saved in the app's settings
/// file (the `markers` map, the same names the app uses), unknown names are ignored, a missing
/// file or field configures nothing, and a malformed field is an error (the run must not clean).
#[test]
fn marker_settings_are_read_from_the_app_settings_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    assert!(
        MarkerSettings::read_from_settings(&file)
            .unwrap()
            .get(Marker::Projects)
            .is_none()
    );
    std::fs::write(
        &file,
        r#"{"version":5,"markers":{"Projects":"D:\\Elegida","DriveD":"D:\\","Nope":"x"},"exclusions":[]}"#,
    )
    .unwrap();
    let read = MarkerSettings::read_from_settings(&file).unwrap();
    assert_eq!(read.get(Marker::Projects), Some(r"D:\Elegida"));
    assert_eq!(read.get(Marker::SteamLibrary), None);

    std::fs::write(&file, r#"{"version":5}"#).unwrap();
    assert!(
        MarkerSettings::read_from_settings(&file)
            .unwrap()
            .get(Marker::Projects)
            .is_none()
    );
    std::fs::write(&file, r#"{"markers":["D:\\x"]}"#).unwrap();
    assert!(MarkerSettings::read_from_settings(&file).is_err());
    std::fs::write(&file, "{not json").unwrap();
    assert!(MarkerSettings::read_from_settings(&file).is_err());
}

/// The configured `{Projects}` wins over a detected one: with `Projects` and `Elegida` both on
/// disk, the configured `Elegida` is what the resolver expands.
#[test]
fn a_configured_projects_folder_wins_over_the_detected_one() {
    let env = env_with(&[]);
    let set = protected(&env);
    let probe = FakeProbe::with_dirs(&[
        r"C:\Users\usuario",
        r"C:\Users\usuario\Projects",
        r"C:\Users\usuario\Elegida",
    ]);
    let detected = Resolver::new(&env, &set, &probe, &MarkerSettings::new());
    let m = detected.resolve(r"{Projects}\*\.angular\cache").unwrap();
    assert_eq!(m.root().as_str(), r"C:\USERS\USUARIO\PROJECTS");

    let chosen = MarkerSettings::from_names([("Projects", r"C:\Users\usuario\Elegida")]);
    let configured = Resolver::new(&env, &set, &probe, &chosen);
    let m = configured.resolve(r"{Projects}\*\.angular\cache").unwrap();
    assert_eq!(m.root().as_str(), r"C:\USERS\USUARIO\ELEGIDA");
}
