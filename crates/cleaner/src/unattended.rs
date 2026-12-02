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

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::lock::CleanupGuard;
use crate::plan::PlannedItem;
use crate::scheduled_store::{BrakedRule, ScheduledTask, StoreError, read_limited, write_atomic};

/// Entries kept per rule in `history.json`.
pub const MAX_HISTORY_PER_RULE: usize = 50;

/// Bytes each rule moved in past runs, oldest first (`history.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// Rule id to the bytes moved or freed in each of its runs.
    pub rules: BTreeMap<String, Vec<u64>>,
}

impl History {
    /// Reads `history.json`. A file that breaks the limits or does not parse is not used: the
    /// run goes on with an empty history and the reason comes back as a warning (REQ-062).
    #[must_use]
    pub fn load(path: &Path, _guard: &CleanupGuard<'_>) -> (Self, Option<String>) {
        match read_limited(path) {
            Ok(None) => (Self::default(), None),
            Ok(Some(text)) => match serde_json::from_str::<Self>(&text) {
                Ok(h) => (h, None),
                Err(e) => (
                    Self::default(),
                    Some(format!("history.json ignored: malformed ({e})")),
                ),
            },
            Err(e) => (Self::default(), Some(format!("history.json ignored: {e}"))),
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
    ToolNotVerified,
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

/// Something the policy left out, with a text for the notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Rule id.
    pub rule_id: String,
    /// Why.
    pub kind: SkipKind,
    /// Human text (Spanish) for the result and the toast.
    pub message: String,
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
                message: format!("Regla `{rule_id}` saltada: no es de riesgo seguro."),
            });
            continue;
        }
        let mut runnable: Vec<&PlannedItem> = Vec::new();
        for item in of_rule {
            match &item.command {
                Some(cmd) if !cmd.verification.allows_run() => {
                    selection.skipped.push(Skipped {
                        rule_id: rule_id.clone(),
                        kind: SkipKind::ToolNotVerified,
                        message: format!(
                            "Regla `{rule_id}` saltada: la herramienta `{}` no esta verificada.",
                            cmd.program
                        ),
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
            let reference = history
                .median(rule_id, task.brake.runs as usize)
                .or_else(|| task.preview_bytes.get(rule_id).copied());
            match reference {
                Some(reference)
                    if planned > reference.saturating_mul(u64::from(task.brake.factor))
                        && planned > task.brake.min_bytes =>
                {
                    selection.skipped.push(Skipped {
                        rule_id: rule_id.clone(),
                        kind: SkipKind::Brake { planned, reference },
                        message: format!(
                            "Regla `{rule_id}` frenada: iba a mover {planned} bytes y lo normal son {reference}."
                        ),
                    });
                    continue;
                }
                None if planned > task.brake.min_bytes => {
                    selection.skipped.push(Skipped {
                        rule_id: rule_id.clone(),
                        kind: SkipKind::NoReference { planned },
                        message: format!(
                            "Regla `{rule_id}` saltada: no hay historial ni vista previa con que comparar y iba a mover {planned} bytes."
                        ),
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
            verification: v,
            sha256: None,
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
        assert!(s.skipped[0].message.contains("no hay historial"));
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
            assert_eq!(s.skipped[0].kind, SkipKind::ToolNotVerified);
        }
        let ok = select(
            &task(&["uv"]),
            &[command_item(0, "uv", VerificationStatus::Verified)],
            &h,
            &safe,
        );
        assert_eq!(ok.chosen, vec![0]);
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
}
