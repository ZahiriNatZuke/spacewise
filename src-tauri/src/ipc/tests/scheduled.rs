//! T22 (IPC part): the scheduled-task commands over the in-memory double of `TaskScheduler`
//! (REQ-057, REQ-067, REQ-068, REQ-070, REQ-071, REQ-072). The real Task Scheduler is never
//! touched.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use spacewise_cleaner::scheduled_store::{Brake, TaskMode};
use spacewise_scheduler::fake::FakeScheduler;
use spacewise_scheduler::{
    InstancesPolicy, LogonType, RunLevel, SPACEWISE_FOLDER, Schedule, TaskDefinition,
    TaskScheduler, Weekday,
};

use super::fixture;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::scheduled_ipc::{
    ScheduleDto, ScheduledInput, WeekdayDto, correct_at_startup, create_scheduled_impl,
    delete_scheduled_impl, get_scheduled_result_impl, list_scheduled_impl, update_scheduled_impl,
};
use crate::state::AppState;

const CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe";
const OLD_CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise-old\spacewise-cli.exe";

fn with_double(state: &mut AppState) -> Arc<FakeScheduler> {
    let fake = Arc::new(FakeScheduler::new());
    state.scheduler = Arc::clone(&fake) as Arc<dyn TaskScheduler + Send + Sync>;
    state.cli_path = Some(PathBuf::from(CLI));
    fake
}

fn input() -> ScheduledInput {
    ScheduledInput {
        drive: "c".to_owned(),
        mode: TaskMode::default(),
        rules: vec!["crashdumps".to_owned()],
        brake: Brake::default(),
        preview_bytes: BTreeMap::new(),
        schedule: ScheduleDto::Daily {
            hour: 9,
            minute: 30,
        },
    }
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
// the full Windows definition pointing at the installed CLI with only `--task <id>`.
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
    assert_eq!(registered.arguments, format!("--task {}", created.id));
    assert_eq!(registered.logon_type, LogonType::InteractiveToken);
    assert_eq!(registered.run_level, RunLevel::LeastPrivilege);
    assert_eq!(registered.multiple_instances, InstancesPolicy::IgnoreNew);
    assert!(registered.hidden && registered.start_when_available);
    assert_eq!(fake.names(SPACEWISE_FOLDER), vec![created.id.clone()]);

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
    assert!(fake.names(SPACEWISE_FOLDER).is_empty());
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
    changed.schedule = ScheduleDto::Daily {
        hour: 22,
        minute: 15,
    };
    let updated = update_scheduled_impl(&f.state, &created.id, &changed).expect("update");
    assert_eq!(updated.id, created.id);
    assert_eq!(updated.mode, TaskMode::Clean);
    assert_eq!(updated.target, r"D:\");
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

// REQ-072: deleting removes the Windows task and the definition, and leaves foreign tasks.
#[test]
fn delete_removes_both_halves_and_leaves_foreign_tasks() {
    let mut f = fixture();
    let fake = with_double(&mut f.state);
    fake.plant("Otra", &weekly("ajena", CLI));
    let created = create_scheduled_impl(&f.state, &input()).expect("create");

    delete_scheduled_impl(&f.state, &created.id).expect("delete");
    assert!(fake.names(SPACEWISE_FOLDER).is_empty());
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
    assert!(fake.names(SPACEWISE_FOLDER).is_empty());
}

// REQ-070: at start-up an old CLI path is corrected and a foreign task is not touched.
#[test]
fn startup_corrects_the_cli_path_and_ignores_foreign_tasks() {
    let fake = FakeScheduler::new();
    fake.plant(SPACEWISE_FOLDER, &weekly("vieja", OLD_CLI));
    fake.plant("Otra", &weekly("ajena", OLD_CLI));

    let report = correct_at_startup(&fake, Some(Path::new(CLI))).expect("report");
    assert_eq!(report.corrected, vec!["vieja".to_owned()]);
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
    assert!(correct_at_startup(&fake, None).is_none());
    assert!(correct_at_startup(&fake, Some(Path::new("relativa.exe"))).is_none());
}
