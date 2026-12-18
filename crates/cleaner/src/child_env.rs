//! Environment and working directory of an external tool process (REQ-077).
//!
//! The child never inherits anything from the parent: the environment block is built from
//! scratch from a per-tool allow-list, the working directory is an empty folder of our own
//! (`%LOCALAPPDATA%\Spacewise\run\<uuid>\`, created per launch and deleted afterwards), and the
//! ancestors of that folder are checked for project configuration that a tool would pick up.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use spacewise_rules::model::ToolId;

use crate::ffi::known_folder;
use crate::verify::reason::make;

/// Variables copied from the parent, by name (compared case-insensitively). Nothing else is.
pub const ALLOWED_HOST_VARS: [&str; 10] = [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "LOCALAPPDATA",
    "APPDATA",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "TEMP",
    "TMP",
];

/// Fixed values compiled into the binary that turn off tool self-updates and version switching.
pub const FIXED_VARS: [(&str, &str); 2] = [
    ("YARN_IGNORE_PATH", "1"),
    ("npm_config_manage_package_manager_versions", "false"),
];

/// Variable that carries the verified `site-packages` path to the fixed `pip` bootstrap code.
pub const PIP_SITE_VAR: &str = "SPACEWISE_PIP_SITE";

/// Errors building the child environment or working directory.
#[derive(Debug, thiserror::Error)]
pub enum ChildEnvError {
    /// A variable the child needs is missing from the parent.
    #[error("required variable `{0}` is not set")]
    MissingVar(&'static str),
    /// A name or value cannot be put in an environment block.
    #[error("invalid environment entry `{0}`")]
    InvalidEntry(String),
    /// The working directory could not be created.
    #[error("cannot create the working directory: {0}")]
    WorkDir(#[from] io::Error),
    /// Windows did not report a program folder.
    #[error("cannot read the program folders: {0}")]
    ProgramFolder(#[source] io::Error),
}

/// The slice of the parent's environment that may reach a child, plus the `PATH` used only to
/// look tools up (it is never passed on).
#[derive(Debug, Clone)]
pub struct HostEnv {
    vars: BTreeMap<String, OsString>,
    search_path: OsString,
    ancestor_scan_floor: Option<PathBuf>,
}

impl HostEnv {
    /// Filters `all_vars` (the full parent environment) down to [`ALLOWED_HOST_VARS`]; `PATH` is
    /// kept apart for tool lookup. Every other variable is dropped here.
    pub fn from_vars<K, V>(all_vars: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        let mut vars = BTreeMap::new();
        let mut search_path = OsString::new();
        for (k, v) in all_vars {
            let key = k.as_ref().to_string_lossy();
            if key.eq_ignore_ascii_case("PATH") {
                search_path = v.as_ref().to_owned();
            } else if let Some(name) = ALLOWED_HOST_VARS
                .iter()
                .find(|n| n.eq_ignore_ascii_case(&key))
            {
                vars.insert((*name).to_owned(), v.as_ref().to_owned());
            }
        }
        Self {
            vars,
            search_path,
            ancestor_scan_floor: None,
        }
    }

    /// Reads the real process environment.
    #[must_use]
    pub fn from_process() -> Self {
        Self::from_vars(std::env::vars_os())
    }

    /// Stops the ancestor check at `floor` instead of the drive root. Only for tests that run
    /// under the system temp directory and must not depend on the developer's real folders;
    /// production code never sets it.
    #[must_use]
    pub fn with_ancestor_scan_floor(mut self, floor: PathBuf) -> Self {
        self.ancestor_scan_floor = Some(floor);
        self
    }

    /// The parent's `PATH`, for [`crate::command::Resolver`] only.
    #[must_use]
    pub fn search_path(&self) -> &OsStr {
        &self.search_path
    }

    /// An allowed variable of the parent.
    #[must_use]
    pub fn var(&self, name: &str) -> Option<&OsStr> {
        self.vars
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_os_str())
    }

    fn required(&self, name: &'static str) -> Result<&OsStr, ChildEnvError> {
        self.var(name).ok_or(ChildEnvError::MissingVar(name))
    }

    /// `%SystemRoot%\System32`.
    ///
    /// # Errors
    /// `SystemRoot` is not set.
    pub fn system32(&self) -> Result<PathBuf, ChildEnvError> {
        Ok(Path::new(self.required("SystemRoot")?).join("System32"))
    }
}

/// The environment of one child process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildEnv {
    entries: Vec<(String, OsString)>,
}

impl ChildEnv {
    /// Builds the environment from scratch: allow-listed host values, `PATH` = the tool's final
    /// folder plus `%SystemRoot%\System32`, the fixed values, (only for `pip`) the verified
    /// `site-packages` path and (only for `dotnet`) the program folders, asked to Windows: NuGet
    /// looks for its machine-wide settings there and stops with an error without them.
    ///
    /// # Errors
    /// `SystemRoot` missing, a value with an embedded `NUL`, or program folders not reported.
    pub fn build(
        tool: ToolId,
        host: &HostEnv,
        tool_dir: &Path,
        pip_site: Option<&Path>,
    ) -> Result<Self, ChildEnvError> {
        let mut entries: Vec<(String, OsString)> = Vec::new();
        for name in ALLOWED_HOST_VARS {
            if let Some(v) = host.var(name) {
                entries.push((name.to_owned(), v.to_owned()));
            }
        }
        let system32 = host.system32()?;
        let mut path = tool_dir.as_os_str().to_owned();
        path.push(";");
        path.push(system32.as_os_str());
        entries.push(("PATH".to_owned(), path));
        for (k, v) in FIXED_VARS {
            entries.push((k.to_owned(), OsString::from(v)));
        }
        if tool == ToolId::Pip
            && let Some(site) = pip_site
        {
            entries.push((PIP_SITE_VAR.to_owned(), site.as_os_str().to_owned()));
        }
        if tool == ToolId::Dotnet {
            for (name, folder) in [
                ("ProgramFiles", known_folder::program_files()),
                ("ProgramFiles(x86)", known_folder::program_files_x86()),
            ] {
                entries.push((
                    name.to_owned(),
                    folder.map_err(ChildEnvError::ProgramFolder)?,
                ));
            }
        }
        for (k, v) in &entries {
            if k.is_empty() || k.contains(['=', '\0']) || v.to_string_lossy().contains('\0') {
                return Err(ChildEnvError::InvalidEntry(k.clone()));
            }
        }
        entries.sort_by_key(|(k, _)| k.to_ascii_uppercase());
        Ok(Self { entries })
    }

