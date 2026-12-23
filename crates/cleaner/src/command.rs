//! Executor of external-tool commands (REQ-024, REQ-074, REQ-077).
//!
//! Only tools of the compiled allow-list ([`ToolId`]) run, each with its own launch form:
//! a direct `.exe`, `node.exe` + the package's JS entry point, or an isolated `python.exe` for
//! `pip`. Tools are looked up by our own search over the absolute entries of `PATH` (never the
//! current or application directory, never `.cmd`/`.bat`/`.ps1`), so `cmd.exe` is never in the
//! chain. `pip` is also looked for in the Python installs outside `PATH`
//! ([`crate::python_lookup`]), still launched only as `python.exe`. The process gets a from-scratch environment and an empty working directory
//! ([`crate::child_env`]), no inherited handles, no window and a time limit.
//!
//! Verification (T40, [`crate::verify`]): the [`ToolVerifier`] passed to [`Runner::new`] decides
//! every launch. The executor refuses anything whose status is not
//! [`VerificationStatus::Verified`], launches the final paths the verifier resolved
//! ([`Verification::launch`]) and keeps [`Verification::hold`] (the executable and package files
//! opened with only `FILE_SHARE_READ`, REQ-074) alive until the child has finished.

use std::any::Any;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use spacewise_rules::model::ToolId;

use crate::child_env::{
    BlockKind, Blocked, ChildEnv, ChildEnvError, HostEnv, WorkDir, check_ancestors, preview_block,
};
use crate::live::LiveSink;
use crate::pnpm_store;
use crate::python_lookup::{PythonHints, pip_candidates};

/// Every tool of the allow-list.
pub const ALL_TOOLS: [ToolId; 7] = [
    ToolId::Uv,
    ToolId::Npm,
    ToolId::Pnpm,
    ToolId::Yarn,
    ToolId::Pip,
    ToolId::Dotnet,
    ToolId::CargoCache,
];

/// Fixed code given to `python.exe -c`: appends the verified `site-packages` (from
/// `SPACEWISE_PIP_SITE`, never from this text) at the END of `sys.path` and runs `pip`.
pub const PIP_BOOTSTRAP: &str = "import os,runpy,sys;sys.path.append(os.environ['SPACEWISE_PIP_SITE']);runpy.run_module('pip',run_name='__main__',alter_sys=True)";

/// Shown in previews where the per-launch `pycache_prefix` folder is not yet known.
pub const PYCACHE_PLACEHOLDER: &str = "<carpeta vacia propia>";

/// Name of a tool as written in rules.
#[must_use]
pub fn tool_name(tool: ToolId) -> &'static str {
    match tool {
        ToolId::Uv => "uv",
        ToolId::Npm => "npm",
        ToolId::Pnpm => "pnpm",
        ToolId::Yarn => "yarn",
        ToolId::Pip => "pip",
        ToolId::Dotnet => "dotnet",
        ToolId::CargoCache => "cargo-cache",
    }
}

/// Maps a program name to the allow-list. Anything else (including `ng`, `cmd`, `powershell`,
/// a path, or a name with an extension) is rejected.
///
/// # Errors
/// [`CommandError::Rejected`].
pub fn parse_program(name: &str) -> Result<ToolId, CommandError> {
    ALL_TOOLS
        .into_iter()
        .find(|t| tool_name(*t) == name)
        .ok_or_else(|| CommandError::Rejected(name.to_owned()))
}

/// How one candidate form of a tool is launched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchForm {
    /// `<exe_name>` found on `PATH`, run directly.
    Exe {
        /// File name, always ending in `.exe`.
        exe_name: &'static str,
    },
    /// `node.exe` + `node_modules\<package>\bin\<entry>` (no `.cmd` is read or run).
    NodeScript {
        /// npm package folder.
        package: &'static str,
        /// File inside `bin`.
        entry: &'static str,
    },
    /// `python.exe -I -S -B -X pycache_prefix=<empty> -c <fixed code>` with the `pip` package.
    PythonPip,
}

/// Launch forms of a tool, in order of preference.
#[must_use]
pub fn launch_forms(tool: ToolId) -> &'static [LaunchForm] {
    match tool {
        ToolId::Uv => &[LaunchForm::Exe { exe_name: "uv.exe" }],
        ToolId::Dotnet => &[LaunchForm::Exe {
            exe_name: "dotnet.exe",
        }],
        ToolId::CargoCache => &[LaunchForm::Exe {
            exe_name: "cargo-cache.exe",
        }],
        ToolId::Pnpm => &[
            LaunchForm::Exe {
                exe_name: "pnpm.exe",
            },
            LaunchForm::NodeScript {
                package: "pnpm",
                entry: "pnpm.cjs",
            },
            // pnpm 12 only ships an ES module entry point.
            LaunchForm::NodeScript {
                package: "pnpm",
                entry: "pnpm.mjs",
            },
        ],
        ToolId::Npm => &[LaunchForm::NodeScript {
            package: "npm",
            entry: "npm-cli.js",
        }],
        ToolId::Yarn => &[LaunchForm::NodeScript {
            package: "yarn",
            entry: "yarn.js",
        }],
        ToolId::Pip => &[LaunchForm::PythonPip],
    }
}

