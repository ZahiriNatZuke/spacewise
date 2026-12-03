//! Automatic detection of the markers `{Projects}` and `{SteamLibrary}`, and of whether the tool
//! each one stands for is installed at all (REQ-020).
//!
//! Detection only proposes a value; [`crate::resolve::Resolver`] validates it, and a value the
//! user configured always wins over the detected one. The file system is reached through
//! [`Probe`] so tests inject a fake machine.

use std::collections::{BTreeMap, BTreeSet};

use crate::normalize::normalize_basic;
use crate::pattern::Marker;
use crate::protected::EnvSource;

/// Largest `libraryfolders.vdf` that is read.
pub const MAX_VDF_BYTES: usize = 1024 * 1024;

/// Read-only view of the file system used for detection and for checking marker values.
pub trait Probe {
    fn dir_exists(&self, path: &str) -> bool;
    /// Text of a file, or `None` if it is missing, unreadable, not UTF-8 or larger than `max`.
    fn read_text(&self, path: &str, max: usize) -> Option<String>;
    /// Whether a regular file exists.
    fn file_exists(&self, _path: &str) -> bool {
        false
    }
    /// Names of the sub-folders of `path` (at most `max`, in no particular order).
    fn list_dirs(&self, _path: &str, _max: usize) -> Vec<String> {
        Vec::new()
    }
    /// Letters of the fixed (non-removable, non-network) drives, upper case.
    fn fixed_drives(&self) -> Vec<char> {
        Vec::new()
    }
    /// `SteamPath` of `HKCU\Software\Valve\Steam`, if the key exists.
    fn steam_registry_path(&self) -> Option<String> {
        None
    }
}

/// The real file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealProbe;

impl Probe for RealProbe {
    fn dir_exists(&self, path: &str) -> bool {
        std::fs::metadata(path).is_ok_and(|m| m.is_dir())
    }

    fn read_text(&self, path: &str, max: usize) -> Option<String> {
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > max as u64 {
            return None;
        }
        std::fs::read_to_string(path).ok()
    }

    fn file_exists(&self, path: &str) -> bool {
        std::fs::metadata(path).is_ok_and(|m| m.is_file())
    }

    fn list_dirs(&self, path: &str, max: usize) -> Vec<String> {
        let Ok(read) = std::fs::read_dir(path) else {
            return Vec::new();
        };
        read.filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
            .filter_map(|e| e.file_name().into_string().ok())
            .take(max)
            .collect()
    }

    fn fixed_drives(&self) -> Vec<char> {
        spacewise_scanner::volumes::enumerate()
            .into_iter()
            .filter(|v| v.class == spacewise_scanner::volumes::VolumeClass::Fixed)
            .map(|v| v.letter.to_ascii_uppercase())
            .collect()
    }

    fn steam_registry_path(&self) -> Option<String> {
        #[cfg(windows)]
        {
            crate::ffi::system::steam_registry_path()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
}

/// Library folders listed in a Steam `libraryfolders.vdf` (the `"path"` entries), unescaped.
#[must_use]
pub fn parse_library_paths(vdf: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in vdf.lines() {
        let tokens = quoted_tokens(line);
        if let [key, value] = tokens.as_slice()
            && key.eq_ignore_ascii_case("path")
            && !value.trim().is_empty()
        {
            out.push(value.clone());
        }
    }
    out
}

fn quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => token.push('\n'),
                    Some(other) => token.push(other),
                    None => break,
                },
                other => token.push(other),
            }
        }
        tokens.push(token);
    }
    tokens
}

