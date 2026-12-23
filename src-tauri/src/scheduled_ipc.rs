//! Scheduled-task commands (T22; REQ-066 to REQ-072): list, create, update and delete the user's
//! tasks and read the latest result of a run.
//!
//! A task has two halves that this module keeps in step: its definition (`tasks.json`, read by
//! `spacewise-cli clean --task <id>`, REQ-062) and its entry in the user's Task Scheduler folder
//! `\Spacewise\<SID>\` (`crates/scheduler`, REQ-067). The UI sends a drive letter, never a path,
//! and never the path of the CLI (REQ-057): the action always points at
//! `InstallLocation\spacewise-cli.exe` of the `HKCU` uninstall key, and only when this executable
//! runs from that folder ([`installed_cli_with`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use spacewise_cleaner::env::CleanEnv;
use spacewise_cleaner::plan::PlanId;
use spacewise_cleaner::scheduled_store::{
    ApprovedItem, ApprovedSet, Brake, MAX_APPROVED_ITEMS, MAX_ID_LEN, MAX_RULES_PER_TASK,
    MAX_TASKS, Outcome, ScheduledStore, ScheduledTask, StoreError, TaskMode, TaskResult,
    is_valid_task_id, validate_task,
};
use spacewise_scheduler::{
    CLI_FILE_NAME, PathCorrection, Schedule, SchedulerError, TaskDefinition, TaskEntry,
    TaskScheduler, Weekday, cli_is_missing, correct_cli_paths, paths_equal, validate_cli_path,
    validate_portable_cli_path,
};

use crate::ipc::error::{IpcError, IpcResult};
use crate::ipc::guard;
use crate::ipc::validate;
use crate::native_confirm;
use crate::state::AppState;

/// Most preview entries a task keeps (one per rule).
const MAX_ENTRIES_PREVIEW: usize = MAX_RULES_PER_TASK;

/// Serialises the read-modify-write cycles of `tasks.json`.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

// ---- DTOs ---------------------------------------------------------------------------------------

/// Day of the week of a weekly schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeekdayDto {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl From<WeekdayDto> for Weekday {
    fn from(day: WeekdayDto) -> Self {
        match day {
            WeekdayDto::Monday => Self::Monday,
            WeekdayDto::Tuesday => Self::Tuesday,
            WeekdayDto::Wednesday => Self::Wednesday,
            WeekdayDto::Thursday => Self::Thursday,
            WeekdayDto::Friday => Self::Friday,
            WeekdayDto::Saturday => Self::Saturday,
            WeekdayDto::Sunday => Self::Sunday,
        }
    }
}

impl From<Weekday> for WeekdayDto {
    fn from(day: Weekday) -> Self {
        match day {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

/// When a task runs (frequency and time of day, local time).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScheduleDto {
    Daily {
        hour: u32,
        minute: u32,
    },
    Weekly {
        days: Vec<WeekdayDto>,
        hour: u32,
        minute: u32,
    },
}

/// What the UI sends to create or replace a task (REQ-071). Everything is validated in Rust.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledInput {
    /// Drive letter to scan; the target becomes `X:\`.
    pub drive: String,
    /// Absent means «solo escanear y avisar» (REQ-068).
    #[serde(default)]
    pub mode: TaskMode,
    /// Ids of the `seguro` rules the task may run.
    #[serde(default)]
    pub rules: Vec<String>,
    /// Absent means the default brake: 3x and 1 GiB, last 5 runs, on.
    #[serde(default)]
    pub brake: Brake,
    /// Bytes the preview showed per rule: the reference of the first run.
    #[serde(default)]
    pub preview_bytes: BTreeMap<String, u64>,
    /// Id of the preview (`build_preview` of the live scan) the user saw for the chosen rules.
    /// Required in «clean» mode: its items, resolved by the backend, become the approved set of
    /// the task (the scheduled run never acts outside it). Never paths from the WebView.
    #[serde(default)]
    pub plan_id: Option<String>,
    pub schedule: ScheduleDto,
}

/// What a «clean» task was approved for: number of items and their bytes in the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ApprovalDto {
    pub items: u32,
    pub bytes: u64,
}

