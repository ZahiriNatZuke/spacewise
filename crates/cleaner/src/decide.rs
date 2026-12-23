//! What the cleaner does with one item, decided right before acting on it (REQ-030, REQ-031,
//! REQ-033, REQ-050; T14).
//!
//! [`decide`] is pure: it takes the order (rule id and requested action, from the stored plan),
//! the result of the revalidation ([`crate::revalidate`]) and the rule looked up by id in the
//! seed embedded in the binary. Whether an item may be deleted permanently comes only from that
//! seed ([`spacewise_rules::policy::permanent_delete_allowed`]), never from a flag of the order.
//!
//! Nothing here deletes anything: the deletion itself is T15, which must act only on
//! [`Decision::Recycle`] and [`Decision::PermanentDelete`].

use std::fmt;
use std::sync::OnceLock;

use spacewise_rules::elevated::{self, ElevatedAction};
use spacewise_rules::load::{self, RuleSet};
use spacewise_rules::model::{Method, Rule};
use spacewise_rules::policy::{self, Actionability, InformativeReason};
use spacewise_scanner::volumes::VolumeClass;

/// Action the user confirmed for one candidate in the stored plan (REQ-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested {
    /// Default for every candidate (REQ-028).
    Recycle,
    /// Only for candidates the plan lists in `permanent_ids` (REQ-050).
    PermanentDelete,
}

/// One item of a confirmed plan, as the backend hands it to the cleaner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order<'a> {
    /// Id of the rule that proposed the candidate; looked up in the embedded seed.
    pub rule_id: &'a str,
    /// What the user asked for.
    pub requested: Requested,
    /// The native second confirmation of REQ-050 (T20) was accepted for this run. Only the
    /// backend sets it, after the `TaskDialogIndirect` returned with the box checked.
    pub permanent_confirmed: bool,
}

/// Why an item is left alone because it no longer matches the preview. Nothing is deleted
/// and the item is logged as skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The entry no longer exists.
    Vanished,
    /// The entry is open by another process without delete sharing (`InUse`).
    InUse,
    /// The entry could not be opened; Win32 error code.
    OpenFailed(i32),
    /// The entry carries cloud attributes (REQ-010, REQ-033); it was not opened.
    Cloud,
    /// A component between the rule root and the item is a junction, symlink or mount point
    /// (REQ-031, REQ-032).
    ReparseComponent,
    /// The item itself is a reparse point and the preview did not record it as a link.
    ReparseItem,
    /// `(VolumeSerial, FileId)` differs from the one saved in the preview (REQ-031).
    IdentityChanged,
    /// The item is on another volume than the rule root (a volume mounted in a folder).
    OtherVolume,
    /// The final path of the handle is not the expected one below the rule root.
    PathChanged,
    /// The rule root could not be opened or resolved.
    RootUnavailable,
    /// The size or the modification time differs from the analysis (duplicates, REQ-096).
    ContentChanged,
    /// The copy that was to stay no longer exists or changed (duplicates, REQ-096).
    KeptCopyMissing,
}

/// Why the order itself is refused. Nothing is deleted and the refusal is logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    /// The path, requested or final, is in the compiled protected list (REQ-030, REQ-033).
    Protected,
    /// The path cannot be normalized (alternate data stream, `.`/`..`, relative, drive root).
    InvalidPath,
    /// The item is not below the root of its rule.
    OutsideRoot,
    /// The volume is removable or USB at the time of cleaning (REQ-001, REQ-031).
    RemovableVolume,
    /// The class of the volume could not be read (unknown drive).
    UnknownVolume,
    /// The volume is a network drive: never cleaned (REQ-099).
    NetworkVolume,
    /// The volume of the item is not the one of the preview: another serial or another letter
    /// (REQ-031, REQ-098).
    VolumeChanged,
    /// The rule id is not an active rule of the embedded seed.
    UnknownRule,
    /// The rule runs a tool (`command`); files are never deleted for it (REQ-024, REQ-050).
    NotFileRule,
    /// The rule is only a guide or informative on this volume (REQ-022).
    NotExecutable,
    /// Permanent delete asked for a rule the embedded seed does not allow it for (REQ-050).
    PermanentNotAllowed,
    /// Permanent delete asked without the native second confirmation (REQ-050).
    PermanentNotConfirmed,
}

/// The revalidation said no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Skip(SkipReason),
    Reject(RejectReason),
}

