//! Start-up loading of the embedded rules seed (T11, REQ-019, REQ-062).

use crate::model::{self, Rule};

/// The seed embedded in the binary. It is also validated at build time by `build.rs`.
pub const EMBEDDED_SEED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/rules/disk-rules-seed.json"
));

/// The seed as a whole cannot be used.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("rules seed rejected: {0}")]
pub struct SeedError(pub String);

/// A rule of the seed: usable, or disabled with the reason why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleEntry {
    Active(Box<Rule>),
    Disabled { id: String, reason: String },
}

/// All rules of a seed, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSet {
    pub entries: Vec<RuleEntry>,
}

impl RuleSet {
    /// Rules that passed validation.
    pub fn active(&self) -> impl Iterator<Item = &Rule> {
        self.entries.iter().filter_map(|e| match e {
            RuleEntry::Active(rule) => Some(rule.as_ref()),
            RuleEntry::Disabled { .. } => None,
        })
    }

    /// Disabled rules as `(id, reason)`.
    pub fn disabled(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().filter_map(|e| match e {
            RuleEntry::Disabled { id, reason } => Some((id.as_str(), reason.as_str())),
            RuleEntry::Active(_) => None,
        })
    }
}

/// Parses a seed text. Oversized seeds, non-arrays and seeds over the rule limit are
/// rejected; an invalid rule becomes `Disabled` and the rest keep working.
pub fn load_seed_str(text: &str) -> Result<RuleSet, SeedError> {
    let parsed = model::parse_seed(text).map_err(SeedError)?;
    let entries = parsed
        .into_iter()
        .map(|entry| match entry {
            Ok(rule) => RuleEntry::Active(Box::new(rule)),
            Err(rejected) => RuleEntry::Disabled {
                id: rejected.id,
                reason: rejected.reason,
            },
        })
        .collect();
    Ok(RuleSet { entries })
}

/// Loads the embedded seed.
pub fn load_embedded() -> Result<RuleSet, SeedError> {
    load_seed_str(EMBEDDED_SEED)
}
