//! Scheduled task definitions and per-run results (REQ-062, REQ-067, REQ-068, REQ-069, T18).
//!
//! Definitions live in `<data>\scheduled\tasks.json` and are untrusted input: size limit before
//! parsing, field limits, and every rule must be an active `seguro` rule of the embedded seed
//! (REQ-068: never `revisar` nor `peligroso`). A task without `mode` is «only scan and warn».
//! Results are written to `<data>\scheduled\results\`, rotated per task; nothing here prints.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::Risk;

use crate::env::CleanEnv;

/// Maximum bytes read from `tasks.json` or `history.json` before parsing (REQ-062).
pub const MAX_JSON_BYTES: u64 = 256 * 1024;
/// Maximum tasks in `tasks.json`.
pub const MAX_TASKS: usize = 50;
/// Maximum rules in one task.
pub const MAX_RULES_PER_TASK: usize = 200;
/// Maximum length of a task id.
pub const MAX_ID_LEN: usize = 64;
/// Maximum length of the scan target of a task.
pub const MAX_TARGET_LEN: usize = 260;
/// Result files kept per task (REQ-060: rotated, at most 5).
pub const MAX_RESULTS_PER_TASK: usize = 5;
/// Default braking factor (REQ-068).
pub const DEFAULT_BRAKE_FACTOR: u32 = 3;
/// Default absolute minimum of the brake: 1 GiB (REQ-068).
pub const DEFAULT_BRAKE_MIN_BYTES: u64 = 1024 * 1024 * 1024;
/// Default number of past runs behind the median (REQ-068).
pub const DEFAULT_BRAKE_RUNS: u32 = 5;
/// Largest approved-set file read before parsing.
pub const MAX_APPROVED_BYTES: u64 = 8 * 1024 * 1024;
/// Most items one approved set holds (the same bound as a stored plan of the CLI).
pub const MAX_APPROVED_ITEMS: usize = 20_000;
/// Longest approved path, in UTF-16-ish characters (Windows' own long-path limit).
pub const MAX_APPROVED_PATH_CHARS: usize = 32_767;
/// Longest approval id.
pub const MAX_APPROVAL_ID_LEN: usize = 64;

/// What an unattended run does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskMode {
    /// Scan and warn; nothing is touched (default).
    #[default]
    ScanOnly,
    /// Clean the chosen `seguro` rules.
    Clean,
}

/// Relative brake per rule (REQ-068).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Brake {
    /// The brake is on.
    pub enabled: bool,
    /// A rule that would move more than `factor` times its reference is skipped...
    pub factor: u32,
    /// ...when it also moves more than this many bytes.
    pub min_bytes: u64,
    /// Runs behind the median (N).
    pub runs: u32,
}

impl Default for Brake {
    fn default() -> Self {
        Self {
            enabled: true,
            factor: DEFAULT_BRAKE_FACTOR,
            min_bytes: DEFAULT_BRAKE_MIN_BYTES,
            runs: DEFAULT_BRAKE_RUNS,
        }
    }
}

/// One scheduled task as the user defined it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledTask {
    /// Id the Task Scheduler passes as the only argument.
    pub id: String,
    /// Mode; absent means «only scan and warn».
    #[serde(default)]
    pub mode: TaskMode,
    /// Drive (`C:`) or folder to scan.
    #[serde(default = "default_target")]
    pub target: String,
    /// Rule ids the user chose (`seguro` only).
    #[serde(default)]
    pub rules: Vec<String>,
    /// Brake settings.
    #[serde(default)]
    pub brake: Brake,
    /// Bytes the preview showed per rule when the task was created: the reference of the first
    /// run (REQ-068).
    #[serde(default)]
    pub preview_bytes: BTreeMap<String, u64>,
    /// What the user saw and approved when saving a «clean» task: the reference of
    /// `scheduled\approved\<id>.<approval>.json`. A «clean» task without it (saved by 0.2.x or
    /// an early 0.3.0) cleans nothing until it is saved again from the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
}

/// Reference from a task to its approved set, with the figures that must agree with the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    /// Id of this approval (lower-case hex); a new one on every save of the task.
    pub id: String,
    /// Number of approved items.
    pub items: u32,
    /// Bytes the preview showed for them, in total.
    pub bytes: u64,
}

/// One item the user approved: the rule and the path the app's preview listed, with its size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovedItem {
    /// Rule id.
    pub rule_id: String,
    /// Path as the preview listed it.
    pub path: String,
    /// Bytes on disk the preview showed.
    pub bytes: u64,
}

