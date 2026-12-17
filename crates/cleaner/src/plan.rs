//! Stored cleanup plan (REQ-026, T17).
//!
//! The preview becomes a [`CleanupPlan`] with an id, kept inside the engine: for every
//! candidate the path, the size, the identity `(VolumeSerial, FileId)`, the rule and the root
//! of the rule; for a command the tool, the fixed `argv`, the exact command line, the
//! verification state and the SHA-256 shown. The UI only ever sends back the plan id and the
//! candidate ids ([`crate::engine::ConfirmRequest`]); nothing it sends is a path, a pattern or a
//! command.

use std::fmt;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use spacewise_rules::candidates::Candidate;
use spacewise_rules::load::{self, RuleSet};
use spacewise_rules::model::Method;

use crate::command::{LaunchPlan, VerificationStatus, tool_name};
use crate::pnpm_store;
use crate::revalidate::FileIdentity;

/// Plans kept at once; the oldest is dropped beyond that.
pub const MAX_STORED_PLANS: usize = 8;

/// Id of a stored plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlanId(String);

impl PlanId {
    /// The id as the UI holds it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// An id received from the UI. Whether a plan exists for it is only known to the store.
    #[must_use]
    pub fn from_ui(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl fmt::Display for PlanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the plan does with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannedAction {
    /// Windows Recycle Bin (REQ-028).
    Recycle,
    /// Permanent delete, only for candidates in `permanent_ids` (REQ-050).
    PermanentDelete,
    /// Run an allow-listed tool (REQ-024).
    Command,
}

/// A command as the preview showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedCommand {
    /// Allow-listed program name (`uv`, `npm`...), from the embedded seed.
    pub program: String,
    /// Fixed arguments, from the embedded seed.
    pub argv: Vec<String>,
    /// Absolute path of the executable.
    pub exe: String,
    /// Exact command line the preview showed.
    pub command_line: String,
    /// The same command for a person to paste in PowerShell.
    pub manual_line: String,
    /// Verification state at preview time.
    pub verification: VerificationStatus,
    /// SHA-256 the preview showed; compared again when the command is launched.
    pub sha256: Option<String>,
    /// A configuration file would stop it: the simulation leaves it out.
    pub blocked: bool,
}

/// One candidate of the stored plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedItem {
    /// Id the UI uses to pick it (its index in the plan).
    pub id: u32,
    /// Rule that proposed it.
    pub rule_id: String,
    /// Absolute path of the item (for a command, the folder the rule shows).
    pub path: String,
    /// Root of the rule that proposed it; empty for a command.
    pub rule_root: String,
    /// Bytes on disk that cleaning frees.
    pub size_on_disk: u64,
    /// Identity read when the preview was built; `None` for a command.
    pub identity: Option<FileIdentity>,
    /// The preview listed the item itself as a link.
    pub is_link: bool,
    /// Method of the rule.
    pub method: Method,
    /// REQ-050: the embedded seed offers permanent delete for this candidate.
    pub permanent_allowed: bool,
    /// Present for `method = command`.
    pub command: Option<PlannedCommand>,
}

impl PlannedItem {
    /// The default action: Recycle Bin for files, run for commands.
    #[must_use]
    pub const fn default_action(&self) -> PlannedAction {
        if self.command.is_some() {
            PlannedAction::Command
        } else {
            PlannedAction::Recycle
        }
    }
}

/// A preview saved in the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupPlan {
    /// Id.
    pub id: PlanId,
    /// Candidates in preview order; `items[i].id == i`.
    pub items: Vec<PlannedItem>,
}

/// Why a candidate could not enter the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// The rule is not an active rule of the embedded seed.
    UnknownRule,
    /// A file rule was added as a command, or the other way round.
    WrongMethod,
    /// The program of the launch plan is not the rule's program.
    ProgramMismatch,
    /// The identity of the item could not be read (it vanished, or it is a cloud file).
    Identity(String),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownRule => f.write_str("rule is not in the embedded seed"),
            Self::WrongMethod => f.write_str("the rule's method does not match"),
            Self::ProgramMismatch => f.write_str("the launch plan is not the rule's program"),
            Self::Identity(e) => write!(f, "identity unreadable: {e}"),
        }
    }
}