    /// A variable of the child (case-insensitive).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&OsStr> {
        self.entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_os_str())
    }

    /// Names of every variable, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|(k, _)| k.as_str()).collect()
    }

    /// The block for `CreateProcessW` with `CREATE_UNICODE_ENVIRONMENT`: `NAME=value\0` for
    /// each entry, sorted case-insensitively, ended by an extra `\0`.
    #[must_use]
    pub fn to_block(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt as _;
        let mut block: Vec<u16> = Vec::new();
        for (k, v) in &self.entries {
            block.extend(k.encode_utf16());
            block.push(u16::from(b'='));
            block.extend(v.encode_wide());
            block.push(0);
        }
        block.push(0);
        block
    }
}

/// Empty folder of our own used as the child's working directory; removed on drop.
#[derive(Debug)]
pub struct WorkDir {
    path: PathBuf,
    pycache: Option<PathBuf>,
}

impl WorkDir {
    /// Creates `%LOCALAPPDATA%\Spacewise\run\<uuid>\` (and, when `with_pycache`, a sibling empty
    /// `<uuid>.pyc` folder for `-X pycache_prefix`).
    ///
    /// # Errors
    /// `LOCALAPPDATA` missing or the folder cannot be created.
    pub fn create(host: &HostEnv, with_pycache: bool) -> Result<Self, ChildEnvError> {
        let base = run_dir(host)?;
        std::fs::create_dir_all(&base)?;
        let id = new_id();
        let path = base.join(&id);
        std::fs::create_dir(&path)?;
        let pycache = if with_pycache {
            let p = base.join(format!("{id}.pyc"));
            if let Err(e) = std::fs::create_dir(&p) {
                let _ = std::fs::remove_dir_all(&path);
                return Err(e.into());
            }
            Some(p)
        } else {
            None
        };
        Ok(Self { path, pycache })
    }

    /// The empty working directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The empty `pycache_prefix` folder, when requested.
    #[must_use]
    pub fn pycache(&self) -> Option<&Path> {
        self.pycache.as_deref()
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // Best effort: nothing useful can be done if the cleanup of our own folder fails.
        let _ = std::fs::remove_dir_all(&self.path);
        if let Some(p) = &self.pycache {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}

/// UUID-shaped identifier (version 4 layout) from std's randomly seeded hasher, the clock, the
/// process id and a counter. It only needs to be unique and unguessable enough for a folder name.
fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut parts = [0u64; 2];
    for part in &mut parts {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(nanos);
        h.write_u32(std::process::id());
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        *part = h.finish();
    }
    let hi = (parts[0] & 0xFFFF_FFFF_FFFF_0FFF) | 0x0000_0000_0000_4000;
    let lo = (parts[1] & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        hi >> 32,
        (hi >> 16) & 0xFFFF,
        hi & 0xFFFF,
        lo >> 48,
        lo & 0xFFFF_FFFF_FFFF
    )
}

/// Why an ancestor folder stops a launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Project config that could change the tool's version: the tool is "unknown version".
    UnknownVersion,
    /// `global.json` could select another .NET SDK: the rule is skipped.
    GlobalJson,
    /// The pnpm store is a link, or cannot be opened: it is not pruned.
    Store,
}

/// An ancestor folder holds configuration the child would pick up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    /// What kind of stop it is.
    pub kind: BlockKind,
    /// The offending file.
    pub path: PathBuf,
    /// Reason in the neutral text of `verify::reason` (it names the file).
    pub reason: String,
}

impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

fn exists(p: &Path) -> bool {
    // `symlink_metadata` also sees dangling links and never follows junctions.
    p.symlink_metadata().is_ok()
}