/// A task as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduledDto {
    pub id: String,
    pub mode: TaskMode,
    pub target: String,
    pub rules: Vec<String>,
    pub brake: Brake,
    pub preview_bytes: BTreeMap<String, u64>,
    /// What the task may clean; `None` for «solo escanear» and for a «clean» task of an earlier
    /// version, which cleans nothing until it is saved again.
    pub approval: Option<ApprovalDto>,
    /// `None` when the Windows task is missing or unreadable (the definition is still there).
    pub schedule: Option<ScheduleDto>,
    /// Next run from the Task Scheduler (`NextRunTime`), local time `YYYY-MM-DDTHH:MM:SS`.
    /// `None` when the Windows task is missing, has no next run or could not be read.
    pub next_run: Option<String>,
}

/// The latest result of a task and whether the user already saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduledResultDto {
    #[serde(flatten)]
    pub result: TaskResult,
    /// This result was marked with `mark_scheduled_result_seen`.
    pub seen: bool,
}

fn schedule_to_dto(schedule: &Schedule) -> ScheduleDto {
    match schedule {
        Schedule::Daily { hour, minute } => ScheduleDto::Daily {
            hour: u32::from(*hour),
            minute: u32::from(*minute),
        },
        Schedule::Weekly { days, hour, minute } => ScheduleDto::Weekly {
            days: days.iter().copied().map(WeekdayDto::from).collect(),
            hour: u32::from(*hour),
            minute: u32::from(*minute),
        },
    }
}

fn to_u8(name: &str, value: u32, max: u32) -> IpcResult<u8> {
    let value = validate::in_range(name, value, 0, max)?;
    u8::try_from(value).map_err(|_| IpcError::invalid(format!("«{name}» fuera de rango")))
}

fn schedule_from_dto(dto: &ScheduleDto) -> IpcResult<Schedule> {
    match dto {
        ScheduleDto::Daily { hour, minute } => Ok(Schedule::Daily {
            hour: to_u8("hora", *hour, 23)?,
            minute: to_u8("minuto", *minute, 59)?,
        }),
        ScheduleDto::Weekly { days, hour, minute } => {
            if days.is_empty() || days.len() > 7 {
                return Err(IpcError::invalid("«días» debe tener de 1 a 7 elementos"));
            }
            let mut days: Vec<Weekday> = days.iter().copied().map(Weekday::from).collect();
            days.sort();
            days.dedup();
            Ok(Schedule::Weekly {
                days,
                hour: to_u8("hora", *hour, 23)?,
                minute: to_u8("minuto", *minute, 59)?,
            })
        }
    }
}

// ---- errors -------------------------------------------------------------------------------------

fn store_error(error: StoreError) -> IpcError {
    match error {
        StoreError::Invalid { reason, .. } => {
            IpcError::invalid(format!("la tarea no es válida: {reason}"))
        }
        StoreError::NotFound(_) => IpcError::not_found("la tarea no existe"),
        StoreError::TooLarge(_) | StoreError::Malformed(_) => {
            tracing::warn!(%error, "tasks.json no se puede usar");
            IpcError::failed("el fichero de tareas programadas no se puede leer")
        }
        StoreError::Io(_) => {
            tracing::warn!(%error, "error de disco con las tareas programadas");
            IpcError::failed("no se pudo leer o escribir el fichero de tareas programadas")
        }
    }
}

fn scheduler_error(error: SchedulerError) -> IpcError {
    match error {
        SchedulerError::Invalid { .. } => IpcError::invalid(error.to_string()),
        other => {
            tracing::warn!(error = %other, "el Programador de tareas falló");
            IpcError::failed("el Programador de tareas de Windows no pudo completar la operación")
        }
    }
}

// ---- helpers ------------------------------------------------------------------------------------

/// Uninstall key the Tauri NSIS installer writes under `HKCU` for a per-user install: its name
/// is the `productName` of `tauri.conf.json` (`Spacewise`).
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Spacewise";
/// Value of [`UNINSTALL_KEY`] with the install folder (written quoted by the installer).
pub const INSTALL_LOCATION_VALUE: &str = "InstallLocation";

/// What [`installed_cli_with`] needs from the system, injectable for tests.
pub trait InstallProbe {
    /// `InstallLocation` of [`UNINSTALL_KEY`] in `HKCU`, as stored (read-only). `None` when the
    /// key or the value is missing or cannot be read.
    fn install_location(&self) -> Option<String>;
    /// Folder of the running executable.
    fn exe_dir(&self) -> Option<PathBuf>;
    /// Final path of an existing folder (`GetFinalPathNameByHandleW`), `None` when it cannot be
    /// opened.
    fn final_path(&self, dir: &Path) -> Option<PathBuf>;
    /// Whether `path` is an existing regular file.
    fn is_file(&self, path: &Path) -> bool;
    /// Whether only the user, SYSTEM and Administrators own `path` and can write to it: no other
    /// account can change what the scheduled tasks would run (REQ-059, REQ-070). `false` also
    /// when the permissions cannot be read.
    fn closed_to_others(&self, path: &Path) -> bool;
}