/// Our own `PATH` search.
#[derive(Debug, Clone)]
pub struct Resolver {
    dirs: Vec<PathBuf>,
    /// Directories never searched (the current one and the application's), canonical.
    excluded: Vec<PathBuf>,
    /// Default corepack home (`%LOCALAPPDATA%\node\corepack`), for corepack shims (REQ-074).
    corepack_home: Option<PathBuf>,
    /// Where Python installs live outside `PATH`, for `pip` ([`crate::python_lookup`]).
    python: PythonHints,
}

fn canon(p: &Path) -> PathBuf {
    strip_verbatim(&p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
}

fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

impl Resolver {
    /// Keeps only the absolute, non-empty entries of `path_var` that are not in `excluded`.
    #[must_use]
    pub fn new(path_var: &OsStr, excluded: &[PathBuf]) -> Self {
        let excluded: Vec<PathBuf> = excluded.iter().map(|p| canon(p)).collect();
        let dirs = std::env::split_paths(path_var)
            .filter(|p| !p.as_os_str().is_empty() && p.is_absolute())
            .filter(|p| {
                let c = canon(p);
                !excluded.iter().any(|e| same(e, &c))
            })
            .collect();
        Self {
            dirs,
            excluded,
            corepack_home: None,
            python: PythonHints::default(),
        }
    }

    /// Also looks for `pip` in the Python installs outside `PATH` that `hints` points to: the
    /// `py` launcher's registrations, per-user installs and `--user` site-packages
    /// ([`crate::python_lookup`]). Only `python.exe` is ever launched.
    #[must_use]
    pub fn with_python_hints(mut self, hints: PythonHints) -> Self {
        self.python = hints;
        self
    }

    /// Looks for the real `pnpm`/`yarn` package of a corepack shim under `home`
    /// (`%LOCALAPPDATA%\node\corepack`); corepack itself is never launched.
    #[must_use]
    pub fn with_corepack_home(mut self, home: PathBuf) -> Self {
        self.corepack_home = Some(home);
        self
    }

    /// Resolver for the real process: excludes the current directory and the application's own.
    #[must_use]
    pub fn from_host(host: &HostEnv) -> Self {
        let mut excluded = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            excluded.push(cwd);
        }
        if let Some(app) = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
        {
            excluded.push(app);
        }
        let me = Self::new(host.search_path(), &excluded)
            .with_python_hints(PythonHints::from_host(host));
        match host.var("LOCALAPPDATA") {
            Some(local) if Path::new(local).is_absolute() => {
                me.with_corepack_home(crate::verify::corepack::default_home(Path::new(local)))
            }
            _ => me,
        }
    }

    /// The directories that survive the filter, in `PATH` order.
    #[must_use]
    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// First `exe_name` found in the filtered directories. Only `.exe` names are ever asked
    /// for, so `.cmd`/`.bat`/`.ps1` can never be returned.
    #[must_use]
    pub fn find_exe(&self, exe_name: &str) -> Option<PathBuf> {
        debug_assert!(exe_name.to_ascii_lowercase().ends_with(".exe"));
        self.dirs
            .iter()
            .map(|d| d.join(exe_name))
            .find(|p| p.is_file())
    }
}

/// Where a Node tool's package was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOrigin {
    /// On `PATH` (next to `node.exe` or in a global npm folder), or not a package tool.
    Path,
    /// Corepack shim: the package comes from the corepack cache; `problem` says why it could
    /// not be found (then `script` is `None` and the tool stays «versión desconocida»).
    Corepack {
        /// Why the cached package is unusable.
        problem: Option<String>,
    },
}

/// A tool found on this machine, ready to be verified and launched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTool {
    /// Which tool.
    pub tool: ToolId,
    /// How it is launched.
    pub form: LaunchForm,
    /// Absolute path of the executable that is started.
    pub exe: PathBuf,
    /// Absolute path of the JS entry point (Node tools).
    pub script: Option<PathBuf>,
    /// Verified-later `site-packages` folder (`pip`).
    pub pip_site: Option<PathBuf>,
    /// Final folder of the executable: becomes the child's `PATH`.
    pub tool_dir: PathBuf,
    /// Where the package was found.
    pub origin: ToolOrigin,
}

/// The tool could not be found; the rule stays a guide with its `command` text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideReason(pub String);

fn dir_of(exe: &Path) -> PathBuf {
    let c = canon(exe);
    c.parent().map_or_else(|| c.clone(), Path::to_path_buf)
}