/// Project files that can change what `tool` runs, or what it cleans (F5-15 to F5-17): only the
/// ones that tool reads. A Yarn file says nothing to `uv` or `pip`.
const fn config_files(tool: ToolId) -> &'static [&'static str] {
    match tool {
        ToolId::Npm => &[".npmrc"],
        ToolId::Pnpm => &[
            ".npmrc",
            "pnpm-workspace.yaml",
            ".pnpmfile.cjs",
            ".pnpmfile.mjs",
        ],
        ToolId::Yarn => &[".npmrc", ".yarnrc", ".yarnrc.yml"],
        _ => &[],
    }
}

/// Largest `.yarnrc` of the profile that is read; a bigger one blocks.
const MAX_YARNRC_BYTES: u64 = 64 * 1024;

/// Whether the `.yarnrc` of `%USERPROFILE%` is harmless. Yarn 1 writes that file by itself (only
/// `lastUpdateCheck`), so its mere presence says nothing. Any other option blocks: it could launch
/// another program (`yarn-path`) or clean a folder the preview did not show (`cache-folder`). It is
/// a closed list of lines because Yarn reads the file again as YAML when its own grammar fails, and
/// YAML has more ways to hide a key (escapes, strings of several lines) than a filter can name.
fn profile_yarnrc_is_harmless(path: &Path) -> io::Result<bool> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_YARNRC_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_YARNRC_BYTES {
        return Ok(false);
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(false);
    };
    Ok(text.split(['\n', '\r']).map(str::trim).all(|line| {
        line.is_empty()
            || line.starts_with('#')
            || line
                .strip_prefix("lastUpdateCheck ")
                .is_some_and(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
    }))
}

fn blocked(kind: BlockKind, code: &str, file: &str, path: PathBuf) -> Blocked {
    let shown = path.display().to_string();
    let params = [("file", file), ("path", shown.as_str())];
    let reason = match code {
        "config_file" => make("config_file", &params),
        "config_global_json" => make("config_global_json", &params),
        "config_package_manager" => make("config_package_manager", &params),
        _ => make("config_unreadable", &params),
    };
    Blocked { kind, path, reason }
}

/// Folder that holds the per-launch working folders. Their ancestors are its own plus itself.
fn run_dir(host: &HostEnv) -> Result<PathBuf, ChildEnvError> {
    Ok(Path::new(host.required("LOCALAPPDATA")?)
        .join("Spacewise")
        .join("run"))
}

/// What [`check_ancestors`] would say about a launch of `tool` now, without creating its working
/// folder: the preview shows it before anything is confirmed.
#[must_use]
pub fn preview_block(tool: ToolId, host: &HostEnv) -> Option<Blocked> {
    let base = run_dir(host).ok()?;
    check_ancestors(&base, tool, host).err()
}

/// Walks `work_dir` and every ancestor up to the drive root (or the test floor) looking for the
/// configuration `tool` reads: see [`config_files`], `package.json` with `packageManager` for the
/// Node tools and `global.json` for `dotnet`. The exceptions are the user's own files in
/// `%USERPROFILE%`: `.npmrc`, and `.yarnrc` when [`profile_yarnrc_is_harmless`].
///
/// # Errors
/// [`Blocked`] with the reason and path of the first match.
pub fn check_ancestors(work_dir: &Path, tool: ToolId, host: &HostEnv) -> Result<(), Blocked> {
    let profile = host.var("USERPROFILE").map(|p| norm(Path::new(p)));
    let floor = host.ancestor_scan_floor.as_deref().map(norm);
    let files = config_files(tool);
    for dir in work_dir.ancestors() {
        let is_profile = profile.as_deref() == Some(norm(dir).as_str());
        if tool == ToolId::Dotnet {
            let p = dir.join("global.json");
            if exists(&p) {
                return Err(blocked(
                    BlockKind::GlobalJson,
                    "config_global_json",
                    "global.json",
                    p,
                ));
            }
        }
        for &name in files {
            if name == ".npmrc" && is_profile {
                continue;
            }
            let p = dir.join(name);
            if !exists(&p) {
                continue;
            }
            let code = if name == ".yarnrc" && is_profile {
                match profile_yarnrc_is_harmless(&p) {
                    Ok(true) => continue,
                    Ok(false) => "config_file",
                    Err(_) => "config_unreadable",
                }
            } else {
                "config_file"
            };
            return Err(blocked(BlockKind::UnknownVersion, code, name, p));
        }
        if !files.is_empty() {
            let pkg = dir.join("package.json");
            let code = match std::fs::read(&pkg) {
                Ok(bytes) if String::from_utf8_lossy(&bytes).contains("packageManager") => {
                    Some("config_package_manager")
                }
                Ok(_) => None,
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(_) => Some("config_unreadable"),
            };
            if let Some(code) = code {
                return Err(blocked(
                    BlockKind::UnknownVersion,
                    code,
                    "package.json",
                    pkg,
                ));
            }
        }
        if floor.as_deref() == Some(norm(dir).as_str()) {
            break;
        }
    }
    Ok(())
}
