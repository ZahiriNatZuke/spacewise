//! `spacewise-cli plan <target>`: scan + candidates + a stored cleanup plan (REQ-066).
//!
//! The plan holds only the executable `seguro` candidates (the preselected ones of REQ-023). It
//! is saved as `<data>\plans\<plan_id>.json` so that `clean <plan_id>` in another process runs
//! the same items. A saved plan is untrusted when it is read back: every item is rebuilt through
//! `PlanBuilder` against the embedded seed, commands are derived again from the seed (their
//! program and arguments are never read from the file) and the engine still revalidates each
//! item right before it acts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use clap::Args;
use serde::{Deserialize, Serialize};
use spacewise_cleaner::command::{LaunchPlan, Preview, Runner, tool_name};
use spacewise_cleaner::kept_inside::{KeptInside, kept_from_tool, kept_in_other_folders};
use spacewise_cleaner::plan::{MAX_STORED_PLANS, PlanBuilder, PlanStore, PlannedItem};
use spacewise_cleaner::pnpm_store::argv_for;
use spacewise_cleaner::revalidate::FileIdentity;
use spacewise_cleaner::scheduled_store::write_atomic;
use spacewise_rules::candidates::{Candidate, CandidateInputs, build_candidates};
use spacewise_rules::detect::{Probe, RealProbe};
use spacewise_rules::estimate::{Estimate, LinkSource, SystemLinks, estimate_plan};
use spacewise_rules::exclusions::{self, ExclusionSet};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::load::{RuleSet, load_embedded};
use spacewise_rules::model::{Method, Risk};
use spacewise_rules::normalize::{ShortNames, UpCase, normalize};
use spacewise_rules::policy::Actionability;
use spacewise_rules::protected::{EnvSource, ProcessEnv, ProtectedSet};
use spacewise_rules::resolve::{MarkerSettings, Resolver};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::progress::{Progress, SystemClock};
use spacewise_scanner::strategy::{ScanStrategy, SystemProbe, select_strategy};
use spacewise_scanner::tree::{NodeId, Tree};
use spacewise_scanner::volumes::{self, VolumeClass};
use spacewise_scanner::walk::{ScanConfig, scan};

use crate::bench::{drive_letter, normalize_target};

/// Largest plan file read back.
const MAX_PLAN_BYTES: u64 = 8 * 1024 * 1024;
/// Largest number of items of a saved plan.
const MAX_PLAN_ITEMS: usize = 20_000;

/// Arguments of `plan`.
#[derive(Debug, Args)]
pub struct PlanArgs {
    /// Drive (`C:`) or folder to scan.
    pub target: String,
}

/// What the rules read from the machine; the tests inject a temporary tree and environment.
pub struct RuleEnv {
    /// Environment variables for the patterns.
    pub env: Box<dyn EnvSource>,
    /// Protected list.
    pub protected: ProtectedSet,
    /// File-system probe for the markers.
    pub probe: Box<dyn Probe>,
    /// Upper-casing table.
    pub upcase: fn() -> Box<dyn UpCase + Send + Sync>,
    /// 8.3 name expansion.
    pub short_names: fn() -> Box<dyn ShortNames + Send + Sync>,
    /// Hardlink source.
    pub links: Box<dyn LinkSource>,
    /// The user's exclusions from the app settings (REQ-097): never candidates.
    pub exclusions: ExclusionSet,
    /// The marker values the user chose in Settings (`{Projects}`, `{SteamLibrary}`), read from
    /// the same settings file as the app. Without them a scheduled run would resolve
    /// `{Projects}` to a detected folder instead of the chosen one.
    pub markers: MarkerSettings,
}

/// Writes the warnings of a [`ProtectedSet`] (sync roots that could not be read) to the CLI's
/// diagnostic log (`logs\spacewise-cli.log`, sanitized); nothing goes to stderr or stdout.
pub fn log_protected_warnings(set: &ProtectedSet) {
    for warning in set.warnings() {
        tracing::warn!(%warning, "raíz de nube ilegible: la lista de protegidas puede estar incompleta");
    }
}