/// The approved set of a «clean» task (`scheduled\approved\<task>.<approval>.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovedSet {
    /// Task it belongs to.
    pub task_id: String,
    /// Approval id the task references.
    pub approval_id: String,
    /// The items.
    pub items: Vec<ApprovedItem>,
}

impl ApprovedSet {
    /// Total bytes of the items.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.items
            .iter()
            .fold(0u64, |sum, i| sum.saturating_add(i.bytes))
    }

    /// The [`Approval`] a task stores for this set.
    #[must_use]
    pub fn approval(&self) -> Approval {
        Approval {
            id: self.approval_id.clone(),
            items: u32::try_from(self.items.len()).unwrap_or(u32::MAX),
            bytes: self.total_bytes(),
        }
    }
}

fn is_valid_approval_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_APPROVAL_ID_LEN
        && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn default_target() -> String {
    r"C:\".to_owned()
}

impl ScheduledTask {
    /// A task in the default mode.
    #[must_use]
    pub fn new(id: &str, rules: &[&str]) -> Self {
        Self {
            id: id.to_owned(),
            mode: TaskMode::default(),
            target: default_target(),
            rules: rules.iter().map(|r| (*r).to_owned()).collect(),
            brake: Brake::default(),
            preview_bytes: BTreeMap::new(),
            approval: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TasksFile {
    tasks: Vec<ScheduledTask>,
}

/// Why a store file or definition was refused.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The file is larger than [`MAX_JSON_BYTES`].
    #[error("file too large ({0} bytes)")]
    TooLarge(u64),
    /// The JSON is malformed or has unknown fields.
    #[error("malformed JSON: {0}")]
    Malformed(String),
    /// A definition breaks a limit or a rule.
    #[error("invalid task `{task}`: {reason}")]
    Invalid {
        /// Task id (as written).
        task: String,
        /// Why.
        reason: String,
    },
    /// No task has that id.
    #[error("task `{0}` does not exist")]
    NotFound(String),
    /// I/O error.
    #[error("i/o: {0}")]
    Io(#[from] io::Error),
}

/// A task id is 1 to 64 characters of `[A-Za-z0-9_-]`; it becomes part of file names.
#[must_use]
pub fn is_valid_task_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Checks one definition against the limits and the embedded seed (REQ-062, REQ-068).
///
/// # Errors
/// [`StoreError::Invalid`] with the reason.
pub fn validate_task(task: &ScheduledTask) -> Result<(), StoreError> {
    let bad = |reason: String| StoreError::Invalid {
        task: task.id.chars().take(MAX_ID_LEN).collect(),
        reason,
    };
    if !is_valid_task_id(&task.id) {
        return Err(bad(
            "the id must be 1-64 characters of A-Z a-z 0-9 _ -".into()
        ));
    }
    if task.target.trim().is_empty()
        || task.target.len() > MAX_TARGET_LEN
        || task.target.contains('\0')
    {
        return Err(bad("the scan target is empty, too long or invalid".into()));
    }
    if task.rules.len() > MAX_RULES_PER_TASK {
        return Err(bad(format!("more than {MAX_RULES_PER_TASK} rules")));
    }
    if !(1..=1000).contains(&task.brake.factor) {
        return Err(bad("the brake factor must be between 1 and 1000".into()));
    }
    if !(1..=50).contains(&task.brake.runs) {
        return Err(bad("the brake runs must be between 1 and 50".into()));
    }
    if let Some(approval) = &task.approval {
        if !is_valid_approval_id(&approval.id) {
            return Err(bad("the approval id is not valid".into()));
        }
        if approval.items as usize > MAX_APPROVED_ITEMS {
            return Err(bad(format!(
                "more than {MAX_APPROVED_ITEMS} approved items"
            )));
        }
    }
    let seed = load_embedded().map_err(|e| bad(format!("the embedded rules failed: {e}")))?;
    for id in &task.rules {
        match seed.active().find(|r| &r.id == id) {
            None => return Err(bad(format!("rule `{id}` is not an active rule"))),
            Some(rule) if rule.risk != Risk::Safe => {
                return Err(bad(format!(
                    "rule `{id}` is not `seguro`: a scheduled task never runs it"
                )));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Rules a task could hold when they were `seguro` and that are not any more. A saved task keeps
/// working without them; refusing it would refuse the whole file, and with it every other task.
const RETIRED_RULES: [&str; 1] = ["node-modules-projects"];

fn is_retired(rule: &str) -> bool {
    RETIRED_RULES.contains(&rule)
}

/// Checks an approved set against its task: ids, limits and rules (REQ-062: untrusted input).
fn check_approved(task: &ScheduledTask, set: &ApprovedSet) -> Result<(), StoreError> {
    let bad = |reason: String| StoreError::Invalid {
        task: task.id.chars().take(MAX_ID_LEN).collect(),
        reason,
    };
    if set.task_id != task.id || !is_valid_task_id(&set.task_id) {
        return Err(bad("the approved set belongs to another task".into()));
    }
    if !is_valid_approval_id(&set.approval_id) {
        return Err(bad("the approval id is not valid".into()));
    }
    if set.items.len() > MAX_APPROVED_ITEMS {
        return Err(bad(format!(
            "more than {MAX_APPROVED_ITEMS} approved items"
        )));
    }
    for item in &set.items {
        if !task.rules.contains(&item.rule_id) && !is_retired(&item.rule_id) {
            return Err(bad(format!(
                "the approved set holds rule `{}`, which the task does not list",
                item.rule_id.chars().take(MAX_ID_LEN).collect::<String>()
            )));
        }
        if item.path.trim().is_empty()
            || item.path.chars().count() > MAX_APPROVED_PATH_CHARS
            || item.path.contains('\0')
        {
            return Err(bad("an approved path is empty, too long or invalid".into()));
        }
    }
    Ok(())
}

/// Reads a JSON file with a size limit before parsing.
///
/// # Errors
/// [`StoreError::TooLarge`] or [`StoreError::Io`].
pub fn read_limited(path: &Path) -> Result<Option<String>, StoreError> {
    read_limited_to(path, MAX_JSON_BYTES)
}

fn read_limited_to(path: &Path, max: u64) -> Result<Option<String>, StoreError> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut text = String::new();
    let read = file.take(max + 1).read_to_string(&mut text)?;
    if read as u64 > max {
        return Err(StoreError::TooLarge(read as u64));
    }
    Ok(Some(text))
}

/// Writes a file through a temporary sibling and a rename, so a reader never sees half of it.
///
/// # Errors
/// I/O error.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Scan only: nothing was touched.
    Scanned,
    /// The chosen rules were cleaned (to the Recycle Bin).
    Cleaned,
    /// Not run (for example another cleanup was running).
    Skipped,
    /// The task definition was refused.
    Invalid,
    /// An internal error stopped the run.
    Failed,
    /// The run began and has not written how it ended: it is still running, or Windows stopped
    /// it (on battery, or past the time limit of the task). The final result replaces it.
    Started,
}

/// A rule the brake stopped (REQ-068).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrakedRule {
    /// Rule id.
    pub rule_id: String,
    /// Bytes the run was going to move.
    pub planned_bytes: u64,
    /// Reference it was compared with (median or preview).
    pub reference_bytes: u64,
}

/// Bytes found per rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleBytes {
    /// Rule id.
    pub rule_id: String,
    /// Bytes on disk.
    pub bytes: u64,
}

/// What a run left (REQ-069); the app shows the latest one when it opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskResult {
    /// Task id.
    pub task_id: String,
    /// UTC start, `YYYY-MM-DDTHH:MM:SSZ`.
    pub started_utc: String,
    /// Mode of the task at run time.
    pub mode: TaskMode,
    /// How it ended.
    pub outcome: Outcome,
    /// Why it was skipped, refused or failed.
    pub reason: Option<String>,
    /// Bytes the chosen rules could free (scan) or were going to move.
    pub found_bytes: u64,
    /// Bytes moved to the Recycle Bin (not free until the bin is emptied).
    pub moved_to_recycle_bin_bytes: u64,
    /// Items processed.
    pub items_total: u64,
    /// Items moved or run.
    pub items_done: u64,
    /// Items skipped, rejected or failed, plus the ones the policy left out.
    pub items_skipped: u64,
    /// Per rule.
    pub rules: Vec<RuleBytes>,
    /// Rules the brake stopped.
    pub braked: Vec<BrakedRule>,
    /// Warnings shown with the summary.
    pub warnings: Vec<String>,
    /// Folder of the operations log with the line of each item (REQ-034).
    pub log_ref: Option<String>,
    /// The cleanup mutex was abandoned by a dead process and taken (REQ-078).
    pub lock_was_abandoned: bool,
}

impl TaskResult {
    /// An empty result for `task_id` that started at `started_utc`.
    #[must_use]
    pub fn new(task_id: &str, started_utc: &str, mode: TaskMode, outcome: Outcome) -> Self {
        Self {
            task_id: task_id.to_owned(),
            started_utc: started_utc.to_owned(),
            mode,
            outcome,
            reason: None,
            found_bytes: 0,
            moved_to_recycle_bin_bytes: 0,
            items_total: 0,
            items_done: 0,
            items_skipped: 0,
            rules: Vec::new(),
            braked: Vec::new(),
            warnings: Vec::new(),
            log_ref: None,
            lock_was_abandoned: false,
        }
    }
}

/// The `scheduled\` folder of the data root.
#[derive(Debug, Clone)]
pub struct ScheduledStore {
    dir: PathBuf,
}

impl ScheduledStore {
    /// `<data_root>\scheduled`.
    #[must_use]
    pub fn new(env: &CleanEnv) -> Self {
        Self {
            dir: env.data_root().join("scheduled"),
        }
    }

    /// Folder of the store.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `tasks.json`.
    #[must_use]
    pub fn tasks_path(&self) -> PathBuf {
        self.dir.join("tasks.json")
    }

    /// `history.json` (read and written only with the cleanup mutex, REQ-078).
    #[must_use]
    pub fn history_path(&self) -> PathBuf {
        self.dir.join("history.json")
    }

    /// `seen.json`: for each task, the `started_utc` of the last result the user saw. Written by
    /// the app only; the CLI never touches it.
    #[must_use]
    pub fn seen_path(&self) -> PathBuf {
        self.dir.join("seen.json")
    }

    /// Folder of the results.
    #[must_use]
    pub fn results_dir(&self) -> PathBuf {
        self.dir.join("results")
    }

    /// Folder of the approved sets.
    #[must_use]
    pub fn approved_dir(&self) -> PathBuf {
        self.dir.join("approved")
    }

    /// File of the approved set `approval_id` of `task_id`. Both ids are checked by the callers
    /// (they become part of a file name).
    fn approved_path(&self, task_id: &str, approval_id: &str) -> PathBuf {
        self.approved_dir()
            .join(format!("{task_id}.{approval_id}.json"))
    }

    /// Writes an approved set (before the task that references it is saved).
    ///
    /// # Errors
    /// An invalid set (ids, limits, a rule the task does not list) or an I/O error.
    pub fn save_approved(&self, task: &ScheduledTask, set: &ApprovedSet) -> Result<(), StoreError> {
        check_approved(task, set)?;
        let json = serde_json::to_vec(set).map_err(|e| StoreError::Malformed(e.to_string()))?;
        if json.len() as u64 > MAX_APPROVED_BYTES {
            return Err(StoreError::Invalid {
                task: task.id.clone(),
                reason: "the approved set is too large".into(),
            });
        }
        write_atomic(&self.approved_path(&set.task_id, &set.approval_id), &json)?;
        Ok(())
    }

    /// The approved set a «clean» task references, checked against the task: same task and
    /// approval id, the same number of items and bytes, only rules the task lists. `Ok(None)`
    /// when the task has no approval (a task saved before approvals existed).
    ///
    /// # Errors
    /// The file is missing, too large, malformed or does not agree with the task.
    pub fn load_approved(&self, task: &ScheduledTask) -> Result<Option<ApprovedSet>, StoreError> {
        let Some(approval) = &task.approval else {
            return Ok(None);
        };
        let bad = |reason: &str| StoreError::Invalid {
            task: task.id.clone(),
            reason: reason.to_owned(),
        };
        if !is_valid_task_id(&task.id) || !is_valid_approval_id(&approval.id) {
            return Err(bad("the approval id is not valid"));
        }
        let path = self.approved_path(&task.id, &approval.id);
        let Some(text) = read_limited_to(&path, MAX_APPROVED_BYTES)? else {
            return Err(bad("the approved set of the task is missing"));
        };
        let mut set: ApprovedSet =
            serde_json::from_str(&text).map_err(|e| StoreError::Malformed(e.to_string()))?;
        check_approved(task, &set)?;
        if set.approval() != *approval {
            return Err(bad("the approved set does not match the task"));
        }
        set.items.retain(|i| !is_retired(&i.rule_id));
        Ok(Some(set))
    }

    /// Removes the approved sets that no task in `tasks` references (best effort).
    pub fn prune_approved(&self, tasks: &[ScheduledTask]) {
        let keep: std::collections::BTreeSet<String> = tasks
            .iter()
            .filter_map(|t| {
                let a = t.approval.as_ref()?;
                Some(format!("{}.{}.json", t.id, a.id))
            })
            .collect();
        let Ok(read) = fs::read_dir(self.approved_dir()) else {
            return;
        };
        for entry in read.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") && !keep.contains(&name) {
                // An antivirus can hold a new file for a moment. One that stays is never used, and
                // the next call tries again.
                for _ in 0..5 {
                    match fs::remove_file(entry.path()) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => {
                            std::thread::sleep(std::time::Duration::from_millis(40));
                        }
                        _ => break,
                    }
                }
            }
        }
    }

    /// All the definitions; each one is validated. A missing file is an empty list.
    ///
    /// # Errors
    /// The file is too large, malformed, or a task is invalid.
    pub fn load_tasks(&self) -> Result<Vec<ScheduledTask>, StoreError> {
        let Some(text) = read_limited(&self.tasks_path())? else {
            return Ok(Vec::new());
        };
        let mut file: TasksFile =
            serde_json::from_str(&text).map_err(|e| StoreError::Malformed(e.to_string()))?;
        for task in &mut file.tasks {
            task.rules.retain(|r| !is_retired(r));
            task.preview_bytes.retain(|r, _| !is_retired(r));
        }
        if file.tasks.len() > MAX_TASKS {
            return Err(StoreError::Invalid {
                task: String::new(),
                reason: format!("more than {MAX_TASKS} tasks"),
            });
        }
        let mut seen = std::collections::BTreeSet::new();
        for task in &file.tasks {
            validate_task(task)?;
            if !seen.insert(task.id.clone()) {
                return Err(StoreError::Invalid {
                    task: task.id.clone(),
                    reason: "duplicate id".into(),
                });
            }
        }
        Ok(file.tasks)
    }

    /// One validated definition. Other tasks of the file must be valid too: a file that does not
    /// comply is rejected as a whole (REQ-062).
    ///
    /// # Errors
    /// [`StoreError::NotFound`] or the errors of [`ScheduledStore::load_tasks`].
    pub fn load_task(&self, id: &str) -> Result<ScheduledTask, StoreError> {
        self.load_tasks()?
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| StoreError::NotFound(id.chars().take(MAX_ID_LEN).collect()))
    }

    /// Replaces `tasks.json` with `tasks` after validating them.
    ///
    /// # Errors
    /// An invalid task or an I/O error.
    pub fn save_tasks(&self, tasks: &[ScheduledTask]) -> Result<(), StoreError> {
        if tasks.len() > MAX_TASKS {
            return Err(StoreError::Invalid {
                task: String::new(),
                reason: format!("more than {MAX_TASKS} tasks"),
            });
        }
        for task in tasks {
            validate_task(task)?;
        }
        let json = serde_json::to_vec_pretty(&TasksFile {
            tasks: tasks.to_vec(),
        })
        .map_err(|e| StoreError::Malformed(e.to_string()))?;
        write_atomic(&self.tasks_path(), &json)?;
        Ok(())
    }

    /// `started_utc` of the last result of `task_id` that was marked as seen. A missing or
    /// unreadable file means nothing was seen.
    ///
    /// # Errors
    /// [`StoreError::Io`] when the file cannot be read.
    pub fn seen_started(&self, task_id: &str) -> Result<Option<String>, StoreError> {
        Ok(self.load_seen()?.remove(task_id))
    }

    fn load_seen(&self) -> Result<std::collections::BTreeMap<String, String>, StoreError> {
        let Some(text) = read_limited(&self.seen_path())? else {
            return Ok(std::collections::BTreeMap::new());
        };
        Ok(serde_json::from_str(&text).unwrap_or_default())
    }

    /// Marks the result of `task_id` that started at `started_utc` as seen. Entries of tasks that
    /// no longer exist are dropped, so the file stays small.
    ///
    /// # Errors
    /// An invalid task id or an I/O error.
    pub fn mark_seen(&self, task_id: &str, started_utc: &str) -> Result<(), StoreError> {
        if !is_valid_task_id(task_id) {
            return Err(StoreError::Invalid {
                task: task_id.to_owned(),
                reason: "invalid task id".to_owned(),
            });
        }
        let known: std::collections::BTreeSet<String> =
            self.load_tasks()?.into_iter().map(|t| t.id).collect();
        let mut seen = self.load_seen()?;
        seen.retain(|id, _| known.contains(id));
        seen.insert(task_id.to_owned(), started_utc.to_owned());
        let json =
            serde_json::to_vec_pretty(&seen).map_err(|e| StoreError::Malformed(e.to_string()))?;
        write_atomic(&self.seen_path(), &json)?;
        Ok(())
    }

    /// Writes the result of a run and rotates the older ones of the same task (at most
    /// [`MAX_RESULTS_PER_TASK`] stay). Returns the file written.
    ///
    /// # Errors
    /// I/O error or an invalid task id.
    pub fn write_result(&self, result: &TaskResult) -> Result<PathBuf, StoreError> {
        if !is_valid_task_id(&result.task_id) {
            return Err(StoreError::Invalid {
                task: result.task_id.chars().take(MAX_ID_LEN).collect(),
                reason: "invalid id for a result file".into(),
            });
        }
        let dir = self.results_dir();
        fs::create_dir_all(&dir)?;
        let stamp: String = result
            .started_utc
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        // The next number is above every existing one of the same second: reusing a freed `X.json`
        // after the rotation removed it would make the newest result sort as the oldest.
        let stem = format!("{}.{stamp}", result.task_id);
        let taken: Vec<u64> = self
            .result_files(&result.task_id)?
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
            .filter_map(|n| n.strip_prefix(&stem)?.strip_suffix(".json"))
            .filter(|rest| rest.is_empty() || rest.starts_with('.'))
            .map(|rest| rest.strip_prefix('.').map_or(0, |d| d.parse().unwrap_or(0)))
            .collect();
        let mut path = dir.join(format!("{stem}.json"));
        if let Some(max) = taken.iter().max() {
            path = dir.join(format!("{stem}.{}.json", max + 1));
        }
        let mut n = taken.iter().max().map_or(1, |m| m + 2);
        while path.exists() {
            path = dir.join(format!("{stem}.{n}.json"));
            n += 1;
        }
        let json =
            serde_json::to_vec_pretty(result).map_err(|e| StoreError::Malformed(e.to_string()))?;
        write_atomic(&path, &json)?;
        self.rotate_results(&result.task_id)?;
        Ok(path)
    }

    /// Replaces the file [`ScheduledStore::write_result`] returned for this run: the `started`
    /// result becomes the final one (REQ-022).
    ///
    /// # Errors
    /// I/O or serialization error.
    pub fn rewrite_result(&self, path: &Path, result: &TaskResult) -> Result<(), StoreError> {
        let json =
            serde_json::to_vec_pretty(result).map_err(|e| StoreError::Malformed(e.to_string()))?;
        write_atomic(path, &json)?;
        Ok(())
    }

    fn result_files(&self, task_id: &str) -> io::Result<Vec<PathBuf>> {
        let prefix = format!("{task_id}.");
        let mut files: Vec<PathBuf> = match fs::read_dir(self.results_dir()) {
            Ok(rd) => rd
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "json")
                        && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            // `<id>.<digits>...`: ids hold no dot, so a longer id never
                            // matches the shorter one.
                            n.strip_prefix(&prefix).is_some_and(|rest| {
                                rest.bytes().next().is_some_and(|b| b.is_ascii_digit())
                            })
                        })
                })
                .collect(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        // `<id>.<stamp>.json` is older than `<id>.<stamp>.<n>.json` (a collision in the same
        // second), but as text `X.json` sorts AFTER `X.1.json`: order by (stamp, n). The stamp is
        // fixed-width digits, so comparing it as text is the time order.
        files.sort_by_cached_key(|p| {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned();
            let rest = name
                .strip_prefix(&prefix)
                .and_then(|r| r.strip_suffix(".json"))
                .unwrap_or_default();
            let (stamp, n) = rest.split_once('.').unwrap_or((rest, "0"));
            (stamp.to_owned(), n.parse::<u64>().unwrap_or(0))
        });
        Ok(files)
    }

    fn rotate_results(&self, task_id: &str) -> io::Result<()> {
        let files = self.result_files(task_id)?;
        let extra = files.len().saturating_sub(MAX_RESULTS_PER_TASK);
        for old in files.into_iter().take(extra) {
            fs::remove_file(old)?;
        }
        Ok(())
    }

    /// The most recent result of a task, if any (the app shows it when it opens).
    ///
    /// # Errors
    /// I/O error, size limit or malformed JSON.
    pub fn latest_result(&self, task_id: &str) -> Result<Option<TaskResult>, StoreError> {
        let Some(path) = self.result_files(task_id)?.pop() else {
            return Ok(None);
        };
        let Some(text) = read_limited(&path)? else {
            return Ok(None);
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| StoreError::Malformed(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    fn store() -> (tempfile::TempDir, ScheduledStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduledStore::new(&CleanEnv::new(dir.path()));
        (dir, store)
    }

    /// REQ-068: a task without `mode` scans only.
    #[test]
    fn a_task_without_mode_is_scan_only_with_the_default_brake() {
        let (_d, s) = store();
        fs::create_dir_all(s.dir()).unwrap();
        fs::write(
            s.tasks_path(),
            r#"{"tasks":[{"id":"nightly","rules":["crashdumps"]}]}"#,
        )
        .unwrap();
        let t = s.load_task("nightly").unwrap();
        assert_eq!(t.mode, TaskMode::ScanOnly);
        assert_eq!(t.brake, Brake::default());
        assert_eq!(t.brake.factor, 3);
        assert_eq!(t.brake.min_bytes, 1024 * 1024 * 1024);
    }

    /// REQ-068 / REQ-062: a `revisar` rule in the definition is refused.
    #[test]
    fn a_review_rule_is_refused_on_load() {
        let (_d, s) = store();
        fs::create_dir_all(s.dir()).unwrap();
        fs::write(
            s.tasks_path(),
            r#"{"tasks":[{"id":"t","mode":"clean","rules":["pnpm-store-prune"]}]}"#,
        )
        .unwrap();
        let err = s.load_tasks().unwrap_err();
        assert!(err.to_string().contains("not `seguro`"), "{err}");
    }

    /// 0.3.1: project folders stopped being `seguro`; a task saved by 0.3.0 with them loads
    /// without that rule, and the other tasks of the file keep working.
    #[test]
    fn a_task_saved_with_a_rule_that_is_no_longer_safe_loses_only_that_rule() {
        let (_d, s) = store();
        fs::create_dir_all(s.approved_dir()).unwrap();
        let item = |rule: &str, bytes| ApprovedItem {
            rule_id: rule.into(),
            path: format!(r"C:\x\{rule}"),
            bytes,
        };
        let set = ApprovedSet {
            task_id: "old".into(),
            approval_id: "ab12".into(),
            items: vec![item("node-modules-projects", 50), item("crashdumps", 7)],
        };
        fs::write(
            s.approved_dir().join("old.ab12.json"),
            serde_json::to_vec(&set).unwrap(),
        )
        .unwrap();
        fs::write(
            s.tasks_path(),
            r#"{"tasks":[
                {"id":"old","mode":"clean","rules":["node-modules-projects","crashdumps"],
                 "preview_bytes":{"node-modules-projects":50,"crashdumps":7},
                 "approval":{"id":"ab12","items":2,"bytes":57}},
                {"id":"only","rules":["node-modules-projects"]},
                {"id":"other","rules":["crashdumps"]}]}"#,
        )
        .unwrap();
        let tasks = s.load_tasks().unwrap();
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0].rules, ["crashdumps"]);
        assert_eq!(tasks[0].preview_bytes.len(), 1);
        assert!(tasks[1].rules.is_empty());
        // Saved again with the rest of the list, it still matches its approved set.
        s.save_tasks(&tasks).unwrap();
        let task = s.load_task("old").unwrap();
        let approved = s.load_approved(&task).unwrap().unwrap();
        assert_eq!(approved.items, [item("crashdumps", 7)]);
        // A new task cannot hold it.
        let new = ScheduledTask::new("n", &["node-modules-projects"]);
        assert!(validate_task(&new).is_err());
    }

    /// REQ-062: unknown rule, bad id, unknown field, oversized and malformed files.
    #[test]
    fn untrusted_definitions_are_refused_with_a_reason() {
        let (_d, s) = store();
        fs::create_dir_all(s.dir()).unwrap();
        for (json, needle) in [
            (
                r#"{"tasks":[{"id":"t","rules":["no-such-rule"]}]}"#,
                "not an active",
            ),
            (r#"{"tasks":[{"id":"..\\x","rules":[]}]}"#, "id must be"),
            (
                r#"{"tasks":[{"id":"t","rules":[],"extra":1}]}"#,
                "malformed",
            ),
            ("{not json", "malformed"),
            (
                r#"{"tasks":[{"id":"t","rules":[],"brake":{"factor":0}}]}"#,
                "factor",
            ),
        ] {
            fs::write(s.tasks_path(), json).unwrap();
            let err = s.load_tasks().unwrap_err().to_string();
            assert!(err.contains(needle), "{json}: {err}");
        }
        fs::write(s.tasks_path(), vec![b' '; (MAX_JSON_BYTES + 10) as usize]).unwrap();
        assert!(matches!(s.load_tasks(), Err(StoreError::TooLarge(_))));
    }

    #[test]
    fn save_then_load_round_trips_and_missing_file_is_empty() {
        let (_d, s) = store();
        assert!(s.load_tasks().unwrap().is_empty());
        assert!(matches!(s.load_task("x"), Err(StoreError::NotFound(_))));
        let mut t = ScheduledTask::new("daily", &["crashdumps", "d3d-shader-cache"]);
        t.mode = TaskMode::Clean;
        t.preview_bytes.insert("crashdumps".into(), 10);
        s.save_tasks(std::slice::from_ref(&t)).unwrap();
        assert_eq!(s.load_task("daily").unwrap(), t);
    }

    /// REQ-069 / REQ-060: results are rotated per task and the latest one is readable.
    #[test]
    fn results_rotate_to_five_per_task_and_the_latest_is_read_back() {
        let (_d, s) = store();
        for i in 0..8 {
            let mut r = TaskResult::new(
                "daily",
                &format!("2026-12-02T10:00:0{i}Z"),
                TaskMode::ScanOnly,
                Outcome::Scanned,
            );
            r.found_bytes = i;
            s.write_result(&r).unwrap();
        }
        let other = TaskResult::new(
            "daily-2",
            "2026-12-02T10:00:00Z",
            TaskMode::Clean,
            Outcome::Skipped,
        );
        s.write_result(&other).unwrap();
        let n = fs::read_dir(s.results_dir()).unwrap().count();
        assert_eq!(n, MAX_RESULTS_PER_TASK + 1);
        assert_eq!(s.latest_result("daily").unwrap().unwrap().found_bytes, 7);
        assert_eq!(
            s.latest_result("daily-2").unwrap().unwrap().outcome,
            Outcome::Skipped
        );
        assert!(s.latest_result("none").unwrap().is_none());
    }

    /// Results of the same task in the same second: the last written is the latest, and the
    /// rotation drops the older ones first (`X.json` is older than `X.1.json`).
    #[test]
    fn the_latest_result_of_the_same_second_is_the_last_written() {
        let (_d, s) = store();
        for i in 0..12 {
            let mut r = TaskResult::new(
                "daily",
                "2026-12-02T10:00:00Z",
                TaskMode::ScanOnly,
                Outcome::Scanned,
            );
            r.found_bytes = i;
            s.write_result(&r).unwrap();
            assert_eq!(s.latest_result("daily").unwrap().unwrap().found_bytes, i);
        }
        assert_eq!(
            fs::read_dir(s.results_dir()).unwrap().count(),
            MAX_RESULTS_PER_TASK
        );
    }

    fn approved_set(task: &ScheduledTask, id: &str, bytes: &[u64]) -> ApprovedSet {
        ApprovedSet {
            task_id: task.id.clone(),
            approval_id: id.to_owned(),
            items: bytes
                .iter()
                .enumerate()
                .map(|(n, b)| ApprovedItem {
                    rule_id: "crashdumps".into(),
                    path: format!(r"C:\x\{n}"),
                    bytes: *b,
                })
                .collect(),
        }
    }

    /// The approved set of a «clean» task round-trips through its own file and must agree with
    /// the task; a task without approval has none; unreferenced files are pruned.
    #[test]
    fn approved_sets_round_trip_must_match_the_task_and_are_pruned() {
        let (_d, s) = store();
        let mut t = ScheduledTask::new("daily", &["crashdumps"]);
        t.mode = TaskMode::Clean;
        assert!(s.load_approved(&t).unwrap().is_none());

        let set = approved_set(&t, "abc1", &[10, 20]);
        s.save_approved(&t, &set).unwrap();
        t.approval = Some(set.approval());
        assert_eq!(t.approval.as_ref().unwrap().bytes, 30);
        s.save_tasks(std::slice::from_ref(&t)).unwrap();
        assert_eq!(s.load_task("daily").unwrap(), t);
        assert_eq!(s.load_approved(&t).unwrap().unwrap(), set);

        // Figures that do not agree, a missing file, a foreign rule, a bad id.
        let mut wrong = t.clone();
        wrong.approval.as_mut().unwrap().items = 3;
        assert!(s.load_approved(&wrong).is_err());
        let mut missing = t.clone();
        missing.approval.as_mut().unwrap().id = "def2".into();
        assert!(s.load_approved(&missing).is_err());
        let mut foreign = approved_set(&t, "abc3", &[1]);
        foreign.items[0].rule_id = "d3d-shader-cache".into();
        assert!(s.save_approved(&t, &foreign).is_err());
        let mut bad_id = t.clone();
        bad_id.approval.as_mut().unwrap().id = "..\\x".into();
        assert!(validate_task(&bad_id).is_err());
        assert!(s.load_approved(&bad_id).is_err());

        // Another save of the task leaves the old file until it is pruned.
        let newer = approved_set(&t, "abc4", &[5]);
        s.save_approved(&t, &newer).unwrap();
        assert_eq!(fs::read_dir(s.approved_dir()).unwrap().count(), 2);
        t.approval = Some(newer.approval());
        s.prune_approved(std::slice::from_ref(&t));
        assert_eq!(fs::read_dir(s.approved_dir()).unwrap().count(), 1);
        assert_eq!(s.load_approved(&t).unwrap().unwrap(), newer);
        s.prune_approved(&[]);
        assert_eq!(fs::read_dir(s.approved_dir()).unwrap().count(), 0);
    }
}
