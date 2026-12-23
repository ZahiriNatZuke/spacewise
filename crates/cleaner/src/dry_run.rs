//! Report of a cleanup, real or dry-run (REQ-027, REQ-029, T17).
//!
//! A dry-run produces the same [`CleanReport`] as a real run (same items, paths, sizes,
//! actions and command lines) with [`ItemResult::DryRun`] as the result of each item. It never
//! opens a file for writing and never calls the executor, so no command is launched.

use std::path::PathBuf;

use crate::command::{CommandError, RunOutcome};
use crate::decide::{RejectReason, SkipReason};
use crate::delete::{CleanOutcome, DeleteOutcome};
use crate::kept_inside::KeptInside;
use crate::oplog::{OpAction, OpRecord};
use crate::plan::{PlanId, PlannedAction, PlannedItem};
use crate::recycle::{NotRecycledReason, RecycleOutcome};

/// What happened to one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemResult {
    /// Dry-run: nothing was touched and nothing was launched.
    DryRun,
    /// In the Recycle Bin: the space is not freed until the bin is emptied (REQ-029).
    MovedToRecycleBin {
        /// Where the shell put it.
        bin_path: PathBuf,
    },
    /// The folder stayed and its other entries went to the Recycle Bin one by one: it is the
    /// root of its rule, or it holds protected entries or cloud files, which stayed (REQ-030,
    /// REQ-033). The space is not freed until the bin is emptied (REQ-029).
    ContentsMovedToRecycleBin {
        /// Entries sent (a subfolder sent whole counts once).
        recycled: u64,
        /// Protected or recent entries and cloud files left in place on purpose.
        kept: u64,
        /// Entries the Recycle Bin did not take, or not verifiably.
        failed: u64,
        /// Paths of the entries sent, to size what went.
        sent_paths: Vec<PathBuf>,
        /// Paths of the entries left in place on purpose, to size what stayed.
        kept_paths: Vec<PathBuf>,
        /// Paths of the entries that stayed or are not verifiably in the bin.
        failed_paths: Vec<PathBuf>,
    },
    /// Deleted for good: the space is free (REQ-050). Nothing failed; what stayed did so on
    /// purpose and was never in the size of the item.
    Freed {
        /// Entries deleted, the item included.
        entries: u64,
        /// Protected or recent entries and cloud files left in place on purpose.
        kept: u64,
    },
    /// Some entries of a folder were deleted and some could not be.
    PartiallyFreed {
        /// Entries deleted.
        deleted: u64,
        /// Entries that could not be deleted.
        failed: u64,
    },
    /// The Recycle Bin could not take it; it stays where it was.
    NotRecycled(NotRecycledReason),
    /// It left its place but is not verifiably in the bin: an error, never freed space.
    Unverified,
    /// It changed since the preview; not touched.
    Skipped(SkipReason),
    /// The order is not allowed; not touched.
    Rejected(RejectReason),
    /// The operation failed; Win32 error.
    Failed(i32),
    /// The command finished.
    CommandRan {
        /// Exit code, if readable.
        exit_code: Option<u32>,
        /// The time limit expired.
        timed_out: bool,
        /// SHA-256 of what was launched.
        sha256: Option<String>,
        /// The launch rested on a manual approval.
        approved_by_user: bool,
        /// Reason the package changed after the check, found by a second pass once the child
        /// exited: the run is untrusted a posteriori (REQ-074).
        untrusted_after: Option<String>,
    },
    /// The command was not launched.
    CommandNotRun {
        /// Stable reason.
        reason: CommandNotRun,
        /// Text of the error, for the log.
        detail: String,
    },
    /// The user cancelled before this item started.
    NotStarted,
}