impl Resolver {
    /// Finds `tool` following its launch forms.
    ///
    /// # Errors
    /// [`GuideReason`] when no form can be satisfied.
    pub fn resolve(&self, tool: ToolId) -> Result<ResolvedTool, GuideReason> {
        for form in launch_forms(tool) {
            match *form {
                LaunchForm::Exe { exe_name } => {
                    if let Some(found) = self.find_exe(exe_name) {
                        let exe = canon(&found);
                        let tool_dir = dir_of(&exe);
                        return Ok(ResolvedTool {
                            tool,
                            form: *form,
                            exe,
                            script: None,
                            pip_site: None,
                            tool_dir,
                            origin: ToolOrigin::Path,
                        });
                    }
                }
                LaunchForm::NodeScript { package, entry } => {
                    let Some(node) = self.find_exe("node.exe") else {
                        continue;
                    };
                    let node = canon(&node);
                    let node_dir = dir_of(&node);
                    let rel = Path::new("node_modules")
                        .join(package)
                        .join("bin")
                        .join(entry);
                    let script = std::iter::once(node_dir.clone())
                        .chain(self.dirs.iter().cloned())
                        .map(|d| d.join(&rel))
                        .find(|p| p.is_file());
                    if let Some(script) = script {
                        return Ok(ResolvedTool {
                            tool,
                            form: *form,
                            exe: node,
                            script: Some(canon(&script)),
                            pip_site: None,
                            tool_dir: node_dir,
                            origin: ToolOrigin::Path,
                        });
                    }
                }
                LaunchForm::PythonPip => {
                    if let Some(found) = self.resolve_pip(*form) {
                        return Ok(found);
                    }
                }
            }
        }
        if let Some(found) = self.resolve_corepack(tool) {
            return Ok(found);
        }
        Err(GuideReason(if tool == ToolId::Pip {
            "`pip` was not found: no Python install on PATH, from the py launcher, in the \
             per-user folders or in the registry has the pip package"
                .to_owned()
        } else {
            format!(
                "`{}` was not found in an absolute PATH directory",
                tool_name(tool)
            )
        }))
    }
}

impl Resolver {
    /// [`Resolver::resolve`] for this very call: when `argv` names a pnpm store, the pnpm that
    /// reads its format (REQ-012). The active one if it does, or another one that corepack has.
    ///
    /// # Errors
    /// [`GuideReason`] when the tool, or a version of it that fits, is not here.
    pub fn resolve_for(&self, tool: ToolId, argv: &[String]) -> Result<ResolvedTool, GuideReason> {
        let found = self.resolve(tool)?;
        let Some(wanted) = pnpm_store::missing(tool, argv) else {
            return Ok(found);
        };
        let Some((_, format)) = pnpm_store::store_of(tool, argv) else {
            return Err(GuideReason(format!(
                "no known pnpm reads this store: {wanted}"
            )));
        };
        // A pnpm of unknown version could work in another folder: it is never used here.
        if package_major(&found).is_some_and(|major| pnpm_store::reads(major, format)) {
            return Ok(found);
        }
        let script = self.corepack_home.as_ref().and_then(|home| {
            crate::verify::corepack::locate_major(home, "pnpm", |m| pnpm_store::reads(m, format))
        });
        let Some(script) = script else {
            return Err(GuideReason(format!(
                "`{wanted}` was not found, and the active pnpm does not read this store"
            )));
        };
        let node = self
            .find_exe("node.exe")
            .ok_or_else(|| GuideReason("`node` was not found".to_owned()))?;
        let node = canon(&node);
        Ok(ResolvedTool {
            tool,
            form: LaunchForm::NodeScript {
                package: "pnpm",
                entry: "pnpm.cjs",
            },
            tool_dir: dir_of(&node),
            exe: node,
            script: Some(canon(&script)),
            pip_site: None,
            origin: ToolOrigin::Corepack { problem: None },
        })
    }

    /// The first `python.exe` + `site-packages` pair, in the order of [`crate::python_lookup`],
    /// whose `site-packages` holds the `pip` package. Only file existence is checked here; the
    /// verifier decides whether it may run.
    fn resolve_pip(&self, form: LaunchForm) -> Option<ResolvedTool> {
        pip_candidates(&self.dirs, &self.python, &self.excluded)
            .into_iter()
            .find_map(|c| {
                if !c.site.join("pip").join("__main__.py").is_file() {
                    return None;
                }
                let exe = canon(&c.python);
                let tool_dir = dir_of(&exe);
                // Never the current or the application's own directory, whatever led here.
                if self.excluded.iter().any(|e| same(e, &tool_dir)) {
                    return None;
                }
                Some(ResolvedTool {
                    tool: ToolId::Pip,
                    form,
                    exe,
                    script: None,
                    pip_site: Some(canon(&c.site)),
                    tool_dir,
                    origin: ToolOrigin::Path,
                })
            })
    }

    /// `pnpm`/`yarn` as corepack shims next to `node.exe`: the real package from the cache.
    fn resolve_corepack(&self, tool: ToolId) -> Option<ResolvedTool> {
        let (package, entry) = match tool {
            ToolId::Pnpm => ("pnpm", "pnpm.cjs"),
            ToolId::Yarn => ("yarn", "yarn.js"),
            _ => return None,
        };
        let home = self.corepack_home.as_ref()?;
        let node = canon(&self.find_exe("node.exe")?);
        let node_dir = dir_of(&node);
        if !crate::verify::corepack::is_shim(&node_dir, package) {
            return None;
        }
        let (script, problem) = match crate::verify::corepack::locate(home, package) {
            Ok(found) => (Some(canon(&found.script)), None),
            Err(p) => (None, Some(p)),
        };
        Some(ResolvedTool {
            tool,
            form: LaunchForm::NodeScript { package, entry },
            exe: node,
            script,
            pip_site: None,
            tool_dir: node_dir,
            origin: ToolOrigin::Corepack { problem },
        })
    }
}