/// The real system: `HKCU` registry, `current_exe` and the file system.
pub struct SystemInstall;

impl InstallProbe for SystemInstall {
    fn install_location(&self) -> Option<String> {
        crate::ffi::registry_string(
            crate::ffi::HKEY_CURRENT_USER,
            UNINSTALL_KEY,
            INSTALL_LOCATION_VALUE,
        )
    }

    fn exe_dir(&self) -> Option<PathBuf> {
        std::env::current_exe()
            .ok()?
            .parent()
            .map(Path::to_path_buf)
    }

    fn final_path(&self, dir: &Path) -> Option<PathBuf> {
        use std::os::windows::fs::OpenOptionsExt;
        /// `FILE_FLAG_BACKUP_SEMANTICS`: needed to open a folder.
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        /// `FILE_READ_ATTRIBUTES | SYNCHRONIZE`.
        const READ_ATTRIBUTES: u32 = 0x0080 | 0x0010_0000;
        let file = std::fs::OpenOptions::new()
            .access_mode(READ_ATTRIBUTES)
            .share_mode(0x7)
            .custom_flags(BACKUP_SEMANTICS)
            .open(dir)
            .ok()?;
        spacewise_cleaner::ffi::final_path::final_path(&file).ok()
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn closed_to_others(&self, path: &Path) -> bool {
        spacewise_cleaner::closed_folder::closed_to_others(path)
    }
}

/// `path` without the `\\?\` prefix of a final path. `None` for a network (`UNC`) path: the task
/// never runs from a share.
fn without_verbatim(path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => Some(PathBuf::from(rest)),
        Some(_) => None,
        None => Some(path.to_path_buf()),
    }
}

/// `InstallLocation` without spaces, surrounding quotes and trailing separators.
fn clean_location(raw: &str) -> Option<&str> {
    let text = raw.trim();
    let text = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text);
    let text = text.trim_end_matches(['\\', '/']);
    (!text.is_empty()).then_some(text)
}

/// Comparable form of a final path: no `\\?\` prefix, backslashes, no trailing separator,
/// lowercase (Windows compares paths without case).
fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.trim_end_matches('\\').to_lowercase()
}

/// Path of the installed CLI, decided on the safe side (REQ-070, REQ-079; `spec.md` «Sin tareas
/// programadas»): `InstallLocation` of the `HKCU` uninstall key must exist and, normalized with
/// `GetFinalPathNameByHandleW`, equal the folder of this executable (case-insensitive). Then the
/// action is the final folder checked plus `spacewise-cli.exe`, never the path of the running
/// process. The folder and the CLI must also be closed to other accounts: owned by the user,
/// SYSTEM or Administrators and with no write right for anyone else (T23 C1). A missing or
/// unreadable key, a different folder (a portable or copied app), a missing CLI or an open
/// folder give `None`: no task is corrected and the commands answer `UnsupportedInPortable`.
#[must_use]
pub fn installed_cli_with(probe: &dyn InstallProbe) -> Option<PathBuf> {
    let raw = probe.install_location()?;
    let location = PathBuf::from(clean_location(&raw)?);
    let installed = probe.final_path(&location)?;
    let running = probe.final_path(&probe.exe_dir()?)?;
    if comparable(&installed) != comparable(&running) {
        tracing::info!("el ejecutable no está en la carpeta instalada: sin tareas programadas");
        return None;
    }
    // The action uses the final, checked folder (junctions and links resolved), never the raw
    // `InstallLocation`, so what is checked is what runs.
    let folder = without_verbatim(&installed)?;
    let cli = folder.join(CLI_FILE_NAME);
    if validate_cli_path(&cli).is_err() || !probe.is_file(&cli) {
        return None;
    }
    // A folder or CLI that another account can write would let it change what the tasks run.
    if !probe.closed_to_others(&folder) || !probe.closed_to_others(&cli) {
        tracing::warn!(
            "la carpeta instalada o el CLI admiten escritura de otras cuentas: sin tareas programadas"
        );
        return None;
    }
    Some(cli)
}

/// [`installed_cli_with`] over the real system.
#[must_use]
pub fn installed_cli() -> Option<PathBuf> {
    installed_cli_with(&SystemInstall)
}