/// Why a command was not launched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandNotRun {
    /// The hash changed since the preview (REQ-076).
    HashChanged,
    /// The verifier did not approve the tool.
    NotVerified,
    /// A manual approval is not valid in this (unattended) run.
    ManualApprovalNotAllowed,
    /// The tool is not installed.
    Guide,
    /// An ancestor folder holds configuration the tool would pick up.
    Blocked,
    /// Other error (argument, environment, process).
    Error,
    /// The stored plan has no command for this item, or no runner is configured.
    NoRunner,
    /// The tool waited for another program to release its cache and was stopped (0.4.1).
    InUse,
    /// The person stopped the cleanup while the tool ran.
    Cancelled,
    /// Its folder holds something the user excluded, and the tool would empty it whole.
    ExcludedInside,
    /// Its folder holds something protected, or could not be read whole.
    ProtectedInside,
}

impl CommandNotRun {
    const fn token(self) -> &'static str {
        match self {
            Self::HashChanged => "hash_changed",
            Self::NotVerified => "not_verified",
            Self::ManualApprovalNotAllowed => "manual_approval_not_allowed",
            Self::Guide => "guide",
            Self::Blocked => "blocked",
            Self::Error => "error",
            Self::NoRunner => "no_runner",
            Self::InUse => "tool_in_use",
            Self::Cancelled => "cancelled",
            Self::ExcludedInside => "excluded_inside",
            Self::ProtectedInside => "protected_inside",
        }
    }
}

impl ItemResult {
    /// Result of a file item from what T15 reported.
    #[must_use]
    pub fn from_clean(outcome: CleanOutcome) -> Self {
        match outcome {
            CleanOutcome::Recycled(RecycleOutcome::Recycled { bin_path }) => {
                Self::MovedToRecycleBin { bin_path }
            }
            CleanOutcome::Recycled(RecycleOutcome::NotRecycled(r)) => Self::NotRecycled(r),
            CleanOutcome::Recycled(RecycleOutcome::Unverified { .. }) => Self::Unverified,
            CleanOutcome::Recycled(RecycleOutcome::Rejected) => {
                Self::Rejected(RejectReason::NotExecutable)
            }
            CleanOutcome::Recycled(RecycleOutcome::Contents(r)) => {
                Self::ContentsMovedToRecycleBin {
                    recycled: r.recycled.len() as u64,
                    kept: r.kept_protected + r.kept_cloud + r.kept_recent,
                    failed: r.not_recycled + r.unverified,
                    sent_paths: r.sent_paths,
                    kept_paths: r.kept_paths,
                    failed_paths: r.failed_paths,
                }
            }
            CleanOutcome::Deleted(DeleteOutcome::Deleted { entries }) => {
                Self::Freed { entries, kept: 0 }
            }
            CleanOutcome::Deleted(DeleteOutcome::Partial(report)) if report.failed == 0 => {
                Self::Freed {
                    entries: report.deleted,
                    kept: report.kept_protected + report.kept_cloud + report.kept_recent,
                }
            }
            CleanOutcome::Deleted(DeleteOutcome::Partial(report)) => Self::PartiallyFreed {
                deleted: report.deleted,
                failed: report.failed,
            },
            CleanOutcome::Deleted(DeleteOutcome::Failed(code)) => Self::Failed(code),
            CleanOutcome::Deleted(DeleteOutcome::Cloud) => Self::Skipped(SkipReason::Cloud),
            CleanOutcome::Deleted(DeleteOutcome::Rejected) => {
                Self::Rejected(RejectReason::NotExecutable)
            }
            CleanOutcome::Skipped(r) => Self::Skipped(r),
            CleanOutcome::Rejected(r) => Self::Rejected(r),
            CleanOutcome::HandleUnreadable(code) => Self::Failed(code),
        }
    }

    /// A command that was not launched because of what its folder holds.
    #[must_use]
    pub fn from_kept_inside(kept: KeptInside) -> Self {
        let (reason, detail) = match kept {
            KeptInside::Excluded => (
                CommandNotRun::ExcludedInside,
                "its folder holds paths the user excluded: not launched",
            ),
            KeptInside::Protected => (
                CommandNotRun::ProtectedInside,
                "its folder holds protected files or folders: not launched",
            ),
            KeptInside::Unreadable => (
                CommandNotRun::ProtectedInside,
                "its folder could not be read whole: not launched",
            ),
        };
        Self::CommandNotRun {
            reason,
            detail: detail.to_owned(),
        }
    }