/// Major version in the `package.json` of a Node tool, or next to a standalone `.exe` (the
/// `@pnpm/exe` package). It only chooses between versions: what
/// the package really is, the verifier says.
fn package_major(tool: &ResolvedTool) -> Option<u32> {
    let root = match &tool.script {
        Some(script) => script.parent()?.parent()?,
        None => tool.exe.parent()?,
    };
    let mut bytes = Vec::new();
    std::fs::File::open(root.join("package.json"))
        .ok()?
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    crate::verify::corepack::major_of(json.get("version")?.as_str()?)
}

/// State of the verification of REQ-073 to REQ-076, filled by the verifier (T40).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationStatus {
    /// No verifier has looked at the tool yet. Never allowed to run.
    NotVerified,
    /// Passed the verification.
    Verified,
    /// Version or identity could not be established.
    Unknown {
        /// Why.
        reason: String,
    },
    /// Failed the verification.
    Untrusted {
        /// Why.
        reason: String,
    },
}

impl VerificationStatus {
    /// Only `Verified` lets a launch go ahead.
    #[must_use]
    pub fn allows_run(&self) -> bool {
        matches!(self, Self::Verified)
    }
}

/// Result of [`ToolVerifier::verify`].
pub struct Verification {
    /// Verdict.
    pub status: VerificationStatus,
    /// Anything the verifier must keep alive until the child exits (REQ-074: handles open with
    /// only `FILE_SHARE_READ`). Dropped by the executor after the child finishes.
    pub hold: Option<Box<dyn Any + Send>>,
    /// SHA-256 shown and approved for «versión desconocida» and written to the operations log:
    /// the executable's, or for package tools the hash of executable + canonical package list.
    pub sha256: Option<String>,
    /// The tool with the final paths resolved on the held handles: what is launched.
    pub launch: Option<ResolvedTool>,
    /// `Verified` comes from a manual approval of this exact hash (REQ-076).
    pub approved_by_user: bool,
    /// Second pass run after the child exits, while the hold is still alive (REQ-074, H7): the
    /// handles do not stop NEW files from appearing inside the package, so it walks the package
    /// again and returns the reason if something is not as verified.
    pub post_check: Option<PostCheck>,
}

/// Re-checks a verified package after the child exited; `Some(reason)` when it no longer matches.
pub type PostCheck = Box<dyn Fn() -> Option<String> + Send + Sync>;

impl Verification {
    /// A verdict with nothing to hold.
    #[must_use]
    pub fn of(status: VerificationStatus) -> Self {
        Self {
            status,
            hold: None,
            sha256: None,
            launch: None,
            approved_by_user: false,
            post_check: None,
        }
    }

    /// What is launched: the verifier's final paths when they belong to the same tool and form,
    /// otherwise `resolved`.
    #[must_use]
    pub fn target<'t>(&'t self, resolved: &'t ResolvedTool) -> &'t ResolvedTool {
        match &self.launch {
            Some(l) if l.tool == resolved.tool && l.form == resolved.form => l,
            _ => resolved,
        }
    }
}

/// Extension point for the verifier of T40.
pub trait ToolVerifier {
    /// Verifies the resolved tool (executable, JS package or `pip` package).
    fn verify(&self, tool: &ResolvedTool) -> Verification;
}

/// Default verifier of T16: verifies nothing, so nothing runs until T40 replaces it.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoVerifier;

impl ToolVerifier for NoVerifier {
    fn verify(&self, _tool: &ResolvedTool) -> Verification {
        Verification::of(VerificationStatus::NotVerified)
    }
}

