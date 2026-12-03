//! Whole-package verification (REQ-074): the JS package of `npm`/`pnpm`/`yarn` and the `pip`
//! package are compared file by file with the list of their version in the table.
//!
//! - The folder is walked without following reparse points; a reparse point inside is
//!   «no confiable».
//! - Every file and folder is opened with only `FILE_SHARE_READ` and the handles are returned in
//!   [`PackageResult::hold`]; the executor keeps them until the child exits, so nobody can
//!   rewrite, rename or delete them meanwhile (TOCTOU, F5-4). A file that cannot be opened that
//!   way is «no confiable».
//! - The version comes from `package.json` (read through its held handle) or from the single
//!   `pip-<version>.dist-info` folder.
//! - A file more, a file less or another hash → «no confiable»; for `npm` the package may match
//!   either the registry variant or the Node-zip variant (`npm-node`), always completely and byte
//!   for byte, never a mix of both; a version missing from the table
//!   → «versión desconocida».
//! - Closed list of extras: only a regular `.corepack` of at most 4 KiB at the root of a package
//!   from the corepack cache. `pip`: `__pycache__` folders are skipped (never read, REQ-077).

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::Verdict;
use super::corepack::valid_version;
use super::final_path::{ATTR_REPARSE_POINT, attributes, open_no_follow};
use super::hash::{Digest, hex, sha256_bytes, sha256_file};
use super::known::KnownTools;
use super::reason::make;

/// Where the package comes from (decides the allowed extras).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageOrigin {
    /// Next to `node.exe` or in the global npm folder.
    Npm,
    /// The corepack cache (`%LOCALAPPDATA%\node\corepack\v1\...`).
    Corepack,
}

/// Largest `.corepack` marker accepted.
pub const COREPACK_MARKER_MAX: u64 = 4 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_DEPTH: usize = 64;
const MAX_PACKAGE_JSON: u64 = 1024 * 1024;

/// Outcome of a package check.
#[derive(Debug)]
pub struct PackageResult {
    /// Verdict for the package.
    pub verdict: Verdict,
    /// Version read from the package.
    pub version: Option<String>,
    /// SHA-256 of the canonical list (`<path>\t<sha256>\n` per file, sorted by path).
    pub list_digest: Option<Digest>,
    /// Handles to keep open until the child exits.
    pub hold: Vec<File>,
}

impl PackageResult {
    fn fail(verdict: Verdict, hold: Vec<File>) -> Self {
        Self {
            verdict,
            version: None,
            list_digest: None,
            hold,
        }
    }
}

#[derive(Default)]
struct Walk {
    files: Vec<(String, File)>,
    hold: Vec<File>,
}

fn untrusted(msg: String) -> Verdict {
    Verdict::Untrusted(msg)
}

fn open_dir_checked(path: &Path, rel: &str) -> Result<File, String> {
    let f = open_no_follow(path, true).map_err(|e| {
        make(
            "cannot_hold_folder",
            &[("rel", rel), ("error", &e.to_string())],
        )
    })?;
    let m = f.metadata().map_err(|e| {
        make(
            "cannot_read_folder",
            &[("rel", rel), ("error", &e.to_string())],
        )
    })?;
    if attributes(&m) & ATTR_REPARSE_POINT != 0 || !m.is_dir() {
        return Err(make("reparse_point", &[("rel", rel)]));
    }
    Ok(f)
}