    /// Result of a command item.
    #[must_use]
    pub fn from_command(result: Result<RunOutcome, CommandError>) -> Self {
        match result {
            Ok(out) => Self::CommandRan {
                exit_code: out.exit_code,
                timed_out: out.timed_out,
                sha256: out.sha256,
                approved_by_user: out.approved_by_user,
                untrusted_after: out.untrusted_after,
            },
            Err(e) => {
                let reason = match &e {
                    CommandError::HashChanged { .. } => CommandNotRun::HashChanged,
                    CommandError::NotVerified(_) => CommandNotRun::NotVerified,
                    CommandError::ManualApprovalNotAllowed => {
                        CommandNotRun::ManualApprovalNotAllowed
                    }
                    CommandError::Guide(_) => CommandNotRun::Guide,
                    CommandError::Blocked(_) => CommandNotRun::Blocked,
                    CommandError::InUse { .. } => CommandNotRun::InUse,
                    CommandError::Cancelled => CommandNotRun::Cancelled,
                    _ => CommandNotRun::Error,
                };
                Self::CommandNotRun {
                    reason,
                    detail: e.to_string(),
                }
            }
        }
    }

    /// Stable text for the log and for the UI to key on.
    #[must_use]
    pub fn token(&self) -> String {
        match self {
            Self::DryRun => "dry_run".to_owned(),
            Self::MovedToRecycleBin { .. } => "moved_to_recycle_bin".to_owned(),
            Self::ContentsMovedToRecycleBin { .. } => "contents_moved_to_recycle_bin".to_owned(),
            Self::Freed { .. } => "freed".to_owned(),
            Self::PartiallyFreed { .. } => "partially_freed".to_owned(),
            Self::NotRecycled(_) => "not_recycled".to_owned(),
            Self::Unverified => "unverified".to_owned(),
            Self::Skipped(_) => "skipped".to_owned(),
            Self::Rejected(_) => "rejected".to_owned(),
            Self::Failed(_) => "failed".to_owned(),
            Self::CommandRan {
                exit_code,
                timed_out,
                ..
            } if *timed_out || exit_code.is_some_and(|c| c != 0) => "command_ran:error".to_owned(),
            Self::CommandRan { .. } => "command_ran".to_owned(),
            Self::CommandNotRun { reason, .. } => format!("command_not_run:{}", reason.token()),
            Self::NotStarted => "not_started".to_owned(),
        }
    }

    /// Extra text for the log line (bin path, reason, counts).
    #[must_use]
    pub fn detail(&self) -> Option<String> {
        match self {
            Self::MovedToRecycleBin { bin_path } => Some(bin_path.to_string_lossy().into_owned()),
            Self::ContentsMovedToRecycleBin {
                recycled,
                kept,
                failed,
                ..
            } => Some(format!("recycled={recycled} kept={kept} failed={failed}")),
            Self::Freed { entries, kept: 0 } => Some(format!("entries={entries}")),
            Self::Freed { entries, kept } => Some(format!("entries={entries} kept={kept}")),
            Self::PartiallyFreed { deleted, failed } => {
                Some(format!("deleted={deleted} failed={failed}"))
            }
            Self::NotRecycled(r) => Some(format!("{r:?}")),
            Self::Skipped(r) => Some(format!("{r:?}")),
            Self::Rejected(r) => Some(format!("{r:?}")),
            Self::Failed(code) => Some(format!("win32={code}")),
            Self::CommandRan {
                exit_code,
                timed_out,
                untrusted_after,
                ..
            } => Some(match untrusted_after {
                None => format!("exit_code={exit_code:?} timed_out={timed_out}"),
                Some(why) => {
                    format!("exit_code={exit_code:?} timed_out={timed_out} untrusted_after={why}")
                }
            }),
            Self::CommandNotRun { detail, .. } => Some(detail.clone()),
            Self::DryRun | Self::Unverified | Self::NotStarted => None,
        }
    }
}

/// The log detail of a folder sent entry by entry, with the bytes that went.
pub(crate) fn with_sent(detail: &str, sent: u64) -> String {
    format!("{detail} sent={sent}")
}