/// The production protected set, its warnings already in the diagnostic log.
#[cfg(windows)]
#[must_use]
pub fn system_protected_set() -> ProtectedSet {
    let set = ProtectedSet::build_system();
    log_protected_warnings(&set);
    set
}

impl RuleEnv {
    /// The real machine, with the exclusions and the marker values saved in `settings_file` (the
    /// app's settings).
    ///
    /// # Errors
    /// The exclusions cannot be read: the CLI then plans and cleans nothing.
    pub fn system(settings_file: &Path) -> Result<Self, String> {
        let exclusions = exclusions::system_from_settings(settings_file)
            .map_err(|e| format!("cannot read the exclusions: {e}"))?;
        let markers = MarkerSettings::read_from_settings(settings_file)
            .map_err(|e| format!("cannot read the folders chosen in Settings: {e}"))?;
        Ok(Self {
            env: Box::new(ProcessEnv),
            protected: system_protected_set(),
            probe: Box::new(RealProbe),
            upcase: || Box::new(SystemUpCase),
            short_names: || Box::new(SystemShortNames),
            links: Box::new(SystemLinks),
            exclusions,
            markers,
        })
    }
}

/// A scanned tree and the class of its volume.
pub struct Scanned {
    /// The tree.
    pub tree: Tree,
    /// Class of the volume it was read from.
    pub volume: VolumeClass,
}

/// Scans `target` (a drive or a folder), read-only.
///
/// # Errors
/// The target is not a folder, the scan fails or was cancelled.
pub fn scan_target(target: &str) -> Result<Scanned, String> {
    let root: PathBuf = normalize_target(target);
    if !root.is_dir() {
        return Err(format!("not a readable folder or drive: {target}"));
    }
    let letter = drive_letter(&root);
    let strategy = letter.map_or(ScanStrategy::Parallel, |l| select_strategy(&SystemProbe, l));
    let config = ScanConfig {
        strategy,
        ..ScanConfig::default()
    };
    let result = scan(
        &root,
        &config,
        &CancelToken::new(),
        &|_: &Progress| {},
        &SystemClock::new(),
    )
    .map_err(|e| e.to_string())?;
    if result.cancelled {
        return Err("the scan was cancelled".to_owned());
    }
    let volume = letter
        .and_then(|l| {
            volumes::enumerate()
                .into_iter()
                .find(|v| v.letter.eq_ignore_ascii_case(&l))
                .map(|v| v.class)
        })
        .unwrap_or(VolumeClass::Fixed);
    Ok(Scanned {
        tree: Tree::from_scan(result),
        volume,
    })
}

/// Items of a plan and what could not enter it.
pub struct Built {
    /// Items in preview order.
    pub items: Vec<PlannedItem>,
    /// Where each item is in the scan it came from; empty for a stored plan.
    pub nodes: BTreeMap<u32, NodeId>,
    /// Candidates left out, with the reason.
    pub warnings: Vec<String>,
}

/// Root of the pattern of `rule` that designates `path` (what the engine checks the item against).
fn rule_root(
    set: &RuleSet,
    rule_id: &str,
    path: &str,
    resolver: &Resolver<'_>,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
) -> Option<String> {
    let rule = set.active().find(|r| r.id == rule_id)?;
    let normalized = normalize(path, upcase, short).ok()?;
    let patterns = rule
        .path_patterns
        .iter()
        .flat_map(|p| resolver.expand_drives(p));
    patterns.into_iter().find_map(|pattern| {
        let matcher = resolver.resolve(&pattern).ok()?;
        matcher
            .is_match(&normalized)
            .then(|| matcher.root().as_str().to_owned())
    })
}

const EXCLUDED_INSIDE: &str = "left out (excluded_inside): it holds paths you excluded";
const PROTECTED_INSIDE: &str = "left out (protected_inside): it holds protected files or folders";
const UNCHECKED: &str = "dropped: its folder could not be checked";

