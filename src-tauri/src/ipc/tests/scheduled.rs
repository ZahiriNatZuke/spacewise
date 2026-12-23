//! T22 (IPC part): the scheduled-task commands over the in-memory double of `TaskScheduler`
//! (REQ-057, REQ-067, REQ-068, REQ-070, REQ-071, REQ-072). The real Task Scheduler is never
//! touched.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use spacewise_cleaner::scheduled_store::{Brake, TaskMode};
use spacewise_scheduler::fake::{FakeScheduler, OWN_FOLDER};
use spacewise_scheduler::{
    InstancesPolicy, LogonType, RunLevel, Schedule, TaskDefinition, TaskScheduler, Weekday,
};

use super::fixture;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::scheduled_ipc::{
    ApprovalDto, ScheduleDto, ScheduledInput, WeekdayDto, correct_at_startup, count_stale,
    create_scheduled_impl, delete_scheduled_impl, get_scheduled_result_impl, list_scheduled_impl,
    mark_scheduled_result_seen_impl, update_scheduled_impl,
};
use crate::state::AppState;

const CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe";
const OLD_CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise-old\spacewise-cli.exe";

fn with_double(state: &mut AppState) -> Arc<FakeScheduler> {
    let fake = Arc::new(FakeScheduler::new());
    state.scheduler = Arc::clone(&fake) as Arc<dyn TaskScheduler + Send + Sync>;
    state.cli_path = Some(PathBuf::from(CLI));
    // Saving a «clean» task asks in a native window: these tests say yes unless they script it.
    state.dialog = Arc::new(crate::native_confirm::testing::Agree);
    fake
}

/// Scripts the native window of this state and returns it to count what it was asked.
fn scripted(
    state: &mut AppState,
    answers: Vec<crate::native_confirm::DialogAnswer>,
) -> Arc<crate::native_confirm::testing::ScriptedDialog> {
    let dialog = Arc::new(crate::native_confirm::testing::ScriptedDialog::new(answers));
    state.dialog = Arc::clone(&dialog) as Arc<dyn crate::native_confirm::NativeDialog>;
    dialog
}

// Audit finding: every save of a task that cleans is confirmed in a native window the page
// cannot press. Cancelling writes nothing; a task that only scans asks nothing; an input that
// would be refused never opens the window.
#[test]
fn saving_a_clean_task_asks_in_a_native_window_every_time() {
    const YES: crate::native_confirm::DialogAnswer = crate::native_confirm::DialogAnswer {
        primary: true,
        checked: false,
    };
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let dialog = scripted(&mut f.state, vec![YES, YES]);
    let clean = |state: &AppState| {
        let mut clean = input();
        clean.mode = TaskMode::Clean;
        clean.drive = "D".to_owned();
        clean.plan_id = Some(preview(state, &[("crashdumps", r"D:\x\CrashDumps", 4096)]));
        clean
    };

    // Only scanning: no window.
    let report = create_scheduled_impl(&f.state, &input()).expect("report task");
    assert_eq!(dialog.count(), 0);

    // A refused input (no preview) never opens the window.
    let mut no_preview = clean(&f.state);
    no_preview.plan_id = None;
    assert_eq!(
        code(create_scheduled_impl(&f.state, &no_preview)),
        ErrorCode::InvalidArgument
    );
    assert_eq!(dialog.count(), 0);

    // From «only scan» to «clean»: asked, and what it shows is what the preview holds.
    let changed = update_scheduled_impl(&f.state, &report.id, &clean(&f.state)).expect("to clean");
    assert_eq!(changed.mode, TaskMode::Clean);
    assert_eq!(dialog.count(), 1);
    let shown = dialog.shown.lock().unwrap()[0].content.clone();
    assert!(
        shown.contains("1 elemento,") || shown.contains("1 item,"),
        "{shown}"
    );
    assert!(shown.contains("D:"), "{shown}");

    // Saved again with the same rules: asked again (a new set of items is approved).
    update_scheduled_impl(&f.state, &report.id, &clean(&f.state)).expect("same rules");
    assert_eq!(dialog.count(), 2);

    // The script is over: the window answers «Cancelar». Nothing is stored nor registered.
    let before = list_scheduled_impl(&f.state).unwrap();
    assert_eq!(
        code(create_scheduled_impl(&f.state, &clean(&f.state))),
        ErrorCode::Cancelled
    );
    assert_eq!(
        code(update_scheduled_impl(
            &f.state,
            &report.id,
            &clean(&f.state)
        )),
        ErrorCode::Cancelled
    );
    assert_eq!(dialog.count(), 4);
    let after = list_scheduled_impl(&f.state).unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].approval, before[0].approval);
    assert_eq!(fake.list().unwrap().len(), 1);
}