/// One line of the report (and, for a real run, of the log).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemReport {
    /// Candidate id in the plan.
    pub candidate_id: u32,
    /// Rule.
    pub rule_id: String,
    /// Original path.
    pub path: String,
    /// Bytes on disk the preview showed; in a dry-run, never more than what would go now.
    pub size_on_disk: u64,
    /// What the plan asked for.
    pub action: PlannedAction,
    /// Exact command line, for commands (REQ-027).
    pub command_line: Option<String>,
    /// Result.
    pub result: ItemResult,
    /// Bytes of the scan that went from a folder sent entry by entry. `None` when nobody could
    /// measure it (the scan is gone).
    pub measured_bytes: Option<u64>,
    /// How much the free space of the item's drive grew while this item ran, measured right
    /// before and right after it (0.4.1). `None` when it could not be measured. For a tool this
    /// is what it freed; for an item sent to the Recycle Bin, growth means Windows deleted it
    /// for good instead (it did not fit in the bin).
    pub disk_freed: Option<u64>,
    /// How much the Recycle Bin of that drive grew while this item ran (0.4.1). `None` when it
    /// could not be read. Tells a Windows purge of older items (the bin grows with what was
    /// sent) from one of what was just sent (it does not).
    pub bin_grew: Option<u64>,
}

impl ItemReport {
    /// Bytes of this item now in the Recycle Bin. Of a folder sent entry by entry, what went this
    /// time: a second pass over what stayed the first time does not count the folder again.
    #[must_use]
    pub fn sent_bytes(&self) -> u64 {
        match self.result {
            ItemResult::MovedToRecycleBin { .. } => self.size_on_disk,
            ItemResult::ContentsMovedToRecycleBin {
                recycled, failed, ..
            } => self
                .measured_bytes
                .unwrap_or(if recycled > 0 && failed == 0 {
                    self.size_on_disk
                } else {
                    0
                }),
            _ => 0,
        }
    }

    pub(crate) fn new(item: &PlannedItem, action: PlannedAction, result: ItemResult) -> Self {
        Self {
            candidate_id: item.id,
            rule_id: item.rule_id.clone(),
            path: item.path.clone(),
            size_on_disk: item.size_on_disk,
            action,
            command_line: item.command.as_ref().map(|c| c.command_line.clone()),
            result,
            measured_bytes: None,
            disk_freed: None,
            bin_grew: None,
        }
    }

    /// Sent to the Recycle Bin, but the drive won at least half of it and the bin did not grow
    /// by half of it: Windows deleted it for good because it did not fit in the bin (0.4.1).
    /// When Windows made room by deleting older items, the drive wins too, but the bin grows
    /// with what was sent: that item is in the bin. Unread, the bin does not rule it out.
    #[must_use]
    pub fn bin_overflowed(&self) -> bool {
        let sent = self.sent_bytes();
        let half = |bytes: u64| bytes.saturating_mul(2) >= sent;
        sent > 0 && self.disk_freed.is_some_and(half) && !self.bin_grew.is_some_and(half)
    }

    /// The log line of this item (REQ-034).
    #[must_use]
    pub fn to_record(&self, dry_run: bool) -> OpRecord {
        let (sha256, approved_by_user) = match &self.result {
            ItemResult::CommandRan {
                sha256,
                approved_by_user,
                ..
            } => (sha256.clone(), *approved_by_user),
            _ => (None, false),
        };
        let detail = match (&self.command_line, self.result.detail()) {
            (Some(line), Some(d)) => Some(format!("{line} | {d}")),
            (Some(line), None) => Some(line.clone()),
            (None, d) => d,
        };
        let (size, detail) = match (&self.result, self.measured_bytes) {
            (ItemResult::ContentsMovedToRecycleBin { .. }, Some(sent)) => {
                (sent, detail.map(|d| with_sent(&d, sent)))
            }
            _ => (self.size_on_disk, detail),
        };
        let detail = match self.disk_freed {
            Some(won) => Some(match detail {
                Some(d) => format!("{d} | disk_freed={won}"),
                None => format!("disk_freed={won}"),
            }),
            None => detail,
        };
        OpRecord {
            rule_id: self.rule_id.clone(),
            path: self.path.clone(),
            size,
            action: match self.action {
                PlannedAction::Recycle => OpAction::Recycle,
                PlannedAction::PermanentDelete => OpAction::PermanentDelete,
                PlannedAction::Command => OpAction::Command,
            },
            result: self.result.token(),
            dry_run,
            detail,
            sha256,
            approved_by_user,
            expert: false,
        }
    }
}

