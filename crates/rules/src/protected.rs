//! Protected paths, compiled into the binary (REQ-030, REQ-033, REQ-018).
//!
//! The list is a `const` table of templates written with environment variables and known folder
//! names, never literal user paths. It has no setting and no file that can widen or narrow it at
//! run time. Only machine facts are added when the set is built: cloud folders resolved from the
//! environment and the sync roots registered in `SyncRootManager` (read-only; the registry reader
//! implements [`SyncRootSource`] in the Windows layer).
//!
//! Every comparison is on normalized paths ([`crate::normalize`]) and fails closed: a path that
//! cannot be normalized (for example an alternate data stream) counts as protected.

use crate::normalize::{
    NoShortNames, NormalizedPath, ShortNames, UnicodeUpCase, UpCase, normalize,
};

/// Source of environment variables. Tests use [`MapEnv`]; production reads the process
/// environment.
pub trait EnvSource {
    fn var(&self, name: &str) -> Option<String>;
}

/// In-memory environment (case-insensitive names, like Windows).
#[derive(Debug, Clone, Default)]
pub struct MapEnv(Vec<(String, String)>);

impl MapEnv {
    #[must_use]
    pub fn new(pairs: &[(&str, &str)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        )
    }
}

impl EnvSource for MapEnv {
    fn var(&self, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }
}

/// The real process environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

