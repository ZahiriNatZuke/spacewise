//! Candidates: resolved rules matched against a scanned tree (REQ-015, REQ-021 to REQ-025,
//! REQ-050).
//!
//! Every folder (or file) of the tree that a rule designates becomes a [`Candidate`] with the
//! space it really frees, what the app may do with it, whether it starts selected and whether
//! permanent delete is offered. Nothing protected enters, and no candidate is ever built from
//! data that comes from outside the rule.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use rayon::prelude::*;
use spacewise_scanner::tree::{NodeFlags, NodeId, Tree};
use spacewise_scanner::volumes::VolumeClass;

use crate::elevated::{self, ElevatedAction};
use crate::estimate::{self, Estimate, LinkSource, PlanRoot};
use crate::load::{RuleEntry, RuleSet};
use crate::manifest::{self, ProjectCheck};
use crate::matcher;
use crate::model::{Method, Risk};
use crate::normalize::NormalizedPath;
use crate::normalize::UpCase;
use crate::policy::{self, Actionability};
use crate::protected::ProtectedSet;
use crate::recent::{Age, DateSource, KeepRecent, SystemDates};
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
    /// Only what is inside is cleaned, never the folder itself (REQ-030): the candidate is the
    /// root of its rule pattern (`%TEMP%` itself), or it holds protected entries.
    pub contents_only: bool,
    /// Protected entries (`.git`, `.env*`, `secrets`...) lie inside: they are never cleaned and
    /// their size is left out of the estimate (REQ-030).
    pub protected_inside: bool,
    /// The topmost protected entries below [`Candidate::node`] (empty unless
    /// `protected_inside`). Anything that recomputes the estimate (the user's exclusions,
    /// REQ-097) leaves these out as well, so the figure never counts them again.
    pub protected_entries: Vec<NodeId>,
    /// The topmost entries below [`Candidate::node`] that the user excluded (REQ-097): left out
    /// of the estimate and of the cleanup, like the protected ones.
    pub excluded_entries: Vec<NodeId>,
    /// The topmost entries below [`Candidate::node`] that are too recent to clean (a rule with
    /// `keep_newer_than_hours`): left out of the estimate and of the cleanup, like the protected
    /// ones. What is recent is decided again when the cleanup runs.
    pub recent_entries: Vec<NodeId>,
    /// Index (in [`CandidateReport::candidates`]) of the closest candidate that holds this one.
    /// Both show their own size, but a file in both frees space once: the totals of the report
    /// and of a selection count it for the outer one only (REQ-021).
    pub nested_in: Option<usize>,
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
    /// Marker (`Projects`, `SteamLibrary`) whose missing value disabled the rule, when that is
    /// the cause: the UI offers to pick its folder (REQ-020).
    pub marker: Option<String>,
}

/// Result of [`build_candidates`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidateReport {
    /// Largest freeable space first (REQ-015); ties by rule id, then path.
    pub candidates: Vec<Candidate>,
    /// Rules that were skipped: invalid in the seed, or patterns that do not resolve.
    pub disabled: Vec<DisabledRule>,
}

/// How a selection becomes a plan: what runs and in which order
/// ([`CandidateReport::plan_layout`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanLayout {
    /// Index of each candidate that runs on its own, in the order to run.
    pub run: Vec<usize>,
    /// `(inner, outer)`: candidates that go with the folder of another one, and which.
    pub contained: Vec<(usize, usize)>,
}

impl PlanLayout {
    /// What [`crate::estimate::estimate_plan`] needs for the figures of this plan: the roots, in
    /// the order of `run`, and what stays out of them.
    #[must_use]
    pub fn estimate_inputs(&self, candidates: &[Candidate]) -> (Vec<PlanRoot>, HashSet<NodeId>) {
        let run = || self.run.iter().filter_map(|&i| candidates.get(i));
        let roots: Vec<PlanRoot> = run()
            .map(|c| PlanRoot {
                node: c.node,
                tool: c.method == Method::Command,
            })
            .collect();
        let own: HashSet<NodeId> = roots.iter().map(|r| r.node).collect();
        let left_out = run()
            .flat_map(|c| {
                // What one rule keeps for being recent is cleaned by another that designates it.
                let recent = c.recent_entries.iter().filter(|n| !own.contains(n));
                c.protected_entries
                    .iter()
                    .chain(&c.excluded_entries)
                    .chain(recent)
            })
            .copied()
            .collect();
        (roots, left_out)
    }
}

