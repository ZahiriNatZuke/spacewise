//! User settings file (REQ-062, REQ-049).
//!
//! The file is untrusted input: it is size-checked before it is parsed (256 KB), its marker
//! paths go through the same safety checks as rule patterns (`rules::resolve`, REQ-020) when they
//! are chosen, and a file that is not usable is rejected with a reason while the app keeps running
//! with the default values. A bad marker never rejects the file: only its rules stay disabled. A
//! file written by a newer format version is opened read-only and is never rewritten.
//!
//! Exposed over IPC by `ipc/app.rs` (`get_settings`, `set_settings`).

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use spacewise_cleaner::language::Language;
use spacewise_rules::detect::Probe;
use spacewise_rules::exclusions::normalize_patterns;
use spacewise_rules::pattern::Marker;
use spacewise_rules::protected::{EnvSource, ProtectedSet};
use spacewise_rules::resolve::{MarkerSettings, Resolver};

/// Largest settings file that is parsed (REQ-062).
pub const MAX_SETTINGS_BYTES: u64 = 256 * 1024;
/// Format version this build reads and writes.
pub const CURRENT_VERSION: u32 = 7;
/// First format version with `welcome_seen`: an older file belongs to someone who already used the app.
const WELCOME_VERSION: u64 = 7;
/// Longest accepted marker value, in characters.
const MAX_MARKER_CHARS: usize = 1024;
/// What a marker whose stored value cannot be used at all (not text, too long, control characters)
/// is read as: not a path, so its rules stay disabled. Dropping it would let detection choose a
/// folder in its place.
const UNUSABLE_MARKER: &str = "?";

/// The settings the app stores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub version: u32,
    /// Marker name (`Projects`, `SteamLibrary`) to the path the user configured.
    pub markers: BTreeMap<String, String>,
    /// Check for updates at start and offer them (REQ-052). Added in format version 2: a version 1
    /// file has no such field and is read as `true`. Off means no network request (REQ-048).
    pub updates_enabled: bool,
    /// Interface language, shared with the CLI (its toasts read this same file). Added in format
    /// version 3: an older file has none and is read with the language of the system.
    pub language: Language,
    /// Colour scheme: follow Windows (the default) or force light or dark. Added in format
    /// version 4: an older file has none and is read as `system` (REQ-017).
    pub theme: Theme,
    /// User exclusions (REQ-097): patterns that are never a candidate of any rule. Added in format
    /// version 5: an older file has none. Stored normalized (`rules::exclusions`).
    pub exclusions: Vec<String>,
    /// Accent for links and selection: the app's own or the one of Windows. Added in format
    /// version 6 (REQ-009).
    pub accent: Accent,
    /// Whether a fatal error may be sent to the reports service. Added in format version 6
    /// (REQ-013).
    pub crash_reports: CrashReports,
    /// Material of the window frame the user asked for. Added in format version 6 (REQ-017).
    pub material: Material,
    /// The welcome was shown and closed: it never comes back. Added in format version 7; an older
    /// file is read as `true`, because whoever has one already used the app.
    pub welcome_seen: bool,
}

/// Accent the user chose (REQ-009).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    /// The accent of the app.
    #[default]
    Spacewise,
    /// The accent colour of Windows.
    Windows,
}

/// Permission to send a crash report (REQ-013). Nothing is sent unless it is `Always`, or the
/// person said `once` for the reports shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CrashReports {
    /// Ask at the first error.
    #[default]
    Ask,
    Always,
    Never,
}

/// Window material the user asked for (REQ-017).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Material {
    #[default]
    Solid,
    Mica,
    Acrylic,
}

/// Colour scheme the user chose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follows the Windows light/dark setting.
    #[default]
    System,
    Light,
    Dark,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            markers: BTreeMap::new(),
            updates_enabled: true,
            language: Language::system(),
            theme: Theme::System,
            exclusions: Vec::new(),
            accent: Accent::Spacewise,
            crash_reports: CrashReports::Ask,
            material: Material::Solid,
            welcome_seen: false,
        }
    }
}

