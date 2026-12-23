//! Safe unattended policy for scheduled runs (REQ-068, T18).
//!
//! Pure decisions over a stored plan: which items an unattended run may confirm and which rules
//! it leaves out, and the per-rule history behind the relative brake. The engine still does the
//! rest: `ConfirmRequest.unattended` makes it refuse permanent delete and manual tool approval,
//! and every item is revalidated against the protected list right before it acts.
//!
//! * Only rules the task lists, and only `seguro` ones (checked again here, whatever the file says).
//! * A `command` item runs only when its tool is `Verified` in this run's preview.
//! * Brake: a rule that would move more than `factor` times its reference **and** more than
//!   `min_bytes` is skipped as a whole; the other rules go on. The reference is the median of the
//!   last `runs` entries of `history.json`, or, with no history, the size the preview showed when
//!   the task was created.
//! * Approved set: a «clean» run acts only on the items the user saw in the app's preview when
//!   saving the task ([`within_approved`]); anything else is left out and reported. The whole
//!   run stops when what it would move exceeds the approved total by more than
//!   `max(10 %, 256 MiB)` ([`approval_brake`]).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::language::Language;
use crate::lock::CleanupGuard;
use crate::plan::PlannedItem;
use crate::scheduled_store::{
    ApprovedSet, BrakedRule, ScheduledTask, StoreError, read_limited, write_atomic,
};
use crate::texts::{format_size, text};

/// Entries kept per rule in `history.json`.
pub const MAX_HISTORY_PER_RULE: usize = 50;
/// Relative margin a run may exceed its approved total by, in percent.
pub const APPROVAL_MARGIN_PERCENT: u64 = 10;
/// Absolute margin a run may always exceed its approved total by: 256 MiB, so a small approved
/// set (a 60 MB cache) can still grow a little between runs.
pub const APPROVAL_MARGIN_MIN_BYTES: u64 = 256 * 1024 * 1024;

/// Bytes each rule moved in past runs, oldest first (`history.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// Rule id to the bytes moved or freed in each of its runs.
    pub rules: BTreeMap<String, Vec<u64>>,
}

impl History {
    /// Reads `history.json`. A file that breaks the limits or does not parse is not used: the
    /// run goes on with an empty history and the reason comes back, for a warning (REQ-062).
    #[must_use]
    pub fn load(path: &Path, _guard: &CleanupGuard<'_>) -> (Self, Option<String>) {
        match read_limited(path) {
            Ok(None) => (Self::default(), None),
            Ok(Some(text)) => match serde_json::from_str::<Self>(&text) {
                Ok(h) => (h, None),
                Err(e) => (Self::default(), Some(format!("malformed ({e})"))),
            },
            Err(e) => (Self::default(), Some(e.to_string())),
        }
    }

    /// Writes `history.json` (needs the cleanup mutex, REQ-078).
    ///
    /// # Errors
    /// Serialization or I/O error.
    pub fn save(&self, path: &Path, _guard: &CleanupGuard<'_>) -> Result<(), StoreError> {
        let json =
            serde_json::to_vec_pretty(self).map_err(|e| StoreError::Malformed(e.to_string()))?;
        write_atomic(path, &json)?;
        Ok(())
    }

    /// Adds a run of `rule_id`; keeps the newest [`MAX_HISTORY_PER_RULE`].
    pub fn record(&mut self, rule_id: &str, bytes: u64) {
        let runs = self.rules.entry(rule_id.to_owned()).or_default();
        runs.push(bytes);
        let extra = runs.len().saturating_sub(MAX_HISTORY_PER_RULE);
        runs.drain(..extra);
    }

    /// Median of the last `n` runs of the rule (the lower middle for an even count), or `None`
    /// without history.
    #[must_use]
    pub fn median(&self, rule_id: &str, n: usize) -> Option<u64> {
        let runs = self.rules.get(rule_id)?;
        let from = runs.len().saturating_sub(n.max(1));
        let mut last: Vec<u64> = runs[from..].to_vec();
        if last.is_empty() {
            return None;
        }
        last.sort_unstable();
        Some(last[(last.len() - 1) / 2])
    }
}

