//! History of scans per volume (REQ-086): a small digest of every finished scan.
//!
//! A digest holds the date, the capacity and used space of the volume, the bytes per category
//! and the size of every folder down to depth 3 (paths relative to the volume root). Folders
//! smaller than [`MIN_FOLDER_BYTES`] are left out (their growth is below what the History shows),
//! and at most [`MAX_FOLDERS`] of the largest are kept; a digest that had to drop more says so
//! (`truncated`) and the comparison then ignores folders it does not list.
//!
//! One file per volume (`history\<LETTER>.json`) keeps the [`MAX_DIGESTS`] most recent digests.
//! The file is untrusted input when it is read back: size, version, counts, sizes and every path
//! are checked ([`validate`]), and a file that does not pass is never trusted; appending to it
//! starts a fresh history.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::tree::{NodeId, ROOT, Tree};

/// Format version of the history file.
pub const DIGEST_VERSION: u32 = 1;
/// Digests kept per volume; older ones rotate out.
pub const MAX_DIGESTS: usize = 30;
/// Folders are measured down to this depth below the volume root (`Users\x\AppData` is 3).
pub const DIGEST_DEPTH: usize = 3;
/// Folders smaller than this are not listed.
pub const MIN_FOLDER_BYTES: u64 = 1024 * 1024;
/// Most folders in one digest.
pub const MAX_FOLDERS: usize = 4000;
/// Largest history file read back.
pub const MAX_HISTORY_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Largest byte count accepted in a file (64 PiB).
const MAX_BYTES: u64 = 1 << 56;
/// Longest folder name, in UTF-16 units (NTFS limit).
const MAX_NAME_UNITS: usize = 255;
/// Latest accepted date: year 2200, in milliseconds since the epoch.
const MAX_TIME_MS: u64 = 7_258_118_400_000;

/// One folder of a digest: its path relative to the volume root and its bytes on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSize(pub String, pub u64);

impl FolderSize {
    #[must_use]
    pub fn path(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn on_disk(&self) -> u64 {
        self.1
    }
}

/// The digest of one finished scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Digest {
    /// When the scan ended, in milliseconds since the Unix epoch.
    pub taken_at_ms: u64,
    /// Capacity of the volume.
    pub capacity: u64,
    /// Used space Windows reported (capacity minus free).
    pub used: u64,
    /// On-disk bytes of the files per category, in the order of the first eight segments of
    /// [`crate::categorize::Category::BAR_ORDER`].
    pub categories: [u64; 8],
    /// More than [`MAX_FOLDERS`] folders qualified and the smallest were dropped.
    pub truncated: bool,
    /// Folders down to [`DIGEST_DEPTH`], largest first.
    pub folders: Vec<FolderSize>,
}

/// The history file of one volume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryFile {
    pub version: u32,
    /// Oldest first.
    pub digests: Vec<Digest>,
}

/// Why a history file is not usable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DigestError {
    #[error("history file cannot be read: {0}")]
    Io(String),
    #[error("history file is {0} bytes, the limit is {MAX_HISTORY_FILE_BYTES}")]
    TooLarge(u64),
    #[error("history file is not valid JSON: {0}")]
    Malformed(String),
    #[error("history file has version {0}")]
    Version(u32),
    #[error("history file is not valid: {0}")]
    Invalid(String),
}

/// A name that can be stored: not empty, no separator, no `:`, no control character, not `.`
/// or `..`, within the NTFS length.
fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.encode_utf16().count() <= MAX_NAME_UNITS
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '/' | ':'))
}