/// Why settings were not loaded or not saved.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("the settings file is {size} bytes and the limit is {max}")]
    TooLarge { size: u64, max: u64 },
    #[error("the settings file could not be read: {0}")]
    Io(String),
    #[error("the settings file is not valid JSON: {0}")]
    Malformed(String),
    #[error("unknown or malformed setting: {0}")]
    Invalid(String),
    #[error("el marcador «{0}» no existe")]
    UnknownMarker(String),
    #[error("el valor del marcador «{0}» es demasiado largo")]
    MarkerTooLong(String),
    #[error("el marcador «{marker}» no es válido: {reason}")]
    MarkerRejected { marker: String, reason: String },
    #[error("los ajustes vienen de una versión más nueva y están en solo lectura")]
    ReadOnly,
    #[error("las exclusiones no son válidas: {0}")]
    Exclusions(String),
}

/// What the environment looks like when marker values are checked. Injected so tests never read
/// the real machine.
pub struct ValidationContext {
    env: Box<dyn EnvSource>,
    protected: ProtectedSet,
    probe: Box<dyn Probe>,
}

impl ValidationContext {
    #[must_use]
    pub fn new(env: Box<dyn EnvSource>, protected: ProtectedSet, probe: Box<dyn Probe>) -> Self {
        Self {
            env,
            protected,
            probe,
        }
    }

    /// The running system: process environment, real protected paths and real file system.
    #[cfg(windows)]
    #[must_use]
    pub fn system() -> Self {
        use spacewise_rules::detect::RealProbe;
        use spacewise_rules::protected::ProcessEnv;
        Self::new(
            Box::new(ProcessEnv),
            crate::logging::system_protected_set(),
            Box::new(RealProbe),
        )
    }
}

/// Result of [`load`]: always usable settings, plus why the file was not honoured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome {
    pub settings: Settings,
    /// Reason the file was rejected (the defaults are in use); `None` when it loaded or is absent.
    pub rejected: Option<String>,
    /// The file has a newer format version: it is not rewritten.
    pub read_only: bool,
}

impl LoadOutcome {
    fn defaults(rejected: Option<String>, read_only: bool) -> Self {
        Self {
            settings: Settings::default(),
            rejected,
            read_only,
        }
    }
}

/// The settings with their exclusions normalized (REQ-097): what is saved and kept in memory.
///
/// # Errors
/// [`SettingsError::Exclusions`] when the list is not valid.
pub fn normalized(settings: &Settings) -> Result<Settings, SettingsError> {
    let exclusions = normalize_patterns(&settings.exclusions)
        .map_err(|e| SettingsError::Exclusions(e.to_string()))?;
    Ok(Settings {
        exclusions,
        ..settings.clone()
    })
}

/// Checks every configured marker with the rules resolver (REQ-020) and the exclusions
/// (REQ-097).
///
/// # Errors
/// The first marker that is unknown, too long or unsafe, or a bad exclusion.
pub fn validate(settings: &Settings, ctx: &ValidationContext) -> Result<(), SettingsError> {
    validate_changed(settings, &BTreeMap::new(), ctx)
}

/// [`validate`], except that a marker with the same value in `stored` is not checked again: its
/// disk may be unplugged, or its folder protected since, and that must not block any other change.
/// The rule resolver checks it every time it is used.
fn validate_changed(
    settings: &Settings,
    stored: &BTreeMap<String, String>,
    ctx: &ValidationContext,
) -> Result<(), SettingsError> {
    normalized(settings)?;
    let mut configured = MarkerSettings::new();
    let mut used = Vec::new();
    for (name, value) in &settings.markers {
        let marker =
            Marker::from_name(name).ok_or_else(|| SettingsError::UnknownMarker(name.clone()))?;
        if value.chars().count() > MAX_MARKER_CHARS {
            return Err(SettingsError::MarkerTooLong(name.clone()));
        }
        if value.trim().is_empty() || stored.get(name) == Some(value) {
            continue;
        }
        configured.set(marker, value);
        used.push(marker);
    }
    let resolver = Resolver::new(
        ctx.env.as_ref(),
        &ctx.protected,
        ctx.probe.as_ref(),
        &configured,
    );
    for info in resolver.markers() {
        if used.contains(&info.marker)
            && let Err(reason) = info.status
        {
            return Err(SettingsError::MarkerRejected {
                marker: info.marker.name().to_owned(),
                reason: reason.to_string(),
            });
        }
    }
    Ok(())
}