/// Path of the portable CLI next to this executable (REQ-100), decided on the safe side like
/// [`installed_cli_with`]: the final folder of the running executable must be on a fixed drive (a
/// USB drive or card can be swapped under the same letter), the CLI must be there, and the folder
/// and the CLI must be closed to other accounts (T23 C1: another account must not be able to
/// change what the tasks run). Anything else gives `None` and the commands answer
/// `UnsupportedInPortable`.
#[must_use]
pub fn portable_cli_with(
    probe: &dyn InstallProbe,
    drive_is_fixed: &dyn Fn(char) -> bool,
) -> Option<PathBuf> {
    let running = probe.final_path(&probe.exe_dir()?)?;
    let folder = without_verbatim(&running)?;
    let cli = folder.join(CLI_FILE_NAME);
    if let Err(error) = validate_portable_cli_path(&cli, drive_is_fixed) {
        tracing::info!(%error, "portable fuera de un disco fijo: sin tareas programadas");
        return None;
    }
    if !probe.is_file(&cli) {
        return None;
    }
    if !probe.closed_to_others(&folder) || !probe.closed_to_others(&cli) {
        tracing::warn!(
            "la carpeta portable o el CLI admiten escritura de otras cuentas: sin tareas programadas"
        );
        return None;
    }
    Some(cli)
}

/// [`portable_cli_with`] over the real system.
#[must_use]
pub fn portable_cli() -> Option<PathBuf> {
    use spacewise_cleaner::revalidate::{SystemVolumes, VolumeProbe};
    use spacewise_scanner::volumes::VolumeClass;
    portable_cli_with(&SystemInstall, &|letter| {
        SystemVolumes.class(letter) == Some(VolumeClass::Fixed)
    })
}

/// Tasks of the user's folder whose CLI is no longer where they point (REQ-100): a portable
/// folder that was moved. Windows cannot start them, so they do nothing; the app warns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StaleTasksDto {
    pub count: u32,
}

/// `get_stale_tasks`: only the portable build asks; the installed one corrects its tasks at
/// start-up (REQ-070).
///
/// # Errors
/// `Failed` when the scheduler cannot be read.
pub fn get_stale_tasks_impl(state: &AppState) -> IpcResult<StaleTasksDto> {
    if state.data_dir.mode() != crate::data_dir::DataMode::Portable {
        return Ok(StaleTasksDto { count: 0 });
    }
    let entries = state.scheduler.list().map_err(scheduler_error)?;
    let owned = owned_ids(state);
    let own_cli = own_cli(state);
    let count = count_stale(&entries, own_cli.as_deref(), &owned, &|p: &Path| {
        p.is_file()
    });
    Ok(StaleTasksDto {
        count: u32::try_from(count).unwrap_or(u32::MAX),
    })
}