impl Digest {
    /// Builds the digest of a finished scan whose root is the volume root.
    #[must_use]
    pub fn from_tree(tree: &Tree, taken_at_ms: u64, capacity: u64, used: u64) -> Self {
        let mut folders = Vec::new();
        let mut level: Vec<(NodeId, String)> = vec![(ROOT, String::new())];
        for _ in 0..DIGEST_DEPTH {
            let mut next = Vec::new();
            for (node, rel) in &level {
                for child in tree.children(*node) {
                    if !tree.is_dir(child) {
                        continue;
                    }
                    let name = tree.name_lossy(child);
                    if !name_ok(&name) {
                        continue;
                    }
                    let path = if rel.is_empty() {
                        name
                    } else {
                        format!("{rel}\\{name}")
                    };
                    let size = tree.on_disk(child);
                    if size >= MIN_FOLDER_BYTES {
                        folders.push(FolderSize(path.clone(), size));
                        // Only a folder that is listed can hold one that is (a child is never
                        // larger than its parent), so smaller ones are not entered.
                        next.push((child, path));
                    }
                }
            }
            level = next;
        }
        folders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let truncated = folders.len() > MAX_FOLDERS;
        folders.truncate(MAX_FOLDERS);
        Self {
            taken_at_ms,
            capacity,
            used: used.min(capacity),
            categories: tree.category_totals(),
            truncated,
            folders,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.taken_at_ms == 0 || self.taken_at_ms > MAX_TIME_MS {
            return Err("date out of range".to_owned());
        }
        if self.capacity > MAX_BYTES || self.used > self.capacity {
            return Err("capacity or used space out of range".to_owned());
        }
        if self.categories.iter().any(|&b| b > MAX_BYTES) {
            return Err("category bytes out of range".to_owned());
        }
        if self.folders.len() > MAX_FOLDERS {
            return Err("too many folders".to_owned());
        }
        let mut seen = std::collections::HashSet::new();
        for FolderSize(path, size) in &self.folders {
            if *size > MAX_BYTES {
                return Err("folder size out of range".to_owned());
            }
            let parts: Vec<&str> = path.split('\\').collect();
            if parts.len() > DIGEST_DEPTH || !parts.iter().all(|p| name_ok(p)) {
                return Err("folder path is not valid".to_owned());
            }
            if !seen.insert(path.as_str()) {
                return Err("repeated folder".to_owned());
            }
        }
        Ok(())
    }
}

/// Checks a history file read from disk.
///
/// # Errors
/// [`DigestError::Version`] or [`DigestError::Invalid`] with the first problem.
pub fn validate(file: &HistoryFile) -> Result<(), DigestError> {
    if file.version != DIGEST_VERSION {
        return Err(DigestError::Version(file.version));
    }
    if file.digests.len() > MAX_DIGESTS {
        return Err(DigestError::Invalid("too many digests".to_owned()));
    }
    for (i, d) in file.digests.iter().enumerate() {
        d.validate()
            .map_err(|reason| DigestError::Invalid(format!("digest {i}: {reason}")))?;
    }
    Ok(())
}

/// Adds `digest` and keeps the [`MAX_DIGESTS`] most recent, oldest first.
pub fn push_rotating(digests: &mut Vec<Digest>, digest: Digest) {
    digests.push(digest);
    digests.sort_by_key(|d| d.taken_at_ms);
    if digests.len() > MAX_DIGESTS {
        let extra = digests.len() - MAX_DIGESTS;
        digests.drain(..extra);
    }
}

/// Reads and validates a history file. A missing file is an empty history.
///
/// # Errors
/// The file cannot be read, is too large, is not JSON or does not validate.
pub fn read_history(path: &Path) -> Result<Vec<Digest>, DigestError> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(DigestError::Io(e.to_string())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_HISTORY_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DigestError::Io(e.to_string()))?;
    if bytes.len() as u64 > MAX_HISTORY_FILE_BYTES {
        return Err(DigestError::TooLarge(bytes.len() as u64));
    }
    let mut parsed: HistoryFile =
        serde_json::from_slice(&bytes).map_err(|e| DigestError::Malformed(e.to_string()))?;
    validate(&parsed)?;
    parsed.digests.sort_by_key(|d| d.taken_at_ms);
    Ok(parsed.digests)
}