impl std::error::Error for PlanError {}

fn embedded() -> Option<&'static RuleSet> {
    static SET: std::sync::OnceLock<Option<RuleSet>> = std::sync::OnceLock::new();
    SET.get_or_init(|| load::load_embedded().ok()).as_ref()
}

/// Builds a plan from the preview. Nothing here changes anything on disk.
#[derive(Debug, Default)]
pub struct PlanBuilder {
    items: Vec<PlannedItem>,
}

impl PlanBuilder {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&self) -> u32 {
        u32::try_from(self.items.len()).unwrap_or(u32::MAX)
    }

    /// Adds a file or folder candidate with the identity read for the preview. Returns its id.
    ///
    /// # Errors
    /// The rule is unknown or runs a command.
    pub fn add_file(
        &mut self,
        candidate: &Candidate,
        rule_root: &str,
        identity: FileIdentity,
        is_link: bool,
    ) -> Result<u32, PlanError> {
        let rule = embedded()
            .and_then(|set| set.active().find(|r| r.id == candidate.rule_id))
            .ok_or(PlanError::UnknownRule)?;
        if rule.method == Method::Command || candidate.method == Method::Command {
            return Err(PlanError::WrongMethod);
        }
        let id = self.next_id();
        self.items.push(PlannedItem {
            id,
            rule_id: candidate.rule_id.clone(),
            path: candidate.path.clone(),
            rule_root: rule_root.to_owned(),
            size_on_disk: candidate.freeable_bytes(),
            identity: Some(identity),
            is_link,
            method: rule.method,
            permanent_allowed: candidate.permanent_delete_allowed,
            command: None,
        });
        Ok(id)
    }

    /// Adds a file candidate reading its identity and link state from disk now.
    ///
    /// # Errors
    /// As [`PlanBuilder::add_file`], or the identity cannot be read.
    #[cfg(windows)]
    pub fn add_file_probing(
        &mut self,
        candidate: &Candidate,
        rule_root: &str,
    ) -> Result<u32, PlanError> {
        use std::ffi::OsString;
        use std::path::Path;

        let identity = crate::revalidate::identify(Path::new(&candidate.path))
            .map_err(|e| PlanError::Identity(e.to_string()))?;
        let attrs = crate::ffi::file_info::path_attributes(&OsString::from(&candidate.path))
            .map_err(|e| PlanError::Identity(e.to_string()))?;
        self.add_file(candidate, rule_root, identity, attrs & 0x400 != 0)
    }

    /// Adds a command candidate with what [`crate::command::Runner::preview`] returned. The
    /// program and the arguments come from the embedded seed, not from the caller.
    ///
    /// # Errors
    /// The rule is unknown, is not a command, or runs another program.
    pub fn add_command(
        &mut self,
        candidate: &Candidate,
        launch: &LaunchPlan,
    ) -> Result<u32, PlanError> {
        let rule = embedded()
            .and_then(|set| set.active().find(|r| r.id == candidate.rule_id))
            .ok_or(PlanError::UnknownRule)?;
        if rule.method != Method::Command {
            return Err(PlanError::WrongMethod);
        }
        if rule.program != Some(launch.tool) {
            return Err(PlanError::ProgramMismatch);
        }
        let id = self.next_id();
        self.items.push(PlannedItem {
            id,
            rule_id: candidate.rule_id.clone(),
            path: candidate.path.clone(),
            rule_root: String::new(),
            size_on_disk: candidate.freeable_bytes(),
            identity: None,
            is_link: false,
            method: Method::Command,
            // Commands never delete files, so there is no permanent delete for them.
            permanent_allowed: false,
            command: Some(PlannedCommand {
                program: tool_name(launch.tool).to_owned(),
                argv: pnpm_store::argv_for(rule, &candidate.path),
                exe: launch.exe.to_string_lossy().into_owned(),
                command_line: launch.command_line.clone(),
                manual_line: launch.manual_line.clone(),
                verification: launch.verification.clone(),
                sha256: launch.sha256.clone(),
                blocked: launch.blocked.is_some(),
            }),
        });
        Ok(id)
    }

    /// Sets the bytes an item adds to the plan: less than its own size when another item of the
    /// plan already counts part of it (REQ-031 of 0.4). Ignores an unknown id.
    pub fn set_size(&mut self, id: u32, bytes: u64) {
        if let Some(item) = self.items.get_mut(id as usize) {
            item.size_on_disk = bytes;
        }
    }

    /// Items added so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No item yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Finishes the plan; the store gives it its id.
    #[must_use]
    pub fn build(self) -> Vec<PlannedItem> {
        self.items
    }
}

