//! Shared test support: compiles the fake tool once and builds simulated machines.
//! Included with `#[path]` by `tests/command.rs` and `tests/child_env.rs`.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use spacewise_cleaner::child_env::HostEnv;
use spacewise_cleaner::command::{
    ResolvedTool, Resolver, RunConfig, Runner, ToolVerifier, Verification, VerificationStatus,
};
use spacewise_testkit::env::TestEnv;

/// Compiles `main.rs` of the fake tool (once per test binary) and returns the `.exe`.
pub fn fake_exe() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-tool/main.rs");
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fake-tool");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("fake-tool.exe");
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
        let status = Command::new(rustc)
            .args(["--edition", "2021", "-O", "-o"])
            .arg(&exe)
            .arg(&src)
            .status()
            .expect("rustc must be available to compile the fake tool");
        assert!(status.success(), "fake tool did not compile");
        exe
    })
}

/// Copies the fake tool as `dir/name` (creating `dir`).
pub fn install(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let target = dir.join(name);
    std::fs::copy(fake_exe(), &target).unwrap();
    target
}

/// A simulated machine: fake profile, a `bin` folder for fake tools, and a hostile parent
/// environment that must never reach a child.
pub struct Machine {
    pub env: TestEnv,
    pub bin: PathBuf,
}

pub const HOSTILE: [(&str, &str); 16] = [
    ("NODE_OPTIONS", "--require x.js"),
    ("NODE_PATH", "C:\\evil\\modules"),
    ("npm_config_userconfig", "C:\\evil\\npmrc"),
    ("npm_config_globalconfig", "C:\\evil\\global"),
    ("npm_config_cache", "C:\\evil\\cache"),
    ("npm_config_prefix", "C:\\evil\\prefix"),
    ("npm_config_manage_package_manager_versions", "true"),
    ("DOTNET_STARTUP_HOOKS", "C:\\evil\\hook.dll"),
    ("DOTNET_ROOT", "C:\\evil\\dotnet"),
    ("COREPACK_HOME", "C:\\evil\\corepack"),
    ("COREPACK_ENABLE_AUTO_PIN", "1"),
    ("PYTHONPATH", "C:\\evil\\py"),
    ("PYTHONSTARTUP", "C:\\evil\\startup.py"),
    ("PYTHONHOME", "C:\\evil\\home"),
    ("YARN_IGNORE_PATH", "0"),
    ("COMSPEC", "C:\\evil\\cmd.exe"),
];

impl Machine {
    pub fn new() -> Self {
        let env = TestEnv::new();
        let bin = env.root().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        Self { env, bin }
    }

    pub fn system_root() -> String {
        std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned())
    }

    /// Full parent environment: fake profile, real `SystemRoot`, `PATH` and the hostile set.
    pub fn parent_vars(&self, path: &std::ffi::OsStr) -> Vec<(OsString, OsString)> {
        let mut vars: BTreeMap<OsString, OsString> = BTreeMap::new();
        for (k, v) in self.env.vars() {
            vars.insert(k.into(), v.into());
        }
        vars.insert("SystemRoot".into(), Self::system_root().into());
        vars.insert("SystemDrive".into(), "C:".into());
        vars.insert("windir".into(), Self::system_root().into());
        vars.insert("HOMEDRIVE".into(), "C:".into());
        vars.insert("HOMEPATH".into(), "\\Users\\user".into());
        vars.insert("PATH".into(), path.to_owned());
        for (k, v) in HOSTILE {
            vars.insert(k.into(), v.into());
        }
        vars.into_iter().collect()
    }

    /// Host environment whose ancestor scan stops at the simulated machine root.
    pub fn host(&self, path_dirs: &[&Path]) -> HostEnv {
        let path = std::env::join_paths(path_dirs).unwrap();
        HostEnv::from_vars(self.parent_vars(&path))
            .with_ancestor_scan_floor(self.env.root().to_path_buf())
    }

    pub fn local_app_data(&self) -> PathBuf {
        PathBuf::from(self.env.get("LOCALAPPDATA").unwrap())
    }

    pub fn run_dir(&self) -> PathBuf {
        self.local_app_data().join("Spacewise").join("run")
    }
}

/// Verifier that approves everything (stands in for T40).
pub struct Approve;

impl ToolVerifier for Approve {
    fn verify(&self, _tool: &ResolvedTool) -> Verification {
        Verification::of(VerificationStatus::Verified)
    }
}

/// Verifier with a fixed verdict.
pub struct Fixed(pub VerificationStatus);

impl ToolVerifier for Fixed {
    fn verify(&self, _tool: &ResolvedTool) -> Verification {
        Verification::of(self.0.clone())
    }
}

pub fn cfg() -> RunConfig {
    RunConfig {
        timeout: std::time::Duration::from_secs(60),
        max_time: std::time::Duration::from_secs(120),
        output_cap: 256 * 1024,
        lock_grace: spacewise_cleaner::command::LOCK_GRACE,
    }
}

pub fn runner<'a>(host: &'a HostEnv, verifier: &'a dyn ToolVerifier) -> Runner<'a> {
    Runner::new(
        host,
        Resolver::new(host.search_path(), &[]),
        verifier,
        cfg(),
    )
}

pub fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|i| (*i).to_owned()).collect()
}

/// Parsed output of the fake tool.
pub struct Dump {
    lines: Vec<String>,
}

impl Dump {
    pub fn parse(stdout: &str) -> Self {
        Self {
            lines: stdout.lines().map(str::to_owned).collect(),
        }
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        let prefix = format!("{key}:");
        self.lines
            .iter()
            .find_map(|l| l.strip_prefix(prefix.as_str()))
    }

    /// `argv[1..]` in order.
    pub fn args(&self) -> Vec<String> {
        let mut found: Vec<(usize, String)> = self
            .lines
            .iter()
            .filter_map(|l| l.strip_prefix("ARG:"))
            .filter_map(|rest| {
                let (i, v) = rest.split_once(':')?;
                Some((i.parse().ok()?, v.to_owned()))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, v)| v).collect()
    }

    /// Value of an environment variable of the child (case-insensitive name).
    pub fn env(&self, name: &str) -> Option<String> {
        self.lines.iter().find_map(|l| {
            let rest = l.strip_prefix("ENV:")?;
            let (k, v) = rest.split_once('=')?;
            k.eq_ignore_ascii_case(name).then(|| v.to_owned())
        })
    }

    pub fn env_names(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|l| l.strip_prefix("ENV:"))
            .filter_map(|rest| rest.split_once('=').map(|(k, _)| k.to_owned()))
            .collect()
    }
}