/// Tasks that no longer run this copy: their CLI is gone, or they are in `owned` (the ids of
/// `tasks.json`) and point at the CLI of another copy.
pub fn count_stale(
    entries: &[TaskEntry],
    own_cli: Option<&Path>,
    owned: &BTreeSet<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> usize {
    entries
        .iter()
        .filter_map(|e| e.definition.as_ref().ok())
        .filter(|d| {
            let another_copy = own_cli.is_some_and(|cli| !paths_equal(&d.command, cli));
            cli_is_missing(&d.command, exists) || (another_copy && owned.contains(&d.id))
        })
        .count()
}

/// Ids of the tasks this copy created, from its `tasks.json`. None when the file is missing or
/// damaged, and in a portable copy that shares the data of the installed one: they are its tasks.
pub(crate) fn owned_ids(state: &AppState) -> BTreeSet<String> {
    if state.data_dir.keeps_scheduled() {
        return BTreeSet::new();
    }
    stored_ids(&store(state))
}

fn stored_ids(store: &ScheduledStore) -> BTreeSet<String> {
    match store.load_tasks() {
        Ok(tasks) => tasks.into_iter().map(|task| task.id).collect(),
        Err(error) => {
            tracing::warn!(%error, "tasks.json no se puede leer: solo cuentan las tareas del CLI propio");
            BTreeSet::new()
        }
    }
}

/// The CLI of this copy, also when it is not allowed to schedule (a folder other accounts can
/// write to): its old tasks are still its own.
pub(crate) fn own_cli(state: &AppState) -> Option<PathBuf> {
    state.cli_path.clone().or_else(|| {
        let exe = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
        Some(exe.parent()?.join(CLI_FILE_NAME))
    })
}

fn cli_path(state: &AppState) -> IpcResult<&Path> {
    state
        .cli_path
        .as_deref()
        .ok_or_else(IpcError::unsupported_in_portable)
}

pub(crate) fn store(state: &AppState) -> ScheduledStore {
    ScheduledStore::new(&CleanEnv::new(state.data_dir.root()))
}

pub(crate) fn lock_writes() -> std::sync::MutexGuard<'static, ()> {
    WRITE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn check_task_id(task_id: &str) -> IpcResult<&str> {
    validate::text("tarea", task_id, MAX_ID_LEN)?;
    if is_valid_task_id(task_id) {
        Ok(task_id)
    } else {
        Err(IpcError::invalid("«tarea» no es un identificador válido"))
    }
}

/// An id that no stored task uses: `tarea-` plus the clock in hexadecimal.
fn new_task_id(existing: &[ScheduledTask]) -> String {
    let mut nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    loop {
        let id = format!("tarea-{nanos:x}");
        if existing.iter().all(|t| t.id != id) {
            return id;
        }
        nanos += 1;
    }
}

/// Validates the input and builds the stored definition and the schedule.
fn build(id: &str, input: &ScheduledInput) -> IpcResult<(ScheduledTask, Schedule)> {
    let letter = validate::drive_letter(&input.drive)?;
    if input.rules.len() > MAX_RULES_PER_TASK {
        return Err(IpcError::invalid("«reglas» tiene demasiados elementos"));
    }
    for rule in &input.rules {
        validate::text("regla", rule, MAX_ID_LEN)?;
    }
    if input.preview_bytes.len() > MAX_ENTRIES_PREVIEW {
        return Err(IpcError::invalid(
            "«tamaños de la vista previa» tiene demasiados elementos",
        ));
    }
    for rule in input.preview_bytes.keys() {
        validate::text("regla", rule, MAX_ID_LEN)?;
        if !input.rules.contains(rule) {
            return Err(IpcError::invalid(
                "la vista previa trae una regla que la tarea no incluye",
            ));
        }
    }
    let schedule = schedule_from_dto(&input.schedule)?;
    let task = ScheduledTask {
        id: id.to_owned(),
        mode: input.mode,
        target: format!("{letter}:\\"),
        rules: input.rules.clone(),
        brake: input.brake.clone(),
        preview_bytes: input.preview_bytes.clone(),
        approval: None,
    };
    validate_task(&task).map_err(store_error)?;
    Ok((task, schedule))
}

/// A new approval id: the clock in hexadecimal (each save of a task gets its own file).
fn new_approval_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{nanos:x}")
}

/// The drive letter a path starts with (`C:\...` or `\\?\C:\...`).
fn drive_of(path: &str) -> Option<char> {
    let text = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            Some(letter.to_ascii_uppercase())
        }
        _ => None,
    }
}

/// For a «clean» task: the approved set from the preview the user saw (`input.plan_id`, a plan
/// the backend built from the live scan), limited to the task's rules and drive. Sets the task's
/// approval and the preview bytes of those rules from the same items. `None` for «solo
/// escanear», which never cleans.
fn approve(
    state: &AppState,
    task: &mut ScheduledTask,
    input: &ScheduledInput,
) -> IpcResult<Option<ApprovedSet>> {
    if task.mode != TaskMode::Clean {
        return Ok(None);
    }
    let Some(plan_id) = input.plan_id.as_deref() else {
        return Err(IpcError::invalid(
            "para limpiar, la tarea necesita la vista previa de un análisis de esta sesión: analiza el disco y guárdala de nuevo",
        ));
    };
    let plan_id = validate::text("plan_id", plan_id, validate::MAX_PLAN_ID_CHARS)?;
    let plan = state.plans.get(&PlanId::from_ui(plan_id)).ok_or_else(|| {
        IpcError::rejected("la vista previa ya no existe: vuelve a abrir la tarea y guárdala")
    })?;
    let drive = drive_of(&task.target);
    let items: Vec<ApprovedItem> = plan
        .items
        .iter()
        .filter(|i| task.rules.contains(&i.rule_id))
        .map(|i| ApprovedItem {
            rule_id: i.rule_id.clone(),
            path: i.path.clone(),
            bytes: i.size_on_disk,
        })
        .collect();
    if items.is_empty() {
        return Err(IpcError::invalid(
            "la vista previa no tiene nada de las reglas elegidas: no hay nada que aprobar",
        ));
    }
    if items.len() > MAX_APPROVED_ITEMS {
        return Err(IpcError::invalid(
            "la vista previa tiene demasiados elementos para una tarea",
        ));
    }
    if items.iter().any(|i| drive_of(&i.path) != drive) {
        return Err(IpcError::rejected(
            "la vista previa es de otro disco que el de la tarea",
        ));
    }
    let mut per_rule: BTreeMap<String, u64> = BTreeMap::new();
    for item in &items {
        let entry = per_rule.entry(item.rule_id.clone()).or_default();
        *entry = entry.saturating_add(item.bytes);
    }
    task.preview_bytes.extend(per_rule);
    let set = ApprovedSet {
        task_id: task.id.clone(),
        approval_id: new_approval_id(),
        items,
    };
    task.approval = Some(set.approval());
    Ok(Some(set))
}

