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
            // 0.3.0 wrote this result also when the tool ended with an error.
            "command_ran" => {
                let status = detail.rsplit(" | ").next().unwrap_or_default();
                let failed = status.contains("timed_out=true")
                    || (status.contains("exit_code=Some(")
                        && !status.contains("exit_code=Some(0)"));
                (!failed).then_some(Self::Tool)
            }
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

/// From when the log can be trusted for a drive: its letter only names the same drive for sure
/// when it is fixed, or while the app is open.
fn trusted_since(since_ms: u64, fixed: bool, session_ms: u64) -> u64 {
    if fixed {
        since_ms
    } else {
        since_ms.max(session_ms)
    }
}

/// One item cleaned, the newest line of its rule and path.
struct Item {
    bytes: u64,
    done: Done,
    /// The whole path left its place, and with it everything that was inside.
    whole: bool,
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
    let since_ms = trusted_since(since_ms, fixed, session);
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
                    whole: matches!(result, "freed" | "moved_to_recycle_bin"),
                });
            }
        }
    }
    out
}

/// Paths that left their place whole, whatever the rule: what the user sent to the Recycle Bin
/// from Explore also takes with it the candidates it holds.
fn whole_paths(items: &BTreeMap<Key, Item>) -> HashSet<&str> {
    items
        .iter()
        .filter(|(_, i)| i.whole)
        .map(|((_, path), _)| path.trim_end_matches('\\'))
        .collect()
}

/// Whether a folder above `path` (lower case) is in `whole`.
fn inside(whole: &HashSet<&str>, path: &str) -> bool {
    path.trim_end_matches('\\')
        .match_indices('\\')
        .any(|(at, _)| whole.contains(&path[..at]))
}

fn total(items: &BTreeMap<Key, Item>) -> u64 {
    let whole = whole_paths(items);
    items
        .iter()
        .filter(|((_, path), i)| {
            matches!(i.done, Done::Freed | Done::Recycled | Done::Rule) && !inside(&whole, path)
        })
        .fold(0, |sum, (_, i)| sum.saturating_add(i.bytes))
}

/// Items and bytes cleaned on a drive after `since_ms`, for a saved scan that is not in memory.
pub(super) fn since(state: &AppState, letter: char, since_ms: u64) -> (u64, u64) {
    let items = items_since(state, letter, since_ms);
    (items.len() as u64, total(&items))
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
    let whole = whole_paths(&items);
    let mut seen = HashSet::new();
    let mut by_rule: BTreeMap<&str, (u64, [u64; 8])> = BTreeMap::new();
    for (i, c) in report.candidates.iter().enumerate() {
        let own = key(&c.rule_id, &c.path);
        let item = items.get(&own).or_else(|| items.get(&key(&c.rule_id, "")));
        let path = own.1.as_str();
        if item.is_none() && !whole.contains(path) && !inside(&whole, path) {
            continue;
        }
        if let Ok(id) = u32::try_from(i) {
            dto.ids.push(id);
        }
        match item {
            Some(item) if item.done == Done::Freed => {
                add_files(&loaded.tree, c.node, &mut seen, &mut dto.freed_by_category);
            }
            Some(item) if item.done == Done::Rule && item.bytes > 0 => {
                let (_, sums) = by_rule
                    .entry(c.rule_id.as_str())
                    .or_insert((item.bytes, [0; 8]));
                add_files(&loaded.tree, c.node, &mut seen, sums);
            }
            _ => {}
        }
    }
    // The helper says how much a rule freed, not which files: never more than that is taken off.
    for (freed, sums) in by_rule.into_values() {
        let found = sums.iter().fold(0_u64, |a, b| a.saturating_add(*b));
        for (slot, sum) in dto.freed_by_category.iter_mut().zip(sums) {
            let part = if found <= freed {
                sum
            } else {
                u64::try_from(u128::from(sum) * u128::from(freed) / u128::from(found))
                    .unwrap_or(sum)
            };
            *slot = slot.saturating_add(part);
        }
    }
    Ok(dto)
}

#[cfg(test)]
mod tests {
    use super::trusted_since;

    #[test]
    fn a_removable_drive_only_counts_what_was_cleaned_in_this_session() {
        assert_eq!(trusted_since(10, true, 50), 10);
        assert_eq!(trusted_since(10, false, 50), 50);
        assert_eq!(trusted_since(70, false, 50), 70);
    }
}