impl CandidateReport {
    /// Resolves the candidates at `chosen` (all of them will be in the plan) so that a file
    /// counts and is cleaned once (REQ-031 of 0.4):
    ///
    /// - inside the folder of another chosen cleanup, a candidate goes with it: it is listed in
    ///   `contained` with the outermost such folder and does not run apart;
    /// - a tool never takes what is inside its folder with it, because it does not delete the
    ///   whole folder: what is inside runs first. [`crate::estimate::estimate_plan`] takes it off
    ///   the figure of the tool.
    ///
    /// Otherwise the order of `chosen` is kept. Repeated and unknown indices are ignored.
    #[must_use]
    pub fn plan_layout(&self, chosen: &[usize]) -> PlanLayout {
        let mut layout = PlanLayout::default();
        let set: HashSet<usize> = chosen
            .iter()
            .copied()
            .filter(|&i| i < self.candidates.len())
            .collect();
        // Nearest chosen tool around each candidate that runs, with what it holds directly.
        let mut inside: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut tops: Vec<usize> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        for &index in chosen {
            if !set.contains(&index) || !seen.insert(index) {
                continue;
            }
            let (mut folder, mut tool) = (None, None);
            let mut current = self.candidates[index].nested_in;
            // The chain is acyclic by construction; the bound only guards against bad data.
            for _ in 0..self.candidates.len() {
                let Some(outer) = current else { break };
                let Some(candidate) = self.candidates.get(outer) else {
                    break;
                };
                if set.contains(&outer) {
                    if candidate.method == Method::Command {
                        tool = tool.or(Some(outer));
                    } else {
                        folder = Some(outer);
                    }
                }
                current = candidate.nested_in;
            }
            match (folder, tool) {
                (Some(outer), _) => layout.contained.push((index, outer)),
                (None, Some(outer)) => inside.entry(outer).or_default().push(index),
                (None, None) => tops.push(index),
            }
        }
        // What is inside a tool goes before it: each one is visited twice, the second to run.
        let mut stack: Vec<(usize, bool)> = tops.into_iter().rev().map(|i| (i, false)).collect();
        while let Some((index, ready)) = stack.pop() {
            let held = inside.get(&index).map_or(&[][..], Vec::as_slice);
            if ready || held.is_empty() {
                layout.run.push(index);
            } else {
                stack.push((index, true));
                stack.extend(held.iter().rev().map(|&i| (i, false)));
            }
        }
        layout
    }

    /// Space the app can really free by running every executable candidate. A candidate nested
    /// in another executable one adds nothing (its files are already in the outer one).
    #[must_use]
    pub fn total_freeable_bytes(&self) -> u64 {
        self.counted_bytes(|i| self.candidates[i].actionability == Actionability::Executable)
    }

    /// Space freed by cleaning the candidates at `selected` (indices into
    /// [`CandidateReport::candidates`]; unknown indices are ignored). A file that lies in two
    /// selected candidates counts once: the outer one wins and the inner one adds 0. With only
    /// the inner one selected, it adds its own size. Hardlinks are checked per candidate, so a
    /// link shared between two selected sibling candidates is conservatively counted as shared;
    /// use [`crate::estimate::estimate_selection_total`] for the exact figure of a selection.
    #[must_use]
    pub fn selection_freeable_bytes(&self, selected: &[usize]) -> u64 {
        let set: HashSet<usize> = selected
            .iter()
            .copied()
            .filter(|&i| i < self.candidates.len())
            .collect();
        self.counted_bytes(|i| set.contains(&i))
    }