fn same_path(a: &str, b: &str) -> bool {
    match (normalize_basic(a), normalize_basic(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Folders where Steam may be installed: the registry value first, then the usual places.
fn steam_dirs(env: &dyn EnvSource, probe: &dyn Probe) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    if let Some(reg) = probe.steam_registry_path() {
        dirs.push(reg.trim_end_matches(['\\', '/']).to_owned());
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = env.var(var).filter(|v| !v.trim().is_empty()) {
            dirs.push(format!("{}\\Steam", pf.trim_end_matches('\\')));
        }
    }
    dirs
}

/// Whether Steam is installed: its registry key, `steam.exe` in a usual place or a
/// `libraryfolders.vdf` (REQ-020: no Steam, no Steam rules and no warning).
fn steam_installed(env: &dyn EnvSource, probe: &dyn Probe) -> bool {
    if probe.steam_registry_path().is_some() {
        return true;
    }
    steam_dirs(env, probe).iter().any(|d| {
        probe.file_exists(&format!("{d}\\steam.exe"))
            || probe
                .read_text(
                    &format!("{d}\\steamapps\\libraryfolders.vdf"),
                    MAX_VDF_BYTES,
                )
                .is_some()
    })
}

fn detect_steam(env: &dyn EnvSource, probe: &dyn Probe) -> Option<String> {
    let steam_dirs = steam_dirs(env, probe);
    let (steam, vdf) = steam_dirs.iter().find_map(|d| {
        probe
            .read_text(
                &format!("{d}\\steamapps\\libraryfolders.vdf"),
                MAX_VDF_BYTES,
            )
            .map(|v| (d.clone(), v))
    })?;
    let libs = parse_library_paths(&vdf);
    // Extra libraries win over the default install, which has its own literal rules. Among the
    // extra ones, the first that exists; if none exists, the first listed (so the resolver can
    // report that it is gone). The default install is used only when it is the sole library.
    let extra: Vec<&String> = libs.iter().filter(|p| !same_path(p, &steam)).collect();
    if extra.is_empty() {
        return libs.first().cloned();
    }
    extra
        .iter()
        .find(|p| probe.dir_exists(p))
        .or_else(|| extra.first())
        .map(|p| (*p).clone())
}

/// Most entries read from one folder while looking for projects.
const MAX_SCANNED_DIRS: usize = 60;
/// A folder holding any of these is a project.
const PROJECT_SIGNS: [&str; 5] = [
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "go.mod",
];
/// Folders of the user profile that never hold projects.
const NOT_PROJECT_PARENTS: [&str; 9] = [
    "appdata",
    "application data",
    "onedrive",
    "downloads",
    "music",
    "pictures",
    "videos",
    "favorites",
    "contacts",
];

fn is_project(probe: &dyn Probe, dir: &str) -> bool {
    PROJECT_SIGNS.iter().any(|sign| {
        let p = format!("{dir}\\{sign}");
        probe.dir_exists(&p) || probe.file_exists(&p)
    })
}

/// Does `dir` contain at least one project (a direct child with a project sign)?
fn holds_projects(probe: &dyn Probe, dir: &str) -> bool {
    probe
        .list_dirs(dir, MAX_SCANNED_DIRS)
        .iter()
        .any(|child| is_project(probe, &format!("{dir}\\{child}")))
}

fn detect_projects(env: &dyn EnvSource, probe: &dyn Probe) -> Option<String> {
    let profile = env
        .var("USERPROFILE")
        .filter(|v| !v.trim().is_empty())
        .map(|p| p.trim_end_matches('\\').to_owned());
    let mut candidates = Vec::new();
    if let Some(profile) = &profile {
        for sub in ["Projects", "source\\repos", "dev", "Documents\\GitHub"] {
            candidates.push(format!("{profile}\\{sub}"));
        }
    }
    let drives = probe.fixed_drives();
    candidates.push("D:\\Projects".to_owned());
    candidates.push("D:\\dev".to_owned());
    if let Some(found) = candidates.into_iter().find(|c| probe.dir_exists(c)) {
        return Some(found);
    }
    // No usual folder: look for the folder where the user keeps projects. A few usual parents
    // that can be the folder itself, then the sub-folders of the profile and of each fixed
    // drive (one level, bounded), so a folder like `D:\code` or `E:/work` is found.
    let mut direct: Vec<String> = Vec::new();
    if let Some(profile) = &profile {
        direct.push(format!("{profile}\\Documents"));
        direct.push(format!("{profile}\\Desktop"));
    }
    if let Some(found) = direct.into_iter().find(|d| holds_projects(probe, d)) {
        return Some(found);
    }
    let mut roots: Vec<String> = profile.into_iter().collect();
    roots.extend(drives.iter().map(|d| format!("{d}:")));
    for root in roots {
        let root_path = if root.ends_with(':') {
            format!("{root}\\")
        } else {
            root.clone()
        };
        for child in probe.list_dirs(&root_path, MAX_SCANNED_DIRS) {
            let lower = child.to_ascii_lowercase();
            if child.starts_with(['.', '$'])
                || NOT_PROJECT_PARENTS.contains(&lower.as_str())
                || [
                    "windows",
                    "program files",
                    "program files (x86)",
                    "programdata",
                ]
                .contains(&lower.as_str())
                || lower == "documents"
                || lower == "desktop"
            {
                continue;
            }
            let dir = format!("{}\\{child}", root.trim_end_matches('\\'));
            if holds_projects(probe, &dir) {
                return Some(dir);
            }
        }
    }
    None
}

/// Files and folders that tell the user develops software, relative to the profile or to
/// Program Files. Any one is enough for the project rules to be offered.
const DEV_PROFILE_SIGNS: [&str; 9] = [
    ".cargo",
    ".rustup",
    ".nvm",
    ".pyenv",
    ".gitconfig",
    ".npmrc",
    "AppData\\Roaming\\npm",
    "AppData\\Local\\pnpm",
    "AppData\\Local\\uv",
];

fn dev_tools_installed(env: &dyn EnvSource, probe: &dyn Probe) -> bool {
    let exists = |p: &str| probe.dir_exists(p) || probe.file_exists(p);
    if let Some(profile) = env.var("USERPROFILE").filter(|v| !v.trim().is_empty()) {
        let profile = profile.trim_end_matches('\\');
        if DEV_PROFILE_SIGNS
            .iter()
            .any(|s| exists(&format!("{profile}\\{s}")))
        {
            return true;
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = env.var(var).filter(|v| !v.trim().is_empty()) {
            let pf = pf.trim_end_matches('\\');
            if ["Git", "nodejs"]
                .iter()
                .any(|s| exists(&format!("{pf}\\{s}")))
            {
                return true;
            }
        }
    }
    false
}

/// Markers whose tool is installed on this machine. A marker that is not in the set has no
/// reason to be shown as missing (REQ-020).
#[must_use]
pub fn detect_installed(env: &dyn EnvSource, probe: &dyn Probe) -> BTreeSet<Marker> {
    let mut out = BTreeSet::new();
    if dev_tools_installed(env, probe) || detect_projects(env, probe).is_some() {
        out.insert(Marker::Projects);
    }
    if steam_installed(env, probe) {
        out.insert(Marker::SteamLibrary);
    }
    out
}

/// Proposes a value for each marker that can be detected; markers with no candidate are absent.
#[must_use]
pub fn detect_markers(env: &dyn EnvSource, probe: &dyn Probe) -> BTreeMap<Marker, String> {
    let mut out = BTreeMap::new();
    if let Some(v) = detect_projects(env, probe) {
        out.insert(Marker::Projects, v);
    }
    if let Some(v) = detect_steam(env, probe) {
        out.insert(Marker::SteamLibrary, v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_library_paths_with_escapes() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"E:\\\\SteamLibrary\"\n\t}\n}\n";
        assert_eq!(
            parse_library_paths(vdf),
            vec![
                r"C:\Program Files (x86)\Steam".to_owned(),
                r"E:\SteamLibrary".to_owned()
            ]
        );
    }
}