/// Why a tool cannot run: it empties its whole folder, so it cannot spare anything inside it
/// (REQ-001). Its `protected_entries` are only places: a protected name that a package brings
/// (`.git`, `.env`) is the content of the tool.
fn tool_blocked_by(c: &Candidate) -> Option<&'static str> {
    if !c.excluded_entries.is_empty() {
        Some(EXCLUDED_INSIDE)
    } else if !c.protected_entries.is_empty() {
        Some(PROTECTED_INSIDE)
    } else {
        None
    }
}

/// [`tool_blocked_by`] for an item of a stored plan, which keeps no entries: its folder is read
/// again and checked with today's exclusions. A folder that cannot be checked is left out. The
/// engine checks once more right before the launch.
fn stored_tool_blocked_by(
    (rule_id, path): (&str, &str),
    env: &RuleEnv,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
) -> Option<&'static str> {
    if !Path::new(path).is_dir() {
        return Some(UNCHECKED);
    }
    kept_from_tool(
        &env.protected,
        &env.exclusions,
        (upcase, short),
        env.env.as_ref(),
        (rule_id, Path::new(path)),
        &|| false,
    )
    .map(kept_text)
}

const fn kept_text(kept: KeptInside) -> &'static str {
    match kept {
        KeptInside::Excluded => EXCLUDED_INSIDE,
        KeptInside::Protected => PROTECTED_INSIDE,
        KeptInside::Unreadable => UNCHECKED,
    }
}

/// Builds the plan items of a scan: the executable `seguro` candidates, limited to `only` when
/// given. Commands need `runner` (their tool is previewed and verified now).
///
/// # Errors
/// The embedded rules cannot be loaded.
pub fn build_items(
    scanned: &Scanned,
    env: &RuleEnv,
    runner: Option<&Runner<'_>>,
    only: Option<&BTreeSet<String>>,
) -> Result<Built, String> {
    let set = load_embedded().map_err(|e| format!("embedded rules: {e}"))?;
    let resolver = Resolver::with_normalizers(
        env.env.as_ref(),
        &env.protected,
        env.probe.as_ref(),
        &env.markers,
        (env.upcase)(),
        (env.short_names)(),
    );
    let upcase = (env.upcase)();
    let short = (env.short_names)();
    let report = build_candidates(&CandidateInputs {
        rules: &set,
        resolver: &resolver,
        protected: &env.protected,
        tree: &scanned.tree,
        volume: scanned.volume,
        upcase: upcase.as_ref(),
        links: env.links.as_ref(),
        cancelled: &|| false,
    });
    let report = exclusions::apply_to_report(
        report,
        &scanned.tree,
        &env.exclusions,
        upcase.as_ref(),
        short.as_ref(),
        env.links.as_ref(),
    );

    let wanted = |c: &Candidate| {
        c.preselected
            && c.risk == Risk::Safe
            && c.actionability == Actionability::Executable
            && only.is_none_or(|set| set.contains(&c.rule_id))
    };
    let mut builder = PlanBuilder::new();
    let mut warnings = Vec::new();
    let mut nodes = BTreeMap::new();
    // First what can enter: a tool that is not here neither runs nor holds anything.
    let mut entering: BTreeMap<usize, Option<LaunchPlan>> = BTreeMap::new();
    for (index, c) in report.candidates.iter().enumerate() {
        if !wanted(c) {
            continue;
        }
        let Some(rule) = set.active().find(|r| r.id == c.rule_id) else {
            continue;
        };
        if rule.method == Method::Command {
            // The scan says what the folder of the candidate holds; the others are read now.
            let blocked = tool_blocked_by(c).or_else(|| {
                kept_in_other_folders(
                    &env.protected,
                    &env.exclusions,
                    (upcase.as_ref(), short.as_ref()),
                    env.env.as_ref(),
                    &c.rule_id,
                    &|| false,
                )
                .map(kept_text)
            });
            if let Some(reason) = blocked {
                warnings.push(format!("rule `{}`: {reason}", c.rule_id));
                continue;
            }
            let Some(runner) = runner else {
                warnings.push(format!("rule `{}`: no command runner", c.rule_id));
                continue;
            };
            let Some(tool) = rule.program else { continue };
            let argv = argv_for(rule, &c.path);
            match runner.preview(tool_name(tool), &argv) {
                Ok(Preview::Ready(launch)) => {
                    if let Some(b) = &launch.blocked {
                        warnings.push(format!("rule `{}`: will not run: {b}", c.rule_id));
                    }
                    entering.insert(index, Some(launch));
                }
                Ok(Preview::Guide(g)) => {
                    warnings.push(format!(
                        "rule `{}`: tool not available ({})",
                        c.rule_id, g.0
                    ));
                }
                Err(e) => warnings.push(format!("rule `{}`: {e}", c.rule_id)),
            }
        } else {
            entering.insert(index, None);
        }
    }
    let order: Vec<usize> = entering.keys().copied().collect();
    let layout = report.plan_layout(&order);
    let (roots, left_out) = layout.estimate_inputs(&report.candidates);
    let sizes = estimate_plan(
        &scanned.tree,
        &roots,
        env.links.as_ref(),
        &left_out,
        &mut |_| {},
    );
    for (&index, size) in layout.run.iter().zip(sizes) {
        let c = &report.candidates[index];
        let added = if let Some(Some(launch)) = entering.get(&index) {
            builder.add_command(c, launch)
        } else {
            let Some(root) = rule_root(
                &set,
                &c.rule_id,
                &c.path,
                &resolver,
                upcase.as_ref(),
                short.as_ref(),
            ) else {
                warnings.push(format!("rule `{}`: no root for `{}`", c.rule_id, c.path));
                continue;
            };
            builder.add_file_probing(c, &root)
        };
        match added {
            Ok(id) => {
                builder.set_size(id, size.on_disk);
                nodes.insert(id, c.node);
            }
            Err(e) => warnings.push(format!("rule `{}`: `{}`: {e}", c.rule_id, c.path)),
        }
    }
    Ok(Built {
        items: builder.build(),
        nodes,
        warnings,
    })
}

