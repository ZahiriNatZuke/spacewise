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
//! Every entry carries a compiled [`Tier`] (REQ-089, REQ-030): [`Tier::System`] is never offered
//! any action; [`Tier::UserData`] only offers «Send to Recycle Bin» with expert mode on
//! (REQ-090, REQ-091). When a path matches entries of both tiers, `System` wins. The tier of an
//! entry is part of the `const` table: no setting or file changes it.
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

/// Where the personal folders (Documents, Desktop, Pictures, Videos, Music, Downloads) are now.
pub trait PersonalFolderSource {
    /// Their absolute paths, plus warnings about the ones that could not be located. Warnings
    /// never carry paths or account names.
    fn read_personal_folders(&self) -> (Vec<String>, Vec<String>);
}

/// A fixed list of personal folders; empty, only the usual places are protected.
#[derive(Debug, Clone, Default)]
pub struct FixedPersonalFolders(pub Vec<String>);

impl PersonalFolderSource for FixedPersonalFolders {
    fn read_personal_folders(&self) -> (Vec<String>, Vec<String>) {
        (self.0.clone(), Vec::new())
    }
}

/// Level of a protected entry (REQ-089). Ordered so that `System < UserData`: the stronger tier
/// sorts first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// Windows, programs, boot, credentials, sessions, Store state, cloud roots: always blocked.
    System,
    /// Personal folders, game installs and `.git`: blocked unless expert mode is on, and then
    /// only to the Recycle Bin.
    UserData,
}

impl Tier {
    /// Stable token for the UI and the logs.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::UserData => "user_data",
        }
    }
}

/// Which tiers the set enforces in [`ProtectedSet::is_protected`] and
/// [`ProtectedSet::covers_protected`]. [`ProtectedSet::tier_of`] always reports the real tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// Both tiers (every cleanup by rules).
    All,
    /// Only [`Tier::System`]: the expert-mode and duplicate removals, which check the
    /// `UserData` tier themselves (REQ-091, REQ-096).
    SystemOnly,
}

/// One entry of the compiled list with its compiled tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub tier: Tier,
    pub rule: Rule,
}

const fn system(rule: Rule) -> Entry {
    Entry {
        tier: Tier::System,
        rule,
    }
}

const fn user_data(rule: Rule) -> Entry {
    Entry {
        tier: Tier::UserData,
        rule,
    }
}

/// The rule of one entry of the compiled list.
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