/// Errors of the executor.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    /// The program is not in the allow-list.
    #[error("program `{0}` is not in the allow-list")]
    Rejected(String),
    /// An argument is empty or has control characters.
    #[error("invalid argument: {0}")]
    BadArgument(String),
    /// The tool is not installed: the rule stays a guide.
    #[error("tool not found, the rule stays a guide: {}", .0.0)]
    Guide(GuideReason),
    /// The verifier did not approve the tool.
    #[error("tool is not verified: {0:?}")]
    NotVerified(VerificationStatus),
    /// The hash of what would launch differs from the one the preview showed (REQ-076, T17).
    #[error("the tool changed since the preview: not launched")]
    HashChanged {
        /// SHA-256 saved in the stored plan.
        planned: Option<String>,
        /// SHA-256 found now.
        found: Option<String>,
    },
    /// The launch relies on a manual approval and this run does not accept one (unattended).
    #[error("manual approval is not valid in an unattended run")]
    ManualApprovalNotAllowed,
    /// An ancestor folder holds configuration the tool would pick up.
    #[error("skipped: {0}")]
    Blocked(Blocked),
    /// Environment or working directory problem.
    #[error(transparent)]
    Env(#[from] ChildEnvError),
    /// The process could not be started or waited for.
    #[error("process error: {0}")]
    Io(#[from] std::io::Error),
    /// The tool kept waiting for another program to release its cache and was stopped.
    #[error("`{tool}` waits for another program to release its cache: {said}")]
    InUse {
        /// Tool name (`uv`, `cargo-cache`...).
        tool: String,
        /// The last line the tool printed about the wait.
        said: String,
    },
    /// The person stopped the cleanup while the tool ran; its process tree was ended.
    #[error("stopped by the user while it ran")]
    Cancelled,
}

impl CommandError {
    /// The `.NET` rule is skipped (not "unknown version") when `global.json` is found.
    #[must_use]
    pub fn is_global_json_skip(&self) -> bool {
        matches!(self, Self::Blocked(b) if b.kind == BlockKind::GlobalJson)
    }
}

/// Time and output limits of a launch.
#[derive(Debug, Clone, Copy)]
pub struct RunConfig {
    /// Maximum time without any activity (CPU or file operations); afterwards the process tree is
    /// killed. A tool that works is not cut (0.4.2).
    pub timeout: Duration,
    /// Maximum run time in all, for a tool that never ends by itself.
    pub max_time: Duration,
    /// Maximum bytes kept of each of `stdout` and `stderr`.
    pub output_cap: usize,
    /// How long a tool may wait on another program's lock before it is stopped.
    pub lock_grace: Duration,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(15 * 60),
            max_time: Duration::from_secs(2 * 60 * 60),
            output_cap: 64 * 1024,
            lock_grace: LOCK_GRACE,
        }
    }
}

/// What a stored plan expects at launch time (T17).
#[derive(Clone)]
pub struct RunExpectation<'a> {
    /// SHA-256 the preview showed (`None` when it showed none). The launch compares it with
    /// the one the verifier computes now and does not start the process if they differ.
    pub sha256: Option<String>,
    /// A launch that rests on a manual approval of an unknown version is valid. Never in an
    /// unattended run (REQ-076).
    pub allow_manual_approval: bool,
    /// Stopping the cleanup ends the running tool at once (0.4.1), not after it finishes.
    pub cancel: Option<crate::engine::CancelToken>,
    /// Hears what the tool prints while it runs (0.4.2).
    pub live: Option<&'a LiveSink<'a>>,
}

/// Lowercase text tools print while they wait for a lock another process holds: uv 0.9+ (`Cache
/// is currently in-use, waiting for other uv processes to finish`, seen on a real machine with
/// two `uvx` MCP servers open), older uv (`Waiting to acquire lock…`), cargo (`Blocking waiting
/// for file lock…`).
pub const LOCK_WAIT_MARKERS: &[&str] = &[
    "is currently in-use",
    "waiting for other",
    "waiting for another",
    "waiting to acquire",
    "blocking waiting for file lock",
    "waiting for lock",
    "waiting for file lock",
];

/// How long a tool may wait on another program's lock before it is stopped.
pub const LOCK_GRACE: Duration = Duration::from_secs(10);

/// Last line of `text` that names a wait, trimmed, for the message to the person.
fn lock_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|l| {
            let lower = l.to_ascii_lowercase();
            LOCK_WAIT_MARKERS.iter().any(|m| lower.contains(m))
        })
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect()
}

/// What the preview shows (REQ-024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// Tool.
    pub tool: ToolId,
    /// Absolute path of the executable.
    pub exe: PathBuf,
    /// Absolute path of the JS entry point, if any.
    pub script: Option<PathBuf>,
    /// Exact command line (quoted as it is passed to the process).
    pub command_line: String,
    /// The same command for a person to paste in PowerShell (0.4.1): never `command_line`, whose
    /// pip form needs an environment only the app sets.
    pub manual_line: String,
    /// Verification state at preview time.
    pub verification: VerificationStatus,
    /// SHA-256 of the verified subject (see [`Verification::sha256`]).
    pub sha256: Option<String>,
    /// A configuration file that would stop the launch now, with its reason. The check is made
    /// again when the command runs.
    pub blocked: Option<Blocked>,
}

/// Result of a preview.
// Built once per rule of a preview and moved at once: boxing it would only add an allocation.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    /// The tool is installed.
    Ready(LaunchPlan),
    /// The tool is missing: show the rule as a guide.
    Guide(GuideReason),
}

/// Result of one finished launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    /// Exit code, `None` if unreadable.
    pub exit_code: Option<u32>,
    /// The time limit expired and the process tree was killed.
    pub timed_out: bool,
    /// Captured `stdout` (lossy UTF-8, capped).
    pub stdout: String,
    /// Captured `stderr` (lossy UTF-8, capped).
    pub stderr: String,
    /// An output stream was cut at the cap.
    pub truncated: bool,
    /// SHA-256 of what was launched, for the operations log (REQ-076).
    pub sha256: Option<String>,
    /// The launch relied on a manual approval of that hash.
    pub approved_by_user: bool,
    /// After the child exited, a second pass over the verified package found something that was
    /// not there at verification (REQ-074, H7): the run is untrusted a posteriori, with the reason.
    pub untrusted_after: Option<String>,
}