/// Id of the task built only to validate the input and count what the dialog shows.
const DRAFT_ID: &str = "draft";

/// Every save of a task that cleans asks in a native window first (creating it, changing it,
/// also with the same rules: each save approves a new set of items). The input is validated and
/// its preview resolved before asking, so the window never opens for something that would be
/// refused, and it opens before the write lock is taken: a window left open blocks nothing.
/// A task that only scans asks nothing.
///
/// # Errors
/// The errors of the input and of its preview, or `Cancelled` when the user says no.
fn confirm_clean(state: &AppState, input: &ScheduledInput) -> IpcResult<()> {
    let (mut draft, _) = build(DRAFT_ID, input)?;
    let Some(set) = approve(state, &mut draft, input)? else {
        return Ok(());
    };
    let bytes = set
        .items
        .iter()
        .fold(0_u64, |sum, item| sum.saturating_add(item.bytes));
    if native_confirm::confirm_scheduled_cleanup(
        state.dialog.as_ref(),
        state.lock_settings().settings.language,
        &draft.target,
        draft.rules.len(),
        set.items.len(),
        bytes,
    ) {
        Ok(())
    } else {
        Err(IpcError::cancelled(
            "se canceló la confirmación; la tarea no se guardó",
        ))
    }
}

/// Removes the approved sets no stored task references (best effort).
fn prune_approved(store: &ScheduledStore) {
    match store.load_tasks() {
        Ok(tasks) => store.prune_approved(&tasks),
        Err(error) => tracing::debug!(%error, "no se revisaron los conjuntos aprobados"),
    }
}

fn dto(state: &AppState, task: ScheduledTask, schedule: Option<&Schedule>) -> ScheduledDto {
    // Only a registered task can have a next run; a failure to read it is not an error.
    let next_run = schedule.and_then(|_| match state.scheduler.next_run(&task.id) {
        Ok(next) => next,
        Err(error) => {
            tracing::warn!(%error, "no se pudo leer la próxima ejecución de la tarea");
            None
        }
    });
    ScheduledDto {
        id: task.id,
        mode: task.mode,
        target: task.target,
        rules: task.rules,
        brake: task.brake,
        preview_bytes: task.preview_bytes,
        approval: task.approval.map(|a| ApprovalDto {
            items: a.items,
            bytes: a.bytes,
        }),
        schedule: schedule.map(schedule_to_dto),
        next_run,
    }
}

/// Registers the task in the Task Scheduler; on failure puts `previous` back in `tasks.json`.
fn register(
    state: &AppState,
    store: &ScheduledStore,
    task: &ScheduledTask,
    schedule: Schedule,
    previous: &[ScheduledTask],
) -> IpcResult<ScheduledDto> {
    let cli = cli_path(state)?;
    let definition = TaskDefinition::new(&task.id, cli, schedule).map_err(scheduler_error)?;
    if let Err(error) = state.scheduler.upsert(&definition) {
        if let Err(restore) = store.save_tasks(previous) {
            tracing::error!(%restore, "no se pudo deshacer el cambio de tasks.json");
        }
        return Err(scheduler_error(error));
    }
    Ok(dto(state, task.clone(), Some(&definition.schedule)))
}

// ---- commands -----------------------------------------------------------------------------------