fn walk(
    dir: &Path,
    prefix: &str,
    w: &mut Walk,
    skip_pycache: bool,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(make("folder_too_deep", &[("prefix", prefix)]));
    }
    let entries = std::fs::read_dir(dir).map_err(|e| {
        make(
            "cannot_list",
            &[("prefix", prefix), ("error", &e.to_string())],
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            make(
                "cannot_list",
                &[("prefix", prefix), ("error", &e.to_string())],
            )
        })?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| make("non_utf8_name", &[("prefix", prefix)]))?
            .to_owned();
        let rel = format!("{prefix}{name}");
        let meta = entry
            .metadata()
            .map_err(|e| make("cannot_read", &[("rel", &rel), ("error", &e.to_string())]))?;
        if skip_pycache && name.eq_ignore_ascii_case("__pycache__") {
            continue;
        }
        if attributes(&meta) & ATTR_REPARSE_POINT != 0 || meta.file_type().is_symlink() {
            return Err(make("reparse_point", &[("rel", &rel)]));
        }
        if w.files.len() + w.hold.len() >= MAX_ENTRIES {
            return Err(make("too_many_entries", &[]));
        }
        let path = entry.path();
        if meta.is_dir() {
            let h = open_dir_checked(&path, &rel)?;
            w.hold.push(h);
            walk(&path, &format!("{rel}/"), w, skip_pycache, depth + 1)?;
        } else if meta.is_file() {
            let f = open_no_follow(&path, false).map_err(|e| {
                make(
                    "cannot_hold_file",
                    &[("rel", &rel), ("error", &e.to_string())],
                )
            })?;
            let m = f
                .metadata()
                .map_err(|e| make("cannot_read", &[("rel", &rel), ("error", &e.to_string())]))?;
            if attributes(&m) & ATTR_REPARSE_POINT != 0 || !m.is_file() {
                return Err(make("reparse_point", &[("rel", &rel)]));
            }
            w.files.push((rel, f));
        } else {
            return Err(make("unexpected_entry", &[("rel", &rel)]));
        }
    }
    Ok(())
}

fn read_limited(file: &File, max: u64) -> Option<Vec<u8>> {
    let len = file.metadata().ok()?.len();
    if len > max {
        return None;
    }
    let mut f = file;
    let mut buf = Vec::new();
    f.take(max + 1).read_to_end(&mut buf).ok()?;
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Start(0)).ok()?;
    (buf.len() as u64 <= max).then_some(buf)
}

fn package_json_version(file: &File) -> Result<String, String> {
    let bytes =
        read_limited(file, MAX_PACKAGE_JSON).ok_or("package.json too large or unreadable")?;
    let v: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| make("package_json_invalid", &[]))?;
    v.get("version")
        .and_then(serde_json::Value::as_str)
        .filter(|s| valid_version(s))
        .map(str::to_owned)
        .ok_or_else(|| make("package_json_no_version", &[]))
}

fn list_digest(actual: &BTreeMap<String, Digest>) -> Option<Digest> {
    let mut text = String::new();
    for (p, d) in actual {
        text.push_str(p);
        text.push('\t');
        text.push_str(&hex(d));
        text.push('\n');
    }
    sha256_bytes(text.as_bytes()).ok()
}

/// Differences between a package on disk and one listed version (empty = identical).
fn differences(
    actual: &BTreeMap<String, Digest>,
    expected: &BTreeMap<String, Digest>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (p, d) in actual {
        match expected.get(p) {
            None => problems.push(format!("extra file `{p}`")),
            Some(e) if e != d => problems.push(format!("hash mismatch in `{p}`")),
            Some(_) => {}
        }
    }
    for p in expected.keys() {
        if !actual.contains_key(p) {
            problems.push(format!("missing file `{p}`"));
        }
    }
    problems
}

fn verdict_of(mut problems: Vec<String>) -> Verdict {
    if problems.is_empty() {
        return Verdict::Verified;
    }
    let total = problems.len();
    problems.truncate(5);
    let more = if total > 5 {
        format!(" (+{} more)", total - 5)
    } else {
        String::new()
    };
    untrusted(make(
        "package_mismatch",
        &[("details", &format!("{}{more}", problems.join(", ")))],
    ))
}

fn compare(actual: &BTreeMap<String, Digest>, expected: &BTreeMap<String, Digest>) -> Verdict {
    verdict_of(differences(actual, expected))
}