/// Why a rule or an item stays out of an unattended run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipKind {
    /// The rule is not `seguro` (the definition should never have got here).
    NotSafe,
    /// A command whose tool is not `Verified` in this run (REQ-076).
    ToolNotVerified {
        /// The tool.
        program: String,
    },
    /// The brake is on but there is nothing to compare with (no history and no preview) and the
    /// run is over the absolute minimum: fail closed (H4).
    NoReference {
        /// Bytes the run was going to move.
        planned: u64,
    },
    /// The relative brake stopped the rule.
    Brake {
        /// Bytes the run was going to move.
        planned: u64,
        /// Median or preview it was compared with.
        reference: u64,
    },
}

/// Something the policy left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Rule id.
    pub rule_id: String,
    /// Why.
    pub kind: SkipKind,
}

impl Skipped {
    /// What the result of the task and its notice say, in the language of the app.
    #[must_use]
    pub fn message(&self, lang: Language) -> String {
        let rule = ("rule_id", self.rule_id.as_str());
        let size = |bytes: u64| format_size(lang, bytes);
        match &self.kind {
            SkipKind::NotSafe => text(lang, "task.not_safe", &[rule]),
            SkipKind::ToolNotVerified { program } => {
                text(lang, "task.tool_unverified", &[rule, ("tool", program)])
            }
            SkipKind::NoReference { planned } => text(
                lang,
                "task.no_reference",
                &[rule, ("planned", &size(*planned))],
            ),
            SkipKind::Brake { planned, reference } => text(
                lang,
                "task.rule_brake",
                &[
                    rule,
                    ("planned", &size(*planned)),
                    ("reference", &size(*reference)),
                ],
            ),
        }
    }
}

/// What an unattended run may confirm.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    /// Candidate ids to confirm.
    pub chosen: Vec<u32>,
    /// Rules and items left out, with the reason.
    pub skipped: Vec<Skipped>,
    /// Bytes planned for the chosen items, per rule.
    pub per_rule: BTreeMap<String, u64>,
}

impl Selection {
    /// Rules the brake stopped.
    #[must_use]
    pub fn braked(&self) -> Vec<BrakedRule> {
        self.skipped
            .iter()
            .filter_map(|s| match s.kind {
                SkipKind::Brake { planned, reference } => Some(BrakedRule {
                    rule_id: s.rule_id.clone(),
                    planned_bytes: planned,
                    reference_bytes: reference,
                }),
                _ => None,
            })
            .collect()
    }
}

/// Applies the policy to the items of a stored plan. `is_safe` answers whether a rule id is a
/// `seguro` rule of the embedded seed.
#[must_use]
pub fn select(
    task: &ScheduledTask,
    items: &[PlannedItem],
    history: &History,
    is_safe: &dyn Fn(&str) -> bool,
) -> Selection {
    let mut selection = Selection::default();
    for rule_id in &task.rules {
        let of_rule: Vec<&PlannedItem> = items.iter().filter(|i| &i.rule_id == rule_id).collect();
        if of_rule.is_empty() {
            continue;
        }
        if !is_safe(rule_id) {
            selection.skipped.push(Skipped {
                rule_id: rule_id.clone(),
                kind: SkipKind::NotSafe,
            });
            continue;
        }
        let mut runnable: Vec<&PlannedItem> = Vec::new();
        for item in of_rule {
            match &item.command {
                Some(cmd) if !cmd.verification.allows_run() => {
                    selection.skipped.push(Skipped {
                        rule_id: rule_id.clone(),
                        kind: SkipKind::ToolNotVerified {
                            program: cmd.program.to_string(),
                        },
                    });
                }
                _ => runnable.push(item),
            }
        }
        if runnable.is_empty() {
            continue;
        }
        let planned: u64 = runnable.iter().map(|i| i.size_on_disk).sum();
        if task.brake.enabled {
            // A braked rule records nothing, so its median alone would hold it back for ever:
            // approving a bigger preview releases it.
            let reference = history
                .median(rule_id, task.brake.runs as usize)
                .max(task.preview_bytes.get(rule_id).copied());
            match reference {
                Some(reference)
                    if planned > reference.saturating_mul(u64::from(task.brake.factor))
                        && planned > task.brake.min_bytes =>
                {
                    selection.skipped.push(Skipped {
                        rule_id: rule_id.clone(),
                        kind: SkipKind::Brake { planned, reference },
                    });
                    continue;
                }
                None if planned > task.brake.min_bytes => {
                    selection.skipped.push(Skipped {
                        rule_id: rule_id.clone(),
                        kind: SkipKind::NoReference { planned },
                    });
                    continue;
                }
                _ => {}
            }
        }
        selection.chosen.extend(runnable.iter().map(|i| i.id));
        selection.per_rule.insert(rule_id.clone(), planned);
    }
    selection.chosen.sort_unstable();
    selection
}