fn input() -> ScheduledInput {
    ScheduledInput {
        drive: "c".to_owned(),
        mode: TaskMode::default(),
        rules: vec!["crashdumps".to_owned()],
        brake: Brake::default(),
        preview_bytes: BTreeMap::new(),
        plan_id: None,
        schedule: ScheduleDto::Daily {
            hour: 9,
            minute: 30,
        },
    }
}

/// Stores a preview in the engine, as `build_preview` does, with `(rule, path, bytes)` items.
fn preview(state: &AppState, items: &[(&str, &str, u64)]) -> String {
    use spacewise_cleaner::plan::PlannedItem;
    let items = items
        .iter()
        .enumerate()
        .map(|(n, (rule, path, bytes))| PlannedItem {
            id: u32::try_from(n).unwrap(),
            rule_id: (*rule).to_owned(),
            path: (*path).to_owned(),
            rule_root: r"D:\x".to_owned(),
            size_on_disk: *bytes,
            identity: None,
            is_link: false,
            method: spacewise_rules::model::Method::Delete,
            permanent_allowed: false,
            command: None,
        })
        .collect();
    state.plans.insert(items).as_str().to_owned()
}

fn store(state: &AppState) -> spacewise_cleaner::scheduled_store::ScheduledStore {
    spacewise_cleaner::scheduled_store::ScheduledStore::new(&spacewise_cleaner::env::CleanEnv::new(
        state.data_dir.root(),
    ))
}

/// A `tasks.json` with these ids, in its own folder.
fn tasks_of(
    ids: &[&str],
) -> (
    tempfile::TempDir,
    spacewise_cleaner::scheduled_store::ScheduledStore,
) {
    use spacewise_cleaner::scheduled_store::{ScheduledStore, ScheduledTask};
    let dir = tempfile::tempdir().unwrap();
    let store = ScheduledStore::new(&spacewise_cleaner::env::CleanEnv::new(dir.path()));
    let tasks: Vec<ScheduledTask> = ids
        .iter()
        .map(|id| ScheduledTask::new(id, &["crashdumps"]))
        .collect();
    store.save_tasks(&tasks).unwrap();
    (dir, store)
}

fn approved_files(state: &AppState) -> usize {
    std::fs::read_dir(store(state).approved_dir()).map_or(0, |d| d.count())
}

type Tweak = Box<dyn Fn(&mut ScheduledInput)>;

fn code<T: std::fmt::Debug>(result: Result<T, IpcError>) -> ErrorCode {
    result.expect_err("must fail").code
}

fn weekly(id: &str, cli: &str) -> TaskDefinition {
    TaskDefinition::new(
        id,
        Path::new(cli),
        Schedule::Weekly {
            days: vec![Weekday::Friday],
            hour: 8,
            minute: 0,
        },
    )
    .unwrap()
}

// REQ-067, REQ-068, REQ-071: creating with defaults stores a "solo escanear" task and registers
// the full Windows definition pointing at the installed CLI with only `clean --task <id>`.
#[test]
fn create_with_defaults_registers_the_full_definition() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let created = create_scheduled_impl(&f.state, &input()).expect("create");
    assert_eq!(created.mode, TaskMode::ScanOnly);
    assert_eq!(created.target, r"C:\");
    assert_eq!(created.brake, Brake::default());
    assert_eq!(
        created.schedule,
        Some(ScheduleDto::Daily {
            hour: 9,
            minute: 30
        })
    );

    let registered = fake.get(&created.id).unwrap().expect("task registered");
    assert_eq!(registered.command, PathBuf::from(CLI));
    assert_eq!(registered.arguments, format!("clean --task {}", created.id));
    assert_eq!(registered.logon_type, LogonType::InteractiveToken);
    assert_eq!(registered.run_level, RunLevel::LeastPrivilege);
    assert_eq!(registered.multiple_instances, InstancesPolicy::IgnoreNew);
    assert!(registered.hidden && registered.start_when_available);
    assert_eq!(fake.names(OWN_FOLDER), vec![created.id.clone()]);

    let listed = list_scheduled_impl(&f.state).expect("list");
    assert_eq!(listed, vec![created]);
}