/// Loads the settings file. Never fails: a missing file gives the defaults silently, and a file
/// that is too big, malformed or with an invalid field gives the defaults with the reason. No
/// problem of a marker does: the rest of the file is honoured (audit 0.8.1, REQ-023).
#[must_use]
pub fn load(path: &Path) -> LoadOutcome {
    match try_load(path) {
        Ok(Some(outcome)) => outcome,
        Ok(None) => LoadOutcome::defaults(None, false),
        Err(error) => LoadOutcome::defaults(Some(error.to_string()), false),
    }
}

/// Makes the markers of a file readable whatever they hold: a name this build does not know is
/// dropped (`{DriveD}` no longer exists since version 4), and a value that cannot be a folder
/// becomes [`UNUSABLE_MARKER`].
fn sanitize_markers(value: &mut serde_json::Value) {
    let Some(markers) = value
        .get_mut("markers")
        .and_then(serde_json::Value::as_object_mut)
    else {
        return;
    };
    markers.retain(|name, _| Marker::from_name(name).is_some());
    for folder in markers.values_mut() {
        let usable = folder.as_str().is_some_and(|text| {
            text.chars().count() <= MAX_MARKER_CHARS && !text.chars().any(char::is_control)
        });
        if !usable {
            *folder = serde_json::Value::from(UNUSABLE_MARKER);
        }
    }
}

fn try_load(path: &Path) -> Result<Option<LoadOutcome>, SettingsError> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SettingsError::Io(e.to_string())),
    };
    let size = file
        .metadata()
        .map_err(|e| SettingsError::Io(e.to_string()))?
        .len();
    if size > MAX_SETTINGS_BYTES {
        return Err(SettingsError::TooLarge {
            size,
            max: MAX_SETTINGS_BYTES,
        });
    }
    // The size can change after the check: never read more than the limit plus one byte.
    let mut bytes = Vec::new();
    file.take(MAX_SETTINGS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| SettingsError::Io(e.to_string()))?;
    if bytes.len() as u64 > MAX_SETTINGS_BYTES {
        return Err(SettingsError::TooLarge {
            size: bytes.len() as u64,
            max: MAX_SETTINGS_BYTES,
        });
    }
    let mut value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| SettingsError::Malformed(e.to_string()))?;
    sanitize_markers(&mut value);
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(u64::from(CURRENT_VERSION));
    if version > u64::from(CURRENT_VERSION) {
        return Ok(Some(LoadOutcome::defaults(
            Some(SettingsError::ReadOnly.to_string()),
            true,
        )));
    }
    let mut settings: Settings =
        serde_json::from_value(value).map_err(|e| SettingsError::Invalid(e.to_string()))?;
    // Migration by `version`: an older file is read with the defaults of the fields it lacks and
    // goes on as the current version (it is rewritten on the next save).
    settings.version = CURRENT_VERSION;
    // A language added after 0.6 lives in a sibling file (see `Language::on_disk`).
    settings.language = Language::resolve(path, settings.language);
    if version < WELCOME_VERSION {
        settings.welcome_seen = true;
    }
    let settings = normalized(&settings)?;
    Ok(Some(LoadOutcome {
        settings,
        rejected: None,
        read_only: false,
    }))
}