/// Checks the fixed arguments: non-empty, no `NUL`, no line breaks.
///
/// # Errors
/// [`CommandError::BadArgument`].
pub fn validate_argv(argv: &[String]) -> Result<(), CommandError> {
    for a in argv {
        if a.is_empty() || a.chars().any(|c| c == '\0' || c == '\r' || c == '\n') {
            return Err(CommandError::BadArgument(format!("{a:?}")));
        }
    }
    Ok(())
}

/// Quotes one argument following the `CommandLineToArgvW` / MSVCRT rules, so the child parses
/// back exactly `arg` and nothing can split into extra arguments.
#[must_use]
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Arguments after the executable for `resolved` and the fixed `argv`.
#[must_use]
pub fn build_args(resolved: &ResolvedTool, argv: &[String], pycache: &str) -> Vec<String> {
    let mut args = Vec::new();
    match resolved.form {
        LaunchForm::Exe { .. } => {}
        LaunchForm::NodeScript { .. } => {
            if let Some(s) = &resolved.script {
                args.push(s.to_string_lossy().into_owned());
            }
        }
        LaunchForm::PythonPip => {
            for a in ["-I", "-S", "-B", "-X"] {
                args.push(a.to_owned());
            }
            args.push(format!("pycache_prefix={pycache}"));
            args.push("-c".to_owned());
            args.push(PIP_BOOTSTRAP.to_owned());
        }
    }
    args.extend(argv.iter().cloned());
    args
}

/// `pip` from the user's site with `-I` on, for a line to paste: no spaces nor double quotes, so
/// both PowerShell 5 and 7 hand it to Python as one word.
pub const USER_PIP_BOOTSTRAP: &str = "__import__('sys').path.append(__import__('site').getusersitepackages());__import__('runpy').run_module('pip',run_name='__main__',alter_sys=True)";

/// One PowerShell word: bare when it only has safe characters, else in single quotes.
fn ps_word(word: &str) -> String {
    // `@` first would splat a variable; the rest of the set means nothing to PowerShell.
    let safe = !word.is_empty()
        && !word.starts_with('@')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./\\:=@".contains(c));
    if safe {
        word.to_owned()
    } else {
        format!("'{}'", ps_quoted(word))
    }
}

/// `text` for the inside of a PowerShell single-quoted string. PowerShell also closes one with the
/// typographic single quotes (U+2018 to U+201B), which a file name can hold: each one is doubled,
/// as `'` is, so the string never ends early.
fn ps_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out
}

/// The command of `resolved` with `argv` as a person pastes it in PowerShell (0.4.1): the call
/// operator and the quoted path, then `node <script>` or `python -m pip` as the tool needs.
#[must_use]
pub fn manual_line(resolved: &ResolvedTool, argv: &[String]) -> String {
    let exe = resolved.exe.to_string_lossy();
    let mut line = format!("& '{}'", ps_quoted(&exe));
    match resolved.form {
        LaunchForm::Exe { .. } => {}
        LaunchForm::NodeScript { .. } => {
            if let Some(script) = &resolved.script {
                line.push(' ');
                line.push_str(&format!("'{}'", ps_quoted(&script.to_string_lossy())));
            }
        }
        // `-I`, as when the app runs it: no module of the current folder is taken for pip. A pip
        // installed with `--user` lives in the user's site, which `-I` leaves out: the line adds
        // it at the end of the path itself, never through the app's environment.
        LaunchForm::PythonPip => {
            let own = resolved
                .exe
                .parent()
                .map(|dir| dir.join("Lib").join("site-packages"));
            let in_own = match (&resolved.pip_site, own) {
                (Some(site), Some(own)) => same(site, &own),
                _ => true,
            };
            if in_own {
                line.push_str(" -I -m pip");
            } else {
                line.push_str(&format!(" -I -c '{}'", ps_quoted(USER_PIP_BOOTSTRAP)));
            }
        }
    }
    for a in argv {
        line.push(' ');
        line.push_str(&ps_word(a));
    }
    line
}

/// Full command line: quoted executable path followed by the quoted arguments.
#[must_use]
pub fn command_line(exe: &Path, args: &[String]) -> String {
    let mut line = quote_arg(&exe.to_string_lossy());
    for a in args {
        line.push(' ');
        line.push_str(&quote_arg(a));
    }
    line
}

/// Resolves, previews and runs allow-listed tools.
pub struct Runner<'a> {
    host: &'a HostEnv,
    resolver: Resolver,
    verifier: &'a dyn ToolVerifier,
    config: RunConfig,
}