/// The plans the engine keeps. Confirming a plan consumes it, so the same preview cannot run
/// twice.
#[derive(Debug, Default)]
pub struct PlanStore {
    plans: Mutex<Vec<CleanupPlan>>,
    /// Goes up with every [`PlanStore::clear`], under the lock of `plans`.
    generation: AtomicU64,
}

fn new_plan_id() -> PlanId {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut parts = [0u64; 2];
    for (i, part) in parts.iter_mut().enumerate() {
        // `RandomState` is seeded randomly by the OS for each instance.
        let mut h = RandomState::new().build_hasher();
        h.write_u64(n);
        h.write_u128(nanos);
        h.write_usize(i);
        *part = h.finish();
    }
    PlanId(format!("{:016x}{:016x}", parts[0], parts[1]))
}

impl PlanStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<CleanupPlan>> {
        // A poisoned lock only means another thread panicked; the list is still valid data.
        self.plans
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Stores the items as a new plan and returns its id.
    pub fn insert(&self, items: Vec<PlannedItem>) -> PlanId {
        let id = new_plan_id();
        Self::push(&mut self.lock(), id.clone(), items);
        id
    }

    fn push(plans: &mut Vec<CleanupPlan>, id: PlanId, items: Vec<PlannedItem>) {
        if plans.len() >= MAX_STORED_PLANS {
            plans.remove(0);
        }
        plans.push(CleanupPlan { id, items });
    }

    /// How many times the store was cleared: read it before what the plan is built from.
    #[must_use]
    pub fn generation(&self) -> u64 {
        let _plans = self.lock();
        self.generation.load(Ordering::Relaxed)
    }

    /// Like [`PlanStore::insert`], unless the store was cleared after `generation` was read: then
    /// the plan was built from what is no longer true and it is not stored.
    pub fn insert_if_current(&self, generation: u64, items: Vec<PlannedItem>) -> Option<PlanId> {
        let id = new_plan_id();
        let mut plans = self.lock();
        if self.generation.load(Ordering::Relaxed) != generation {
            return None;
        }
        Self::push(&mut plans, id.clone(), items);
        Some(id)
    }

    /// A copy of the plan, if it exists. It does not consume it.
    #[must_use]
    pub fn get(&self, id: &PlanId) -> Option<CleanupPlan> {
        self.lock().iter().find(|p| &p.id == id).cloned()
    }

    /// Removes and returns the plan.
    #[must_use]
    pub fn take(&self, id: &PlanId) -> Option<CleanupPlan> {
        let mut plans = self.lock();
        let at = plans.iter().position(|p| &p.id == id)?;
        Some(plans.remove(at))
    }

    /// Drops the plan (the preview was closed without confirming).
    pub fn discard(&self, id: &PlanId) {
        let _ = self.take(id);
    }

    /// Drops every stored plan: what they were built from changed, so none may run any more.
    pub fn clear(&self) {
        let mut plans = self.lock();
        plans.clear();
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Number of stored plans.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// No plan stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }
}