#[test]
fn weekly_schedule_round_trips_sorted_and_deduplicated() {
    let mut f = fixture();
    with_double(&mut f.state);
    let mut wanted = input();
    wanted.schedule = ScheduleDto::Weekly {
        days: vec![WeekdayDto::Sunday, WeekdayDto::Monday, WeekdayDto::Sunday],
        hour: 0,
        minute: 5,
    };
    let created = create_scheduled_impl(&f.state, &wanted).expect("create");
    assert_eq!(
        created.schedule,
        Some(ScheduleDto::Weekly {
            days: vec![WeekdayDto::Monday, WeekdayDto::Sunday],
            hour: 0,
            minute: 5,
        })
    );
}

// REQ-057: every argument is validated at the border; nothing is stored or registered.
#[test]
fn invalid_arguments_are_rejected_and_nothing_is_written() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let cases: Vec<(&str, Tweak)> = vec![
        ("drive path", Box::new(|i| i.drive = r"C:\Windows".into())),
        ("drive empty", Box::new(|i| i.drive = String::new())),
        (
            "hour",
            Box::new(|i| {
                i.schedule = ScheduleDto::Daily {
                    hour: 24,
                    minute: 0,
                }
            }),
        ),
        (
            "minute",
            Box::new(|i| {
                i.schedule = ScheduleDto::Daily {
                    hour: 0,
                    minute: 60,
                }
            }),
        ),
        (
            "no days",
            Box::new(|i| {
                i.schedule = ScheduleDto::Weekly {
                    days: vec![],
                    hour: 1,
                    minute: 1,
                }
            }),
        ),
        (
            "unknown rule",
            Box::new(|i| i.rules = vec!["no-such-rule".into()]),
        ),
        (
            "not safe",
            Box::new(|i| i.rules = vec!["pnpm-store-prune".into()]),
        ),
        (
            "long rule",
            Box::new(|i| i.rules = vec!["a".repeat(1_000_000)]),
        ),
        (
            "many rules",
            Box::new(|i| i.rules = vec!["crashdumps".into(); 201]),
        ),
        ("control chars", Box::new(|i| i.rules = vec!["a\nb".into()])),
        (
            "preview of a foreign rule",
            Box::new(|i| i.preview_bytes = BTreeMap::from([("other".to_owned(), 1_u64)])),
        ),
        (
            "brake factor",
            Box::new(|i| {
                i.brake = Brake {
                    factor: 0,
                    ..Brake::default()
                }
            }),
        ),
    ];
    for (name, change) in cases {
        let mut bad = input();
        change(&mut bad);
        assert_eq!(
            code(create_scheduled_impl(&f.state, &bad)),
            ErrorCode::InvalidArgument,
            "{name}"
        );
    }
    assert!(fake.names(OWN_FOLDER).is_empty());
    assert!(list_scheduled_impl(&f.state).expect("list").is_empty());
    for bad_id in ["", "../x", "a b", &"a".repeat(65), "tarea\n"] {
        assert_eq!(
            code(delete_scheduled_impl(&f.state, bad_id)),
            ErrorCode::InvalidArgument,
            "{bad_id:?}"
        );
        assert_eq!(
            code(get_scheduled_result_impl(&f.state, bad_id)),
            ErrorCode::InvalidArgument,
            "{bad_id:?}"
        );
    }
}

#[test]
fn update_replaces_and_unknown_ids_are_not_found() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let created = create_scheduled_impl(&f.state, &input()).expect("create");

    let mut changed = input();
    changed.mode = TaskMode::Clean;
    changed.drive = "D".to_owned();
    changed.plan_id = Some(preview(
        &f.state,
        &[
            ("crashdumps", r"D:\x\CrashDumps", 4096),
            ("d3d-shader-cache", r"D:\x\D3DSCache", 100),
        ],
    ));
    changed.schedule = ScheduleDto::Daily {
        hour: 22,
        minute: 15,
    };
    let updated = update_scheduled_impl(&f.state, &created.id, &changed).expect("update");
    assert_eq!(updated.id, created.id);
    assert_eq!(updated.mode, TaskMode::Clean);
    assert_eq!(updated.target, r"D:\");
    // Only the chosen rule of the preview is approved, and its bytes are the reference.
    assert_eq!(
        updated.approval,
        Some(ApprovalDto {
            items: 1,
            bytes: 4096
        })
    );
    assert_eq!(
        updated.preview_bytes,
        BTreeMap::from([("crashdumps".to_owned(), 4096)])
    );
    assert_eq!(
        fake.get(&created.id).unwrap().unwrap().schedule,
        Schedule::Daily {
            hour: 22,
            minute: 15
        }
    );
    assert_eq!(list_scheduled_impl(&f.state).unwrap().len(), 1);

    assert_eq!(
        code(update_scheduled_impl(&f.state, "no-existe", &changed)),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(delete_scheduled_impl(&f.state, "no-existe")),
        ErrorCode::NotFound
    );
}