impl EnvSource for ProcessEnv {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// Sync roots registered under `HKLM\...\SyncRootManager` (read-only), as absolute paths.
pub trait SyncRootSource {
    fn sync_roots(&self) -> Vec<String>;
}

/// A fixed list of sync roots (tests, or values already read from the registry).
#[derive(Debug, Clone, Default)]
pub struct FixedSyncRoots(pub Vec<String>);

impl SyncRootSource for FixedSyncRoots {
    fn sync_roots(&self) -> Vec<String> {
        self.0.clone()
    }
}

/// One entry of the compiled list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The folder or file and everything below it. Template with `%VAR%` tokens.
    Tree(&'static str),
    /// Any path that has this exact component, on any drive (for example `.git`).
    AnyComponent(&'static str),
    /// Any path with a component that starts with this prefix (for example `.env*`).
    AnyComponentPrefix(&'static str),
    /// Any path with these two components one right after the other (for example
    /// `steamapps\common`).
    AnyPair(&'static str, &'static str),
    /// A direct child of a drive root with this name, on any drive (for example `D:\Pictures`).
    DriveRootChild(&'static str),
}

/// The compiled list: union of research-state-of-art 4.1 and the private disk inventory 6.
/// Order is irrelevant. Do not add a way to change it at run time.
pub const PROTECTED_RULES: &[Rule] = &[
    // Windows and installed software.
    Rule::Tree("%SystemRoot%"),
    Rule::Tree("%SystemDrive%\\Windows"),
    Rule::Tree("%ProgramFiles%"),
    Rule::Tree("%ProgramFiles(x86)%"),
    Rule::Tree("%ProgramW6432%"),
    Rule::Tree("%ProgramData%\\Package Cache"),
    Rule::Tree("%ProgramData%\\Microsoft\\Windows\\Start Menu"),
    Rule::Tree("%ProgramData%\\Microsoft\\Crypto"),
    Rule::Tree("%ProgramFiles%\\WindowsApps"),
    Rule::Tree("%SystemDrive%\\Recovery"),
    Rule::Tree("%SystemDrive%\\Boot"),
    Rule::Tree("%SystemDrive%\\System Volume Information"),
    Rule::Tree("%SystemDrive%\\$Recycle.Bin"),
    Rule::Tree("%SystemDrive%\\pagefile.sys"),
    Rule::Tree("%SystemDrive%\\hiberfil.sys"),
    Rule::Tree("%SystemDrive%\\swapfile.sys"),
    Rule::AnyComponent("$RECYCLE.BIN"),
    Rule::AnyComponent("SYSTEM VOLUME INFORMATION"),
    // User profile: personal folders and credentials (show-only, REQ-018).
    Rule::Tree("%USERPROFILE%\\Documents"),
    Rule::Tree("%USERPROFILE%\\Desktop"),
    Rule::Tree("%USERPROFILE%\\Pictures"),
    Rule::Tree("%USERPROFILE%\\Videos"),
    Rule::Tree("%USERPROFILE%\\Music"),
    Rule::Tree("%USERPROFILE%\\Downloads"),
    Rule::Tree("%USERPROFILE%\\.ssh"),
    Rule::Tree("%USERPROFILE%\\.gnupg"),
    Rule::Tree("%USERPROFILE%\\.aws"),
    Rule::Tree("%USERPROFILE%\\.kube"),
    Rule::Tree("%USERPROFILE%\\.claude\\secrets"),
    Rule::Tree("%APPDATA%\\Microsoft\\Credentials"),
    Rule::Tree("%APPDATA%\\Microsoft\\Protect"),
    Rule::Tree("%LOCALAPPDATA%\\Microsoft\\Credentials"),
    Rule::Tree("%LOCALAPPDATA%\\Packages"),
    // Browser sessions and passwords (whole profile store: conservative).
    Rule::Tree("%LOCALAPPDATA%\\Google\\Chrome\\User Data"),
    Rule::Tree("%LOCALAPPDATA%\\Microsoft\\Edge\\User Data"),
    // Messaging sessions.
    Rule::Tree("%APPDATA%\\Telegram Desktop\\tdata"),
    // Cloud folders (REQ-033): resolved from the environment; registered sync roots are added
    // when the set is built.
    Rule::Tree("%OneDrive%"),
    Rule::Tree("%OneDriveConsumer%"),
    Rule::Tree("%OneDriveCommercial%"),
    Rule::Tree("%USERPROFILE%\\OneDrive"),
    Rule::Tree("%USERPROFILE%\\Google Drive"),
    Rule::Tree("%LOCALAPPDATA%\\Google\\DriveFS"),
    // Anywhere on any drive.
    Rule::AnyComponent(".git"),
    Rule::AnyComponent(".ssh"),
    Rule::AnyComponent("secrets"),
    Rule::AnyComponentPrefix(".env"),
    Rule::AnyPair("steamapps", "common"),
    Rule::DriveRootChild("Pictures"),
    Rule::DriveRootChild("Documents"),
    Rule::DriveRootChild("Desktop"),
    Rule::DriveRootChild("Videos"),
];

/// A protected set built for this machine.
pub struct ProtectedSet {
    roots: Vec<NormalizedPath>,
    components: Vec<String>,
    prefixes: Vec<String>,
    pairs: Vec<(String, String)>,
    drive_children: Vec<String>,
    upcase: Box<dyn UpCase + Send + Sync>,
    short: Box<dyn ShortNames + Send + Sync>,
    /// Templates of the list that could not be resolved on this machine (variable missing or
    /// empty). Informational.
    unresolved: Vec<&'static str>,
}

impl std::fmt::Debug for ProtectedSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProtectedSet")
            .field("roots", &self.roots.len())
            .field("unresolved", &self.unresolved)
            .finish_non_exhaustive()
    }
}

impl ProtectedSet {
    /// Builds the set with Unicode folding and no 8.3 expansion (tests and non-Windows hosts).
    #[must_use]
    pub fn build_basic(env: &dyn EnvSource, sync: &dyn SyncRootSource) -> Self {
        Self::build(env, sync, Box::new(UnicodeUpCase), Box::new(NoShortNames))
    }

    /// Builds the production set: process environment, registered sync roots read from the
    /// registry, the operating system's case table and real 8.3 expansion.
    #[cfg(windows)]
    #[must_use]
    pub fn build_system() -> Self {
        use crate::ffi::system::{RegistrySyncRoots, SystemShortNames, SystemUpCase};
        Self::build(
            &ProcessEnv,
            &RegistrySyncRoots,
            Box::new(SystemUpCase),
            Box::new(SystemShortNames),
        )
    }

    /// Builds the set, resolving `%VAR%` templates from `env` and adding the registered sync
    /// roots. Entries that do not normalize are dropped (they cannot match anything).
    #[must_use]
    pub fn build(
        env: &dyn EnvSource,
        sync: &dyn SyncRootSource,
        upcase: Box<dyn UpCase + Send + Sync>,
        short: Box<dyn ShortNames + Send + Sync>,
    ) -> Self {
        let mut set = Self {
            roots: Vec::new(),
            components: Vec::new(),
            prefixes: Vec::new(),
            pairs: Vec::new(),
            drive_children: Vec::new(),
            upcase,
            short,
            unresolved: Vec::new(),
        };
        for rule in PROTECTED_RULES {
            match *rule {
                Rule::Tree(template) => match expand_template(template, env) {
                    Some(path) => set.add_root(&path),
                    None => set.unresolved.push(template),
                },
                Rule::AnyComponent(c) => set.components.push(set.upcase.upper(c)),
                Rule::AnyComponentPrefix(c) => set.prefixes.push(set.upcase.upper(c)),
                Rule::AnyPair(a, b) => {
                    set.pairs.push((set.upcase.upper(a), set.upcase.upper(b)));
                }
                Rule::DriveRootChild(c) => set.drive_children.push(set.upcase.upper(c)),
            }
        }
        for root in sync.sync_roots() {
            set.add_root(&root);
        }
        set.roots.sort();
        set.roots.dedup();
        set
    }

    fn add_root(&mut self, path: &str) {
        if let Ok(p) = normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            // A drive root alone is never added as a tree: it would protect the whole drive and
            // hide a bad template. Shallow roots are still valid (for example `C:\Windows`).
            if p.depth() >= 1 {
                self.roots.push(p);
            }
        }
    }

    /// Normalized roots in the set (resolved templates plus sync roots).
    #[must_use]
    pub fn roots(&self) -> &[NormalizedPath] {
        &self.roots
    }

    /// Templates that could not be resolved on this machine.
    #[must_use]
    pub fn unresolved(&self) -> &[&'static str] {
        &self.unresolved
    }

    /// True when the path is protected, or when it cannot be normalized (fail closed).
    #[must_use]
    pub fn is_protected(&self, path: &str) -> bool {
        match normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            Ok(p) => self.is_protected_normalized(&p),
            Err(_) => true,
        }
    }