    fn counted_bytes(&self, picked: impl Fn(usize) -> bool) -> u64 {
        let mut total = 0u64;
        for index in 0..self.candidates.len() {
            if !picked(index) {
                continue;
            }
            let mut current = self.candidates[index].nested_in;
            let mut covered = false;
            // The chain is acyclic by construction; the bound only guards against bad data.
            for _ in 0..=self.candidates.len() {
                let Some(outer) = current else { break };
                if picked(outer) {
                    covered = true;
                    break;
                }
                current = self.candidates.get(outer).and_then(|c| c.nested_in);
            }
            if !covered {
                total = total.saturating_add(self.candidates[index].estimate.on_disk);
            }
        }
        total
    }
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
    /// Polled during the long phases; when it turns true the report is partial (discard it).
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
}

/// Where [`build_candidates_with_stage`] is, for a progress indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateStage {
    /// Matching the rules against the tree: `done` of `total` rules.
    Matching { done: usize, total: usize },
    /// Looking for protected entries inside the candidates: `done` of `total` candidates.
    Checking { done: usize, total: usize },
    /// Measuring what the candidates really free.
    Measuring,
}

/// Builds the candidates of a scan.
#[must_use]
pub fn build_candidates(inputs: &CandidateInputs<'_, '_>) -> CandidateReport {
    build_candidates_with_stage(inputs, &|_| {})
}

/// [`build_candidates`] that says where it is through `stage` (called often: keep it cheap).
#[must_use]
pub fn build_candidates_with_stage(
    inputs: &CandidateInputs<'_, '_>,
    stage: &dyn Fn(CandidateStage),
) -> CandidateReport {
    build_candidates_with_dates(inputs, stage, &SystemDates, SystemTime::now())
}

