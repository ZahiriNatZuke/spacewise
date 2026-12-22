//! Validation and code generation for the embedded table of known tool hashes (REQ-075, T40).
//!
//! Shared by `build.rs` (which embeds the table and fails the build on any error) and by the
//! unit tests of `verify::known` (which feed it broken tables). Pure Rust + `serde_json`.

use std::collections::HashSet;
use std::fmt::Write as _;

/// Upper bound for `data/known-tools.json` (T41, ronda 3, hallazgo 7). Raised only by the PR
/// that needs it. From 2 to 4 MiB on 2026-12-22, before schema 2 halved the table. The cap only bounds
/// its size; each tool is still checked by its hashes.
pub const MAX_TABLE_BYTES: usize = 4 * 1024 * 1024;

/// Tool keys the executor knows how to use.
///
/// `npm-node` is the `npm` repackaged inside the official Node.js zip (same version as `npm`, other
/// bytes); the verifier accepts a package that matches exactly one variant of `npm`.
pub const KNOWN_KEYS: [&str; 7] = [
    "npm",
    "npm-node",
    "pnpm",
    "pnpm-standalone",
    "yarn",
    "pip",
    "uv",
];

/// What `build.rs` writes to `OUT_DIR`.
pub struct Generated {
    /// All distinct SHA-256 values, 32 bytes each, in table order.
    pub hashes_bin: Vec<u8>,
    /// Rust source with `ENTRIES: &[EmbeddedEntry]`.
    pub rust_src: String,
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex_val(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        _ => b - b'a' + 10,
    }
}

/// A version used as a folder name (corepack cache) and table key: short and harmless.
pub fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 64
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'+')
        && !v.contains("..")
        && !v.starts_with('.')
}

/// A relative path inside a package, written with `/`.
pub fn valid_rel_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 512
        && !p.starts_with('/')
        && !p.contains(['\\', ':', '\0'])
        && !p.chars().any(char::is_control)
        && p.split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// `value` as an index into a list of `len` items.
fn index_into(value: &serde_json::Value, len: usize) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok().filter(|n| *n < len)
}

/// The distinct `(path, hash index)` pairs of the table, with their paths resolved.
fn shared_files(
    obj: &serde_json::Map<String, serde_json::Value>,
    hashes: usize,
) -> Result<Vec<(&str, usize)>, String> {
    let list = |key: &str| {
        obj.get(key)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("known-tools.json: `{key}` must be an array"))
    };
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for (i, p) in list("paths")?.iter().enumerate() {
        let path = p
            .as_str()
            .filter(|p| valid_rel_path(p))
            .ok_or_else(|| format!("known-tools.json: paths[{i}]: invalid path"))?;
        if !seen.insert(path) {
            return Err(format!("known-tools.json: paths[{i}] is duplicated"));
        }
        paths.push(path);
    }
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for (i, f) in list("files")?.iter().enumerate() {
        let pair = f
            .as_array()
            .filter(|p| p.len() == 2)
            .ok_or_else(|| format!("known-tools.json: files[{i}] must be [path, hash]"))?;
        let path = index_into(&pair[0], paths.len())
            .ok_or_else(|| format!("known-tools.json: files[{i}]: path index out of range"))?;
        let hash = index_into(&pair[1], hashes)
            .ok_or_else(|| format!("known-tools.json: files[{i}]: hash index out of range"))?;
        if !seen.insert((path, hash)) {
            return Err(format!("known-tools.json: files[{i}] is duplicated"));
        }
        files.push((paths[path], hash));
    }
    Ok(files)
}