    /// Same as [`Self::is_protected`] for an already normalized path.
    #[must_use]
    pub fn is_protected_normalized(&self, p: &NormalizedPath) -> bool {
        if self.roots.iter().any(|r| p.starts_with(r)) {
            return true;
        }
        let comps: Vec<&str> = p.as_str().split('\\').filter(|c| !c.is_empty()).collect();
        let is_unc = p.as_str().starts_with("\\\\");
        // Skip the root parts (`C:` or `SERVER`, `SHARE`) for the component rules.
        let skip = if is_unc { 2 } else { 1 };
        let below: &[&str] = comps.get(skip..).unwrap_or(&[]);
        if below.iter().any(|c| {
            self.components.iter().any(|x| x == c)
                || self.prefixes.iter().any(|x| c.starts_with(x.as_str()))
        }) {
            return true;
        }
        if below
            .windows(2)
            .any(|w| self.pairs.iter().any(|(a, b)| a == w[0] && b == w[1]))
        {
            return true;
        }
        if !is_unc && !below.is_empty() && self.drive_children.iter().any(|c| c == below[0]) {
            return true;
        }
        false
    }

    /// True when `path` is an ancestor of (or equal to) some protected root: a cleaning
    /// operation on it would reach protected data (used by rule root validation, REQ-030).
    #[must_use]
    pub fn covers_protected(&self, path: &str) -> bool {
        match normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            Ok(p) => self.roots.iter().any(|r| r.starts_with(&p)),
            Err(_) => true,
        }
    }
}

