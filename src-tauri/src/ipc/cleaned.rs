//! What was already cleaned since a scan ended, read from the operations log: the saved tree is
//! a photo of the drive before those cleanups, so the screens must not offer them again.
//!
//! The log is the only source, so nothing new is stored: it also covers a cleanup of another
//! session and those of the scheduled tasks. Reading needs no cleanup mutex: lines are only
//! appended, and a half-written last line is ignored.
//!
//! The log names a drive by its letter. A removable drive can give its letter to another one, so
//! for those only what was cleaned since the app started counts.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use spacewise_cleaner::oplog::{MAX_FILES, format_utc};
use spacewise_scanner::tree::{NodeId, Tree};
use spacewise_scanner::volumes::VolumeClass;

use super::clean::read_log_file;
use super::error::IpcResult;
use crate::state::AppState;

/// Answer of `get_cleaned_since`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanedSinceDto {
    pub scan_id: u64,
    /// Candidates of the scan already cleaned (ids of `get_recommendations`).
    pub ids: Vec<u32>,
    /// Bytes deleted or sent to the Recycle Bin since the scan. What a tool freed is not known.
    pub bytes: u64,
    /// Of those deleted for good, the on-disk bytes per category of their files in the scan, in
    /// the order of the first eight segments of the bar.
    pub freed_by_category: [u64; 8],
}

/// What happened to the item of a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Done {
    /// Deleted for good: its bytes are free.
    Freed,
    /// Most of it was deleted: how many bytes is not known.
    Mostly,
    /// In the Recycle Bin: out of its place, not free yet.
    Recycled,
    /// Its own tool cleaned it.
    Tool,
    /// The elevated helper ran the whole rule, and freed all it could.
    Rule,
}

impl Done {
    /// What a log line says was done; `None` when the item is still there, or most of it.
    fn parse(result: &str, detail: &str) -> Option<Self> {
        let count = |name: &str| {
            detail
                .split_whitespace()
                .find_map(|word| {
                    word.strip_prefix(name)?
                        .strip_prefix('=')?
                        .parse::<u64>()
                        .ok()
                })
                .unwrap_or(0)
        };
        match result {
            "freed" => Some(Self::Freed),
            "partially_freed" => (count("deleted") > count("failed")).then_some(Self::Mostly),
            "moved_to_recycle_bin" => Some(Self::Recycled),
            "contents_moved_to_recycle_bin" => {
                (count("recycled") > count("failed")).then_some(Self::Recycled)
            }
            "command_ran" => Some(Self::Tool),
            "done" | "partial" | "nothing" => Some(Self::Rule),
            _ => None,
        }
    }
}

/// When the app started, as far as this module knows: `list_saved_scans` asks on start.
fn session_start_ms() -> u64 {
    static START: OnceLock<u64> = OnceLock::new();
    *START.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    })
}

/// One item cleaned, the newest line of its rule and path.
struct Item {
    bytes: u64,
    done: Done,
}

type Key = (String, String);

fn key(rule: &str, path: &str) -> Key {
    (rule.to_owned(), path.to_lowercase())
}

/// Items of the drive `letter` cleaned after `since_ms`, each path once.
fn items_since(state: &AppState, letter: char, since_ms: u64) -> BTreeMap<Key, Item> {
    let session = session_start_ms();
    let fixed = state
        .platform
        .volumes()
        .iter()
        .any(|v| v.letter == letter && v.class == VolumeClass::Fixed);
    let since_ms = if fixed {
        since_ms
    } else {
        since_ms.max(session)
    };
    // The log has whole seconds in fixed-width UTC, so its times compare as text.
    let since = format_utc(since_ms / 1000);
    let log = state.backend.oplog();
    let mut out = BTreeMap::new();
    for n in 0..MAX_FILES {
        let Some(text) = read_log_file(&log.file_path(n)) else {
            continue;
        };
        for line in text.lines().rev() {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let field = |name: &str| v.get(name).and_then(serde_json::Value::as_str);
            let Some(time) = field("time") else { continue };
            if time < since.as_str() {
                return out;
            }
            let (Some(rule), Some(path), Some(result)) =
                (field("rule"), field("path"), field("result"))
            else {
                continue;
            };
            let dry_run = v.get("dry_run").and_then(serde_json::Value::as_bool) != Some(false);
            let here = path
                .strip_prefix(r"\\?\")
                .unwrap_or(path)
                .chars()
                .next()
                .is_some_and(|c| c.eq_ignore_ascii_case(&letter));
            if dry_run || !here {
                continue;
            }
            if let Some(done) = Done::parse(result, field("detail").unwrap_or_default()) {
                // The helper takes rules, not paths: its line stands for every path of the rule.
                let path = if done == Done::Rule { "" } else { path };
                out.entry(key(rule, path)).or_insert(Item {
                    bytes: v
                        .get("size")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0),
                    done,
                });
            }
        }
    }
    out
}

fn total(items: &BTreeMap<Key, Item>) -> u64 {
    items
        .values()
        .filter(|i| matches!(i.done, Done::Freed | Done::Recycled | Done::Rule))
        .fold(0, |sum, i| sum.saturating_add(i.bytes))
}

/// Bytes cleaned on a drive after `since_ms`, for a saved scan that is not in memory.
pub(super) fn bytes_since(state: &AppState, letter: char, since_ms: u64) -> u64 {
    total(&items_since(state, letter, since_ms))
}

/// Adds the files under `root` to `out`, each one once.
fn add_files(tree: &Tree, root: NodeId, seen: &mut HashSet<NodeId>, out: &mut [u64; 8]) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        if tree.is_dir(node) {
            stack.extend(tree.children(node));
        } else if let Some(slot) = out.get_mut(tree.category(node).bar_index()) {
            *slot = slot.saturating_add(tree.on_disk(node));
        }
    }
}

/// `get_cleaned_since(scan_id)`: what was cleaned after the scan in memory ended. With no log, or
/// one that cannot be read, nothing is reported as cleaned.
///
/// # Errors
/// `NoScan` or `NotFound` (that scan is not in memory).
pub fn get_cleaned_since(state: &AppState, scan_id: u64) -> IpcResult<CleanedSinceDto> {
    let loaded = state.hub.loaded(scan_id)?;
    let items = loaded
        .letter
        .map(|l| items_since(state, l, loaded.finished_at_ms))
        .unwrap_or_default();
    let mut dto = CleanedSinceDto {
        scan_id,
        ids: Vec::new(),
        bytes: total(&items),
        freed_by_category: [0; 8],
    };
    if items.is_empty() {
        return Ok(dto);
    }
    let report = loaded.report();
    let mut seen = HashSet::new();
    for (i, c) in report.candidates.iter().enumerate() {
        let Some(item) = items
            .get(&key(&c.rule_id, &c.path))
            .or_else(|| items.get(&key(&c.rule_id, "")))
        else {
            continue;
        };
        if let Ok(id) = u32::try_from(i) {
            dto.ids.push(id);
        }
        if item.done == Done::Freed {
            add_files(&loaded.tree, c.node, &mut seen, &mut dto.freed_by_category);
        }
    }
    Ok(dto)
}
