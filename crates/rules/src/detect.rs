//! Automatic detection of the markers `{Projects}`, `{DriveD}` and `{SteamLibrary}` (REQ-020).
//!
//! Detection only proposes a value; [`crate::resolve::Resolver`] validates it, and a value the
//! user configured always wins over the detected one. The file system is reached through
//! [`Probe`] so tests inject a fake machine.

use std::collections::BTreeMap;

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

fn detect_steam(env: &dyn EnvSource, probe: &dyn Probe) -> Option<String> {
    let pf = env
        .var("ProgramFiles(x86)")
        .or_else(|| env.var("ProgramFiles"))
        .filter(|v| !v.trim().is_empty())?;
    let steam = format!("{}\\Steam", pf.trim_end_matches('\\'));
    let vdf = probe.read_text(
        &format!("{steam}\\steamapps\\libraryfolders.vdf"),
        MAX_VDF_BYTES,
    )?;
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

fn detect_projects(env: &dyn EnvSource, probe: &dyn Probe) -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(profile) = env.var("USERPROFILE").filter(|v| !v.trim().is_empty()) {
        let profile = profile.trim_end_matches('\\');
        for sub in ["Projects", "source\\repos", "dev", "Documents\\GitHub"] {
            candidates.push(format!("{profile}\\{sub}"));
        }
    }
    candidates.push("D:\\Projects".to_owned());
    candidates.push("D:\\dev".to_owned());
    candidates.into_iter().find(|c| probe.dir_exists(c))
}

fn detect_drive_d(probe: &dyn Probe) -> Option<String> {
    probe.dir_exists("D:\\").then(|| "D:\\".to_owned())
}

/// Proposes a value for each marker that can be detected; markers with no candidate are absent.
#[must_use]
pub fn detect_markers(env: &dyn EnvSource, probe: &dyn Probe) -> BTreeMap<Marker, String> {
    let mut out = BTreeMap::new();
    if let Some(v) = detect_projects(env, probe) {
        out.insert(Marker::Projects, v);
    }
    if let Some(v) = detect_drive_d(probe) {
        out.insert(Marker::DriveD, v);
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