/// Expands `%VAR%` tokens. `None` when any variable is missing or empty.
fn expand_template(template: &str, env: &dyn EnvSource) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        let value = env.var(&after[..end])?;
        if value.trim().is_empty() {
            return None;
        }
        out.push_str(value.trim_end_matches('\\'));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> MapEnv {
        MapEnv::new(&[
            ("SystemRoot", r"C:\Windows"),
            ("SystemDrive", "C:"),
            ("ProgramFiles", r"C:\Program Files"),
            ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
            ("ProgramW6432", r"C:\Program Files"),
            ("ProgramData", r"C:\ProgramData"),
            ("USERPROFILE", r"C:\Users\usuario"),
            ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
            ("OneDrive", r"D:\Cloud\OneDrive"),
        ])
    }

    fn set(sync: &[&str]) -> ProtectedSet {
        let sync = FixedSyncRoots(sync.iter().map(|s| (*s).to_owned()).collect());
        ProtectedSet::build_basic(&env(), &sync)
    }

    /// Walks the compiled list: every resolvable tree rule must be protected itself and for its
    /// descendants, under case changes, `\\?\`, trailing dot and a stream suffix.
    #[test]
    fn every_root_and_descendant_is_protected_in_all_spellings() {
        let s = set(&[]);
        assert!(s.roots().len() > 30);
        for root in s.roots() {
            let r = root.as_str();
            let child = format!(r"{r}\child\file.txt");
            for p in [
                r.to_owned(),
                child.clone(),
                r.to_lowercase(),
                child.to_lowercase(),
                format!(r"\\?\{r}"),
                format!(r"\\?\{child}"),
                format!("{r}."),
                format!("{r}\\"),
                format!("{r}:stream"),
                format!("{child}:Zone.Identifier"),
            ] {
                assert!(s.is_protected(&p), "not protected: {p}");
            }
        }
    }

    #[test]
    fn unrelated_paths_are_not_protected() {
        let s = set(&[]);
        for p in [
            r"C:\Temp\cache",
            r"C:\Users\usuario\AppData\Local\Temp",
            r"C:\Windowsish\x",
            r"D:\Projects\app\target",
            r"C:\Program Files Extra\x",
        ] {
            assert!(!s.is_protected(p), "wrongly protected: {p}");
        }
    }

    #[test]
    fn short_names_are_expanded_before_comparing() {
        struct Fs;
        impl ShortNames for Fs {
            fn expand(&self, parent: &str, c: &str) -> Option<String> {
                (parent == "C:" && c.eq_ignore_ascii_case("PROGRA~1"))
                    .then(|| "Program Files".to_owned())
            }
        }
        let s = ProtectedSet::build(
            &env(),
            &FixedSyncRoots::default(),
            Box::new(UnicodeUpCase),
            Box::new(Fs),
        );
        assert!(s.is_protected(r"C:\PROGRA~1\App\x.dll"));
        assert!(s.is_protected(r"c:\progra~1"));
    }

    #[test]
    fn alternate_streams_and_garbage_fail_closed() {
        let s = set(&[]);
        assert!(s.is_protected(r"D:\Projects\app\file.txt:hidden"));
        assert!(s.is_protected(r"relative\path"));
        assert!(s.is_protected(""));
    }

    #[test]
    fn component_rules_apply_on_any_drive() {
        let s = set(&[]);
        assert!(s.is_protected(r"D:\Projects\app\.git\objects"));
        assert!(s.is_protected(r"E:\work\.GIT"));
        assert!(s.is_protected(r"D:\Projects\app\.env.local"));
        assert!(s.is_protected(r"D:\SteamLibrary\steamapps\common\Game\x.exe"));
        assert!(s.is_protected(r"D:\Pictures\2024"));
        assert!(!s.is_protected(r"D:\Projects\Pictures\x"));
        assert!(!s.is_protected(r"D:\Projects\gitlike\x"));
    }

    #[test]
    fn simulated_sync_root_and_cloud_folder_are_protected() {
        let s = set(&[r"\\?\E:\Sync\Team Drive"]);
        assert!(s.is_protected(r"E:\Sync\Team Drive\file.docx"));
        assert!(s.is_protected(r"e:\sync\team drive"));
        assert!(!s.is_protected(r"E:\Sync\Other"));
        // OneDrive resolved from the environment.
        assert!(s.is_protected(r"D:\Cloud\OneDrive\Docs\a.txt"));
    }

    #[test]
    fn covers_protected_detects_ancestors() {
        let s = set(&[]);
        assert!(s.covers_protected(r"C:\Users\usuario"));
        assert!(s.covers_protected(r"C:\Users"));
        assert!(s.covers_protected(r"C:\"));
        assert!(!s.covers_protected(r"D:\Projects"));
    }

    #[test]
    fn empty_or_missing_variables_are_reported_not_broadened() {
        let env = MapEnv::new(&[("SystemDrive", "C:"), ("OneDrive", "  ")]);
        let s = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
        assert!(s.unresolved().contains(&"%OneDrive%"));
        // A missing variable never turns into a drive-wide root.
        assert!(s.roots().iter().all(|r| r.depth() >= 1));
        assert!(!s.is_protected(r"C:\Temp\x"));
    }

    #[test]
    fn list_has_no_literal_user_profile_paths() {
        for rule in PROTECTED_RULES {
            if let Rule::Tree(t) = rule {
                assert!(
                    !t.to_ascii_lowercase().contains(r"c:\users"),
                    "literal path: {t}"
                );
            }
        }
    }
}