// Scheduled cleanup scope (PC test 2026-12-12): a «clean» task stores what the user approved in
// the preview of this session, resolved by the backend from the plan id; without a preview, with
// an unknown one, one of another drive or one without the chosen rules nothing is written.
#[test]
fn a_clean_task_stores_the_approved_preview_and_refuses_without_one() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let mut clean = input();
    clean.mode = TaskMode::Clean;
    clean.drive = "D".to_owned();
    assert_eq!(
        code(create_scheduled_impl(&f.state, &clean)),
        ErrorCode::InvalidArgument
    );
    clean.plan_id = Some("f".repeat(32));
    assert_eq!(
        code(create_scheduled_impl(&f.state, &clean)),
        ErrorCode::Rejected
    );
    clean.plan_id = Some(preview(&f.state, &[("crashdumps", r"C:\x\CrashDumps", 1)]));
    assert_eq!(
        code(create_scheduled_impl(&f.state, &clean)),
        ErrorCode::Rejected,
        "a preview of another drive"
    );
    clean.plan_id = Some(preview(
        &f.state,
        &[("d3d-shader-cache", r"D:\x\D3DSCache", 1)],
    ));
    assert_eq!(
        code(create_scheduled_impl(&f.state, &clean)),
        ErrorCode::InvalidArgument,
        "nothing of the chosen rules"
    );
    assert!(fake.names(OWN_FOLDER).is_empty());
    assert!(list_scheduled_impl(&f.state).unwrap().is_empty());
    assert_eq!(approved_files(&f.state), 0);

    clean.plan_id = Some(preview(
        &f.state,
        &[
            ("crashdumps", r"D:\Elegida\CrashDumps", 60),
            ("crashdumps", r"D:\Elegida\otra\CrashDumps", 40),
        ],
    ));
    let created = create_scheduled_impl(&f.state, &clean).expect("create");
    assert_eq!(
        created.approval,
        Some(ApprovalDto {
            items: 2,
            bytes: 100
        })
    );
    let task = store(&f.state).load_task(&created.id).unwrap();
    let set = store(&f.state)
        .load_approved(&task)
        .unwrap()
        .expect("approved set");
    assert_eq!(set.items.len(), 2);
    assert_eq!(set.items[0].path, r"D:\Elegida\CrashDumps");
    assert_eq!(approved_files(&f.state), 1);

    // Saving it again replaces the approval; «solo escanear» drops it; deleting leaves none.
    let again = update_scheduled_impl(&f.state, &created.id, &clean).expect("update");
    assert!(again.approval.is_some());
    assert_eq!(approved_files(&f.state), 1);
    let mut scan = clean.clone();
    scan.mode = TaskMode::ScanOnly;
    let scanned = update_scheduled_impl(&f.state, &created.id, &scan).expect("scan only");
    assert_eq!(scanned.approval, None);
    assert_eq!(approved_files(&f.state), 0);
    let back = update_scheduled_impl(&f.state, &created.id, &clean).expect("clean again");
    assert!(back.approval.is_some());
    delete_scheduled_impl(&f.state, &created.id).expect("delete");
    assert_eq!(approved_files(&f.state), 0);
}

// REQ-072: deleting removes the Windows task and the definition, and leaves foreign tasks.
#[test]
fn delete_removes_both_halves_and_leaves_foreign_tasks() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    fake.plant("Otra", &weekly("ajena", CLI));
    let created = create_scheduled_impl(&f.state, &input()).expect("create");

    delete_scheduled_impl(&f.state, &created.id).expect("delete");
    assert!(fake.names(OWN_FOLDER).is_empty());
    assert!(list_scheduled_impl(&f.state).unwrap().is_empty());
    assert!(fake.raw("Otra", "ajena").is_some());
}

// A definition whose Windows task is gone is still listed, without a schedule.
#[test]
fn a_missing_windows_task_lists_without_schedule() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let created = create_scheduled_impl(&f.state, &input()).expect("create");
    fake.delete(&created.id).expect("delete");
    let listed = list_scheduled_impl(&f.state).expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].schedule, None);
}

