#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Logic tests against the in-memory double of `TaskScheduler`.

use spacewise_scheduler::fake::FakeScheduler;
use spacewise_scheduler::{
    InstancesPolicy, LogonType, RunLevel, SPACEWISE_FOLDER, Schedule, TaskDefinition,
    TaskScheduler, Weekday, correct_cli_paths, remove_all, validate_cli_path, validate_id, xml,
};
use std::path::Path;

const CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe";
const OLD_CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise-old\spacewise-cli.exe";

fn daily(id: &str, cli: &str) -> TaskDefinition {
    TaskDefinition::new(
        id,
        Path::new(cli),
        Schedule::Daily {
            hour: 9,
            minute: 30,
        },
    )
    .unwrap()
}

/// REQ-067: the fixed definition carries every required setting.
#[test]
fn definition_has_the_full_required_shape() {
    let d = daily("weekly-scan", CLI);
    assert_eq!(d.logon_type, LogonType::InteractiveToken);
    assert_eq!(d.run_level, RunLevel::LeastPrivilege);
    assert!(d.start_when_available);
    assert_eq!(d.multiple_instances, InstancesPolicy::IgnoreNew);
    assert_eq!(d.execution_time_limit, "PT2H");
    assert!(d.disallow_start_if_on_batteries && d.stop_if_going_on_batteries);
    assert!(d.hidden);
    assert_eq!(d.command, Path::new(CLI));
    assert_eq!(d.arguments, "--task weekly-scan");
}