// --- stored plans ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredItem {
    rule_id: String,
    path: String,
    rule_root: String,
    size_on_disk: u64,
    volume_serial: u64,
    /// `FileId` as hex text (a JSON number does not hold 128 bits).
    file_id: String,
    is_link: bool,
    /// For a command: the SHA-256 the preview showed.
    command_sha256: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPlan {
    version: u32,
    target: String,
    items: Vec<StoredItem>,
}

/// A plan id is exactly 32 lower-case hex digits; anything else (a path, say) is not an id.
#[must_use]
pub fn is_plan_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Folder of the stored plans.
#[must_use]
pub fn plans_dir(data_root: &Path) -> PathBuf {
    data_root.join("plans")
}

/// Saves the items as a new plan and returns its id. Older plans beyond
/// [`MAX_STORED_PLANS`] are removed.
///
/// # Errors
/// I/O or serialization error.
pub fn save_plan(
    data_root: &Path,
    target: &str,
    items: Vec<PlannedItem>,
) -> Result<String, String> {
    let stored: Vec<StoredItem> = items
        .iter()
        .map(|i| StoredItem {
            rule_id: i.rule_id.clone(),
            path: i.path.clone(),
            rule_root: i.rule_root.clone(),
            size_on_disk: i.size_on_disk,
            volume_serial: i.identity.map_or(0, |x| x.volume_serial),
            file_id: format!("{:x}", i.identity.map_or(0, |x| x.file_id)),
            is_link: i.is_link,
            command_sha256: i.command.as_ref().and_then(|c| c.sha256.clone()),
        })
        .collect();
    let id = PlanStore::new().insert(items).as_str().to_owned();
    let json = serde_json::to_vec_pretty(&StoredPlan {
        version: 1,
        target: target.to_owned(),
        items: stored,
    })
    .map_err(|e| format!("cannot serialize the plan: {e}"))?;
    let dir = plans_dir(data_root);
    write_atomic(&dir.join(format!("{id}.json")), &json)
        .map_err(|e| format!("cannot save the plan: {e}"))?;
    prune_plans(&dir);
    Ok(id)
}