/// Most bytes a run may move for an approved total: `approved + max(10 % of it, 256 MiB)`.
#[must_use]
pub fn approval_limit(approved: u64) -> u64 {
    let relative =
        approved / 100 * APPROVAL_MARGIN_PERCENT + approved % 100 * APPROVAL_MARGIN_PERCENT / 100;
    approved.saturating_add(relative.max(APPROVAL_MARGIN_MIN_BYTES))
}

/// Comparable form of a path for the approved set: backslashes, no trailing separator, lower
/// case (Windows compares names without case). A path that does not compare equal is treated as
/// not approved, which only ever leaves an item out.
#[must_use]
pub fn path_key(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Items of a rule that the run found outside the approved set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    /// Rule id.
    pub rule_id: String,
    /// How many items.
    pub items: u64,
    /// Their bytes on disk.
    pub bytes: u64,
}

/// The items of this run that the user approved (same rule and same path as an item of the
/// preview saved with the task), and per rule what was left out. Ids are kept, so the chosen
/// ids still point into the full plan.
#[must_use]
pub fn within_approved(
    items: &[PlannedItem],
    approved: &ApprovedSet,
) -> (Vec<PlannedItem>, Vec<Outside>) {
    let keys: std::collections::BTreeSet<(&str, String)> = approved
        .items
        .iter()
        .map(|i| (i.rule_id.as_str(), path_key(&i.path)))
        .collect();
    let mut inside = Vec::new();
    let mut outside: BTreeMap<String, Outside> = BTreeMap::new();
    for item in items {
        if keys.contains(&(item.rule_id.as_str(), path_key(&item.path))) {
            inside.push(item.clone());
        } else {
            let entry = outside
                .entry(item.rule_id.clone())
                .or_insert_with(|| Outside {
                    rule_id: item.rule_id.clone(),
                    items: 0,
                    bytes: 0,
                });
            entry.items += 1;
            entry.bytes = entry.bytes.saturating_add(item.size_on_disk);
        }
    }
    (inside, outside.into_values().collect())
}

/// A run stopped as a whole because it would move more than was approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalBrake {
    /// Bytes the run was going to move.
    pub planned: u64,
    /// Bytes the user approved.
    pub approved: u64,
    /// The limit it went over ([`approval_limit`] of `approved`).
    pub limit: u64,
    /// Per rule: planned against approved bytes.
    pub rules: Vec<BrakedRule>,
}