/// REQ-067: the rendered XML states each setting (no S4U, no password, no schtasks line).
#[test]
fn rendered_xml_states_every_setting() {
    let text = xml::render(&daily("t1", CLI));
    for needle in [
        "<LogonType>InteractiveToken</LogonType>",
        "<RunLevel>LeastPrivilege</RunLevel>",
        "<StartWhenAvailable>true</StartWhenAvailable>",
        "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
        "<ExecutionTimeLimit>PT2H</ExecutionTimeLimit>",
        "<DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>",
        "<StopIfGoingOnBatteries>true</StopIfGoingOnBatteries>",
        "<Hidden>true</Hidden>",
        "<Arguments>--task t1</Arguments>",
        "T09:30:00",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
    assert!(!text.contains("S4U") && !text.contains("<Password"));
}

/// REQ-067: definitions survive render and parse, daily and weekly.
#[test]
fn xml_roundtrip_daily_and_weekly() {
    let d = daily("a_b-1", CLI);
    assert_eq!(xml::parse("a_b-1", &xml::render(&d)).unwrap(), d);
    let w = TaskDefinition::new(
        "w1",
        Path::new(CLI),
        Schedule::Weekly {
            days: vec![Weekday::Friday, Weekday::Monday],
            hour: 23,
            minute: 5,
        },
    )
    .unwrap();
    let back = xml::parse("w1", &xml::render(&w)).unwrap();
    assert_eq!(
        back.schedule,
        Schedule::Weekly {
            days: vec![Weekday::Monday, Weekday::Friday],
            hour: 23,
            minute: 5
        }
    );
}

/// REQ-067: a path with XML metacharacters is escaped and read back identically.
#[test]
fn command_is_xml_escaped() {
    let cli = r"C:\Users\usuario\A&B 'x'\spacewise-cli.exe";
    let d = daily("t1", cli);
    let text = xml::render(&d);
    assert!(text.contains("A&amp;B &apos;x&apos;"));
    assert_eq!(xml::parse("t1", &text).unwrap().command, Path::new(cli));
}

/// REQ-067 / REQ-070: ids, paths and times are validated before reaching the Scheduler.
#[test]
fn invalid_inputs_are_rejected() {
    for id in ["", "a b", "a;b", "..", "a\"b", &"x".repeat(65), "ñ"] {
        assert!(validate_id(id).is_err(), "{id:?}");
    }
    for path in [
        r"spacewise-cli.exe",
        r"\\server\share\spacewise-cli.exe",
        r"C:\x\..\y\spacewise-cli.exe",
        r"C:\x\other.exe",
        r"C:\x\spacewise-cli.exe --evil",
        "C:\\x\\spacewise-cli.exe\"",
    ] {
        assert!(validate_cli_path(Path::new(path)).is_err(), "{path}");
    }
    let c = Path::new(CLI);
    assert!(
        TaskDefinition::new(
            "t",
            c,
            Schedule::Daily {
                hour: 24,
                minute: 0
            }
        )
        .is_err()
    );
    assert!(
        TaskDefinition::new(
            "t",
            c,
            Schedule::Daily {
                hour: 0,
                minute: 60
            }
        )
        .is_err()
    );
    let none = Schedule::Weekly {
        days: vec![],
        hour: 1,
        minute: 1,
    };
    assert!(TaskDefinition::new("t", c, none).is_err());
}

/// REQ-067: upsert replaces, get/list/delete behave.
#[test]
fn upsert_get_list_delete() {
    let s = FakeScheduler::new();
    s.upsert(&daily("a", CLI)).unwrap();
    s.upsert(&daily("b", CLI)).unwrap();
    let changed =
        TaskDefinition::new("a", Path::new(CLI), Schedule::Daily { hour: 1, minute: 2 }).unwrap();
    s.upsert(&changed).unwrap();
    assert_eq!(s.get("a").unwrap().unwrap(), changed);
    assert_eq!(s.list().unwrap().len(), 2);
    assert!(s.delete("a").unwrap());
    assert!(!s.delete("a").unwrap());
    assert!(s.get("a").unwrap().is_none());
}

/// REQ-070: an old CLI path is corrected; a task already right is left alone.
#[test]
fn old_cli_path_is_corrected() {
    let s = FakeScheduler::new();
    s.upsert(&daily("old", OLD_CLI)).unwrap();
    s.upsert(&daily("fine", CLI)).unwrap();
    let report = correct_cli_paths(&s, Path::new(CLI)).unwrap();
    assert_eq!(report.corrected, vec!["old"]);
    assert_eq!(report.unchanged, vec!["fine"]);
    assert_eq!(s.get("old").unwrap().unwrap().command, Path::new(CLI));
    let again = correct_cli_paths(&s, Path::new(CLI)).unwrap();
    assert!(again.corrected.is_empty());
}

/// REQ-070: path comparison ignores case and slash style.
#[test]
fn path_comparison_is_case_and_slash_insensitive() {
    let s = FakeScheduler::new();
    s.upsert(&daily("t", CLI)).unwrap();
    let alt = CLI.to_uppercase().replace('\\', "/");
    let report = correct_cli_paths(&s, Path::new(&alt)).unwrap();
    assert!(report.corrected.is_empty());
}

/// REQ-070: tasks outside `\Spacewise\` are never touched by the correction.
#[test]
fn foreign_tasks_are_not_touched_by_correction() {
    let s = FakeScheduler::new();
    s.upsert(&daily("mine", OLD_CLI)).unwrap();
    s.plant_raw("Microsoft", "Foreign", "<Task>whatever</Task>");
    s.plant("OtherFolder", &daily("lookalike", OLD_CLI));
    let before = (
        s.raw("Microsoft", "Foreign"),
        s.raw("OtherFolder", "lookalike"),
    );
    correct_cli_paths(&s, Path::new(CLI)).unwrap();
    assert_eq!(
        (
            s.raw("Microsoft", "Foreign"),
            s.raw("OtherFolder", "lookalike")
        ),
        before
    );
}

/// REQ-070: an unreadable task is reported and left as is, and a bad installed path is refused.
#[test]
fn unreadable_tasks_are_reported_not_rewritten() {
    let s = FakeScheduler::new();
    s.plant_raw(SPACEWISE_FOLDER, "weird", "<Task>not ours</Task>");
    let report = correct_cli_paths(&s, Path::new(CLI)).unwrap();
    assert_eq!(report.unreadable.len(), 1);
    assert_eq!(
        s.raw(SPACEWISE_FOLDER, "weird").unwrap(),
        "<Task>not ours</Task>"
    );
    assert!(correct_cli_paths(&s, Path::new("relative.exe")).is_err());
}

/// REQ-072: `remove_all` deletes only the Spacewise folder and its tasks.
#[test]
fn remove_all_only_touches_the_spacewise_folder() {
    let s = FakeScheduler::new();
    s.upsert(&daily("a", CLI)).unwrap();
    s.upsert(&daily("b", CLI)).unwrap();
    s.plant("Other", &daily("keep", CLI));
    s.plant_raw("Microsoft", "Foreign", "<Task/>");
    assert_eq!(remove_all(&s).unwrap(), 2);
    assert!(!s.has_folder(SPACEWISE_FOLDER));
    assert_eq!(s.names("Other"), vec!["keep"]);
    assert_eq!(s.names("Microsoft"), vec!["Foreign"]);
}

/// REQ-072: `remove_all` with nothing registered is a no-op, not an error.
#[test]
fn remove_all_without_folder_is_ok() {
    assert_eq!(remove_all(&FakeScheduler::new()).unwrap(), 0);
}

/// REQ-067: Windows omits settings equal to the schema default; reading back still yields the
/// full definition.
#[test]
fn parse_accepts_windows_omitted_defaults() {
    let d = daily("t1", CLI);
    let text = xml::render(&d)
        .replace("<RunLevel>LeastPrivilege</RunLevel>", "")
        .replace(
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            "",
        )
        .replace(
            "<DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>",
            "",
        )
        .replace("<StopIfGoingOnBatteries>true</StopIfGoingOnBatteries>", "");
    assert_eq!(xml::parse("t1", &text).unwrap(), d);
}

/// REQ-067: a task that is not ours (another run level or logon type) is reported unreadable.
#[test]
fn parse_rejects_foreign_principals() {
    let text = xml::render(&daily("t1", CLI)).replace("LeastPrivilege", "HighestAvailable");
    assert!(xml::parse("t1", &text).is_err());
    let text = xml::render(&daily("t1", CLI)).replace("InteractiveToken", "S4U");
    assert!(xml::parse("t1", &text).is_err());
}
