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
//!
//! The list is precise where whole-tree protection would block the caches the seed cleans
//! (REQ-050): browser profiles protect the entries with personal data, not the cache folders;
//! Store app packages protect their state folders, not `LocalCache` or `TempState`; and
//! `Program Files` keeps a few exact cache paths of the seed carved out ([`Rule::Except`]).

use crate::exclusions::ExclusionSet;
use crate::matcher::{PatternMatcher, Piece};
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

    /// The roots plus warnings about the ones that could not be read (the list is then
    /// incomplete). The crate has no logger: the caller of [`ProtectedSet::warnings`] writes
    /// them to its own log (H12). Warnings never carry paths or account names.
    fn read_sync_roots(&self) -> (Vec<String>, Vec<String>) {
        (self.sync_roots(), Vec::new())
    }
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
    /// Below `base` (a template without wildcards), every path that matches one of the relative
    /// `tails`, and everything below it. A tail is a `\`-separated list of components where `*`
    /// matches zero or more characters inside one component (for example `*\Cookies*`).
    ///
    /// These entries are checked on each path ([`ProtectedSet::is_protected`]) but are not
    /// roots: they do not make `base` an ancestor of protected data in
    /// [`ProtectedSet::covers_protected`], so a rule may target a cache folder next to them
    /// (`User Data\*\Cache`) while every item it reaches is still checked against them.
    Glob {
        base: &'static str,
        tails: &'static [&'static str],
    },
    /// An exact cache path carved out of a broader [`Rule::Tree`] above it (template). It never
    /// lifts the component rules (`.git`, `steamapps\common`...), glob entries, or a tree that
    /// lies at or below the exception itself.
    Except(&'static str),
}

/// Entries of a Chromium profile store (`User Data`) that hold personal data: sessions,
/// passwords, history, site storage, settings and extensions. Cache folders (`Cache`,
/// `Code Cache`, `GPUCache`, `Service Worker\CacheStorage`...) are not listed on purpose.
const CHROMIUM_SENSITIVE: &[&str] = &[
    // Top level of `User Data`: holds the key that encrypts cookies and passwords.
    "Local State",
    "*\\Cookies*",
    "*\\Network",
    "*\\Login Data*",
    "*\\History*",
    "*\\Archived History*",
    "*\\Visited Links",
    "*\\Top Sites*",
    "*\\Shortcuts*",
    "*\\Favicons*",
    "*\\Web Data*",
    "*\\Account Web Data*",
    "*\\Affiliation Database*",
    "*\\Trust Tokens*",
    "*\\Bookmarks*",
    "*\\Preferences",
    "*\\Secure Preferences",
    "*\\Sessions",
    "*\\Current Session",
    "*\\Current Tabs",
    "*\\Last Session",
    "*\\Last Tabs",
    "*\\Local Storage",
    "*\\Session Storage",
    "*\\IndexedDB",
    "*\\databases",
    "*\\File System",
    "*\\Storage",
    "*\\Extension*",
    "*\\* Extension Settings",
    "*\\Sync Data",
    "*\\Sync App Settings",
    "*\\Web Applications",
    "*\\Collections",
    "*\\Wallet*",
    "*\\Service Worker\\Database",
];