/// `list_scheduled`: the stored tasks with their schedule from the Task Scheduler.
///
/// # Errors
/// `UnsupportedInPortable` without the installed CLI; `Failed` when a store or the scheduler
/// cannot be read.
pub fn list_scheduled_impl(state: &AppState) -> IpcResult<Vec<ScheduledDto>> {
    cli_path(state)?;
    let tasks = store(state).load_tasks().map_err(store_error)?;
    let mut registered: BTreeMap<String, Schedule> = state
        .scheduler
        .list()
        .map_err(scheduler_error)?
        .into_iter()
        .filter_map(|entry| Some((entry.id, entry.definition.ok()?.schedule)))
        .collect();
    Ok(tasks
        .into_iter()
        .map(|task| {
            let schedule = registered.remove(&task.id);
            dto(state, task, schedule.as_ref())
        })
        .collect())
}

/// `create_scheduled(input)`: stores the definition and registers the Windows task.
///
/// # Errors
/// `InvalidArgument` (drive, rules, schedule, limits), `UnsupportedInPortable` or `Failed`.
pub fn create_scheduled_impl(state: &AppState, input: &ScheduledInput) -> IpcResult<ScheduledDto> {
    cli_path(state)?;
    confirm_clean(state, input)?;
    let _guard = lock_writes();
    let store = store(state);
    let previous = store.load_tasks().map_err(store_error)?;
    if previous.len() >= MAX_TASKS {
        return Err(IpcError::invalid(format!(
            "no puede haber más de {MAX_TASKS} tareas programadas"
        )));
    }
    let (mut task, schedule) = build(&new_task_id(&previous), input)?;
    let approved = approve(state, &mut task, input)?;
    if let Some(set) = &approved {
        store.save_approved(&task, set).map_err(store_error)?;
    }
    let mut next = previous.clone();
    next.push(task.clone());
    let saved = store
        .save_tasks(&next)
        .map_err(store_error)
        .and_then(|()| register(state, &store, &task, schedule, &previous));
    prune_approved(&store);
    saved
}

/// `update_scheduled(taskId, input)`: replaces the definition and the Windows task.
///
/// # Errors
/// `NotFound` when the id is not stored, plus the errors of [`create_scheduled`].
pub fn update_scheduled_impl(
    state: &AppState,
    task_id: &str,
    input: &ScheduledInput,
) -> IpcResult<ScheduledDto> {
    let task_id = check_task_id(task_id)?;
    cli_path(state)?;
    if !store(state)
        .load_tasks()
        .map_err(store_error)?
        .iter()
        .any(|t| t.id == task_id)
    {
        return Err(IpcError::not_found("la tarea no existe"));
    }
    confirm_clean(state, input)?;
    let _guard = lock_writes();
    let store = store(state);
    let previous = store.load_tasks().map_err(store_error)?;
    let Some(position) = previous.iter().position(|t| t.id == task_id) else {
        return Err(IpcError::not_found("la tarea no existe"));
    };
    let (mut task, schedule) = build(task_id, input)?;
    let approved = approve(state, &mut task, input)?;
    if let Some(set) = &approved {
        store.save_approved(&task, set).map_err(store_error)?;
    }
    let mut next = previous.clone();
    next[position] = task.clone();
    let saved = store
        .save_tasks(&next)
        .map_err(store_error)
        .and_then(|()| register(state, &store, &task, schedule, &previous));
    prune_approved(&store);
    saved
}

/// `delete_scheduled(taskId)`: deletes the Windows task and then the stored definition.
///
/// # Errors
/// `NotFound` when neither exists, `InvalidArgument` for a bad id, `Failed`.
pub fn delete_scheduled_impl(state: &AppState, task_id: &str) -> IpcResult<()> {
    let task_id = check_task_id(task_id)?;
    cli_path(state)?;
    let _guard = lock_writes();
    let store = store(state);
    let previous = store.load_tasks().map_err(store_error)?;
    let in_scheduler = state.scheduler.delete(task_id).map_err(scheduler_error)?;
    let in_store = previous.iter().any(|t| t.id == task_id);
    if in_store {
        let next: Vec<ScheduledTask> = previous.into_iter().filter(|t| t.id != task_id).collect();
        store.save_tasks(&next).map_err(store_error)?;
        prune_approved(&store);
    }
    if in_scheduler || in_store {
        Ok(())
    } else {
        Err(IpcError::not_found("la tarea no existe"))
    }
}

/// `get_scheduled_result(taskId)`: the latest result of a run with its «seen» mark, or `None` if
/// it never ran.
///
/// # Errors
/// `InvalidArgument` for a bad id, `UnsupportedInPortable`, `Failed`.
pub fn get_scheduled_result_impl(
    state: &AppState,
    task_id: &str,
) -> IpcResult<Option<ScheduledResultDto>> {
    let task_id = check_task_id(task_id)?;
    cli_path(state)?;
    let store = store(state);
    let Some(result) = store.latest_result(task_id).map_err(store_error)? else {
        return Ok(None);
    };
    let seen = result.outcome != Outcome::Started
        && store
            .seen_started(task_id)
            .map_err(store_error)?
            .is_some_and(|started| started == result.started_utc);
    Ok(Some(ScheduledResultDto { result, seen }))
}