/// Result of confirming a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanReport {
    /// Plan that ran.
    pub plan_id: PlanId,
    /// Dry-run: nothing was touched.
    pub dry_run: bool,
    /// Items in plan order.
    pub items: Vec<ItemReport>,
    /// The user cancelled; items after the one in progress are [`ItemResult::NotStarted`].
    pub cancelled: bool,
    /// The cleanup mutex was abandoned by a dead process; it was taken and logged (REQ-078).
    pub lock_was_abandoned: bool,
    /// Lines the log could not write.
    pub log_errors: u32,
}

impl CleanReport {
    /// Bytes moved to the Recycle Bin: not free yet (REQ-029).
    #[must_use]
    pub fn moved_to_recycle_bin_bytes(&self) -> u64 {
        // What Windows deleted for good because it did not fit is not in the bin (0.4.1).
        self.items
            .iter()
            .filter(|i| !i.bin_overflowed())
            .map(ItemReport::sent_bytes)
            .fold(0, u64::saturating_add)
    }

    /// Bytes deleted for good: free now.
    #[must_use]
    pub fn freed_bytes(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| matches!(i.result, ItemResult::Freed { entries, .. } if entries > 0))
            .map(|i| i.size_on_disk)
            .sum()
    }

    /// The same listing without results: what a dry-run and a real run both show.
    #[must_use]
    pub fn listing(&self) -> Vec<(u32, String, String, u64, PlannedAction, Option<String>)> {
        self.items
            .iter()
            .map(|i| {
                (
                    i.candidate_id,
                    i.rule_id.clone(),
                    i.path.clone(),
                    i.size_on_disk,
                    i.action,
                    i.command_line.clone(),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod overflow_tests {
    use std::path::PathBuf;

    use super::{ItemReport, ItemResult};
    use crate::plan::PlannedAction;

    const MIB: u64 = 1024 * 1024;

    fn sent(disk_freed: Option<u64>, bin_grew: Option<u64>) -> ItemReport {
        ItemReport {
            candidate_id: 0,
            rule_id: "r".to_owned(),
            path: r"D:\x".to_owned(),
            size_on_disk: 100 * MIB,
            action: PlannedAction::Recycle,
            command_line: None,
            result: ItemResult::MovedToRecycleBin {
                bin_path: PathBuf::from(r"D:\$Recycle.Bin\x"),
            },
            measured_bytes: None,
            disk_freed,
            bin_grew,
        }
    }

    /// Found by the result review of 0.4.1: Windows made room by deleting older items, so the
    /// drive won, but what was sent is in the bin and can be restored.
    #[test]
    fn a_purge_of_older_items_is_not_this_item_deleted_for_good() {
        assert!(!sent(Some(60 * MIB), Some(100 * MIB)).bin_overflowed());
        assert!(!sent(Some(60 * MIB), Some(50 * MIB)).bin_overflowed());
    }

    #[test]
    fn what_did_not_go_into_the_bin_was_deleted_for_good() {
        assert!(sent(Some(100 * MIB), Some(0)).bin_overflowed());
        assert!(sent(Some(100 * MIB), Some(10 * MIB)).bin_overflowed());
        // The bin unread: the drive alone decides, as before.
        assert!(sent(Some(100 * MIB), None).bin_overflowed());
        // The drive did not win: nothing was deleted, whatever the bin says.
        assert!(!sent(Some(0), Some(0)).bin_overflowed());
        assert!(!sent(None, Some(0)).bin_overflowed());
    }
}
