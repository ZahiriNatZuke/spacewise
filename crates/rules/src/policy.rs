//! What the app may do with a candidate (REQ-022, REQ-023, REQ-050, REQ-098, REQ-099).
//!
//! Everything is computed from the rule, never from a flag that comes from outside. The
//! permanent-delete decision for a rule id is taken from the seed embedded in the binary.

use std::sync::OnceLock;

use spacewise_scanner::volumes::VolumeClass;

use crate::elevated;
use crate::load::{self, RuleSet};
use crate::model::{Method, Risk, Rule};

/// Why a candidate is only informative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InformativeReason {
    /// The volume is removable or USB without an active Recycle Bin, or the rule cannot act
    /// there (REQ-001, REQ-022, REQ-098).
    RemovableVolume,
    /// The volume is a network drive: no Recycle Bin, never cleaned (REQ-099).
    NetworkVolume,
    /// The rule needs administrator rights (REQ-022).
    RequiresAdmin,
    /// The rule is `peligroso` (REQ-022).
    Dangerous,
}

/// What the app does for a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actionability {
    /// The app runs it: deletes or recycles the folder, or runs an allow-listed tool.
    Executable,
    /// Shows a command to copy; the app never runs it.
    Guide,
    /// Runs only through the elevated helper, after a native confirmation and the UAC prompt
    /// (REQ-092, REQ-093). Never selected beforehand and never part of a normal cleanup plan.
    Elevated,
    /// Shown with size and explanation, with no action button.
    Informative(InformativeReason),
}

/// Classifies a rule on a volume.
///
/// On a removable NTFS drive with an active Recycle Bin (REQ-098) only the file rules
/// (`delete`/`recycle`) can act, with the same risk rules as on a fixed drive; a rule that runs
/// a tool stays informative there, because the tool would act on its own folders, not on the
/// drive the user confirmed.
#[must_use]
pub fn classify(rule: &Rule, volume: VolumeClass) -> Actionability {
    match volume {
        VolumeClass::Fixed => {}
        VolumeClass::Network => {
            return Actionability::Informative(InformativeReason::NetworkVolume);
        }
        VolumeClass::Removable => {
            return Actionability::Informative(InformativeReason::RemovableVolume);
        }
        VolumeClass::RemovableWithBin => {
            if rule.method == Method::Command {
                return Actionability::Informative(InformativeReason::RemovableVolume);
            }
        }
    }
    if rule.requires_admin {
        // The helper works on the compiled folders of the system: on a USB drive an admin rule
        // stays informative (REQ-098).
        if volume == VolumeClass::Fixed && elevated::action(&rule.id).is_some() {
            return Actionability::Elevated;
        }
        return Actionability::Informative(InformativeReason::RequiresAdmin);
    }
    if rule.risk == Risk::Dangerous {
        return Actionability::Informative(InformativeReason::Dangerous);
    }
    if rule.method == Method::Command && rule.guide_only {
        return Actionability::Guide;
    }
    Actionability::Executable
}

/// REQ-023: only `seguro` candidates the app can execute start selected, and only on a fixed
/// drive: on a removable one the user picks each item (REQ-098).
#[must_use]
pub fn is_preselected(rule: &Rule, volume: VolumeClass) -> bool {
    volume == VolumeClass::Fixed
        && rule.risk == Risk::Safe
        && classify(rule, volume) == Actionability::Executable
}

/// REQ-050: permanent delete is offered only for executable `delete`/`recycle` rules that are
/// `seguro` and regenerate, on a fixed volume. `command` rules never offer it.
#[must_use]
pub fn permanent_delete_eligible(rule: &Rule, volume: VolumeClass) -> bool {
    volume == VolumeClass::Fixed
        && matches!(rule.method, Method::Delete | Method::Recycle)
        && rule.risk == Risk::Safe
        && rule.regenerates
        && !rule.requires_admin
        && classify(rule, volume) == Actionability::Executable
}

fn embedded() -> Option<&'static RuleSet> {
    static SET: OnceLock<Option<RuleSet>> = OnceLock::new();
    SET.get_or_init(|| load::load_embedded().ok()).as_ref()
}

/// REQ-050 for a rule id: looks the rule up in the seed embedded in the binary and decides
/// with its data. An unknown, disabled or unreadable-seed rule is never eligible.
#[must_use]
pub fn permanent_delete_allowed(rule_id: &str, volume: VolumeClass) -> bool {
    embedded()
        .and_then(|set| set.active().find(|r| r.id == rule_id))
        .is_some_and(|rule| permanent_delete_eligible(rule, volume))
}