fn prune_plans(dir: &Path) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = read
        .filter_map(Result::ok)
        .filter(|e| {
            e.path()
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(is_plan_id)
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    let extra = files.len().saturating_sub(MAX_STORED_PLANS);
    for (_, path) in files.into_iter().take(extra) {
        let _ = fs::remove_file(path);
    }
}

/// Removes a plan file once it ran.
pub fn delete_plan(data_root: &Path, id: &str) {
    if is_plan_id(id) {
        let _ = fs::remove_file(plans_dir(data_root).join(format!("{id}.json")));
    }
}

/// Why a stored plan could not be loaded.
#[derive(Debug)]
pub enum LoadError {
    /// The argument is not a plan id.
    NotAnId,
    /// There is no such plan.
    Unknown,
    /// The file is unusable.
    Bad(String),
}

/// Reads a stored plan and rebuilds its items through `PlanBuilder`. Items the seed or the tool
/// no longer back are dropped with a warning.
///
/// # Errors
/// [`LoadError`].
pub fn load_plan(
    data_root: &Path,
    id: &str,
    runner: Option<&Runner<'_>>,
    env: &RuleEnv,
) -> Result<Built, LoadError> {
    if !is_plan_id(id) {
        return Err(LoadError::NotAnId);
    }
    let path = plans_dir(data_root).join(format!("{id}.json"));
    let file = fs::File::open(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            LoadError::Unknown
        } else {
            LoadError::Bad(e.to_string())
        }
    })?;
    let mut text = String::new();
    file.take(MAX_PLAN_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| LoadError::Bad(e.to_string()))?;
    if text.len() as u64 > MAX_PLAN_BYTES {
        return Err(LoadError::Bad("the plan file is too large".to_owned()));
    }
    let stored: StoredPlan =
        serde_json::from_str(&text).map_err(|e| LoadError::Bad(format!("malformed plan: {e}")))?;
    if stored.version != 1 || stored.items.len() > MAX_PLAN_ITEMS {
        return Err(LoadError::Bad("unsupported plan".to_owned()));
    }
    let set = load_embedded().map_err(|e| LoadError::Bad(format!("embedded rules: {e}")))?;
    let resolver = Resolver::with_normalizers(
        env.env.as_ref(),
        &env.protected,
        env.probe.as_ref(),
        &env.markers,
        (env.upcase)(),
        (env.short_names)(),
    );
    let upcase = (env.upcase)();
    let short = (env.short_names)();
    let mut builder = PlanBuilder::new();
    let mut warnings = Vec::new();
    for item in stored.items {
        let Some(rule) = set.active().find(|r| r.id == item.rule_id) else {
            warnings.push(format!(
                "rule `{}` is not in the seed: dropped",
                item.rule_id
            ));
            continue;
        };
        if rule.risk != Risk::Safe {
            warnings.push(format!("rule `{}` is not `seguro`: dropped", item.rule_id));
            continue;
        }
        let candidate = Candidate {
            rule_id: rule.id.clone(),
            node: 0,
            path: item.path.clone(),
            risk: rule.risk,
            method: rule.method,
            regenerates: rule.regenerates,
            actionability: Actionability::Executable,
            preselected: true,
            // A scheduled or CLI run never deletes for good.
            permanent_delete_allowed: false,
            estimate: Estimate {
                on_disk: item.size_on_disk,
                ..Estimate::default()
            },
            // Decided again by the engine on the handle (REQ-030).
            contents_only: false,
            protected_inside: false,
            protected_entries: Vec::new(),
            excluded_entries: Vec::new(),
            recent_entries: Vec::new(),
            nested_in: None,
        };
        // The path and the root are never taken from the file on trust: the root is worked out again
        // from the rule and the path, as `build_items` does, and an item that does not agree is
        // dropped (REQ-028). A tool cleans its own folder whatever the path says, so with another one
        // nobody would have looked at what it empties.
        let root = rule_root(
            &set,
            &item.rule_id,
            &item.path,
            &resolver,
            upcase.as_ref(),
            short.as_ref(),
        );
        let not_of_the_rule = || {
            format!(
                "item `{}`: not under a root of rule `{}`: dropped",
                item.path, item.rule_id
            )
        };
        if rule.method == Method::Command {
            let (Some(runner), Some(tool)) = (runner, rule.program) else {
                warnings.push(format!("rule `{}`: no command runner", item.rule_id));
                continue;
            };
            if let Some(reason) =
                stored_tool_blocked_by((&rule.id, &item.path), env, upcase.as_ref(), short.as_ref())
            {
                warnings.push(format!("rule `{}`: {reason}", item.rule_id));
                continue;
            }
            // After the reason: a folder that now holds a protected place is no root either.
            if root.is_none() {
                warnings.push(not_of_the_rule());
                continue;
            }
            let argv = argv_for(rule, &candidate.path);
            match runner.preview(tool_name(tool), &argv) {
                Ok(Preview::Ready(launch)) if launch.sha256 == item.command_sha256 => {
                    if let Err(e) = builder.add_command(&candidate, &launch) {
                        warnings.push(format!("rule `{}`: {e}", item.rule_id));
                    }
                }
                Ok(Preview::Ready(_)) => warnings.push(format!(
                    "rule `{}`: the tool changed since the plan: dropped",
                    item.rule_id
                )),
                Ok(Preview::Guide(_)) | Err(_) => warnings.push(format!(
                    "rule `{}`: the tool is not available: dropped",
                    item.rule_id
                )),
            }
        } else {
            let Ok(file_id) = u128::from_str_radix(&item.file_id, 16) else {
                warnings.push(format!("item `{}`: bad identity: dropped", item.path));
                continue;
            };
            let Some(root) = root else {
                warnings.push(not_of_the_rule());
                continue;
            };
            if root != item.rule_root {
                warnings.push(format!(
                    "item `{}`: the stored root does not match the rule: dropped",
                    item.path
                ));
                continue;
            }
            let identity = FileIdentity {
                volume_serial: item.volume_serial,
                file_id,
            };
            if let Err(e) = builder.add_file(&candidate, &root, identity, item.is_link) {
                warnings.push(format!("item `{}`: {e}", item.path));
            }
        }
    }
    Ok(Built {
        items: builder.build(),
        nodes: BTreeMap::new(),
        warnings,
    })
}