/// [`build_candidates_with_stage`] with another source of dates and another clock.
#[must_use]
pub fn build_candidates_with_dates(
    inputs: &CandidateInputs<'_, '_>,
    stage: &dyn Fn(CandidateStage),
    dates: &dyn DateSource,
    now: SystemTime,
) -> CandidateReport {
    let mut report = CandidateReport::default();
    let mut seen: HashSet<(String, NodeId)> = HashSet::new();
    let mut keep_recent: HashMap<String, KeepRecent> = HashMap::new();
    // Candidates in discovery order, with whether they are only shown over a protected path.
    let mut pending: Vec<(Candidate, bool)> = Vec::new();

    let rules_total = inputs.rules.entries.len();
    for (done, entry) in inputs.rules.entries.iter().enumerate() {
        stage(CandidateStage::Matching {
            done,
            total: rules_total,
        });
        if (inputs.cancelled)() {
            return report;
        }
        let rule = match entry {
            RuleEntry::Active(rule) => rule.as_ref(),
            RuleEntry::Disabled { id, reason } => {
                report.disabled.push(DisabledRule {
                    id: id.clone(),
                    reason: reason.clone(),
                    marker: None,
                });
                continue;
            }
        };
        // REQ-022/REQ-030: a rule the app can never run (informative or guide-only) is shown even
        // over a protected path; an executable rule never is.
        if let Some(keep) = KeepRecent::of(rule, now) {
            keep_recent.insert(rule.id.clone(), keep);
        }
        let actionability = policy::classify(rule, inputs.volume);
        let view_only = actionability != Actionability::Executable;
        let patterns = rule
            .path_patterns
            .iter()
            .flat_map(|p| inputs.resolver.expand_drives(p));
        for pattern in patterns {
            let pattern = pattern.as_str();
            let resolved = if view_only {
                inputs.resolver.resolve_display_only(pattern)
            } else {
                inputs.resolver.resolve(pattern)
            };
            let matcher = match resolved {
                Ok(m) => m,
                Err(reason) => {
                    // The tool behind the marker is not installed: the rule has nothing to
                    // clean here, so it is left out without a warning (REQ-020).
                    if let Some(marker) = reason.marker()
                        && !inputs.resolver.marker_installed(marker)
                    {
                        continue;
                    }
                    report.disabled.push(DisabledRule {
                        id: rule.id.clone(),
                        reason: reason.explain(),
                        marker: reason.marker().map(|m| m.name().to_owned()),
                    });
                    continue;
                }
            };
            // A pattern without wildcards designates its own root: only its contents go.
            let is_rule_root = matcher.rest().is_empty();
            for node in matcher::find_matches(inputs.tree, &matcher, inputs.upcase) {
                if !seen.insert((rule.id.clone(), node)) {
                    continue;
                }
                let path = inputs.tree.path(node);
                let on_protected = inputs.protected.is_protected(&path)
                    || inputs.protected.covers_protected(&path);
                if on_protected && !view_only {
                    continue;
                }
                // An admin rule that also designates a folder of the user (`%LOCALAPPDATA%` of
                // `wer-reports`) needs no admin there: the app cleans it like any other rule, and
                // the helper never deletes inside a folder the user can redirect (REQ-093).
                let (actionability, view_only) = if actionability == Actionability::Elevated
                    && elevated::action(&rule.id) == Some(ElevatedAction::DeleteContents)
                    && !on_protected
                    && inputs.resolver.in_profile(&path)
                {
                    (Actionability::Executable, false)
                } else {
                    (actionability, view_only)
                };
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
                if rule.id == manifest::STEAM_DOWNLOADING
                    && !manifest::is_steam_leftover(inputs.tree, node, inputs.upcase)
                {
                    continue;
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
                        actionability,
                        // Whatever is not executable is never selected nor deleted for good.
                        preselected: !view_only && policy::is_preselected(rule, inputs.volume),
                        permanent_delete_allowed: !view_only
                            && policy::permanent_delete_allowed(&rule.id, inputs.volume),
                        estimate: Estimate::default(),
                        contents_only: is_rule_root,
                        protected_inside: false,
                        protected_entries: Vec::new(),
                        excluded_entries: Vec::new(),
                        recent_entries: Vec::new(),
                        nested_in: None,
                    },
                    on_protected,
                ));
            }
        }
    }

    // REQ-030: protected entries inside an executable candidate stay; the candidate is then
    // cleaned entry by entry and the protected subtrees free nothing. A tool empties its folder
    // whole: only a place the list protects holds it back, never a name that a package brings, so
    // it has its own marks and the ones another candidate left by name do not count.
    let mut excluded: HashSet<NodeId> = HashSet::new();
    let pending_total = pending.len();
    for (done, (candidate, on_protected)) in pending.iter_mut().enumerate() {
        stage(CandidateStage::Checking {
            done,
            total: pending_total,
        });
        if *on_protected || candidate.actionability != Actionability::Executable {
            continue;
        }
        let is_tool = candidate.method == Method::Command;
        let mut own = HashSet::new();
        let found = mark_protected_below(
            inputs.tree,
            candidate.node,
            (inputs.protected, is_tool),
            if is_tool { &mut own } else { &mut excluded },
            &mut candidate.protected_entries,
            inputs.cancelled,
        );
        excluded.extend(own);
        if found {
            candidate.protected_inside = true;
            candidate.contents_only = true;
        }
        if let Some(keep) = keep_recent.get(&candidate.rule_id) {
            candidate.recent_entries =
                recent_below(inputs, candidate.node, &excluded, dates, *keep);
        }
    }

    // Closest candidate that holds each one (by discovery index).
    let mut by_node: HashMap<NodeId, Vec<usize>> = HashMap::new();
    for (index, (candidate, _)) in pending.iter().enumerate() {
        by_node.entry(candidate.node).or_default().push(index);
    }
    // Kept by the candidate around it for being recent: this one frees it on its own.
    let mut kept_outside = vec![false; pending.len()];
    let container: Vec<Option<usize>> = pending
        .iter()
        .enumerate()
        .map(|(index, (candidate, _))| {
            // The same node under an earlier rule holds this one first.
            let same = by_node
                .get(&candidate.node)
                .and_then(|v| v.iter().copied().find(|&j| j < index));
            if same.is_some() {
                return same;
            }
            let mut below = candidate.node;
            while let Some(node) = inputs.tree.parent(below) {
                for &outer in by_node.get(&node).into_iter().flatten() {
                    if pending[outer].0.recent_entries.contains(&below) {
                        kept_outside[index] = true;
                    } else {
                        return Some(outer);
                    }
                }
                below = node;
            }
            None
        })
        .collect();

    stage(CandidateStage::Measuring);
    // Outermost candidates are estimated together (a hardlink between them counts when all its
    // links are selected); nested ones on their own, so every candidate shows its own size.
    let joint: Vec<usize> = (0..pending.len())
        .filter(|&i| container[i].is_none() && !pending[i].1 && !kept_outside[i])
        .collect();
    let tools: HashSet<NodeId> = joint
        .iter()
        .map(|&i| &pending[i].0)
        .filter(|c| c.method == Method::Command)
        .map(|c| c.node)
        .collect();
    let in_a_tool = |mut node: NodeId| {
        while let Some(parent) = inputs.tree.parent(node) {
            if tools.contains(&parent) {
                return true;
            }
            node = parent;
        }
        false
    };
    let mut left_out: HashSet<NodeId> = excluded
        .iter()
        .copied()
        .filter(|&n| !in_a_tool(n))
        .collect();
    for &i in &joint {
        left_out.extend(&pending[i].0.protected_entries);
        left_out.extend(&pending[i].0.recent_entries);
    }
    let roots: Vec<NodeId> = joint.iter().map(|&i| pending[i].0.node).collect();
    let mut estimates = vec![Estimate::default(); pending.len()];
    for (&i, estimate) in joint.iter().zip(estimate::estimate_selection_cancellable(
        inputs.tree,
        &roots,
        inputs.links,
        &left_out,
        inputs.cancelled,
    )) {
        estimates[i] = estimate;
    }
    for (i, (candidate, on_protected)) in pending.iter().enumerate() {
        if (inputs.cancelled)() {
            return report;
        }
        if *on_protected {
            // Over a protected path nothing of the system is opened: size from the tree only.
            estimates[i] = estimate::estimate_from_tree(inputs.tree, candidate.node);
        } else if container[i].is_some() || kept_outside[i] {
            let own: HashSet<NodeId>;
            let is_tool = candidate.method == Method::Command;
            let left_out = if candidate.recent_entries.is_empty() && !is_tool {
                &excluded
            } else {
                let kept: Vec<NodeId> = if is_tool {
                    candidate.protected_entries.clone()
                } else {
                    excluded.iter().copied().collect()
                };
                own = kept
                    .iter()
                    .chain(&candidate.recent_entries)
                    .copied()
                    .collect();
                &own
            };
            estimates[i] = estimate::estimate_one_excluding(
                inputs.tree,
                candidate.node,
                inputs.links,
                left_out,
            );
        }
    }

    // REQ-003: with everything in it recent, a rule has nothing to clean and is not offered. What
    // frees nothing for another reason stays, because the row says why.
    let offered: Vec<bool> = pending
        .iter()
        .zip(&estimates)
        .map(|((candidate, _), e)| {
            candidate.recent_entries.is_empty()
                || e.on_disk > 0
                || e.logical > 0
                || e.shared_files > 0
                || e.unreadable_files > 0
        })
        .collect();
    let mut ordered: Vec<(usize, Candidate)> = pending
        .into_iter()
        .zip(estimates)
        .enumerate()
        .filter(|(i, _)| offered[*i])
        .map(|(i, ((mut candidate, _), estimate))| {
            candidate.estimate = estimate;
            (i, candidate)
        })
        .collect();
    ordered.sort_by(|(_, a), (_, b)| {
        b.estimate
            .on_disk
            .cmp(&a.estimate.on_disk)
            .then_with(|| b.estimate.logical.cmp(&a.estimate.logical))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut final_index = vec![0usize; ordered.len()];
    for (position, (i, _)) in ordered.iter().enumerate() {
        final_index[*i] = position;
    }
    report.candidates = ordered
        .into_iter()
        .map(|(i, mut candidate)| {
            // One inside a folder that is not offered goes to the next one around it.
            let mut outer = container[i];
            while let Some(at) = outer.filter(|&at| !offered[at]) {
                outer = container[at];
            }
            candidate.nested_in = outer.map(|at| final_index[at]);
            candidate
        })
        .collect();
    report
}

/// The entries right below `node` that `keep` keeps. A protected or cloud entry stays anyway, so
/// it is not looked at.
fn recent_below(
    inputs: &CandidateInputs<'_, '_>,
    node: NodeId,
    excluded: &HashSet<NodeId>,
    dates: &dyn DateSource,
    keep: KeepRecent,
) -> Vec<NodeId> {
    let entries: Vec<NodeId> = inputs
        .tree
        .children(node)
        .filter(|id| {
            !excluded.contains(id) && !inputs.tree.flags(*id).contains(NodeFlags::CLOUD_ONLY)
        })
        .collect();
    entries
        .into_par_iter()
        .filter(|&id| {
            let path = inputs.tree.path(id);
            keep.age(dates, Path::new(&path), inputs.cancelled) == Age::Recent
        })
        .collect()
}

/// Adds to `excluded` the topmost protected entries below `node` (not `node` itself), lists
/// them in `entries` (also those another candidate already marked) and says whether there is
/// any. A protected subtree is not walked further. With `only_places`, a name the list protects
/// anywhere does not count.
fn mark_protected_below(
    tree: &Tree,
    node: NodeId,
    (protected, only_places): (&ProtectedSet, bool),
    excluded: &mut HashSet<NodeId>,
    entries: &mut Vec<NodeId>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> bool {
    let mut found = false;
    // Level by level: the protection test of every node of a level runs in parallel, the marks
    // are applied in order afterwards. Each node is normalized from its parent's normalized path
    // plus its own name (the same result as normalizing its whole path, which made the cost of
    // every node grow with its depth); a name that needs the whole path takes the full test.
    // `level` holds each node with the index of its parent's normalized path in `parents`.
    let mut parents: Vec<Option<NormalizedPath>> = vec![protected.normalize(&tree.path(node)).ok()];
    let mut level: Vec<(NodeId, usize)> = tree.children(node).map(|id| (id, 0)).collect();
    while !level.is_empty() {
        if cancelled() {
            return found;
        }
        let known = &*excluded;
        let verdicts: Vec<(bool, Option<NormalizedPath>)> = level
            .par_iter()
            .map(|&(id, at)| {
                if known.contains(&id) {
                    return (false, None);
                }
                let own = parents
                    .get(at)
                    .and_then(Option::as_ref)
                    .and_then(|p| protected.normalize_child(p, &tree.name_lossy(id)));
                let hit = match &own {
                    Some(path) if only_places => protected.is_place_protected_normalized(path),
                    None if only_places => protected.is_place_protected(&tree.path(id)),
                    Some(path) => protected.is_protected_normalized(path),
                    None => protected.is_protected(&tree.path(id)),
                };
                (hit, own)
            })
            .collect();
        let mut next: Vec<(NodeId, usize)> = Vec::new();
        let mut next_parents: Vec<Option<NormalizedPath>> = Vec::new();
        for (&(id, _), (hit, own)) in level.iter().zip(verdicts) {
            if excluded.contains(&id) {
                entries.push(id);
                found = true;
            } else if hit {
                excluded.insert(id);
                entries.push(id);
                found = true;
            } else if tree.is_dir(id) {
                let at = next_parents.len();
                next_parents.push(own);
                next.extend(tree.children(id).map(|c| (c, at)));
            }
        }
        level = next;
        parents = next_parents;
    }
    found
}