/// Whether the chosen items exceed the approved total by more than the margin
/// (`approved + max(10 %, 256 MiB)`); then nothing of the run may be moved.
#[must_use]
pub fn approval_brake(selection: &Selection, approved: &ApprovedSet) -> Option<ApprovalBrake> {
    let planned = selection
        .per_rule
        .values()
        .fold(0u64, |sum, b| sum.saturating_add(*b));
    let total = approved.total_bytes();
    let limit = approval_limit(total);
    if planned <= limit {
        return None;
    }
    let mut per_rule_approved: BTreeMap<&str, u64> = BTreeMap::new();
    for item in &approved.items {
        let entry = per_rule_approved.entry(item.rule_id.as_str()).or_default();
        *entry = entry.saturating_add(item.bytes);
    }
    let rules = selection
        .per_rule
        .iter()
        .map(|(rule_id, bytes)| BrakedRule {
            rule_id: rule_id.clone(),
            planned_bytes: *bytes,
            reference_bytes: per_rule_approved
                .get(rule_id.as_str())
                .copied()
                .unwrap_or(0),
        })
        .collect();
    Some(ApprovalBrake {
        planned,
        approved: total,
        limit,
        rules,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use spacewise_rules::model::Method;

    use super::*;
    use crate::command::VerificationStatus;
    use crate::plan::PlannedCommand;
    use crate::scheduled_store::TaskMode;

    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;

    fn item(id: u32, rule: &str, size: u64) -> PlannedItem {
        PlannedItem {
            id,
            rule_id: rule.to_owned(),
            path: format!(r"C:\x\{rule}{id}"),
            rule_root: r"C:\x".to_owned(),
            size_on_disk: size,
            identity: None,
            is_link: false,
            method: Method::Delete,
            permanent_allowed: true,
            command: None,
        }
    }

    fn command_item(id: u32, rule: &str, v: VerificationStatus) -> PlannedItem {
        let mut i = item(id, rule, 5 * MB);
        i.method = Method::Command;
        i.command = Some(PlannedCommand {
            program: "uv".into(),
            argv: vec![],
            exe: r"C:\t\uv.exe".into(),
            command_line: "uv".into(),
            manual_line: "uv".into(),
            verification: v,
            sha256: None,
            blocked: false,
        });
        i
    }

    fn task(rules: &[&str]) -> ScheduledTask {
        let mut t = ScheduledTask::new("t", rules);
        t.mode = TaskMode::Clean;
        t
    }

    fn history(rule: &str, runs: &[u64]) -> History {
        let mut h = History::default();
        for r in runs {
            h.record(rule, *r);
        }
        h
    }

    fn safe(_: &str) -> bool {
        true
    }

    /// REQ-068: median 200 MB, a rule going for 1.5 GB is braked and another rule is cleaned.
    #[test]
    fn a_rule_over_three_times_its_median_and_one_gb_is_skipped_and_the_rest_runs() {
        let mut h = history("big", &[200 * MB; 5]);
        h.record("normal", 100 * MB);
        let items = [item(0, "big", GB + 512 * MB), item(1, "normal", 150 * MB)];
        let s = select(&task(&["big", "normal"]), &items, &h, &safe);
        assert_eq!(s.chosen, vec![1]);
        let braked = s.braked();
        assert_eq!(braked.len(), 1);
        assert_eq!(braked[0].rule_id, "big");
        assert_eq!(braked[0].reference_bytes, 200 * MB);
    }

    /// REQ-068: median 10 MB and 200 MB planned is over 3x but under 1 GB: it runs.
    #[test]
    fn over_three_times_but_under_the_minimum_still_runs() {
        let h = history("cache", &[10 * MB; 3]);
        let s = select(&task(&["cache"]), &[item(0, "cache", 200 * MB)], &h, &safe);
        assert_eq!(s.chosen, vec![0]);
        assert!(s.skipped.is_empty());
    }

    /// REQ-068: the first run compares with the preview saved at creation.
    #[test]
    fn first_run_uses_the_saved_preview_as_reference() {
        let mut t = task(&["cache"]);
        t.preview_bytes.insert("cache".into(), 100 * MB);
        let s = select(&t, &[item(0, "cache", 2 * GB)], &History::default(), &safe);
        assert!(s.chosen.is_empty());
        assert_eq!(s.braked()[0].reference_bytes, 100 * MB);
    }

    /// Approving a bigger preview releases a rule its old median had braked; a median above the
    /// preview still counts.
    #[test]
    fn the_reference_is_the_larger_of_the_median_and_the_approved_preview() {
        let h = history("cache", &[200 * MB; 5]);
        let mut t = task(&["cache"]);
        t.preview_bytes.insert("cache".into(), GB + 512 * MB);
        let s = select(&t, &[item(0, "cache", GB + 512 * MB)], &h, &safe);
        assert_eq!(s.chosen, vec![0]);
        let s = select(&t, &[item(0, "cache", 5 * GB)], &h, &safe);
        assert_eq!(s.braked()[0].reference_bytes, GB + 512 * MB);

        t.preview_bytes.insert("cache".into(), 100 * MB);
        let s = select(&t, &[item(0, "cache", 2 * GB)], &h, &safe);
        assert_eq!(s.braked()[0].reference_bytes, 200 * MB);
    }

    /// H4: without history nor preview, a run over the minimum is skipped with a notice (fail
    /// closed); one under the minimum cannot trip the brake and runs.
    #[test]
    fn without_any_reference_a_big_run_is_skipped_and_a_small_one_runs() {
        let s = select(
            &task(&["cache"]),
            &[item(0, "cache", 2 * GB)],
            &History::default(),
            &safe,
        );
        assert!(s.chosen.is_empty());
        assert_eq!(s.skipped.len(), 1);
        assert_eq!(s.skipped[0].kind, SkipKind::NoReference { planned: 2 * GB });
        assert!(
            s.skipped[0]
                .message(Language::Es)
                .contains("no hay con qué")
        );
        let s = select(
            &task(&["cache"]),
            &[item(0, "cache", 200 * MB)],
            &History::default(),
            &safe,
        );
        assert_eq!(s.chosen, vec![0]);
    }

    /// REQ-068: brake off, nothing is skipped by size; the factor and the minimum are settings.
    #[test]
    fn disabled_brake_skips_nothing_and_settings_apply() {
        let h = history("big", &[MB; 5]);
        let mut t = task(&["big"]);
        t.brake.enabled = false;
        assert_eq!(
            select(&t, &[item(0, "big", 9 * GB)], &h, &safe).chosen,
            vec![0]
        );
        t.brake.enabled = true;
        t.brake.factor = 100;
        t.brake.min_bytes = 0;
        // 100 MB is under 100x 1 MB: runs. 200 MB is over: braked.
        assert_eq!(
            select(&t, &[item(0, "big", 100 * MB)], &h, &safe).chosen,
            vec![0]
        );
        assert!(
            select(&t, &[item(0, "big", 200 * MB)], &h, &safe)
                .chosen
                .is_empty()
        );
    }

    /// REQ-068: only the last N runs count.
    #[test]
    fn median_uses_the_last_n_runs() {
        let h = history("r", &[900, 900, 900, 1, 2, 3, 4, 5]);
        assert_eq!(h.median("r", 5), Some(3));
        assert_eq!(h.median("r", 1), Some(5));
        assert_eq!(h.median("none", 5), None);
    }

    /// REQ-068: a command runs only with a verified tool; unknown or untrusted are skipped.
    #[test]
    fn commands_need_a_verified_tool() {
        let h = History::default();
        for status in [
            VerificationStatus::Unknown { reason: "x".into() },
            VerificationStatus::Untrusted { reason: "x".into() },
            VerificationStatus::NotVerified,
        ] {
            let s = select(&task(&["uv"]), &[command_item(0, "uv", status)], &h, &safe);
            assert!(s.chosen.is_empty());
            assert!(matches!(
                s.skipped[0].kind,
                SkipKind::ToolNotVerified { .. }
            ));
        }
        let ok = select(
            &task(&["uv"]),
            &[command_item(0, "uv", VerificationStatus::Verified)],
            &h,
            &safe,
        );
        assert_eq!(ok.chosen, vec![0]);
    }

    /// REQ-007 of 0.7: what was left out is said whole in the language of the app.
    #[test]
    fn the_reasons_are_told_in_every_language() {
        for kind in [
            SkipKind::NotSafe,
            SkipKind::ToolNotVerified {
                program: "uv".to_owned(),
            },
            SkipKind::NoReference { planned: 2 * GB },
            SkipKind::Brake {
                planned: 3 * GB,
                reference: GB,
            },
        ] {
            let skipped = Skipped {
                rule_id: "npm-cache".to_owned(),
                kind,
            };
            let told: std::collections::BTreeSet<String> = Language::ALL
                .iter()
                .map(|lang| skipped.message(*lang))
                .collect();
            assert_eq!(told.len(), Language::ALL.len(), "{told:?}");
            assert!(
                told.iter()
                    .all(|m| m.contains("`npm-cache`") && !m.contains('{'))
            );
        }
    }

    /// REQ-068: only the rules of the task, and a rule that is not `seguro` never.
    #[test]
    fn only_listed_safe_rules_are_chosen() {
        let items = [item(0, "a", MB), item(1, "b", MB), item(2, "c", MB)];
        let only_a_and_c = |r: &str| r != "c";
        let s = select(
            &task(&["a", "c"]),
            &items,
            &History::default(),
            &only_a_and_c,
        );
        assert_eq!(s.chosen, vec![0]);
        assert_eq!(s.skipped[0].kind, SkipKind::NotSafe);
    }

    #[test]
    fn history_keeps_the_newest_entries_and_round_trips_through_the_file() {
        let mut h = History::default();
        for i in 0..60 {
            h.record("r", i);
        }
        assert_eq!(h.rules["r"].len(), MAX_HISTORY_PER_RULE);
        assert_eq!(h.rules["r"][0], 10);
    }

    fn approved(items: &[(&str, &str, u64)]) -> ApprovedSet {
        ApprovedSet {
            task_id: "t".into(),
            approval_id: "a1".into(),
            items: items
                .iter()
                .map(|(rule, path, bytes)| crate::scheduled_store::ApprovedItem {
                    rule_id: (*rule).to_owned(),
                    path: (*path).to_owned(),
                    bytes: *bytes,
                })
                .collect(),
        }
    }

    fn at(id: u32, rule: &str, path: &str, size: u64) -> PlannedItem {
        let mut i = item(id, rule, size);
        i.path = path.to_owned();
        i
    }

    /// The bug of the PC test (2026-12-12): the user approved a 60 MB Angular cache inside the
    /// chosen projects folder; the run found 21.3 GB of caches in another folder. Only the
    /// approved item survives, the rest is reported per rule and never chosen.
    #[test]
    fn only_the_approved_items_survive_and_the_rest_is_reported() {
        let set = approved(&[("angular-cache", r"D:\Elegida\app\.angular\cache", 60 * MB)]);
        let items = [
            at(
                0,
                "angular-cache",
                r"d:\elegida\APP\.angular\cache\",
                61 * MB,
            ),
            at(
                1,
                "angular-cache",
                r"C:\Users\usuario\Projects\a\.angular\cache",
                300 * MB,
            ),
            at(
                2,
                "node-modules-projects",
                r"C:\Users\usuario\Projects\a\node_modules",
                21 * GB,
            ),
            // Same path, another rule: not approved either.
            at(
                3,
                "node-modules-projects",
                r"D:\Elegida\app\.angular\cache",
                MB,
            ),
        ];
        let (inside, outside) = within_approved(&items, &set);
        assert_eq!(inside.iter().map(|i| i.id).collect::<Vec<_>>(), vec![0]);
        assert_eq!(
            outside,
            vec![
                Outside {
                    rule_id: "angular-cache".into(),
                    items: 1,
                    bytes: 300 * MB,
                },
                Outside {
                    rule_id: "node-modules-projects".into(),
                    items: 2,
                    bytes: 21 * GB + MB,
                },
            ]
        );
        let mut t = task(&["angular-cache", "node-modules-projects"]);
        t.preview_bytes.insert("angular-cache".into(), 60 * MB);
        let s = select(&t, &inside, &History::default(), &safe);
        assert_eq!(s.chosen, vec![0]);
        assert!(approval_brake(&s, &set).is_none());
    }

    /// The approval brake: the limit is the approved total plus 10 % or 256 MiB, whichever is
    /// larger.
    #[test]
    fn the_approval_limit_is_ten_percent_or_256_mib() {
        assert_eq!(approval_limit(0), 256 * MB);
        assert_eq!(approval_limit(60 * MB), 60 * MB + 256 * MB);
        assert_eq!(approval_limit(10 * GB), 11 * GB);
        assert_eq!(approval_limit(u64::MAX), u64::MAX);
    }

    /// A run over the limit stops as a whole, with the planned and approved bytes per rule; one
    /// at the limit runs.
    #[test]
    fn a_run_over_the_approved_estimate_is_stopped_as_a_whole() {
        let set = approved(&[("a", r"C:\x\a", 10 * GB), ("b", r"C:\x\b", 100 * MB)]);
        let mut t = task(&["a", "b"]);
        t.brake.enabled = false;
        // 10 GiB + 100 MiB approved: the limit is 11 GiB + 110 MiB (10 %).
        let fits = [
            at(0, "a", r"C:\x\a", 11 * GB),
            at(1, "b", r"C:\x\b", 110 * MB),
        ];
        let s = select(&t, &fits, &History::default(), &safe);
        assert_eq!(s.chosen, vec![0, 1]);
        assert!(approval_brake(&s, &set).is_none());

        let over = [
            at(0, "a", r"C:\x\a", 11 * GB),
            at(1, "b", r"C:\x\b", 111 * MB),
        ];
        let s = select(&t, &over, &History::default(), &safe);
        let brake = approval_brake(&s, &set).expect("over the limit");
        assert_eq!(brake.approved, 10 * GB + 100 * MB);
        assert_eq!(brake.planned, 11 * GB + 111 * MB);
        assert_eq!(brake.limit, 11 * GB + 110 * MB);
        assert_eq!(brake.rules.len(), 2);
        assert_eq!(brake.rules[1].rule_id, "b");
        assert_eq!(brake.rules[1].reference_bytes, 100 * MB);

        // A small approved set: 60 MB may grow to 316 MB, not to 317 MB.
        let small = approved(&[("a", r"C:\x\a", 60 * MB)]);
        let ok = select(
            &t,
            &[at(0, "a", r"C:\x\a", 316 * MB)],
            &History::default(),
            &safe,
        );
        assert!(approval_brake(&ok, &small).is_none());
        let big = select(
            &t,
            &[at(0, "a", r"C:\x\a", 317 * MB)],
            &History::default(),
            &safe,
        );
        assert!(approval_brake(&big, &small).is_some());
    }
}