#[test]
fn no_result_before_the_first_run() {
    let mut f = fixture();
    with_double(&mut f.state);
    let created = create_scheduled_impl(&f.state, &input()).expect("create");
    assert_eq!(
        get_scheduled_result_impl(&f.state, &created.id).unwrap(),
        None
    );
}

// REQ-079: without the installed CLI every command answers `UnsupportedInPortable` and touches
// nothing.
#[test]
fn without_the_installed_cli_the_commands_are_unsupported() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    f.state.cli_path = None;
    assert_eq!(
        code(create_scheduled_impl(&f.state, &input())),
        ErrorCode::UnsupportedInPortable
    );
    assert_eq!(
        code(list_scheduled_impl(&f.state)),
        ErrorCode::UnsupportedInPortable
    );
    assert_eq!(
        code(delete_scheduled_impl(&f.state, "x")),
        ErrorCode::UnsupportedInPortable
    );
    assert_eq!(
        code(mark_scheduled_result_seen_impl(&f.state, "x")),
        ErrorCode::UnsupportedInPortable
    );
    assert!(fake.names(OWN_FOLDER).is_empty());
}

// Decision of 2026-12-02: the next run comes from the Task Scheduler, never from the definition.
#[test]
fn the_next_run_is_read_from_the_task_scheduler() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    let created = create_scheduled_impl(&f.state, &input()).expect("create");
    assert_eq!(created.next_run, None);
    fake.set_next_run(&created.id, "2026-12-03T09:30:00");
    let listed = list_scheduled_impl(&f.state).expect("list");
    assert_eq!(listed[0].next_run.as_deref(), Some("2026-12-03T09:30:00"));
    let updated = update_scheduled_impl(&f.state, &created.id, &input()).expect("update");
    assert_eq!(updated.next_run.as_deref(), Some("2026-12-03T09:30:00"));
}

// Decision of 2026-12-02: the user marks the last result as seen; a newer run is unseen again.
#[test]
fn the_last_result_is_marked_as_seen_until_a_newer_run() {
    use spacewise_cleaner::env::CleanEnv;
    use spacewise_cleaner::scheduled_store::{Outcome, ScheduledStore, TaskResult};
    let mut f = fixture();
    with_double(&mut f.state);
    let created = create_scheduled_impl(&f.state, &input()).expect("create");
    let id = created.id;
    assert_eq!(
        code(mark_scheduled_result_seen_impl(&f.state, &id)),
        ErrorCode::NotFound
    );
    let store = ScheduledStore::new(&CleanEnv::new(f.state.data_dir.root()));
    let run = |started: &str| TaskResult::new(&id, started, TaskMode::ScanOnly, Outcome::Scanned);
    store.write_result(&run("2026-12-02T10:00:00Z")).unwrap();
    let first = get_scheduled_result_impl(&f.state, &id).unwrap().unwrap();
    assert!(!first.seen);
    mark_scheduled_result_seen_impl(&f.state, &id).expect("mark");
    assert!(
        get_scheduled_result_impl(&f.state, &id)
            .unwrap()
            .unwrap()
            .seen
    );
    store.write_result(&run("2026-12-03T10:00:00Z")).unwrap();
    let second = get_scheduled_result_impl(&f.state, &id).unwrap().unwrap();
    assert!(!second.seen);
    assert_eq!(second.result.started_utc, "2026-12-03T10:00:00Z");
    assert_eq!(
        code(mark_scheduled_result_seen_impl(&f.state, "bad id!")),
        ErrorCode::InvalidArgument
    );
}

// REQ-022 of the 0.8.1 review: looking at a run in progress does not mark its result as seen; the
// final one, with the same start, is still new.
#[test]
fn a_started_result_is_never_marked_as_seen() {
    use spacewise_cleaner::scheduled_store::{Outcome, TaskResult};
    let mut f = fixture();
    with_double(&mut f.state);
    let id = create_scheduled_impl(&f.state, &input())
        .expect("create")
        .id;
    let store = store(&f.state);
    let result = |outcome| TaskResult::new(&id, "2026-12-02T10:00:00Z", TaskMode::Clean, outcome);
    let path = store.write_result(&result(Outcome::Started)).unwrap();
    mark_scheduled_result_seen_impl(&f.state, &id).expect("nothing to mark is not an error");
    let seen = || {
        get_scheduled_result_impl(&f.state, &id)
            .unwrap()
            .unwrap()
            .seen
    };
    assert!(!seen());

    store
        .rewrite_result(&path, &result(Outcome::Scanned))
        .unwrap();
    assert!(!seen(), "the final result of that run was never shown");
    mark_scheduled_result_seen_impl(&f.state, &id).expect("mark");
    assert!(seen());
}

