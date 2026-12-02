//! Candidates: resolved rules matched against a scanned tree (REQ-015, REQ-021 to REQ-025,
//! REQ-050).
//!
//! Every folder (or file) of the tree that a rule designates becomes a [`Candidate`] with the
//! space it really frees, what the app may do with it, whether it starts selected and whether
//! permanent delete is offered. Nothing protected enters, and no candidate is ever built from
//! data that comes from outside the rule.

use std::collections::HashSet;

use spacewise_scanner::tree::{NodeId, Tree};
use spacewise_scanner::volumes::VolumeClass;

use crate::estimate::{self, Estimate, LinkSource};
use crate::load::{RuleEntry, RuleSet};
use crate::manifest::{self, ProjectCheck};
use crate::matcher;
use crate::model::{Method, Risk};
use crate::normalize::UpCase;
use crate::policy::{self, Actionability};
use crate::protected::ProtectedSet;
use crate::resolve::Resolver;

/// One thing a rule proposes to clean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub rule_id: String,
    pub node: NodeId,
    /// Path in the scanned tree.
    pub path: String,
    pub risk: Risk,
    pub method: Method,
    pub regenerates: bool,
    pub actionability: Actionability,
    /// REQ-023: only `seguro` executable candidates.
    pub preselected: bool,
    /// REQ-050, decided from the embedded seed by rule id.
    pub permanent_delete_allowed: bool,
    pub estimate: Estimate,
}

impl Candidate {
    /// Bytes on disk that cleaning really frees.
    #[must_use]
    pub fn freeable_bytes(&self) -> u64 {
        self.estimate.on_disk
    }
}

/// A rule that could not be used, with the reason in plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisabledRule {
    pub id: String,
    pub reason: String,
}

/// Result of [`build_candidates`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidateReport {
    /// Largest freeable space first (REQ-015); ties by rule id, then path.
    pub candidates: Vec<Candidate>,
    /// Rules that were skipped: invalid in the seed, or patterns that do not resolve.
    pub disabled: Vec<DisabledRule>,
}

/// Everything [`build_candidates`] reads.
pub struct CandidateInputs<'a, 'r> {
    pub rules: &'a RuleSet,
    pub resolver: &'a Resolver<'r>,
    pub protected: &'a ProtectedSet,
    pub tree: &'a Tree,
    /// Class of the volume the tree was scanned from (T5).
    pub volume: VolumeClass,
    pub upcase: &'a dyn UpCase,
    pub links: &'a dyn LinkSource,
}

/// Builds the candidates of a scan.
#[must_use]
pub fn build_candidates(inputs: &CandidateInputs<'_, '_>) -> CandidateReport {
    let mut report = CandidateReport::default();
    let mut seen: HashSet<(String, NodeId)> = HashSet::new();
    // (rule index in `pending`, node) in discovery order, estimated together afterwards.
    let mut pending: Vec<(Candidate, NodeId)> = Vec::new();

    for entry in &inputs.rules.entries {
        let rule = match entry {
            RuleEntry::Active(rule) => rule.as_ref(),
            RuleEntry::Disabled { id, reason } => {
                report.disabled.push(DisabledRule {
                    id: id.clone(),
                    reason: reason.clone(),
                });
                continue;
            }
        };
        for pattern in &rule.path_patterns {
            let matcher = match inputs.resolver.resolve(pattern) {
                Ok(m) => m,
                Err(reason) => {
                    report.disabled.push(DisabledRule {
                        id: rule.id.clone(),
                        reason: reason.explain(),
                    });
                    continue;
                }
            };
            for node in matcher::find_matches(inputs.tree, &matcher, inputs.upcase) {
                if !seen.insert((rule.id.clone(), node)) {
                    continue;
                }
                let path = inputs.tree.path(node);
                if inputs.protected.is_protected(&path) || inputs.protected.covers_protected(&path)
                {
                    continue;
                }
                let name = inputs.tree.name_lossy(node);
                match manifest::check_for(&rule.id, &name, inputs.upcase) {
                    ProjectCheck::NotProjectRule => {}
                    ProjectCheck::Unknown => continue,
                    ProjectCheck::Required(req) => {
                        if !manifest::is_satisfied(inputs.tree, node, &req, inputs.upcase) {
                            continue;
                        }
                    }
                }
                if inputs.tree.logical(node) == 0 && inputs.tree.on_disk(node) == 0 {
                    continue;
                }
                pending.push((
                    Candidate {
                        rule_id: rule.id.clone(),
                        node,
                        path,
                        risk: rule.risk,
                        method: rule.method,
                        regenerates: rule.regenerates,
                        actionability: policy::classify(rule, inputs.volume),
                        preselected: policy::is_preselected(rule, inputs.volume),
                        permanent_delete_allowed: policy::permanent_delete_allowed(
                            &rule.id,
                            inputs.volume,
                        ),
                        estimate: Estimate::default(),
                    },
                    node,
                ));
            }
        }
    }

    let roots: Vec<NodeId> = pending.iter().map(|(_, node)| *node).collect();
    let estimates = estimate::estimate_selection(inputs.tree, &roots, inputs.links);
    report.candidates = pending
        .into_iter()
        .zip(estimates)
        .map(|((mut candidate, _), estimate)| {
            candidate.estimate = estimate;
            candidate
        })
        .collect();
    report.candidates.sort_by(|a, b| {
        b.estimate
            .on_disk
            .cmp(&a.estimate.on_disk)
            .then_with(|| b.estimate.logical.cmp(&a.estimate.logical))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.path.cmp(&b.path))
    });
    report
}