/// Validates and writes the settings atomically (temporary file, then rename). A marker is checked
/// when it is not the one the file already holds.
///
/// # Errors
/// [`SettingsError::ReadOnly`] when the file came from a newer version, a validation error, or
/// an I/O error.
pub fn save(
    path: &Path,
    settings: &Settings,
    ctx: &ValidationContext,
    read_only: bool,
) -> Result<(), SettingsError> {
    if read_only {
        return Err(SettingsError::ReadOnly);
    }
    let on_disk = try_load(path);
    let stored = match &on_disk {
        Ok(Some(outcome)) => outcome.settings.markers.clone(),
        _ => BTreeMap::new(),
    };
    validate_changed(settings, &stored, ctx)?;
    let mut to_write = normalized(settings)?;
    to_write.version = CURRENT_VERSION;
    // Version 0.6 rejects a language it does not know, and with it the whole file: what goes to
    // `settings.json` is one it reads, and the real one goes to a sibling file.
    to_write.language = settings.language.on_disk();
    let text =
        serde_json::to_vec_pretty(&to_write).map_err(|e| SettingsError::Invalid(e.to_string()))?;
    if text.len() as u64 > MAX_SETTINGS_BYTES {
        return Err(SettingsError::TooLarge {
            size: text.len() as u64,
            max: MAX_SETTINGS_BYTES,
        });
    }
    let tmp = path.with_extension("json.tmp");
    write_synced(&tmp, &text).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        SettingsError::Io(e.to_string())
    })?;
    // Only what was read and refused is kept aside. A file that could not be read at all (in use, no
    // access, something else in its place) is left where it is: the save fails on its own.
    if matches!(&on_disk, Err(error) if !matches!(error, SettingsError::Io(_))) {
        keep_rejected_copy(path);
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        SettingsError::Io(e.to_string())
    })?;
    Language::save_sibling(path, settings.language).map_err(|e| SettingsError::Io(e.to_string()))
}

/// Writes `bytes` and flushes them to the disk before returning: after the rename that follows, a
/// power cut leaves either the old file or the whole new one, never an empty one.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Extension of the copy kept of a settings file that could not be read.
pub const REJECTED_COPY_EXTENSION: &str = "json.bak";