/// State folders of every Store app package (`%LOCALAPPDATA%\Packages\<app>`), plus the whole
/// WhatsApp package (session and chats). `LocalCache` and `TempState` are left out on purpose.
const PACKAGES_SENSITIVE: &[&str] = &[
    "*\\LocalState",
    "*\\RoamingState",
    "*\\Settings",
    "*\\AC",
    "*\\SystemAppData",
    "5319275A.WhatsAppDesktop_*",
];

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
    // Exact cache paths of the seed inside `Program Files (x86)` (steam-shadercache and the
    // literal pattern of steam-downloading). `steamapps\common` stays protected.
    Rule::Except("%ProgramFiles(x86)%\\Steam\\steamapps\\shadercache"),
    Rule::Except("%ProgramFiles(x86)%\\Steam\\steamapps\\downloading"),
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
    // Store apps: state folders of every package, not their caches.
    Rule::Glob {
        base: "%LOCALAPPDATA%\\Packages",
        tails: PACKAGES_SENSITIVE,
    },
    // Browser sessions, passwords, history and site data (not the cache folders).
    Rule::Glob {
        base: "%LOCALAPPDATA%\\Google\\Chrome\\User Data",
        tails: CHROMIUM_SENSITIVE,
    },
    Rule::Glob {
        base: "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data",
        tails: CHROMIUM_SENSITIVE,
    },
    // Messaging sessions. The WhatsApp package is also a root (its family name is fixed), so a
    // rule rooted at `Packages` is reported as containing protected data.
    Rule::Tree("%LOCALAPPDATA%\\Packages\\5319275A.WhatsAppDesktop_cv1g1gvanyjgm"),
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
    exceptions: Vec<NormalizedPath>,
    globs: Vec<PatternMatcher>,
    components: Vec<String>,
    prefixes: Vec<String>,
    pairs: Vec<(String, String)>,
    drive_children: Vec<String>,
    upcase: Box<dyn UpCase + Send + Sync>,
    short: Box<dyn ShortNames + Send + Sync>,
    /// Templates of the list that could not be resolved on this machine (variable missing or
    /// empty). Informational.
    unresolved: Vec<&'static str>,
    /// Sync roots that could not be read when the set was built. Informational.
    warnings: Vec<String>,
    /// The user's exclusions (REQ-097), only when the caller layered them on: they only add
    /// protection. Empty for the set the explorer and the rules resolver use.
    exclusions: ExclusionSet,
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
            exceptions: Vec::new(),
            globs: Vec::new(),
            components: Vec::new(),
            prefixes: Vec::new(),
            pairs: Vec::new(),
            drive_children: Vec::new(),
            upcase,
            short,
            unresolved: Vec::new(),
            warnings: Vec::new(),
            exclusions: ExclusionSet::empty(),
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
                Rule::Glob { base, tails } => match expand_template(base, env) {
                    Some(path) => set.add_globs(&path, tails),
                    None => set.unresolved.push(base),
                },
                Rule::Except(template) => match expand_template(template, env) {
                    Some(path) => {
                        if let Ok(p) = normalize(&path, set.upcase.as_ref(), set.short.as_ref()) {
                            set.exceptions.push(p);
                        }
                    }
                    None => set.unresolved.push(template),
                },
            }
        }
        let (roots, warnings) = sync.read_sync_roots();
        for root in roots {
            set.add_root(&root);
        }
        set.warnings = warnings;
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

    fn add_globs(&mut self, base: &str, tails: &[&str]) {
        let Ok(base) = normalize(base, self.upcase.as_ref(), self.short.as_ref()) else {
            return;
        };
        if base.depth() == 0 {
            return;
        }
        for tail in tails {
            let rest: Vec<Vec<Piece>> = tail
                .split('\\')
                .filter(|c| !c.is_empty())
                .map(|c| glob_pieces(&self.upcase.upper(c)))
                .collect();
            if !rest.is_empty() {
                self.globs.push(PatternMatcher::new(base.clone(), rest));
            }
        }
    }

    /// True when a tree root protects `p` and no exception below that root carves it out.
    fn tree_protects(&self, p: &NormalizedPath) -> bool {
        self.roots.iter().any(|r| {
            p.starts_with(r)
                && !self
                    .exceptions
                    .iter()
                    .any(|e| p.starts_with(e) && e.starts_with(r) && e.depth() > r.depth())
        })
    }

    /// The same set with the user's exclusions layered on top (REQ-097, REQ-030 rewritten): every
    /// excluded path also counts as protected. Exclusions can only add protection; nothing in
    /// them can make a protected path unprotected. Used by the cleaning executors, so the
    /// revalidation and the folder walks of REQ-031 keep excluded entries too.
    #[must_use]
    pub fn with_exclusions(mut self, exclusions: ExclusionSet) -> Self {
        self.exclusions = exclusions;
        self
    }

    /// The exclusions layered with [`Self::with_exclusions`] (empty otherwise).
    #[must_use]
    pub fn exclusions(&self) -> &ExclusionSet {
        &self.exclusions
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

    /// Warnings about sync roots that could not be read: the protected list may be incomplete.
    /// For the caller's log.
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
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
        if self.exclusions.is_excluded(p) {
            return true;
        }
        if self.tree_protects(p) || self.globs.iter().any(|g| g.is_within(p)) {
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

/// Splits one upper-cased glob component on `*`.
fn glob_pieces(component: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for (i, lit) in component.split('*').enumerate() {
        if i > 0 {
            pieces.push(Piece::Star);
        }
        if !lit.is_empty() {
            pieces.push(Piece::Lit(lit.to_owned()));
        }
    }
    pieces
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

    /// A source that read one root and could not read another (H12): the readable root still
    /// protects, and the set carries the warning for the caller's log.
    #[test]
    fn an_unreadable_sync_root_gives_a_warning_and_keeps_the_others() {
        struct Partial;
        impl SyncRootSource for Partial {
            fn sync_roots(&self) -> Vec<String> {
                self.read_sync_roots().0
            }
            fn read_sync_roots(&self) -> (Vec<String>, Vec<String>) {
                (
                    vec![r"E:\Sync\Good".to_owned()],
                    vec![
                        "sync root provider `OneDrive`: value 1 cannot be read (code 5)".to_owned(),
                    ],
                )
            }
        }
        let s = ProtectedSet::build_basic(&env(), &Partial);
        assert_eq!(s.warnings().len(), 1);
        assert!(s.warnings()[0].contains("code 5"));
        assert!(s.is_protected(r"E:\Sync\Good\a.txt"));
        assert!(set(&[]).warnings().is_empty());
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
            let t = match rule {
                Rule::Tree(t) | Rule::Except(t) | Rule::Glob { base: t, .. } => t,
                _ => continue,
            };
            assert!(
                !t.to_ascii_lowercase().contains(r"c:\users"),
                "literal path: {t}"
            );
        }
    }
}
