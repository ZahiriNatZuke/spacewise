//! Corepack shims (REQ-074, F5-6): when `pnpm`/`yarn` are corepack shims (the folder of
//! `node.exe` has `node_modules\corepack` and not the real package), corepack is never launched.
//! The real package is looked up in the default corepack cache
//! (`%LOCALAPPDATA%\node\corepack\v1\<tool>\<version>\`, version from `lastKnownGood.json` read
//! with a size limit), verified like any package and launched with `node.exe`.

use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest `lastKnownGood.json` read.
pub const LAST_KNOWN_GOOD_MAX: u64 = 64 * 1024;

/// A version that is safe as a folder name and a table key.
#[must_use]
pub fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 64
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'+')
        && !v.contains("..")
        && !v.starts_with('.')
}

/// Default corepack home under `%LOCALAPPDATA%` (`COREPACK_HOME` is never honoured).
#[must_use]
pub fn default_home(local_app_data: &Path) -> PathBuf {
    local_app_data.join("node").join("corepack")
}

/// `node_dir` holds corepack and not the real `package`.
#[must_use]
pub fn is_shim(node_dir: &Path, package: &str) -> bool {
    let modules = node_dir.join("node_modules");
    modules.join("corepack").is_dir() && !modules.join(package).exists()
}

/// Entry points of a package inside the corepack cache, in order of preference.
#[must_use]
pub fn entries(package: &str) -> &'static [&'static str] {
    match package {
        "pnpm" => &["bin/pnpm.cjs", "bin/pnpm.mjs"],
        "yarn" => &["bin/yarn.js"],
        _ => &[],
    }
}

/// Version of `tool` in `lastKnownGood.json` content.
///
/// # Errors
/// Malformed content or no valid version for `tool`.
pub fn parse_last_known_good(bytes: &[u8], tool: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| "corepack lastKnownGood.json is malformed".to_owned())?;
    let raw = v
        .get(tool)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("corepack lastKnownGood.json has no version for {tool}"))?;
    // Values may look like `9.1.0+sha512.<hash>`: only the version is used.
    let version = raw.split('+').next().unwrap_or_default();
    if valid_version(version) {
        Ok(version.to_owned())
    } else {
        Err("corepack lastKnownGood.json has an invalid version".to_owned())
    }
}

/// A package found in the corepack cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedPackage {
    /// Package root (`...\v1\<tool>\<version>`).
    pub root: PathBuf,
    /// Absolute entry point inside it.
    pub script: PathBuf,
    /// Version from `lastKnownGood.json`.
    pub version: String,
}

/// Finds the cached package of `tool`.
///
/// # Errors
/// Why it cannot be used (missing or oversized `lastKnownGood.json`, version not cached, no
/// entry point): the tool stays «versión desconocida».
pub fn locate(home: &Path, tool: &str) -> Result<CachedPackage, String> {
    let lkg = home.join("lastKnownGood.json");
    let file = std::fs::File::open(&lkg)
        .map_err(|_| "corepack lastKnownGood.json not found".to_owned())?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
    if len > LAST_KNOWN_GOOD_MAX {
        return Err(format!(
            "corepack lastKnownGood.json is larger than {LAST_KNOWN_GOOD_MAX} bytes"
        ));
    }
    let mut bytes = Vec::new();
    file.take(LAST_KNOWN_GOOD_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "corepack lastKnownGood.json unreadable".to_owned())?;
    if bytes.len() as u64 > LAST_KNOWN_GOOD_MAX {
        return Err(format!(
            "corepack lastKnownGood.json is larger than {LAST_KNOWN_GOOD_MAX} bytes"
        ));
    }
    let version = parse_last_known_good(&bytes, tool)?;
    let root = home.join("v1").join(tool).join(&version);
    if !root.is_dir() {
        return Err(format!("{tool} {version} is not in the corepack cache"));
    }
    let script = entries(tool)
        .iter()
        .map(|e| e.split('/').fold(root.clone(), |p, c| p.join(c)))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("{tool} {version} in the corepack cache has no entry point"))?;
    Ok(CachedPackage {
        root,
        script,
        version,
    })
}
