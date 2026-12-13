//! Where `pip` can live on Windows (REQ-024, REQ-074, REQ-077).
//!
//! `pip` is never launched through `pip.exe`, `py.exe` or a Microsoft Store alias: what runs is
//! always an isolated `python.exe` with the verified `pip` package of a `site-packages` folder
//! ([`crate::command::LaunchForm::PythonPip`]). This module only lists, in order, the
//! `(python.exe, site-packages)` pairs worth trying; nothing here runs a program. The order:
//!
//! 1. `pip.exe` / `pip3.exe` in an absolute `PATH` directory: the installation it belongs to
//!    (`<install>\Scripts\pip.exe` → `<install>\python.exe`);
//! 2. when the `py` launcher is installed (`%WINDIR%\py.exe` or
//!    `%LOCALAPPDATA%\Programs\Python\Launcher\py.exe`), the interpreters it would pick: the ones
//!    registered under PEP 514 (`HKCU`, then `HKLM`, newest first). `py.exe` itself never runs;
//! 3. `python.exe` / `python3.exe` in an absolute `PATH` directory, skipping the Microsoft Store
//!    aliases of `%LOCALAPPDATA%\Microsoft\WindowsApps` (empty app execution aliases that open the
//!    Store);
//! 4. per-user installs `%LOCALAPPDATA%\Programs\Python\Python3*\python.exe`, newest first;
//! 5. the PEP 514 registrations, when step 2 did not already list them.
//!
//! For each interpreter, its own `Lib\site-packages` comes first and then the matching user
//! `site-packages` of a `pip install --user` (`%APPDATA%\Python\Python3XY\site-packages`, the
//! folder of `%APPDATA%\Python\Python3XY\Scripts\pip.exe`), matched by the interpreter's folder
//! name (`Python312`) or registry tag (`3.12`). Every pair still goes through the
//! verifier (signature, folder permissions, `pip` package file by file) before anything launches.

use std::path::{Path, PathBuf};

/// One interpreter registered under `Software\Python\PythonCore\<tag>` (PEP 514).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredPython {
    /// Registry tag, such as `3.12` or `3.12-32`.
    pub tag: String,
    /// Absolute path of its `python.exe` (`ExecutablePath`, or `InstallPath` + `python.exe`).
    pub exe: PathBuf,
}

/// Places outside `PATH` where Python installs are looked for. Filled from the host by
/// [`PythonHints::from_host`]; tests build it by hand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PythonHints {
    /// `%LOCALAPPDATA%`.
    pub local_app_data: Option<PathBuf>,
    /// `%APPDATA%`.
    pub app_data: Option<PathBuf>,
    /// `%WINDIR%`.
    pub windir: Option<PathBuf>,
    /// PEP 514 registrations, `HKCU` before `HKLM`, newest first inside each.
    pub registered: Vec<RegisteredPython>,
}

/// How a pair was found (for the logs and the tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// From `pip.exe`/`pip3.exe` on `PATH`.
    PipOnPath,
    /// From the PEP 514 registrations, because the `py` launcher is installed.
    PyLauncher,
    /// From `python.exe`/`python3.exe` on `PATH`.
    PythonOnPath,
    /// From `%LOCALAPPDATA%\Programs\Python\Python3*`.
    PerUser,
    /// From the PEP 514 registrations.
    Registry,
}

/// A `python.exe` and a `site-packages` folder to try, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipCandidate {
    /// Interpreter that would run.
    pub python: PathBuf,
    /// Folder that must hold `pip\__main__.py`.
    pub site: PathBuf,
    /// Step of the lookup that produced it.
    pub found: Found,
}