/// Table key of the variant of `key` repackaged by the Node.js zip (same version, other bytes:
/// CRLF line endings, trailing whitespace trimmed, some test folders pruned, an empty `.npmrc`).
const NODE_VARIANT_KEY: &str = "npm-node";

/// Compares `actual` with every variant of `key` at `version` (the registry package and, for
/// `npm`, the one bundled with Node). The package is accepted only if it matches ONE variant
/// completely (files present, files absent and every hash, byte for byte, no normalization);
/// a package that mixes files of two variants matches none and is untrusted.
fn compare_variants(
    actual: &BTreeMap<String, Digest>,
    key: &str,
    version: &str,
    table: &KnownTools,
) -> Verdict {
    let mut candidates = vec![table.get(key, version)];
    if key == "npm" {
        candidates.push(table.get(NODE_VARIANT_KEY, version));
    }
    let best = candidates
        .into_iter()
        .flatten()
        .map(|known| differences(actual, &known.files))
        .min_by_key(Vec::len);
    match best {
        None => Verdict::Unknown(make(
            "version_not_in_table",
            &[("version", version), ("tool", key)],
        )),
        Some(problems) => verdict_of(problems),
    }
}

fn hash_all(files: &[(String, File)], skip: &[&str]) -> Result<BTreeMap<String, Digest>, String> {
    let mut out = BTreeMap::new();
    for (rel, f) in files {
        if skip.contains(&rel.as_str()) {
            continue;
        }
        let d = sha256_file(f)
            .map_err(|e| make("cannot_hash", &[("rel", rel), ("error", &e.to_string())]))?;
        out.insert(rel.clone(), d);
    }
    Ok(out)
}

/// Which package a second pass must walk again (H7).
#[derive(Debug, Clone)]
pub enum PackageSpec {
    /// A JS package: its root folder, table key and origin.
    Js {
        /// Folder holding `package.json`.
        root: std::path::PathBuf,
        /// Key in the table.
        key: String,
        /// Where it comes from.
        origin: PackageOrigin,
    },
    /// The `pip` package inside this `site-packages`.
    Pip(std::path::PathBuf),
}

/// Second pass of H7: the handles held until the child exits (`FILE_SHARE_READ`) do not stop NEW
/// files from being created inside the package folders, so after the child exits the package is
/// walked again with the same verification function. `Some(reason)` when the list of files or
/// its hash differs from `first` (the digest of the first pass) or the package is no longer
/// readable as it was.
#[must_use]
pub fn recheck(spec: &PackageSpec, table: &KnownTools, first: Option<Digest>) -> Option<String> {
    let again = match spec {
        PackageSpec::Js { root, key, origin } => verify_js_package(root, key, *origin, table),
        PackageSpec::Pip(site) => verify_pip(site, table),
    };
    if let Verdict::Untrusted(why) = &again.verdict {
        return Some(make("package_recheck_failed", &[("why", why)]));
    }
    if again.list_digest != first {
        return Some(make("package_list_changed", &[]));
    }
    None
}