/// A settings file the app could not read (malformed, invalid or too big) is about to be replaced:
/// it is moved aside first, so whoever edited it by hand can recover it. One copy only: a newer
/// rejected file replaces the older copy. Best effort: a failure never blocks the save.
fn keep_rejected_copy(path: &Path) {
    let _ = fs::rename(path, path.with_extension(REJECTED_COPY_EXTENSION));
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacewise_rules::protected::{FixedSyncRoots, MapEnv};

    /// File system with a fixed list of existing directories.
    struct FakeProbe(Vec<&'static str>);

    impl Probe for FakeProbe {
        fn dir_exists(&self, path: &str) -> bool {
            self.0.iter().any(|d| d.eq_ignore_ascii_case(path))
        }
        fn read_text(&self, _path: &str, _max: usize) -> Option<String> {
            None
        }
    }

    fn ctx() -> ValidationContext {
        let env = MapEnv::new(&[
            ("USERPROFILE", "C:\\Users\\usuario"),
            ("WINDIR", "C:\\Windows"),
            ("SystemRoot", "C:\\Windows"),
            ("ProgramFiles", "C:\\Program Files"),
            ("LOCALAPPDATA", "C:\\Users\\usuario\\AppData\\Local"),
        ]);
        let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
        ValidationContext::new(
            Box::new(env),
            protected,
            Box::new(FakeProbe(vec!["D:\\Projects", "D:\\"])),
        )
    }

    fn write(dir: &Path, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.join("settings.json");
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn missing_file_gives_defaults_without_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let out = load(&dir.path().join("settings.json"));
        assert_eq!(out.settings, Settings::default());
        assert_eq!(out.rejected, None);
        assert!(!out.read_only);
    }

    #[test]
    fn valid_file_loads_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut s = Settings::default();
        s.markers.insert("Projects".into(), "D:\\Projects".into());
        save(&path, &s, &ctx(), false).unwrap();
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert_eq!(out.settings, s);
    }

    // REQ-062: a 10 MB settings file is rejected before parsing; the app uses the defaults.
    #[test]
    fn ten_megabyte_file_is_rejected_with_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), &vec![b' '; 10 * 1024 * 1024]);
        let out = load(&path);
        assert_eq!(out.settings, Settings::default());
        assert!(out.rejected.is_some_and(|r| r.contains("limit")));
    }

    // REQ-062: malformed JSON.
    #[test]
    fn malformed_json_is_rejected_with_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), b"{ \"version\": 1, ");
        let out = load(&path);
        assert_eq!(out.settings, Settings::default());
        assert!(out.rejected.is_some_and(|r| r.contains("JSON")));
    }

    // An unknown field still rejects the file.
    #[test]
    fn an_unknown_field_is_rejected_with_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), br#"{"version":1,"extra":true}"#);
        let out = load(&path);
        assert_eq!(out.settings, Settings::default());
        assert!(out.rejected.is_some());
    }

    // Audit 0.8.1, REQ-023: no problem of a marker (drive root, missing folder, user profile, inside
    // a protected zone, unknown name, unusable value) costs the user the rest of the file. The
    // marker keeps its rules disabled, and never falls back to a detected folder.
    #[test]
    fn a_bad_marker_never_discards_the_rest_of_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let long = "D".repeat(MAX_MARKER_CHARS + 1);
        let long = format!(r#""{long}""#);
        for (value, kept) in [
            (r#""C:\\""#, r"C:\"),
            (r#""D:\\NoExiste""#, r"D:\NoExiste"),
            (r#""C:\\Users\\usuario""#, r"C:\Users\usuario"),
            (
                r#""C:\\Users\\usuario\\Documents\\Projects""#,
                r"C:\Users\usuario\Documents\Projects",
            ),
            (r#""D:\\Pro\njects""#, UNUSABLE_MARKER),
            (long.as_str(), UNUSABLE_MARKER),
            ("5", UNUSABLE_MARKER),
        ] {
            let body = format!(
                r#"{{"version":7,"markers":{{"Projects":{value},"Nope":"D:\\Projects"}},"updates_enabled":false,"crash_reports":"never","exclusions":["D:\\keep"]}}"#
            );
            let path = write(dir.path(), body.as_bytes());
            let out = load(&path);
            assert_eq!(out.rejected, None, "{value}");
            assert!(!out.settings.updates_enabled, "{value}");
            assert_eq!(out.settings.crash_reports, CrashReports::Never, "{value}");
            assert_eq!(out.settings.exclusions, [r"D:\keep"], "{value}");
            assert_eq!(
                out.settings.markers,
                BTreeMap::from([("Projects".to_owned(), kept.to_owned())]),
                "{value}"
            );
            assert!(
                matches!(
                    validate(&out.settings, &ctx()),
                    Err(SettingsError::MarkerRejected { .. })
                ),
                "the rules of the marker must stay disabled: {value}"
            );

            // The rest can still be changed and saved with that marker in place...
            let changed = Settings {
                theme: Theme::Dark,
                ..out.settings.clone()
            };
            save(&path, &changed, &ctx(), false).unwrap();
            assert_eq!(load(&path).settings, changed, "{value}");
            // ...while a new folder for it is still checked.
            let mut other = changed.clone();
            other.markers.insert("Projects".into(), r"D:\Other".into());
            assert!(save(&path, &other, &ctx(), false).is_err(), "{value}");
        }
    }

    // Audit 0.8.1, REQ-023 with REQ-009: a marker inside a Documents folder moved to another disk
    // keeps the exclusions and the updates switch, and disables only the rules of that marker.
    #[test]
    fn a_marker_inside_a_moved_documents_folder_only_disables_its_own_rules() {
        use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase};
        use spacewise_rules::protected::FixedPersonalFolders;
        use spacewise_rules::resolve::{DisabledReason, RootProblem};

        const MOVED: &str = r"D:\Datos\Mis documentos";
        const INSIDE: &str = r"D:\Datos\Mis documentos\Projects";
        let env = MapEnv::new(&[
            ("USERPROFILE", r"C:\Users\usuario"),
            ("SystemRoot", r"C:\Windows"),
            ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
        ]);
        let protected = ProtectedSet::build_with_folders(
            &env,
            &FixedSyncRoots::default(),
            &FixedPersonalFolders(vec![MOVED.to_owned()]),
            Box::new(UnicodeUpCase),
            Box::new(NoShortNames),
        );
        let moved =
            ValidationContext::new(Box::new(env), protected, Box::new(FakeProbe(vec![INSIDE])));

        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            br#"{"version":7,"markers":{"Projects":"D:\\Datos\\Mis documentos\\Projects"},"updates_enabled":false,"exclusions":["D:\\keep"]}"#,
        );
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert!(!out.settings.updates_enabled);
        assert_eq!(out.settings.exclusions, [r"D:\keep"]);
        assert!(matches!(
            validate(&out.settings, &moved),
            Err(SettingsError::MarkerRejected { .. })
        ));

        let resolver = |markers: &MarkerSettings| {
            Resolver::new(
                moved.env.as_ref(),
                &moved.protected,
                moved.probe.as_ref(),
                markers,
            )
        };
        let configured = MarkerSettings::from_names(
            out.settings
                .markers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        );
        let (with, without) = (resolver(&configured), resolver(&MarkerSettings::new()));
        let rules = spacewise_rules::load::load_embedded().unwrap();
        let mut disabled = 0;
        for pattern in rules.active().flat_map(|rule| &rule.path_patterns) {
            let result = with.resolve(pattern).map(drop);
            if pattern.starts_with("{Projects}") {
                assert_eq!(
                    result,
                    Err(DisabledReason::UnsafeMarker {
                        marker: Marker::Projects,
                        problem: RootProblem::InsideProtected,
                    }),
                    "{pattern}"
                );
                disabled += 1;
            } else {
                assert_eq!(result, without.resolve(pattern).map(drop), "{pattern}");
            }
        }
        assert!(disabled > 0, "the seed has rules built on the marker");

        // The rest can still be changed and saved with that marker in place.
        let changed = Settings {
            theme: Theme::Dark,
            ..out.settings.clone()
        };
        save(&path, &changed, &moved, false).unwrap();
        assert_eq!(load(&path).settings, changed);
    }

    // REQ-079: a newer format version opens read-only and is not rewritten.
    #[test]
    fn newer_version_is_read_only_and_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let body = br#"{"version":99,"cosa":"nueva"}"#;
        let path = write(dir.path(), body);
        let out = load(&path);
        assert!(out.read_only);
        assert_eq!(
            save(&path, &out.settings, &ctx(), out.read_only),
            Err(SettingsError::ReadOnly)
        );
        assert_eq!(fs::read(&path).unwrap(), body);
    }

    // REQ-052: updates are on by default.
    #[test]
    fn updates_are_enabled_by_default() {
        assert!(Settings::default().updates_enabled);
    }

    // Migration 1 -> 2: a file without `updates_enabled` loads with it on and as version 2; a file
    // that switched it off keeps it off (REQ-048).
    #[test]
    fn version_one_file_migrates_with_updates_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), br#"{"version":1,"markers":{}}"#);
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert!(!out.read_only);
        assert!(out.settings.updates_enabled);
        assert_eq!(out.settings.version, CURRENT_VERSION);

        let path = write(
            dir.path(),
            br#"{"version":2,"markers":{},"updates_enabled":false}"#,
        );
        assert!(!load(&path).settings.updates_enabled);
    }

    // Migration 2 -> 3: a file without `language` loads with the language of the system; one that
    // has it keeps it and the CLI reads the same value from the file.
    #[test]
    fn version_two_file_gets_the_system_language_and_a_saved_one_survives() {
        use spacewise_cleaner::language::Language;
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            br#"{"version":2,"markers":{},"updates_enabled":true}"#,
        );
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert_eq!(out.settings.language, Language::system());
        assert_eq!(out.settings.version, CURRENT_VERSION);

        let other = if Language::system() == Language::Es {
            Language::En
        } else {
            Language::Es
        };
        let s = Settings {
            language: other,
            ..Settings::default()
        };
        save(&path, &s, &ctx(), false).unwrap();
        assert_eq!(load(&path).settings.language, other);
        assert_eq!(Language::read_from_settings(&path), Some(other));
    }

    #[test]
    fn a_new_language_is_saved_as_english_with_the_real_one_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings {
            language: Language::Fr,
            exclusions: vec![r"%LOCALAPPDATA%\Keep\**".to_owned()],
            ..Settings::default()
        };
        save(&path, &settings, &ctx(), false).unwrap();
        // What version 0.6 reads: English, and the exclusion still there.
        let on_disk: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(on_disk["language"], "en");
        assert_eq!(on_disk["exclusions"].as_array().map(Vec::len), Some(1));
        assert!(dir.path().join("language.json").exists());
        let loaded = load(&path);
        assert_eq!(loaded.settings.language, Language::Fr);
        assert_eq!(loaded.settings.exclusions.len(), 1);
        let es = Settings {
            language: Language::Es,
            ..settings
        };
        save(&path, &es, &ctx(), false).unwrap();
        assert!(!dir.path().join("language.json").exists());
        assert_eq!(load(&path).settings.language, Language::Es);
    }

    #[test]
    fn an_unknown_language_is_rejected_with_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), br#"{"version":3,"language":"xx"}"#);
        let out = load(&path);
        assert!(out.rejected.is_some());
        assert_eq!(out.settings, Settings::default());
    }

    #[test]
    fn updates_switch_survives_a_save_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let s = Settings {
            updates_enabled: false,
            ..Settings::default()
        };
        save(&path, &s, &ctx(), false).unwrap();
        assert!(!load(&path).settings.updates_enabled);
    }

    #[test]
    fn save_rejects_an_invalid_marker_and_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut s = Settings::default();
        s.markers.insert("Projects".into(), "C:\\".into());
        assert!(matches!(
            save(&path, &s, &ctx(), false),
            Err(SettingsError::MarkerRejected { .. })
        ));
        assert!(!path.exists());
    }

    // `{DriveD}` was removed (version 4): saving it is an unknown marker.
    #[test]
    fn save_rejects_the_removed_drive_d_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut s = Settings::default();
        s.markers.insert("DriveD".into(), "D:\\".into());
        assert!(matches!(
            save(&path, &s, &ctx(), false),
            Err(SettingsError::UnknownMarker(_))
        ));
        assert!(!path.exists());
    }

    // Migration 3 -> 4: a file saved with `DriveD` loads (the value is ignored and dropped), the
    // other markers survive, and the theme is `system`.
    #[test]
    fn version_three_file_drops_drive_d_and_gets_the_system_theme() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            br#"{"version":3,"markers":{"DriveD":"D:\\","Projects":"D:\\Projects"},"updates_enabled":true,"language":"es"}"#,
        );
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert!(!out.settings.markers.contains_key("DriveD"));
        assert_eq!(
            out.settings.markers.get("Projects").map(String::as_str),
            Some("D:\\Projects")
        );
        assert_eq!(out.settings.theme, Theme::System);
        assert_eq!(out.settings.version, CURRENT_VERSION);
    }

    #[test]
    fn a_chosen_theme_survives_a_save_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for theme in [Theme::Light, Theme::Dark, Theme::System] {
            let s = Settings {
                theme,
                ..Settings::default()
            };
            save(&path, &s, &ctx(), false).unwrap();
            assert_eq!(load(&path).settings.theme, theme);
        }
    }

    // Migration 4 -> 5: a file without `exclusions` loads with none.
    #[test]
    fn version_four_file_gets_no_exclusions() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), br#"{"version":4,"markers":{},"theme":"dark"}"#);
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert!(out.settings.exclusions.is_empty());
        assert_eq!(out.settings.version, CURRENT_VERSION);
    }

    // REQ-015: a 0.4.2 file (format 5) is kept whole and gets the new fields at their defaults.
    #[test]
    fn version_five_file_is_kept_and_gets_the_new_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            br#"{"version":5,"markers":{},"updates_enabled":false,"language":"en","theme":"dark","exclusions":["%LOCALAPPDATA%\\Keep\\**"]}"#,
        );
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert!(!out.read_only);
        let s = out.settings;
        assert_eq!(s.version, CURRENT_VERSION);
        assert!(!s.updates_enabled);
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.exclusions.len(), 1);
        assert_eq!(s.accent, Accent::Spacewise);
        assert_eq!(s.crash_reports, CrashReports::Ask);
        assert_eq!(s.material, Material::Solid);
    }

    // The welcome is for a first install only: any file written by an earlier format already
    // belongs to someone who used the app.
    #[test]
    fn an_older_file_has_seen_the_welcome_and_a_new_install_has_not() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!load(&dir.path().join("none.json")).settings.welcome_seen);
        let old = write(dir.path(), br#"{"version":6,"markers":{},"language":"en"}"#);
        assert!(load(&old).settings.welcome_seen);
        let fresh = Settings::default();
        assert!(!fresh.welcome_seen);
        save(&old, &fresh, &ctx(), false).unwrap();
        assert!(
            !load(&old).settings.welcome_seen,
            "format 7 keeps what was saved"
        );
        let seen = Settings {
            welcome_seen: true,
            ..Settings::default()
        };
        save(&old, &seen, &ctx(), false).unwrap();
        assert!(load(&old).settings.welcome_seen);
    }

    // A file the app could not read is moved aside before the next save replaces it.
    #[test]
    fn a_rejected_file_is_kept_as_a_copy_when_it_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), b"{ not json, edited by hand");
        let copy = path.with_extension(REJECTED_COPY_EXTENSION);
        assert!(load(&path).rejected.is_some());
        save(&path, &Settings::default(), &ctx(), false).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), b"{ not json, edited by hand");
        assert_eq!(load(&path).rejected, None);

        // A good file is replaced without a copy, and the old copy stays as it was.
        save(&path, &Settings::default(), &ctx(), false).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), b"{ not json, edited by hand");

        // A newer rejected file replaces the copy: copies never pile up.
        fs::write(&path, b"second bad file").unwrap();
        save(&path, &Settings::default(), &ctx(), false).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), b"second bad file");
        let left: Vec<_> = fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert_eq!(left.len(), 2, "only the settings and one copy: {left:?}");
    }

    // No temporary file is left behind, and what is written is the whole document.
    #[test]
    fn a_save_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        save(&path, &Settings::default(), &ctx(), false).unwrap();
        assert!(!path.with_extension("json.tmp").exists());
        assert_eq!(load(&path).settings, Settings::default());
    }

    // The new choices survive a save and reload, and bad values are rejected.
    #[test]
    fn the_new_choices_roundtrip_and_unknown_values_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let s = Settings {
            accent: Accent::Windows,
            crash_reports: CrashReports::Never,
            material: Material::Acrylic,
            ..Settings::default()
        };
        save(&path, &s, &ctx(), false).unwrap();
        assert_eq!(load(&path).settings, s);
        for body in [
            r#"{"version":6,"material":"glass"}"#,
            r#"{"version":6,"crash_reports":"sometimes"}"#,
            r#"{"version":6,"accent":"red"}"#,
        ] {
            let bad = write(dir.path(), body.as_bytes());
            assert!(load(&bad).rejected.is_some(), "{body}");
        }
    }

    // REQ-097: exclusions are validated and saved normalized; a bad one is not saved.
    #[test]
    fn exclusions_are_saved_normalized_and_bad_ones_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let s = Settings {
            exclusions: vec![
                "d:/keep/".to_owned(),
                r"D:\KEEP".to_owned(),
                r"%localappdata%\x".to_owned(),
            ],
            ..Settings::default()
        };
        save(&path, &s, &ctx(), false).unwrap();
        let out = load(&path);
        assert_eq!(out.rejected, None);
        assert_eq!(
            out.settings.exclusions,
            vec![r"D:\keep".to_owned(), r"%LOCALAPPDATA%\x".to_owned()]
        );
        let too_many: Vec<String> = (0..101).map(|i| format!(r"D:\k{i}")).collect();
        for bad in [
            vec!["relative".to_owned()],
            vec![String::new()],
            vec![r"%PATH%\x".to_owned()],
            too_many,
        ] {
            let s = Settings {
                exclusions: bad,
                ..Settings::default()
            };
            assert!(matches!(
                save(&path, &s, &ctx(), false),
                Err(SettingsError::Exclusions(_))
            ));
        }
        // A file edited by hand with a bad exclusion is rejected as a whole (defaults in use).
        let path = write(dir.path(), br#"{"version":5,"exclusions":["nope"]}"#);
        let out = load(&path);
        assert!(out.rejected.is_some());
        assert_eq!(out.settings, Settings::default());
    }

    #[test]
    fn an_unknown_theme_is_rejected_with_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), br#"{"version":4,"theme":"sepia"}"#);
        let out = load(&path);
        assert!(out.rejected.is_some());
        assert_eq!(out.settings, Settings::default());
    }
}