/// Output of `plan`.
#[derive(Debug, Serialize)]
pub struct PlanOutput {
    /// Id to give to `clean`.
    pub plan_id: String,
    /// What was scanned.
    pub target: String,
    /// Items of the plan.
    pub items: Vec<PlanItemOutput>,
    /// Bytes the plan would free.
    pub total_freeable_bytes: u64,
    /// Candidates left out.
    pub warnings: Vec<String>,
}

/// One item of the plan, as printed.
#[derive(Debug, Serialize)]
pub struct PlanItemOutput {
    /// Index in the plan.
    pub id: u32,
    /// Rule.
    pub rule_id: String,
    /// Path (for a command, the folder the rule shows).
    pub path: String,
    /// Bytes on disk.
    pub size_on_disk: u64,
    /// `recycle` or `command`.
    pub action: &'static str,
    /// Exact command line, for commands.
    pub command_line: Option<String>,
}

/// Runs `plan`: scan, candidates, saved plan.
///
/// # Errors
/// Scan, rules or I/O errors, as plain messages.
pub fn run(
    args: &PlanArgs,
    env: &RuleEnv,
    runner: Option<&Runner<'_>>,
    data_root: &Path,
) -> Result<PlanOutput, String> {
    let scanned = scan_target(&args.target)?;
    let built = build_items(&scanned, env, runner, None)?;
    let items_out: Vec<PlanItemOutput> = built
        .items
        .iter()
        .map(|i| PlanItemOutput {
            id: i.id,
            rule_id: i.rule_id.clone(),
            path: i.path.clone(),
            size_on_disk: i.size_on_disk,
            action: if i.command.is_some() {
                "command"
            } else {
                "recycle"
            },
            command_line: i.command.as_ref().map(|c| c.command_line.clone()),
        })
        .collect();
    let total = built.items.iter().map(|i| i.size_on_disk).sum();
    let plan_id = save_plan(data_root, &args.target, built.items)?;
    Ok(PlanOutput {
        plan_id,
        target: args.target.clone(),
        items: items_out,
        total_freeable_bytes: total,
        warnings: built.warnings,
    })
}