impl<'a> Runner<'a> {
    /// A runner over `host` using `resolver` and `verifier`.
    #[must_use]
    pub fn new(
        host: &'a HostEnv,
        resolver: Resolver,
        verifier: &'a dyn ToolVerifier,
        config: RunConfig,
    ) -> Self {
        Self {
            host,
            resolver,
            verifier,
            config,
        }
    }

    /// Builds the preview without running anything.
    ///
    /// # Errors
    /// Program not in the allow-list or a bad argument.
    pub fn preview(&self, program: &str, argv: &[String]) -> Result<Preview, CommandError> {
        let tool = parse_program(program)?;
        validate_argv(argv)?;
        match self.resolver.resolve_for(tool, argv) {
            Err(g) => Ok(Preview::Guide(g)),
            Ok(resolved) => {
                let verification = self.verifier.verify(&resolved);
                let target = verification.target(&resolved).clone();
                let args = build_args(&target, argv, PYCACHE_PLACEHOLDER);
                Ok(Preview::Ready(LaunchPlan {
                    tool,
                    command_line: command_line(&target.exe, &args),
                    manual_line: manual_line(&target, argv),
                    exe: target.exe,
                    script: target.script,
                    verification: verification.status,
                    sha256: verification.sha256,
                    blocked: preview_block(tool, self.host).or_else(|| {
                        let (store, _) = pnpm_store::store_of(tool, argv)?;
                        pnpm_store::check(store).err()
                    }),
                }))
            }
        }
    }

    /// Runs `program` with the fixed `argv`.
    ///
    /// # Errors
    /// Rejected program, bad argument, tool missing, not verified, blocked by an ancestor
    /// folder, environment failure or process failure.
    pub fn run(&self, program: &str, argv: &[String]) -> Result<RunOutcome, CommandError> {
        self.run_inner(program, argv, None)
    }

    /// Like [`Runner::run`], for a stored plan: the process only starts when the verifier's
    /// SHA-256 now equals `expect.sha256` (the one the preview showed) and a manual approval is
    /// accepted only when `expect.allow_manual_approval` (REQ-076, T17).
    ///
    /// # Errors
    /// Those of [`Runner::run`], plus [`CommandError::HashChanged`] and
    /// [`CommandError::ManualApprovalNotAllowed`].
    pub fn run_expecting(
        &self,
        program: &str,
        argv: &[String],
        expect: &RunExpectation<'_>,
    ) -> Result<RunOutcome, CommandError> {
        self.run_inner(program, argv, Some(expect))
    }

    fn run_inner(
        &self,
        program: &str,
        argv: &[String],
        expect: Option<&RunExpectation<'_>>,
    ) -> Result<RunOutcome, CommandError> {
        let tool = parse_program(program)?;
        validate_argv(argv)?;
        let resolved = self
            .resolver
            .resolve_for(tool, argv)
            .map_err(CommandError::Guide)?;
        let verification = self.verifier.verify(&resolved);
        if !verification.status.allows_run() {
            return Err(CommandError::NotVerified(verification.status));
        }
        if let Some(expect) = expect {
            if verification.sha256 != expect.sha256 {
                return Err(CommandError::HashChanged {
                    planned: expect.sha256.clone(),
                    found: verification.sha256.clone(),
                });
            }
            if verification.approved_by_user && !expect.allow_manual_approval {
                return Err(CommandError::ManualApprovalNotAllowed);
            }
        }
        let resolved = verification.target(&resolved).clone();
        if matches!(resolved.form, LaunchForm::NodeScript { .. }) && resolved.script.is_none() {
            let reason = match &resolved.origin {
                ToolOrigin::Corepack { problem: Some(p) } => p.clone(),
                _ => crate::verify::reason::make("no_js_entry", &[]),
            };
            return Err(CommandError::NotVerified(VerificationStatus::Unknown {
                reason,
            }));
        }
        let work = WorkDir::create(self.host, resolved.form == LaunchForm::PythonPip)?;
        check_ancestors(work.path(), tool, self.host).map_err(CommandError::Blocked)?;
        let store = pnpm_store::store_of(tool, argv)
            .map(|(store, _)| pnpm_store::hold(store))
            .transpose()
            .map_err(CommandError::Blocked)?;
        let env = ChildEnv::build(
            tool,
            self.host,
            &resolved.tool_dir,
            resolved.pip_site.as_deref(),
        )?;
        let pycache = work
            .pycache()
            .map_or_else(OsString::new, |p| p.as_os_str().to_owned())
            .to_string_lossy()
            .into_owned();
        let args = build_args(&resolved, argv, &pycache);
        let line = command_line(&resolved.exe, &args);
        let cancel = expect.and_then(|e| e.cancel.as_ref());
        // Checking the tool can take a while: «Stop» meanwhile means it never starts.
        if cancel.is_some_and(crate::engine::CancelToken::is_cancelled) {
            return Err(CommandError::Cancelled);
        }
        let mut outcome = launch(
            &resolved.exe,
            &line,
            &env,
            work.path(),
            &self.config,
            tool_name(tool),
            (
                cancel.map(crate::engine::CancelToken::flag),
                expect.and_then(|e| e.live),
            ),
        )?;
        outcome.sha256.clone_from(&verification.sha256);
        outcome.approved_by_user = verification.approved_by_user;
        // The handles do not stop new files: look again while they are still held (H7).
        outcome.untrusted_after = verification.post_check.as_ref().and_then(|check| check());
        // The verifier's hold and the working folder end only after the child is gone.
        drop(verification.hold);
        drop(store);
        drop(work);
        Ok(outcome)
    }
}