// REQ-018 of the 0.8.1 review: the portable copy counts as broken its own tasks that another copy
// took over, and not the tasks of that copy.
#[test]
fn the_portable_copy_counts_its_tasks_that_run_another_cli() {
    const OTHER: &str = r"D:\Tools\Spacewise\spacewise-cli.exe";
    let fake = FakeScheduler::new();
    let owned = std::collections::BTreeSet::from(["mine".to_owned()]);
    let stale = |exists: bool| {
        count_stale(&fake.list().unwrap(), Some(Path::new(CLI)), &owned, &|_| {
            exists
        })
    };
    fake.plant(OWN_FOLDER, &weekly("mine", CLI));
    fake.plant(OWN_FOLDER, &weekly("theirs", OTHER));
    assert_eq!(stale(true), 0);
    fake.plant(OWN_FOLDER, &weekly("mine", OTHER));
    assert_eq!(stale(true), 1, "it exists, but it is not this copy");
    // A moved folder: the CLI they point at is gone.
    assert_eq!(stale(false), 2);
}

// REQ-070: at start-up an old CLI path is corrected and a foreign task is not touched.
#[test]
fn startup_corrects_the_cli_path_and_ignores_foreign_tasks() {
    let fake = FakeScheduler::new();
    let (_dir, tasks) = tasks_of(&["vieja"]);
    fake.plant(OWN_FOLDER, &weekly("vieja", OLD_CLI));
    // Another copy of the same user (its id is not in this tasks.json).
    fake.plant(OWN_FOLDER, &weekly("portable", OLD_CLI));
    fake.plant("Otra", &weekly("ajena", OLD_CLI));

    let report = correct_at_startup(&fake, Some(Path::new(CLI)), &tasks).expect("report");
    assert_eq!(report.corrected, vec!["vieja".to_owned()]);
    assert_eq!(report.foreign, vec!["portable".to_owned()]);
    assert_eq!(
        fake.get("portable").unwrap().unwrap().command,
        PathBuf::from(OLD_CLI)
    );
    assert_eq!(
        fake.get("vieja").unwrap().unwrap().command,
        PathBuf::from(CLI)
    );
    assert!(fake.raw("Otra", "ajena").unwrap().contains("Spacewise-old"));
}

// A failure at start-up (or no CLI) is only logged: the function returns and the app starts.
#[test]
fn startup_without_cli_or_with_a_bad_path_does_not_fail() {
    let fake = FakeScheduler::new();
    let (_dir, tasks) = tasks_of(&[]);
    assert!(correct_at_startup(&fake, None, &tasks).is_none());
    assert!(correct_at_startup(&fake, Some(Path::new("relativa.exe")), &tasks).is_none());
}

// ---- T23 B2: the installed CLI comes from `InstallLocation`, never from the running exe ----

/// Probe double: final paths are looked up in a map (a junction maps to its target), anything
/// else cannot be opened.
struct FakeProbe {
    location: Option<String>,
    exe_dir: PathBuf,
    finals: Vec<(PathBuf, PathBuf)>,
    files: Vec<PathBuf>,
    /// Answer of `closed_to_others` for every path.
    closed: bool,
}

impl crate::scheduled_ipc::InstallProbe for FakeProbe {
    fn install_location(&self) -> Option<String> {
        self.location.clone()
    }
    fn exe_dir(&self) -> Option<PathBuf> {
        Some(self.exe_dir.clone())
    }
    fn final_path(&self, dir: &Path) -> Option<PathBuf> {
        self.finals
            .iter()
            .find(|(from, _)| from == dir)
            .map(|(_, to)| to.clone())
    }
    fn is_file(&self, path: &Path) -> bool {
        self.files.iter().any(|f| f == path)
    }
    fn closed_to_others(&self, _path: &Path) -> bool {
        self.closed
    }
}

const INSTALLED_DIR: &str = r"C:\Users\usuario\AppData\Local\Spacewise";

fn installed_probe() -> FakeProbe {
    FakeProbe {
        location: Some(format!("\"{INSTALLED_DIR}\"")),
        exe_dir: PathBuf::from(INSTALLED_DIR),
        finals: vec![(
            PathBuf::from(INSTALLED_DIR),
            PathBuf::from(format!(r"\\?\{INSTALLED_DIR}")),
        )],
        files: vec![Path::new(INSTALLED_DIR).join("spacewise-cli.exe")],
        closed: true,
    }
}