/// What the cleaner does with the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Send it to the Recycle Bin (REQ-028).
    Recycle,
    /// Delete it for good, on the revalidated handle (REQ-050, T15).
    PermanentDelete,
    /// Leave it: it changed since the preview.
    Skip(SkipReason),
    /// Leave it: the order is not allowed.
    Rejected(RejectReason),
}

impl Decision {
    /// True when T15 may act on the item.
    #[must_use]
    pub const fn acts(&self) -> bool {
        matches!(self, Self::Recycle | Self::PermanentDelete)
    }
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vanished => f.write_str("the item no longer exists"),
            Self::InUse => f.write_str("the item is in use"),
            Self::OpenFailed(code) => write!(f, "the item could not be opened (error {code})"),
            Self::Cloud => f.write_str("cloud file"),
            Self::ReparseComponent => f.write_str("a folder on the way is a link"),
            Self::ReparseItem => f.write_str("the item became a link"),
            Self::IdentityChanged => f.write_str("the item was replaced"),
            Self::OtherVolume => f.write_str("the item is on another volume"),
            Self::PathChanged => f.write_str("the final path changed"),
            Self::RootUnavailable => f.write_str("the rule root is unavailable"),
            Self::ContentChanged => f.write_str("the item changed since the analysis"),
            Self::KeptCopyMissing => f.write_str("the copy that stays is gone or changed"),
        }
    }
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Protected => "protected path",
            Self::InvalidPath => "invalid path",
            Self::OutsideRoot => "outside the rule root",
            Self::RemovableVolume => "removable volume",
            Self::UnknownVolume => "unknown volume",
            Self::NetworkVolume => "network volume",
            Self::VolumeChanged => "the volume changed since the preview",
            Self::UnknownRule => "unknown rule",
            Self::NotFileRule => "the rule runs a tool",
            Self::NotExecutable => "the rule is not executable here",
            Self::PermanentNotAllowed => "permanent delete is not allowed for this rule",
            Self::PermanentNotConfirmed => "permanent delete was not confirmed",
        })
    }
}

fn embedded() -> Option<&'static RuleSet> {
    static SET: OnceLock<Option<RuleSet>> = OnceLock::new();
    SET.get_or_init(|| load::load_embedded().ok()).as_ref()
}

pub(crate) fn embedded_rule(id: &str) -> Option<&'static Rule> {
    embedded().and_then(|set| set.active().find(|r| r.id == id))
}

/// Decides what to do with one item.
///
/// `check` is the result of the revalidation: the class of the volume the item is on, or why
/// the revalidation refused it. Every doubt ends in `Skip` or `Rejected`; a refused permanent
/// delete never falls back to the Recycle Bin (or the other way round) on its own.
#[must_use]
pub fn decide(order: &Order<'_>, check: Result<VolumeClass, Refusal>) -> Decision {
    let Some(rule) = embedded_rule(order.rule_id) else {
        return Decision::Rejected(RejectReason::UnknownRule);
    };
    if rule.method == Method::Command {
        return Decision::Rejected(RejectReason::NotFileRule);
    }
    let volume = match check {
        Ok(volume) => volume,
        Err(Refusal::Reject(reason)) => return Decision::Rejected(reason),
        Err(Refusal::Skip(reason)) => return Decision::Skip(reason),
    };
    match policy::classify(rule, volume) {
        Actionability::Executable => {}
        Actionability::Informative(InformativeReason::RemovableVolume) => {
            return Decision::Rejected(RejectReason::RemovableVolume);
        }
        Actionability::Informative(InformativeReason::NetworkVolume) => {
            return Decision::Rejected(RejectReason::NetworkVolume);
        }
        // The user's own folder of an admin rule (`wer-reports` in `%LOCALAPPDATA%`): the preview
        // offers it without admin and this process has none. The admin folders of the same rule
        // are protected or never reach a plan (`candidates.rs`).
        Actionability::Elevated
            if elevated::action(order.rule_id) == Some(ElevatedAction::DeleteContents) => {}
        Actionability::Informative(_) | Actionability::Guide | Actionability::Elevated => {
            return Decision::Rejected(RejectReason::NotExecutable);
        }
    }
    match order.requested {
        Requested::Recycle => Decision::Recycle,
        Requested::PermanentDelete => {
            if !policy::permanent_delete_allowed(order.rule_id, volume) {
                Decision::Rejected(RejectReason::PermanentNotAllowed)
            } else if !order.permanent_confirmed {
                Decision::Rejected(RejectReason::PermanentNotConfirmed)
            } else {
                Decision::PermanentDelete
            }
        }
    }
}