#[cfg(windows)]
fn launch(
    exe: &Path,
    line: &str,
    env: &ChildEnv,
    cwd: &Path,
    cfg: &RunConfig,
    tool: &str,
    (cancel, live): (
        Option<&std::sync::atomic::AtomicBool>,
        Option<&LiveSink<'_>>,
    ),
) -> Result<RunOutcome, CommandError> {
    use crate::ffi::process::{Stopped, Watch};
    let raw = crate::ffi::process::spawn_capture(
        exe,
        line,
        &env.to_block(),
        cwd,
        cfg.timeout,
        cfg.output_cap,
        &Watch {
            cancel,
            lock_markers: LOCK_WAIT_MARKERS,
            lock_grace: cfg.lock_grace,
            max_time: cfg.max_time,
            live,
        },
    )?;
    match raw.stopped {
        Some(Stopped::Cancelled) => return Err(CommandError::Cancelled),
        Some(Stopped::InUse) => {
            let text = [raw.stderr.as_slice(), raw.stdout.as_slice()].concat();
            return Err(CommandError::InUse {
                tool: tool.to_owned(),
                said: lock_line(&String::from_utf8_lossy(&text)),
            });
        }
        None => {}
    }
    Ok(RunOutcome {
        exit_code: raw.exit_code,
        timed_out: raw.timed_out,
        stdout: String::from_utf8_lossy(&raw.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&raw.stderr).into_owned(),
        truncated: raw.stdout_truncated || raw.stderr_truncated,
        sha256: None,
        approved_by_user: false,
        untrusted_after: None,
    })
}

#[cfg(not(windows))]
fn launch(
    _exe: &Path,
    _line: &str,
    _env: &ChildEnv,
    _cwd: &Path,
    _cfg: &RunConfig,
    _tool: &str,
    _watch: (
        Option<&std::sync::atomic::AtomicBool>,
        Option<&LiveSink<'_>>,
    ),
) -> Result<RunOutcome, CommandError> {
    Err(CommandError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "external tools only run on Windows",
    )))
}

#[cfg(test)]
mod ps_tests {
    use std::path::PathBuf;

    use super::{
        LaunchForm, ResolvedTool, ToolId, ToolOrigin, USER_PIP_BOOTSTRAP, manual_line, ps_quoted,
        ps_word,
    };

    fn pip_at(site: &str) -> ResolvedTool {
        ResolvedTool {
            tool: ToolId::Pip,
            form: LaunchForm::PythonPip,
            exe: PathBuf::from(r"C:\Python312\python.exe"),
            script: None,
            pip_site: Some(PathBuf::from(site)),
            tool_dir: PathBuf::from(r"C:\Python312"),
            origin: ToolOrigin::Path,
        }
    }

    /// A pip installed with `--user` lives outside what `-I` lets Python see (found by the result
    /// review of 0.4.1): the line adds the user's site itself, without the app's environment.
    #[test]
    fn the_pip_line_finds_a_pip_installed_with_user() {
        let argv = ["cache".to_owned(), "purge".to_owned()];
        let own = manual_line(&pip_at(r"c:\python312\Lib\site-packages\"), &argv);
        assert_eq!(own, r"& 'C:\Python312\python.exe' -I -m pip cache purge");
        let user = manual_line(
            &pip_at(r"C:\Users\user\AppData\Roaming\Python\Python312\site-packages"),
            &argv,
        );
        assert_eq!(
            user,
            format!(
                "& 'C:\\Python312\\python.exe' -I -c '{}' cache purge",
                USER_PIP_BOOTSTRAP.replace('\'', "''")
            )
        );
        assert!(!user.contains("SPACEWISE") && !USER_PIP_BOOTSTRAP.contains([' ', '"']));
    }

    #[test]
    fn a_pasted_word_never_ends_its_quotes_early() {
        assert_eq!(ps_word("store"), "store");
        assert_eq!(ps_word("--force"), "--force");
        // `@x` alone would splat a variable.
        assert_eq!(ps_word("@scope/pkg"), "'@scope/pkg'");
        assert_eq!(ps_word("a b"), "'a b'");
        assert_eq!(ps_word("O'Neil"), "'O''Neil'");
        // PowerShell closes a single-quoted string with these too.
        assert_eq!(ps_quoted("O\u{2019}Neil; rm"), "O\u{2019}\u{2019}Neil; rm");
        assert_eq!(
            ps_quoted("\u{2018}\u{201A}\u{201B}"),
            "\u{2018}\u{2018}\u{201A}\u{201A}\u{201B}\u{201B}"
        );
    }
}