/// `mark_scheduled_result_seen(taskId)`: marks the latest result of the task as seen. A newer
/// run later has another start time and is unseen again. A run in progress (or cut) is not marked:
/// its final result has the same start time and nobody has seen it yet (REQ-022 of the 0.8.1
/// review).
///
/// # Errors
/// `InvalidArgument` for a bad id, `UnsupportedInPortable`, `NotFound` when the task has no
/// result yet, `Failed`.
pub fn mark_scheduled_result_seen_impl(state: &AppState, task_id: &str) -> IpcResult<()> {
    let task_id = check_task_id(task_id)?;
    cli_path(state)?;
    let _guard = lock_writes();
    let store = store(state);
    let Some(result) = store.latest_result(task_id).map_err(store_error)? else {
        return Err(IpcError::not_found("la tarea todavía no tiene resultados"));
    };
    if result.outcome == Outcome::Started {
        return Ok(());
    }
    store
        .mark_seen(task_id, &result.started_utc)
        .map_err(store_error)
}

/// Start-up (REQ-070): rewrites the action of the tasks of `store` that point at another CLI.
/// It holds the same write lock as the IPC commands, so it never undoes an edit made at the same
/// time (T23 B5). A failure goes to the log and never stops the app.
pub fn correct_at_startup(
    scheduler: &dyn TaskScheduler,
    installed_cli: Option<&Path>,
    store: &ScheduledStore,
) -> Option<PathCorrection> {
    let Some(cli) = installed_cli else {
        tracing::debug!("la app no es la instalada: no se revisan las tareas");
        return None;
    };
    let _guard = lock_writes();
    match correct_cli_paths(scheduler, cli, &stored_ids(store)) {
        Ok(report) => {
            if !report.corrected.is_empty()
                || !report.unreadable.is_empty()
                || !report.failed.is_empty()
            {
                tracing::info!(
                    corregidas = report.corrected.len(),
                    ilegibles = report.unreadable.len(),
                    fallidas = report.failed.len(),
                    "ruta del CLI revisada en las tareas programadas"
                );
            }
            Some(report)
        }
        Err(error) => {
            tracing::warn!(%error, "no se pudo revisar la ruta del CLI de las tareas programadas");
            None
        }
    }
}

// ---- Tauri wrappers -----------------------------------------------------------------------------

#[tauri::command(async)]
pub fn get_stale_tasks(state: tauri::State<'_, AppState>) -> IpcResult<StaleTasksDto> {
    guard::run(|| self::get_stale_tasks_impl(&state))
}

#[tauri::command(async)]
pub fn list_scheduled(state: tauri::State<'_, AppState>) -> IpcResult<Vec<ScheduledDto>> {
    guard::run(|| self::list_scheduled_impl(&state))
}

#[tauri::command(async)]
pub fn create_scheduled(
    state: tauri::State<'_, AppState>,
    input: ScheduledInput,
) -> IpcResult<ScheduledDto> {
    guard::run(|| self::create_scheduled_impl(&state, &input))
}

#[tauri::command(async)]
pub fn update_scheduled(
    state: tauri::State<'_, AppState>,
    task_id: String,
    input: ScheduledInput,
) -> IpcResult<ScheduledDto> {
    guard::run(|| self::update_scheduled_impl(&state, &task_id, &input))
}

#[tauri::command(async)]
pub fn delete_scheduled(state: tauri::State<'_, AppState>, task_id: String) -> IpcResult<()> {
    guard::run(|| self::delete_scheduled_impl(&state, &task_id))
}

#[tauri::command(async)]
pub fn get_scheduled_result(
    state: tauri::State<'_, AppState>,
    task_id: String,
) -> IpcResult<Option<ScheduledResultDto>> {
    guard::run(|| self::get_scheduled_result_impl(&state, &task_id))
}

#[tauri::command(async)]
pub fn mark_scheduled_result_seen(
    state: tauri::State<'_, AppState>,
    task_id: String,
) -> IpcResult<()> {
    guard::run(|| self::mark_scheduled_result_seen_impl(&state, &task_id))
}