/// The compiled list: union of research-state-of-art 4.1 and the private disk inventory 6, each
/// entry with its tier (REQ-089). Order is irrelevant. Do not add a way to change it, or the
/// tier of an entry, at run time.
pub const PROTECTED_RULES: &[Entry] = &[
    // Windows and installed software.
    system(Rule::Tree("%SystemRoot%")),
    system(Rule::Tree("%SystemDrive%\\Windows")),
    system(Rule::Tree("%ProgramFiles%")),
    system(Rule::Tree("%ProgramFiles(x86)%")),
    system(Rule::Tree("%ProgramW6432%")),
    system(Rule::Tree("%ProgramData%\\Package Cache")),
    system(Rule::Tree("%ProgramData%\\Microsoft\\Windows\\Start Menu")),
    system(Rule::Tree("%ProgramData%\\Microsoft\\Crypto")),
    system(Rule::Tree("%ProgramFiles%\\WindowsApps")),
    // Exact cache paths of the seed inside `Program Files (x86)` (steam-shadercache and the
    // literal pattern of steam-downloading). `steamapps\common` stays protected.
    system(Rule::Except(
        "%ProgramFiles(x86)%\\Steam\\steamapps\\shadercache",
    )),
    system(Rule::Except(
        "%ProgramFiles(x86)%\\Steam\\steamapps\\downloading",
    )),
    system(Rule::Tree("%SystemDrive%\\Recovery")),
    system(Rule::Tree("%SystemDrive%\\Boot")),
    system(Rule::Tree("%SystemDrive%\\System Volume Information")),
    system(Rule::Tree("%SystemDrive%\\$Recycle.Bin")),
    system(Rule::Tree("%SystemDrive%\\pagefile.sys")),
    system(Rule::Tree("%SystemDrive%\\hiberfil.sys")),
    system(Rule::Tree("%SystemDrive%\\swapfile.sys")),
    system(Rule::AnyComponent("$RECYCLE.BIN")),
    system(Rule::AnyComponent("SYSTEM VOLUME INFORMATION")),
    // User profile: personal folders (user data, REQ-018) and credentials (system).
    user_data(Rule::Tree("%USERPROFILE%\\Documents")),
    user_data(Rule::Tree("%USERPROFILE%\\Desktop")),
    user_data(Rule::Tree("%USERPROFILE%\\Pictures")),
    user_data(Rule::Tree("%USERPROFILE%\\Videos")),
    user_data(Rule::Tree("%USERPROFILE%\\Music")),
    user_data(Rule::Tree("%USERPROFILE%\\Downloads")),
    system(Rule::Tree("%USERPROFILE%\\.ssh")),
    system(Rule::Tree("%USERPROFILE%\\.gnupg")),
    system(Rule::Tree("%USERPROFILE%\\.aws")),
    system(Rule::Tree("%USERPROFILE%\\.kube")),
    system(Rule::Tree("%USERPROFILE%\\.claude\\secrets")),
    system(Rule::Tree("%APPDATA%\\Microsoft\\Credentials")),
    system(Rule::Tree("%APPDATA%\\Microsoft\\Protect")),
    system(Rule::Tree("%LOCALAPPDATA%\\Microsoft\\Credentials")),
    // Store apps: state folders of every package, not their caches.
    system(Rule::Glob {
        base: "%LOCALAPPDATA%\\Packages",
        tails: PACKAGES_SENSITIVE,
    }),
    // Browser sessions, passwords, history and site data (not the cache folders).
    system(Rule::Glob {
        base: "%LOCALAPPDATA%\\Google\\Chrome\\User Data",
        tails: CHROMIUM_SENSITIVE,
    }),
    system(Rule::Glob {
        base: "%LOCALAPPDATA%\\Microsoft\\Edge\\User Data",
        tails: CHROMIUM_SENSITIVE,
    }),
    // Messaging sessions. The WhatsApp package is also a root (its family name is fixed), so a
    // rule rooted at `Packages` is reported as containing protected data.
    system(Rule::Tree(
        "%LOCALAPPDATA%\\Packages\\5319275A.WhatsAppDesktop_cv1g1gvanyjgm",
    )),
    system(Rule::Tree("%APPDATA%\\Telegram Desktop\\tdata")),
    // Cloud folders (REQ-033): resolved from the environment; registered sync roots are added
    // (as system) when the set is built.
    system(Rule::Tree("%OneDrive%")),
    system(Rule::Tree("%OneDriveConsumer%")),
    system(Rule::Tree("%OneDriveCommercial%")),
    system(Rule::Tree("%USERPROFILE%\\OneDrive")),
    system(Rule::Tree("%USERPROFILE%\\Google Drive")),
    system(Rule::Tree("%LOCALAPPDATA%\\Google\\DriveFS")),
    // Anywhere on any drive.
    user_data(Rule::AnyComponent(".git")),
    system(Rule::AnyComponent(".ssh")),
    system(Rule::AnyComponent("secrets")),
    system(Rule::AnyComponentPrefix(".env")),
    user_data(Rule::AnyPair("steamapps", "common")),
    user_data(Rule::DriveRootChild("Pictures")),
    user_data(Rule::DriveRootChild("Documents")),
    user_data(Rule::DriveRootChild("Desktop")),
    user_data(Rule::DriveRootChild("Videos")),
    user_data(Rule::DriveRootChild("Music")),
    user_data(Rule::DriveRootChild("Downloads")),
];