fn eq_ci(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn lower(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// `true` when `inner` is `outer` or below it (no case, either slash).
fn is_under(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (lower(inner), lower(outer));
    !o.is_empty() && (i == o || i.starts_with(&format!("{o}\\")))
}

impl PythonHints {
    /// `%LOCALAPPDATA%\Microsoft\WindowsApps`: the folder of the Store aliases.
    #[must_use]
    pub fn store_aliases(&self) -> Option<PathBuf> {
        self.local_app_data
            .as_ref()
            .map(|l| l.join("Microsoft").join("WindowsApps"))
    }

    /// The `py` launcher is installed in one of its usual places.
    #[must_use]
    pub fn has_py_launcher(&self) -> bool {
        let system = self.windir.as_ref().map(|w| w.join("py.exe"));
        let user = self.local_app_data.as_ref().map(|l| {
            l.join("Programs")
                .join("Python")
                .join("Launcher")
                .join("py.exe")
        });
        [system, user].into_iter().flatten().any(|p| p.is_file())
    }

    /// A Microsoft Store alias, or any empty file standing in for an executable: never a real
    /// interpreter. They live in `%LOCALAPPDATA%\Microsoft\WindowsApps` and open the Store.
    #[must_use]
    pub fn is_store_stub(&self, exe: &Path) -> bool {
        if self.store_aliases().is_some_and(|dir| is_under(exe, &dir)) {
            return true;
        }
        std::fs::symlink_metadata(exe).is_ok_and(|m| m.len() == 0)
    }
}

/// `Python312` → `(3, 12)`; `Python39-32` → `(3, 9)`. `None` for any other name.
#[must_use]
pub fn version_of_folder(name: &str) -> Option<(u32, u32)> {
    let rest = name.get(..6).filter(|p| eq_ci(p, "python"))?;
    let digits: String = name[rest.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let major = digits.get(..1)?.parse().ok()?;
    let minor = digits.get(1..).filter(|m| !m.is_empty())?.parse().ok()?;
    Some((major, minor))
}

/// `3.12` → `(3, 12)`; `3.12-32` → `(3, 12)`.
#[must_use]
pub fn version_of_tag(tag: &str) -> Option<(u32, u32)> {
    let (major, rest) = tag.split_once('.')?;
    let minor: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Folder name of the user `site-packages` of a registry tag: `3.12-32` → `Python312-32`.
#[must_use]
pub fn user_folder_of_tag(tag: &str) -> Option<String> {
    let (major, minor) = version_of_tag(tag)?;
    let suffix = tag.split_once('-').map(|(_, s)| format!("-{s}"));
    Some(format!(
        "Python{major}{minor}{}",
        suffix.unwrap_or_default()
    ))
}

/// Sorts PEP 514 registrations newest first, keeping the given order on ties.
pub fn sort_registered(list: &mut [RegisteredPython]) {
    list.sort_by_key(|r| std::cmp::Reverse(version_of_tag(&r.tag)));
}

struct Lister<'a> {
    hints: &'a PythonHints,
    excluded: &'a [PathBuf],
    out: Vec<PipCandidate>,
}

impl Lister<'_> {
    fn push(&mut self, python: &Path, site: PathBuf, found: Found) {
        if !python.is_absolute() || !site.is_absolute() {
            return;
        }
        // Never an interpreter of the current or the application's own directory.
        if let Some(dir) = python.parent()
            && self.excluded.iter().any(|e| lower(e) == lower(dir))
        {
            return;
        }
        let key = (lower(python), lower(&site));
        if self
            .out
            .iter()
            .any(|c| (lower(&c.python), lower(&c.site)) == key)
        {
            return;
        }
        self.out.push(PipCandidate {
            python: python.to_path_buf(),
            site,
            found,
        });
    }

    /// The interpreter with its own `site-packages`, then the matching user `site-packages`.
    fn interpreter(&mut self, python: &Path, user_folder: Option<String>, found: Found) {
        if !python.is_file() || self.hints.is_store_stub(python) {
            return;
        }
        let Some(dir) = python.parent() else {
            return;
        };
        self.push(python, dir.join("Lib").join("site-packages"), found);
        let folder = user_folder.or_else(|| {
            let name = name_of(dir);
            version_of_folder(&name).map(|_| name)
        });
        if let (Some(folder), Some(app_data)) = (folder, &self.hints.app_data) {
            let site = app_data.join("Python").join(folder).join("site-packages");
            self.push(python, site, found);
        }
    }

    fn registered(&mut self, found: Found) {
        for r in &self.hints.registered {
            self.interpreter(&r.exe, user_folder_of_tag(&r.tag), found);
        }
    }
}

/// The `(python.exe, site-packages)` pairs to try, in the order of the module documentation.
/// `path_dirs` are the absolute `PATH` directories the resolver kept; `excluded` the current and
/// the application's own directories. Only file existence is looked at.
#[must_use]
pub fn pip_candidates(
    path_dirs: &[PathBuf],
    hints: &PythonHints,
    excluded: &[PathBuf],
) -> Vec<PipCandidate> {
    let mut l = Lister {
        hints,
        excluded,
        out: Vec::new(),
    };
    // 1. pip.exe / pip3.exe on PATH, mapped back to the install it belongs to.
    for dir in path_dirs {
        for exe in ["pip.exe", "pip3.exe"] {
            let pip = dir.join(exe);
            if !pip.is_file() || hints.is_store_stub(&pip) || !eq_ci(&name_of(dir), "Scripts") {
                continue;
            }
            let Some(install) = dir.parent() else {
                continue;
            };
            let python = install.join("python.exe");
            // A `--user` pip (`%APPDATA%\Python\Python3XY\Scripts`) has no interpreter next to
            // it: its site-packages is paired with each interpreter of that version below.
            if python.is_file() {
                l.interpreter(&python, None, Found::PipOnPath);
            }
        }
    }
    // 2. The py launcher: the interpreters it would choose (it is never run).
    let launcher = hints.has_py_launcher();
    if launcher {
        l.registered(Found::PyLauncher);
    }
    // 3. python.exe / python3.exe on PATH, without the Store aliases.
    for dir in path_dirs {
        for exe in ["python.exe", "python3.exe"] {
            let python = dir.join(exe);
            if python.is_file() {
                l.interpreter(&python, None, Found::PythonOnPath);
            }
        }
    }
    // 4. Per-user installs.
    for python in per_user(hints) {
        l.interpreter(&python, None, Found::PerUser);
    }
    // 5. The registry, when the launcher step did not cover it.
    if !launcher {
        l.registered(Found::Registry);
    }
    l.out
}

/// `%LOCALAPPDATA%\Programs\Python\Python3*\python.exe` that exist, newest version first.
fn per_user(hints: &PythonHints) -> Vec<PathBuf> {
    let Some(local) = &hints.local_app_data else {
        return Vec::new();
    };
    let root = local.join("Programs").join("Python");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut found: Vec<((u32, u32), String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version = version_of_folder(&name)?;
            let python = e.path().join("python.exe");
            python.is_file().then_some((version, name, python))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, _, p)| p).collect()
}

/// PEP 514 registrations of this computer: `HKCU`, then `HKLM` (64-bit, then 32-bit view),
/// each newest first. Only `PythonCore`.
#[cfg(windows)]
#[must_use]
pub fn registered_from_system() -> Vec<RegisteredPython> {
    use crate::ffi::registry::{self, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let mut all = Vec::new();
    for (root, base) in [
        (HKEY_CURRENT_USER, r"Software\Python\PythonCore"),
        (HKEY_LOCAL_MACHINE, r"Software\Python\PythonCore"),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Python\PythonCore",
        ),
    ] {
        let mut hive: Vec<RegisteredPython> = registry::subkeys(root, base)
            .into_iter()
            .filter_map(|tag| {
                let key = format!(r"{base}\{tag}\InstallPath");
                let exe = registry::string(root, &key, "ExecutablePath")
                    .map(PathBuf::from)
                    .or_else(|| {
                        registry::string(root, &key, "")
                            .map(|d| PathBuf::from(d).join("python.exe"))
                    })?;
                exe.is_absolute().then_some(RegisteredPython { tag, exe })
            })
            .collect();
        sort_registered(&mut hive);
        all.extend(hive);
    }
    all
}

/// Without Windows there is no registry.
#[cfg(not(windows))]
#[must_use]
pub fn registered_from_system() -> Vec<RegisteredPython> {
    Vec::new()
}

impl PythonHints {
    /// The hints of this computer: the allowed host variables and the PEP 514 registrations.
    #[must_use]
    pub fn from_host(host: &crate::child_env::HostEnv) -> Self {
        let abs = |name: &str| {
            host.var(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        Self {
            local_app_data: abs("LOCALAPPDATA"),
            app_data: abs("APPDATA"),
            windir: abs("windir").or_else(|| abs("SystemRoot")),
            registered: registered_from_system(),
        }
    }
}