/// Validates the JSON table and produces the embedded form.
///
/// # Errors
/// A message naming the first problem found.
pub fn generate(json: &[u8]) -> Result<Generated, String> {
    if json.len() > MAX_TABLE_BYTES {
        return Err(format!(
            "known-tools.json has {} bytes, over the {MAX_TABLE_BYTES}-byte cap (raise MAX_TABLE_BYTES in its own reviewed PR)",
            json.len()
        ));
    }
    let root: serde_json::Value = serde_json::from_slice(json)
        .map_err(|e| format!("known-tools.json is not valid JSON: {e}"))?;
    let obj = root
        .as_object()
        .ok_or("known-tools.json: the root must be an object")?;
    for key in obj.keys() {
        if !matches!(
            key.as_str(),
            "schema" | "hashes" | "paths" | "files" | "tools"
        ) {
            return Err(format!(
                "known-tools.json: unexpected top-level key `{key}`"
            ));
        }
    }
    if obj.get("schema").and_then(serde_json::Value::as_u64) != Some(2) {
        return Err("known-tools.json: `schema` must be 2".into());
    }
    let hashes = obj
        .get("hashes")
        .and_then(serde_json::Value::as_array)
        .ok_or("known-tools.json: `hashes` must be an array")?;
    let mut seen = HashSet::new();
    let mut hashes_bin = Vec::with_capacity(hashes.len() * 32);
    for (i, h) in hashes.iter().enumerate() {
        let s = h.as_str().filter(|s| is_hex64(s)).ok_or_else(|| {
            format!("known-tools.json: hashes[{i}] is not 64 lowercase hex digits")
        })?;
        if !seen.insert(s) {
            return Err(format!("known-tools.json: hashes[{i}] is duplicated"));
        }
        for pair in s.as_bytes().chunks(2) {
            hashes_bin.push((hex_val(pair[0]) << 4) | hex_val(pair[1]));
        }
    }
    let table_files = shared_files(obj, hashes.len())?;
    let tools = obj
        .get("tools")
        .and_then(serde_json::Value::as_object)
        .ok_or("known-tools.json: `tools` must be an object")?;
    let mut src = String::from(
        "/// Generated by build.rs from data/known-tools.json. Do not edit.\npub(crate) static ENTRIES: &[EmbeddedEntry] = &[\n",
    );
    for (tool, versions) in tools {
        if !KNOWN_KEYS.contains(&tool.as_str()) {
            return Err(format!("known-tools.json: unknown tool key `{tool}`"));
        }
        let versions = versions
            .as_object()
            .ok_or_else(|| format!("known-tools.json: tools.{tool} must be an object"))?;
        for (version, entry) in versions {
            let at = format!("tools.{tool}.{version}");
            if !valid_version(version) {
                return Err(format!("known-tools.json: {at}: invalid version"));
            }
            let entry = entry
                .as_object()
                .ok_or_else(|| format!("known-tools.json: {at} must be an object"))?;
            let source = entry
                .get("source")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("known-tools.json: {at}.source missing"))?;
            entry
                .get("integrity")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("known-tools.json: {at}.integrity missing"))?;
            let files = entry
                .get("files")
                .and_then(serde_json::Value::as_array)
                .filter(|f| !f.is_empty())
                .ok_or_else(|| format!("known-tools.json: {at}.files must be a non-empty array"))?;
            let mut paths = HashSet::new();
            let _ = writeln!(
                src,
                "    EmbeddedEntry {{ tool: {tool:?}, version: {version:?}, source: {source:?}, files: &["
            );
            for (i, f) in files.iter().enumerate() {
                let (path, idx) = index_into(f, table_files.len())
                    .map(|n| table_files[n])
                    .ok_or_else(|| {
                        format!("known-tools.json: {at}.files[{i}]: file index out of range")
                    })?;
                // By the resolved path, not the index: two indexes may hold the same path with
                // different hashes, and only one of them would survive in the verifier.
                if !paths.insert(path.to_ascii_lowercase()) {
                    return Err(format!("known-tools.json: {at}: duplicated path `{path}`"));
                }
                let _ = writeln!(src, "        ({path:?}, {idx}),");
            }
            src.push_str("    ] },\n");
        }
    }
    src.push_str("];\n");
    Ok(Generated {
        hashes_bin,
        rust_src: src,
    })
}