/// Where the folder at `path` really is, with every link on the way resolved. It is opened without
/// access to its content. `None` when it does not exist or is on the network, where asking could
/// block for long.
#[cfg(windows)]
fn real_location(path: &str) -> std::io::Result<Option<String>> {
    use spacewise_scanner::volumes::DRIVE_REMOTE;

    let on_drive = path.as_bytes().get(1) == Some(&b':');
    let Some(drive) = path.get(..2).filter(|_| on_drive) else {
        return Ok(None);
    };
    if spacewise_scanner::ffi::r#enum::drive_type(&format!("{drive}\\")) == DRIVE_REMOTE {
        return Ok(None);
    }
    match std::fs::canonicalize(path) {
        Ok(real) => Ok(Some(real.to_string_lossy().into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(windows))]
fn real_location(_path: &str) -> std::io::Result<Option<String>> {
    Ok(None)
}

/// A protected set built for this machine.
pub struct ProtectedSet {
    /// Tree roots, sorted and deduplicated; `root_tiers[i]` is the tier of `roots[i]` (the
    /// strongest when two entries resolve to the same folder).
    roots: Vec<NormalizedPath>,
    root_tiers: Vec<Tier>,
    exceptions: Vec<NormalizedPath>,
    globs: Vec<(PatternMatcher, Tier)>,
    components: Vec<(String, Tier)>,
    prefixes: Vec<(String, Tier)>,
    pairs: Vec<(String, String, Tier)>,
    drive_children: Vec<(String, Tier)>,
    upcase: Box<dyn UpCase + Send + Sync>,
    short: Box<dyn ShortNames + Send + Sync>,
    /// Tiers enforced by `is_protected` and `covers_protected`.
    scope: Scope,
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
            .field("scope", &self.scope)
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
    /// registry, the personal folders where Windows says they are, the operating system's case table and real 8.3 expansion.
    #[cfg(windows)]
    #[must_use]
    pub fn build_system() -> Self {
        use crate::ffi::personal_folders::SystemPersonalFolders;
        use crate::ffi::system::{RegistrySyncRoots, SystemShortNames, SystemUpCase};
        Self::build_with_folders(
            &ProcessEnv,
            &RegistrySyncRoots,
            &SystemPersonalFolders,
            Box::new(SystemUpCase),
            Box::new(SystemShortNames),
        )
    }

    /// The set the elevated helper uses for one rule (REQ-093): the whole compiled list, with the
    /// exact folders of that rule in [`crate::elevated`] carved out. An unknown rule has none.
    #[must_use]
    pub fn build_for_elevated_rule(
        env: &dyn EnvSource,
        sync: &dyn SyncRootSource,
        upcase: Box<dyn UpCase + Send + Sync>,
        short: Box<dyn ShortNames + Send + Sync>,
        rule_id: &str,
    ) -> Self {
        let mut set = Self::build(env, sync, upcase, short);
        for template in crate::elevated::exceptions(rule_id) {
            match expand_template(template, env)
                .and_then(|p| normalize(&p, set.upcase.as_ref(), set.short.as_ref()).ok())
            {
                Some(p) => set.exceptions.push(p),
                None => set.unresolved.push(template),
            }
        }
        set
    }

    /// Protects one more path and what is inside, in the [`Tier::System`] tier (always enforced).
    pub fn protect(&mut self, path: &str) {
        let mut added = Vec::new();
        self.add_root(&mut added, path, Tier::System);
        for (root, tier) in added {
            match self.roots.binary_search(&root) {
                // Already a root: it keeps the strongest tier.
                Ok(i) => self.root_tiers[i] = tier,
                Err(i) => {
                    self.roots.insert(i, root);
                    self.root_tiers.insert(i, tier);
                }
            }
        }
    }

    /// Builds the set, resolving `%VAR%` templates from `env` and adding the registered sync
    /// roots (tier [`Tier::System`]). Entries that do not normalize are dropped (they cannot
    /// match anything).
    #[must_use]
    pub fn build(
        env: &dyn EnvSource,
        sync: &dyn SyncRootSource,
        upcase: Box<dyn UpCase + Send + Sync>,
        short: Box<dyn ShortNames + Send + Sync>,
    ) -> Self {
        Self::build_with_folders(env, sync, &FixedPersonalFolders::default(), upcase, short)
    }

    /// [`Self::build`] that also protects the personal folders where `folders` says they are
    /// (tier [`Tier::UserData`]), besides their usual places.
    #[must_use]
    pub fn build_with_folders(
        env: &dyn EnvSource,
        sync: &dyn SyncRootSource,
        folders: &dyn PersonalFolderSource,
        upcase: Box<dyn UpCase + Send + Sync>,
        short: Box<dyn ShortNames + Send + Sync>,
    ) -> Self {
        let mut set = Self {
            roots: Vec::new(),
            root_tiers: Vec::new(),
            exceptions: Vec::new(),
            globs: Vec::new(),
            components: Vec::new(),
            prefixes: Vec::new(),
            pairs: Vec::new(),
            drive_children: Vec::new(),
            upcase,
            short,
            scope: Scope::All,
            unresolved: Vec::new(),
            warnings: Vec::new(),
            exclusions: ExclusionSet::empty(),
        };
        let mut roots: Vec<(NormalizedPath, Tier)> = Vec::new();
        for entry in PROTECTED_RULES {
            let tier = entry.tier;
            match entry.rule {
                Rule::Tree(template) => match expand_template(template, env) {
                    Some(path) => set.add_root(&mut roots, &path, tier),
                    None => set.unresolved.push(template),
                },
                Rule::AnyComponent(c) => set.components.push((set.upcase.upper(c), tier)),
                Rule::AnyComponentPrefix(c) => set.prefixes.push((set.upcase.upper(c), tier)),
                Rule::AnyPair(a, b) => {
                    set.pairs
                        .push((set.upcase.upper(a), set.upcase.upper(b), tier));
                }
                Rule::DriveRootChild(c) => set.drive_children.push((set.upcase.upper(c), tier)),
                Rule::Glob { base, tails } => match expand_template(base, env) {
                    Some(path) => set.add_globs(&path, tails, tier),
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
        let (sync_roots, warnings) = sync.read_sync_roots();
        for root in sync_roots {
            set.add_root(&mut roots, &root, Tier::System);
        }
        set.warnings = warnings;
        let (personal, warnings) = folders.read_personal_folders();
        set.warnings.extend(warnings);
        let profile = expand_template("%USERPROFILE%", env)
            .and_then(|p| normalize(&p, set.upcase.as_ref(), set.short.as_ref()).ok());
        for folder in personal {
            set.add_personal_folder(&mut roots, &folder, profile.as_ref());
        }
        // Sorted by path, then by tier (`System` first), so the dedup keeps the strongest tier.
        roots.sort();
        roots.dedup_by(|later, kept| later.0 == kept.0);
        (set.roots, set.root_tiers) = roots.into_iter().unzip();
        set
    }

    /// The same set enforcing only [`Tier::System`] in [`Self::is_protected`],
    /// [`Self::is_protected_normalized`] and [`Self::covers_protected`]. For the expert-mode and
    /// duplicate removals only (REQ-091, REQ-096), which check the `UserData` tier themselves
    /// against the expert-mode switch. No entry changes tier and `System` is never lifted.
    #[must_use]
    pub fn system_tier_only(mut self) -> Self {
        self.scope = Scope::SystemOnly;
        self
    }

    /// Adds a personal folder where its path says and where it really is, when a link leads to
    /// another place. A whole drive, or a folder that holds the whole `profile`, is not protected,
    /// but it is said: it would switch off every cleanup in it.
    fn add_personal_folder(
        &mut self,
        roots: &mut Vec<(NormalizedPath, Tier)>,
        path: &str,
        profile: Option<&NormalizedPath>,
    ) {
        const WHOLE_DRIVE: &str =
            "a personal folder is a whole drive or share: it is not protected as a folder";
        const WHOLE_PROFILE: &str =
            "a personal folder holds the whole user profile: it is not protected as a folder";
        let too_wide = |set: &Self, path: &str| {
            let Ok(p) = normalize(path, set.upcase.as_ref(), set.short.as_ref()) else {
                return Some(WHOLE_DRIVE);
            };
            if p.depth() == 0 {
                Some(WHOLE_DRIVE)
            } else if profile.is_some_and(|profile| profile.starts_with(&p)) {
                Some(WHOLE_PROFILE)
            } else {
                None
            }
        };
        if let Some(warning) = too_wide(self, path) {
            self.warnings.push(warning.to_owned());
            return;
        }
        self.add_root(roots, path, Tier::UserData);
        match real_location(path) {
            Ok(Some(real)) => match too_wide(self, &real) {
                Some(warning) => self.warnings.push(warning.to_owned()),
                None => self.add_root(roots, &real, Tier::UserData),
            },
            Ok(None) => {}
            Err(e) => self.warnings.push(format!(
                "the real location of a personal folder could not be read (code {})",
                e.raw_os_error().unwrap_or(-1)
            )),
        }
    }

    fn add_root(&self, roots: &mut Vec<(NormalizedPath, Tier)>, path: &str, tier: Tier) {
        if let Ok(p) = normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            // A drive root alone is never added as a tree: it would protect the whole drive and
            // hide a bad template. Shallow roots are still valid (for example `C:\Windows`).
            if p.depth() >= 1 {
                roots.push((p, tier));
            }
        }
    }

    fn add_globs(&mut self, base: &str, tails: &[&str], tier: Tier) {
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
                self.globs
                    .push((PatternMatcher::new(base.clone(), rest), tier));
            }
        }
    }

    /// Roots of the given tier.
    fn tier_roots(&self, tier: Tier) -> impl Iterator<Item = &NormalizedPath> {
        self.roots
            .iter()
            .zip(&self.root_tiers)
            .filter(move |&(_, &t)| t == tier)
            .map(|(r, _)| r)
    }

    /// True when a tree root of `tier` protects `p` and no exception below that root carves it
    /// out.
    fn tree_protects(&self, p: &NormalizedPath, tier: Tier) -> bool {
        self.tier_roots(tier).any(|r| {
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

    /// True when an entry of `tier` protects `p`.
    fn matches(&self, p: &NormalizedPath, tier: Tier) -> bool {
        self.matches_place(p, tier) || self.matches_name(p, tier)
    }

    /// The entries that protect a place: trees (with the sync roots and the personal folders),
    /// patterns with a base and the folders at the root of a drive.
    fn matches_place(&self, p: &NormalizedPath, tier: Tier) -> bool {
        if self.tree_protects(p, tier)
            || self.globs.iter().any(|(g, t)| *t == tier && g.is_within(p))
        {
            return true;
        }
        if p.as_str().starts_with("\\\\") {
            return false;
        }
        let first = p.as_str().split('\\').filter(|c| !c.is_empty()).nth(1);
        first.is_some_and(|name| {
            self.drive_children
                .iter()
                .any(|(c, t)| *t == tier && c == name)
        })
    }

    /// The entries that protect a name wherever it is (`.git`, `secrets`, `.env*`,
    /// `steamapps\common`).
    fn matches_name(&self, p: &NormalizedPath, tier: Tier) -> bool {
        let comps: Vec<&str> = p.as_str().split('\\').filter(|c| !c.is_empty()).collect();
        // Skip the root parts (`C:` or `SERVER`, `SHARE`) for the component rules.
        let skip = if p.as_str().starts_with("\\\\") { 2 } else { 1 };
        let below: &[&str] = comps.get(skip..).unwrap_or(&[]);
        if below.iter().any(|c| {
            self.components.iter().any(|(x, t)| *t == tier && x == c)
                || self
                    .prefixes
                    .iter()
                    .any(|(x, t)| *t == tier && c.starts_with(x.as_str()))
        }) {
            return true;
        }
        below.windows(2).any(|w| {
            self.pairs
                .iter()
                .any(|(a, b, t)| *t == tier && a == w[0] && b == w[1])
        })
    }

    /// Tiers enforced now, strongest first.
    fn enforced(&self) -> &'static [Tier] {
        match self.scope {
            Scope::All => &[Tier::System, Tier::UserData],
            Scope::SystemOnly => &[Tier::System],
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
        self.enforced().iter().any(|&t| self.matches(p, t))
    }

    /// True when the path is protected for where it is (or excluded), not only for a name that is
    /// protected anywhere; also when it cannot be normalized (fail closed). It is the question for
    /// what lies inside the folder a tool empties: a `.git` or a `.env` there came with a package
    /// and is the content of the tool. The folder itself takes [`Self::is_protected`].
    #[must_use]
    pub fn is_place_protected(&self, path: &str) -> bool {
        match normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            Ok(p) => self.is_place_protected_normalized(&p),
            Err(_) => true,
        }
    }

    /// Same as [`Self::is_place_protected`] for an already normalized path.
    #[must_use]
    pub fn is_place_protected_normalized(&self, p: &NormalizedPath) -> bool {
        self.exclusions.is_excluded(p) || self.enforced().iter().any(|&t| self.matches_place(p, t))
    }

    /// The tier of the path (REQ-089): `System` when any system entry matches, else `UserData`
    /// when a user-data entry matches, else `None`. A path that cannot be normalized is
    /// `System` (fail closed). Not affected by [`Self::system_tier_only`].
    #[must_use]
    pub fn tier_of(&self, path: &str) -> Option<Tier> {
        match normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            Ok(p) => self.tier_of_normalized(&p),
            Err(_) => Some(Tier::System),
        }
    }

    /// Same as [`Self::tier_of`] for an already normalized path.
    #[must_use]
    pub fn tier_of_normalized(&self, p: &NormalizedPath) -> Option<Tier> {
        [Tier::System, Tier::UserData]
            .into_iter()
            .find(|&t| self.matches(p, t))
    }

    /// True when `path` is an ancestor of (or equal to) some protected root: a cleaning
    /// operation on it would reach protected data (used by rule root validation, REQ-030).
    #[must_use]
    pub fn covers_protected(&self, path: &str) -> bool {
        match normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            Ok(p) => self
                .enforced()
                .iter()
                .any(|&t| self.tier_roots(t).any(|r| r.starts_with(&p))),
            Err(_) => true,
        }
    }

    /// True when `path` is an ancestor of (or equal to) a tree root of `tier` (for example
    /// `C:\Users\<name>` holds `.ssh`). Only the tree roots are known without walking: a folder
    /// can still hold a component entry (`.ssh`, `secrets`) further down, which the caller finds
    /// by walking its subtree with [`Self::tier_of`]. A path that cannot be normalized answers
    /// `true`.
    #[must_use]
    pub fn covers_tier(&self, path: &str, tier: Tier) -> bool {
        match normalize(path, self.upcase.as_ref(), self.short.as_ref()) {
            Ok(p) => self.covers_tier_normalized(&p, tier),
            Err(_) => true,
        }
    }

    /// Same as [`Self::covers_tier`] for an already normalized path.
    #[must_use]
    pub fn covers_tier_normalized(&self, p: &NormalizedPath, tier: Tier) -> bool {
        self.tier_roots(tier).any(|r| r.starts_with(p))
    }

    /// Normalized form of the entry `name` inside the normalized folder `parent`, with the
    /// list's normalizers (see [`crate::normalize::normalize_child`]). `None` when the name needs
    /// the full path: normalize that with [`Self::normalize`] or test it with
    /// [`Self::is_protected`].
    #[must_use]
    pub fn normalize_child(&self, parent: &NormalizedPath, name: &str) -> Option<NormalizedPath> {
        crate::normalize::normalize_child(parent, name, self.upcase.as_ref(), self.short.as_ref())
    }

    /// Normalizes `path` like the list does (for callers that check many related paths).
    ///
    /// # Errors
    /// The path cannot be normalized; treat it as protected.
    pub fn normalize(
        &self,
        path: &str,
    ) -> Result<NormalizedPath, crate::normalize::NormalizeError> {
        normalize(path, self.upcase.as_ref(), self.short.as_ref())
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
#[must_use]
pub fn expand_template(template: &str, env: &dyn EnvSource) -> Option<String> {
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

    #[test]
    fn a_name_protected_anywhere_is_not_a_protected_place() {
        let s = set(&[r"E:\Sync"]);
        for path in [
            r"D:\cache\pkg\.git\HEAD",
            r"D:\cache\pkg\.ssh",
            r"D:\cache\pkg\secrets\k.js",
            r"D:\cache\pkg\.env.local",
            r"D:\cache\steamapps\common\game",
            r"\\server\share\.git",
        ] {
            assert!(s.is_protected(path), "{path}");
            assert!(!s.is_place_protected(path), "{path}");
        }
        for path in [
            r"E:\Sync\.git",
            r"C:\Users\usuario\Documents\a.txt",
            r"C:\Users\usuario\.ssh\config",
            r"C:\Users\usuario\AppData\Local\Packages\App_1\LocalState\a",
            r"D:\Downloads\a.zip",
            r"cache\without\drive",
        ] {
            assert!(s.is_protected(path), "{path}");
            assert!(s.is_place_protected(path), "{path}");
        }
        for path in [r"D:\", r"D:\cache\Downloads", r"\\server\share\Downloads"] {
            assert!(!s.is_place_protected(path), "{path}");
        }
        let excluded = ExclusionSet::compile(
            &[r"D:\cache\keep".to_owned()],
            &env(),
            &UnicodeUpCase,
            &NoShortNames,
        )
        .unwrap();
        let s = s.with_exclusions(excluded);
        assert!(s.is_place_protected(r"D:\cache\keep\a"));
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
        for entry in PROTECTED_RULES {
            let t = match &entry.rule {
                Rule::Tree(t) | Rule::Except(t) | Rule::Glob { base: t, .. } => t,
                _ => continue,
            };
            assert!(
                !t.to_ascii_lowercase().contains(r"c:\users"),
                "literal path: {t}"
            );
        }
    }

    #[test]
    fn tier_of_reports_the_strongest_tier() {
        let s = set(&[r"E:\Sync\Team"]);
        assert_eq!(s.tier_of(r"C:\Windows\System32"), Some(Tier::System));
        assert_eq!(
            s.tier_of(r"C:\Users\usuario\Downloads\setup.exe"),
            Some(Tier::UserData)
        );
        assert_eq!(s.tier_of(r"D:\Downloads\x.iso"), Some(Tier::UserData));
        assert_eq!(s.tier_of(r"D:\Music"), Some(Tier::UserData));
        // `.ssh` inside a user-data folder is still system.
        assert_eq!(
            s.tier_of(r"C:\Users\usuario\Documents\.ssh\id_ed25519"),
            Some(Tier::System)
        );
        // A game in `Program Files (x86)` is system: the tree wins over the user-data pair.
        assert_eq!(
            s.tier_of(r"C:\Program Files (x86)\Steam\steamapps\common\Game"),
            Some(Tier::System)
        );
        assert_eq!(
            s.tier_of(r"D:\SteamLibrary\steamapps\common\Game"),
            Some(Tier::UserData)
        );
        assert_eq!(s.tier_of(r"E:\Sync\Team\a.docx"), Some(Tier::System));
        assert_eq!(s.tier_of(r"D:\Projects\app\target"), None);
        assert_eq!(s.tier_of(r"D:\x.txt:stream"), Some(Tier::System));
    }

    #[test]
    fn system_tier_only_keeps_system_and_lifts_nothing_else() {
        let s = set(&[]).system_tier_only();
        assert!(s.is_protected(r"C:\Windows\notepad.exe"));
        assert!(s.is_protected(r"C:\Users\usuario\Downloads\.ssh\key"));
        assert!(s.is_protected(r"D:\work\.env.local"));
        assert!(s.is_protected(r"D:\x.txt:stream"));
        assert!(!s.is_protected(r"C:\Users\usuario\Downloads\setup.exe"));
        assert!(!s.is_protected(r"D:\Projects\app\.git\objects"));
        // The tier is still reported as it is.
        assert_eq!(
            s.tier_of(r"C:\Users\usuario\Downloads"),
            Some(Tier::UserData)
        );
        assert!(s.covers_protected(r"C:\Users\usuario"));
        assert!(!s.covers_protected(r"C:\Users\usuario\Downloads"));
    }

    #[test]
    fn covers_tier_finds_system_roots_below() {
        let s = set(&[]);
        assert!(s.covers_tier(r"C:\Users\usuario", Tier::System));
        assert!(s.covers_tier(r"C:\Users\usuario\AppData", Tier::System));
        assert!(!s.covers_tier(r"C:\Users\usuario\Downloads", Tier::System));
        assert!(s.covers_tier(r"C:\Users\usuario", Tier::UserData));
    }
}