#[test]
fn installed_cli_comes_from_install_location_when_the_exe_runs_there() {
    let cli = crate::scheduled_ipc::installed_cli_with(&installed_probe());
    assert_eq!(
        cli,
        Some(Path::new(INSTALLED_DIR).join("spacewise-cli.exe"))
    );

    // Trailing separator and another case in the registry, a junction for the exe folder.
    let mut probe = installed_probe();
    probe.location = Some(format!("\"{}\\\"", INSTALLED_DIR.to_uppercase()));
    let upper = PathBuf::from(INSTALLED_DIR.to_uppercase());
    probe.finals.push((
        upper.clone(),
        PathBuf::from(format!(r"\\?\{INSTALLED_DIR}")),
    ));
    probe.files.push(upper.join("spacewise-cli.exe"));
    probe.exe_dir = PathBuf::from(r"C:\Atajo\Spacewise");
    probe.finals.push((
        PathBuf::from(r"C:\Atajo\Spacewise"),
        PathBuf::from(format!(r"\\?\{INSTALLED_DIR}\")),
    ));
    // The action is the final folder, not the raw registry text (T23 C2).
    assert_eq!(
        crate::scheduled_ipc::installed_cli_with(&probe),
        Some(Path::new(INSTALLED_DIR).join("spacewise-cli.exe"))
    );
}

#[test]
fn an_install_folder_that_others_can_write_gets_no_cli() {
    let mut probe = installed_probe();
    probe.closed = false;
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
}

// ---- T23 C1 and C2 over the real file system and the real ACL check ----

/// Real folder checks with a fake registry: `InstallLocation` and the exe folder are given.
struct RealFsProbe {
    location: PathBuf,
    exe_dir: PathBuf,
}

impl crate::scheduled_ipc::InstallProbe for RealFsProbe {
    fn install_location(&self) -> Option<String> {
        Some(format!("\"{}\"", self.location.display()))
    }
    fn exe_dir(&self) -> Option<PathBuf> {
        Some(self.exe_dir.clone())
    }
    fn final_path(&self, dir: &Path) -> Option<PathBuf> {
        crate::scheduled_ipc::SystemInstall.final_path(dir)
    }
    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }
    fn closed_to_others(&self, path: &Path) -> bool {
        crate::scheduled_ipc::SystemInstall.closed_to_others(path)
    }
}

/// `icacls` with explicit SIDs (`*S-1-...`), so no account name is needed.
fn icacls(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("icacls")
        .arg(dir)
        .args(args)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("icacls");
    assert!(status.success(), "icacls {args:?}");
}

/// A folder with a CLI inside, its DACL protected and limited to the user, SYSTEM and
/// Administrators.
fn closed_install(tree: &spacewise_testkit::tree::SyntheticTree, rel: &str) -> PathBuf {
    let dir = tree.dir(rel).expect("dir");
    tree.file(&format!(r"{rel}\spacewise-cli.exe"), b"MZ")
        .expect("cli");
    let me = spacewise_cleaner::ffi::mutex::current_user_sid().expect("sid");
    icacls(
        &dir,
        &[
            "/inheritance:r",
            "/grant:r",
            &format!("*{me}:(OI)(CI)F"),
            "/grant",
            "*S-1-5-18:(OI)(CI)F",
            "/grant",
            "*S-1-5-32-544:(OI)(CI)F",
        ],
    );
    dir
}

// C1: the folder lets `Authenticated Users` modify; with its own DACL it is accepted.
#[test]
fn only_a_folder_closed_to_other_accounts_gets_a_cli() {
    let tree = spacewise_testkit::tree::SyntheticTree::new().expect("tree");
    let dir = closed_install(&tree, r"Apps\Spacewise");
    let probe = RealFsProbe {
        location: dir.clone(),
        exe_dir: dir.clone(),
    };
    let cli = crate::scheduled_ipc::installed_cli_with(&probe).expect("closed folder is accepted");
    assert!(cli.ends_with("spacewise-cli.exe"));

    icacls(&dir, &["/grant", "*S-1-5-11:(OI)(CI)M"]);
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
}

// C1: the folder is closed but the CLI itself is writable by `Authenticated Users`.
#[test]
fn a_cli_that_others_can_write_gets_no_cli() {
    let tree = spacewise_testkit::tree::SyntheticTree::new().expect("tree");
    let dir = closed_install(&tree, r"Apps\Spacewise");
    let probe = RealFsProbe {
        location: dir.clone(),
        exe_dir: dir.clone(),
    };
    assert!(crate::scheduled_ipc::installed_cli_with(&probe).is_some());
    icacls(&dir.join("spacewise-cli.exe"), &["/grant", "*S-1-5-11:M"]);
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
}

// C2: `InstallLocation` goes through a junction; the task stores the final path.
#[test]
fn install_location_through_a_junction_stores_the_final_path() {
    let tree = spacewise_testkit::tree::SyntheticTree::new().expect("tree");
    let real = closed_install(&tree, r"Real\Spacewise");
    let link = tree.junction("Atajo", &real).expect("junction");
    let probe = RealFsProbe {
        location: link.clone(),
        exe_dir: real.clone(),
    };
    let cli = crate::scheduled_ipc::installed_cli_with(&probe).expect("junction resolves");
    let expected = std::fs::canonicalize(&real).expect("canonical");
    let expected = PathBuf::from(
        expected
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_owned(),
    )
    .join("spacewise-cli.exe");
    assert_eq!(cli, expected);
    assert!(!cli.starts_with(&link));
    assert!(!cli.to_string_lossy().starts_with(r"\\?\"));
}

#[test]
fn an_exe_outside_install_location_gets_no_cli() {
    // A portable or copied app next to its own `spacewise-cli.exe`.
    let mut probe = installed_probe();
    let copy = PathBuf::from(r"C:\Users\usuario\Downloads\Spacewise");
    probe.exe_dir = copy.clone();
    probe.finals.push((copy.clone(), copy.clone()));
    probe.files.push(copy.join("spacewise-cli.exe"));
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
}

#[test]
fn without_the_uninstall_key_there_is_no_cli() {
    let mut probe = installed_probe();
    probe.location = None;
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
    probe.location = Some("\"\"".to_owned());
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
}

#[test]
fn an_unopenable_folder_or_a_missing_cli_gets_no_cli() {
    let mut probe = installed_probe();
    probe.files.clear();
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
    let mut probe = installed_probe();
    probe.finals.clear();
    assert_eq!(crate::scheduled_ipc::installed_cli_with(&probe), None);
}

// Without the installed CLI nothing is corrected at start-up and the commands are refused.
#[test]
fn a_portable_copy_corrects_nothing_and_is_unsupported() {
    let fake = FakeScheduler::new();
    fake.plant(OWN_FOLDER, &weekly("vieja", OLD_CLI));
    let mut probe = installed_probe();
    probe.exe_dir = PathBuf::from(r"D:\Portable");
    probe
        .finals
        .push((PathBuf::from(r"D:\Portable"), PathBuf::from(r"D:\Portable")));
    let cli = crate::scheduled_ipc::installed_cli_with(&probe);
    assert!(correct_at_startup(&fake, cli.as_deref(), &tasks_of(&["vieja"]).1).is_none());
    assert!(
        fake.raw(OWN_FOLDER, "vieja")
            .unwrap()
            .contains("Spacewise-old")
    );
}

// ---- T23 B5: the start-up correction waits for the write lock of the IPC commands ----

#[test]
fn startup_correction_waits_for_the_write_lock() {
    let fake = Arc::new(FakeScheduler::new());
    fake.plant(OWN_FOLDER, &weekly("vieja", OLD_CLI));
    let (_dir, tasks) = tasks_of(&["vieja"]);
    let guard = crate::scheduled_ipc::lock_writes();
    let worker = {
        let fake = Arc::clone(&fake);
        std::thread::spawn(move || correct_at_startup(fake.as_ref(), Some(Path::new(CLI)), &tasks))
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        fake.raw(OWN_FOLDER, "vieja")
            .unwrap()
            .contains("Spacewise-old"),
        "the correction ran while the lock was held"
    );
    drop(guard);
    let report = worker.join().unwrap().expect("report");
    assert_eq!(report.corrected, vec!["vieja".to_owned()]);
}

// The real probe opens a folder and returns its final path; a missing folder gives `None`.
#[test]
fn system_probe_reads_the_final_path_of_a_folder() {
    use crate::scheduled_ipc::{InstallProbe, SystemInstall};
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("Carpeta Instalada");
    std::fs::create_dir(&inner).unwrap();
    let found = SystemInstall.final_path(&inner).expect("final path");
    assert!(found.to_string_lossy().starts_with(r"\\?\"), "{found:?}");
    assert!(found.ends_with("Carpeta Instalada"), "{found:?}");
    assert!(SystemInstall.final_path(&inner.join("no-existe")).is_none());
}