/// Appends `digest` to the history file at `path` (rotating to [`MAX_DIGESTS`]) and writes it
/// atomically: a temporary file next to it, then a rename. A file that does not validate is
/// replaced by a fresh history; that is returned as `Ok(true)` so the caller can log it.
///
/// # Errors
/// The folder or the file cannot be written.
pub fn append(path: &Path, digest: Digest) -> Result<bool, DigestError> {
    let (mut digests, reset) = match read_history(path) {
        Ok(d) => (d, false),
        Err(DigestError::Io(e)) => return Err(DigestError::Io(e)),
        Err(_) => (Vec::new(), true),
    };
    push_rotating(&mut digests, digest);
    let file = HistoryFile {
        version: DIGEST_VERSION,
        digests,
    };
    let text = serde_json::to_vec(&file).map_err(|e| DigestError::Io(e.to_string()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| DigestError::Io(e.to_string()))?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &text).map_err(|e| DigestError::Io(e.to_string()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        DigestError::Io(e.to_string())
    })?;
    Ok(reset)
}

/// A folder that changed between two digests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderDelta {
    /// Relative to the volume root.
    pub path: String,
    pub before: u64,
    pub after: u64,
}

impl FolderDelta {
    /// Signed change in bytes.
    #[must_use]
    pub fn delta(&self) -> i128 {
        i128::from(self.after) - i128::from(self.before)
    }
}

/// The folders that grew and shrank most from one digest to the next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Growth {
    /// Largest growth first.
    pub grew: Vec<FolderDelta>,
    /// Largest shrink first.
    pub shrank: Vec<FolderDelta>,
}

/// A parent whose change a listed child explains at least this much (in percent) is left out:
/// the child is the useful answer.
const EXPLAINED_PERCENT: i128 = 80;

/// Compares two digests of the same volume: at most `limit` folders that grew and `limit` that
/// shrank. A folder missing from one side counts as 0 bytes there (it did not exist or was below
/// [`MIN_FOLDER_BYTES`]), unless that side was truncated, in which case it is not compared. A
/// parent whose change is mostly explained by one of its listed children is left out.
#[must_use]
pub fn diff(previous: &Digest, current: &Digest, limit: usize) -> Growth {
    let before: HashMap<&str, u64> = previous
        .folders
        .iter()
        .map(|f| (f.path(), f.on_disk()))
        .collect();
    let after: HashMap<&str, u64> = current
        .folders
        .iter()
        .map(|f| (f.path(), f.on_disk()))
        .collect();
    let mut deltas: Vec<FolderDelta> = Vec::new();
    for (path, &now) in &after {
        let was = match before.get(path) {
            Some(&b) => b,
            None if previous.truncated => continue,
            None => 0,
        };
        if was != now {
            deltas.push(FolderDelta {
                path: (*path).to_owned(),
                before: was,
                after: now,
            });
        }
    }
    if !current.truncated {
        for (path, &was) in &before {
            if !after.contains_key(path) {
                deltas.push(FolderDelta {
                    path: (*path).to_owned(),
                    before: was,
                    after: 0,
                });
            }
        }
    }
    // Leave out a parent that one child explains.
    let by_path: HashMap<&str, i128> = deltas
        .iter()
        .map(|d| (d.path.as_str(), d.delta()))
        .collect();
    let mut explained = std::collections::HashSet::new();
    for d in &deltas {
        let change = d.delta();
        let mut path = d.path.as_str();
        while let Some((parent, _)) = path.rsplit_once('\\') {
            if let Some(&parent_change) = by_path.get(parent)
                && parent_change.signum() == change.signum()
                && change.abs() * 100 >= parent_change.abs() * EXPLAINED_PERCENT
            {
                explained.insert(parent.to_owned());
            }
            path = parent;
        }
    }
    deltas.retain(|d| !explained.contains(&d.path));
    let mut grew: Vec<FolderDelta> = deltas.iter().filter(|d| d.delta() > 0).cloned().collect();
    let mut shrank: Vec<FolderDelta> = deltas.into_iter().filter(|d| d.delta() < 0).collect();
    grew.sort_by(|a, b| b.delta().cmp(&a.delta()).then_with(|| a.path.cmp(&b.path)));
    shrank.sort_by(|a, b| a.delta().cmp(&b.delta()).then_with(|| a.path.cmp(&b.path)));
    grew.truncate(limit);
    shrank.truncate(limit);
    Growth { grew, shrank }
}