/// Verifies the JS package rooted at `root` (the folder holding `package.json`) against the
/// versions of `key` in `table`.
#[must_use]
pub fn verify_js_package(
    root: &Path,
    key: &str,
    origin: PackageOrigin,
    table: &KnownTools,
) -> PackageResult {
    let mut w = Walk::default();
    match open_dir_checked(root, ".") {
        Ok(h) => w.hold.push(h),
        Err(e) => return PackageResult::fail(untrusted(e), Vec::new()),
    }
    if let Err(e) = walk(root, "", &mut w, false, 0) {
        return PackageResult::fail(untrusted(e), w.hold);
    }
    let Walk { files, mut hold } = w;
    let mut skip: Vec<&str> = Vec::new();
    let mut marker_problem = None;
    if let Some((_, f)) = files.iter().find(|(r, _)| r == ".corepack") {
        let small = f.metadata().is_ok_and(|m| m.len() <= COREPACK_MARKER_MAX);
        if origin == PackageOrigin::Corepack && small {
            skip.push(".corepack");
        } else if origin == PackageOrigin::Corepack {
            marker_problem = Some(make("marker_too_large", &[]));
        }
    }
    let version = match files.iter().find(|(r, _)| r == "package.json") {
        Some((_, f)) => package_json_version(f),
        None => Err(make("package_json_missing", &[])),
    };
    let actual = match hash_all(&files, &skip) {
        Ok(a) => a,
        Err(e) => {
            hold.extend(files.into_iter().map(|(_, f)| f));
            return PackageResult::fail(untrusted(e), hold);
        }
    };
    let mut all = actual.clone();
    if !skip.is_empty()
        && let Ok(full) = hash_all(&files, &[])
    {
        all = full;
    }
    let digest = list_digest(&all);
    hold.extend(files.into_iter().map(|(_, f)| f));
    let verdict = if let Some(m) = marker_problem {
        untrusted(m)
    } else {
        match &version {
            Err(e) => Verdict::Unknown(make("package_version_unknown", &[("error", e)])),
            Ok(v) => compare_variants(&actual, key, v, table),
        }
    };
    PackageResult {
        verdict,
        version: version.ok(),
        list_digest: digest,
        hold,
    }
}

/// Verifies `<site>\pip\` against the `pip/` files of its version (read from the single
/// `pip-<version>.dist-info` folder). The `dist-info` folder itself is only used for the version:
/// installers rewrite its `RECORD` and add `INSTALLER`/`REQUESTED`, and `pip` never runs code
/// from it.
#[must_use]
pub fn verify_pip(site: &Path, table: &KnownTools) -> PackageResult {
    let mut w = Walk::default();
    let pip_dir = site.join("pip");
    for (p, rel) in [(site, "site-packages"), (pip_dir.as_path(), "pip")] {
        match open_dir_checked(p, rel) {
            Ok(h) => w.hold.push(h),
            Err(e) => return PackageResult::fail(untrusted(e), w.hold),
        }
    }
    let mut versions = Vec::new();
    if let Ok(rd) = std::fs::read_dir(site) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(v) = name
                .strip_prefix("pip-")
                .and_then(|r| r.strip_suffix(".dist-info"))
            {
                let is_dir = e
                    .metadata()
                    .is_ok_and(|m| m.is_dir() && attributes(&m) & ATTR_REPARSE_POINT == 0);
                if is_dir && valid_version(v) {
                    versions.push(v.to_owned());
                }
            }
        }
    }
    if let Err(e) = walk(&pip_dir, "pip/", &mut w, true, 0) {
        return PackageResult::fail(untrusted(e), w.hold);
    }
    let Walk { files, mut hold } = w;
    let actual = match hash_all(&files, &[]) {
        Ok(a) => a,
        Err(e) => {
            hold.extend(files.into_iter().map(|(_, f)| f));
            return PackageResult::fail(untrusted(e), hold);
        }
    };
    let digest = list_digest(&actual);
    hold.extend(files.into_iter().map(|(_, f)| f));
    let version = (versions.len() == 1).then(|| versions.remove(0));
    let verdict = match &version {
        None => Verdict::Unknown(make(
            "pip_version_unknown",
            &[("count", &versions.len().to_string())],
        )),
        Some(v) => match table.get("pip", v) {
            None => Verdict::Unknown(make(
                "version_not_in_table",
                &[("version", v), ("tool", "pip")],
            )),
            Some(known) => {
                let expected: BTreeMap<String, Digest> = known
                    .files
                    .iter()
                    .filter(|(p, _)| p.starts_with("pip/") && !p.contains("/__pycache__/"))
                    .map(|(p, d)| (p.clone(), *d))
                    .collect();
                compare(&actual, &expected)
            }
        },
    };
    PackageResult {
        verdict,
        version,
        list_digest: digest,
        hold,
    }
}
