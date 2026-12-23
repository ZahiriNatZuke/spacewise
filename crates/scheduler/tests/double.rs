#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Logic tests against the in-memory double of `TaskScheduler`.

use spacewise_scheduler::fake::{FAKE_USER_SID, FakeScheduler, OTHER_USER_SID, OWN_FOLDER};
use spacewise_scheduler::{
    InstancesPolicy, LogonType, RemoveReport, RunLevel, SPACEWISE_FOLDER, Schedule, TaskDefinition,
    TaskScheduler, Weekday, correct_cli_paths, remove_own, validate_cli_path, validate_id, xml,
};
use std::collections::BTreeSet;
use std::path::Path;

const CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe";
const OLD_CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise-old\spacewise-cli.exe";

/// The XML as Windows stores it for the fake's user.
fn registered(d: &TaskDefinition) -> String {
    xml::as_registered(&xml::render(d), FAKE_USER_SID)
}

fn other_users_folder() -> String {
    format!("{SPACEWISE_FOLDER}\\{OTHER_USER_SID}")
}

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
    assert_eq!(d.arguments, "clean --task weekly-scan");
}

/// REQ-067: the rendered XML states each setting (no S4U, no password, no schtasks line).
#[test]
fn rendered_xml_states_every_setting() {
    let text = registered(&daily("t1", CLI));
    for needle in [
        "<LogonType>InteractiveToken</LogonType>",
        "<RunLevel>LeastPrivilege</RunLevel>",
        "<StartWhenAvailable>true</StartWhenAvailable>",
        "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
        "<ExecutionTimeLimit>PT2H</ExecutionTimeLimit>",
        "<DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>",
        "<StopIfGoingOnBatteries>true</StopIfGoingOnBatteries>",
        "<Hidden>true</Hidden>",
        "<Arguments>clean --task t1</Arguments>",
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
    assert_eq!(
        xml::parse("a_b-1", &registered(&d), FAKE_USER_SID).unwrap(),
        d
    );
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
    let back = xml::parse("w1", &registered(&w), FAKE_USER_SID).unwrap();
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
    let text = registered(&d);
    assert!(text.contains("A&amp;B &apos;x&apos;"));
    assert_eq!(
        xml::parse("t1", &text, FAKE_USER_SID).unwrap().command,
        Path::new(cli)
    );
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

fn id_set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

/// Ids of this copy's `tasks.json` in the correction tests.
const OWNED: &[&str] = &[
    "old", "fine", "t", "mine", "a", "b", "c", "planted", "weird",
];

/// REQ-018 of the 0.8.1 review: the task of a portable copy of the same user is neither rewritten
/// nor deleted; the own ones go by their CLI or by their id, and the folder stays with the rest.
#[test]
fn the_tasks_of_another_copy_stay() {
    const PORTABLE: &str = r"D:\Tools\Spacewise\spacewise-cli.exe";
    let s = FakeScheduler::new();
    s.upsert(&daily("theirs", PORTABLE)).unwrap();
    s.upsert(&daily("moved", OLD_CLI)).unwrap();
    s.upsert(&daily("forgotten", CLI)).unwrap();
    s.plant_raw(OWN_FOLDER, "weird", "<Task>not ours</Task>");
    let theirs = s.raw(OWN_FOLDER, "theirs");

    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(&["moved"])).unwrap();
    assert_eq!(report.corrected, vec!["moved"]);
    assert_eq!(report.foreign, vec!["theirs"]);
    assert_eq!(s.raw(OWN_FOLDER, "theirs"), theirs);

    s.upsert(&daily("moved", OLD_CLI)).unwrap();
    // The final path of the CLI, as the uninstaller resolves it.
    let own = format!(r"\\?\{CLI}");
    let removed = remove_own(&s, Some(Path::new(&own)), &id_set(&["moved"])).unwrap();
    assert_eq!(removed.deleted, 2);
    assert!(removed.failed.is_empty(), "{removed:?}");
    assert_eq!(removed.warnings.len(), 1, "{removed:?}");
    assert_eq!(s.names(OWN_FOLDER), vec!["theirs", "weird"]);
    assert_eq!(s.raw(OWN_FOLDER, "theirs"), theirs);
}

/// REQ-070: an old CLI path is corrected; a task already right is left alone.
#[test]
fn old_cli_path_is_corrected() {
    let s = FakeScheduler::new();
    s.upsert(&daily("old", OLD_CLI)).unwrap();
    s.upsert(&daily("fine", CLI)).unwrap();
    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert_eq!(report.corrected, vec!["old"]);
    assert_eq!(report.unchanged, vec!["fine"]);
    assert_eq!(s.get("old").unwrap().unwrap().command, Path::new(CLI));
    let again = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert!(again.corrected.is_empty());
}

/// REQ-070: path comparison ignores case and slash style.
#[test]
fn path_comparison_is_case_and_slash_insensitive() {
    let s = FakeScheduler::new();
    s.upsert(&daily("t", CLI)).unwrap();
    let alt = CLI.to_uppercase().replace('\\', "/");
    let report = correct_cli_paths(&s, Path::new(&alt), &id_set(OWNED)).unwrap();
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
    correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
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
    s.plant_raw(OWN_FOLDER, "weird", "<Task>not ours</Task>");
    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert_eq!(report.unreadable.len(), 1);
    assert_eq!(s.raw(OWN_FOLDER, "weird").unwrap(), "<Task>not ours</Task>");
    assert!(correct_cli_paths(&s, Path::new("relative.exe"), &id_set(OWNED)).is_err());
}

/// REQ-072: `remove_all` deletes only the Spacewise folder and its tasks.
#[test]
fn remove_all_only_touches_the_spacewise_folder() {
    let s = FakeScheduler::new();
    s.upsert(&daily("a", CLI)).unwrap();
    s.upsert(&daily("b", CLI)).unwrap();
    s.plant("Other", &daily("keep", CLI));
    s.plant_raw("Microsoft", "Foreign", "<Task/>");
    assert_eq!(
        remove_own(&s, Some(Path::new(CLI)), &id_set(&[]))
            .unwrap()
            .deleted,
        2
    );
    assert!(!s.has_folder(OWN_FOLDER));
    assert_eq!(s.names("Other"), vec!["keep"]);
    assert_eq!(s.names("Microsoft"), vec!["Foreign"]);
}

/// REQ-072: `remove_all` with nothing registered is a no-op, not an error.
#[test]
fn remove_all_without_folder_is_ok() {
    assert_eq!(
        remove_own(&FakeScheduler::new(), None, &id_set(&[])).unwrap(),
        RemoveReport::default()
    );
}

/// REQ-067: Windows omits settings equal to the schema default; reading back still yields the
/// full definition.
#[test]
fn parse_accepts_windows_omitted_defaults() {
    let d = daily("t1", CLI);
    let text = registered(&d)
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
    assert_eq!(xml::parse("t1", &text, FAKE_USER_SID).unwrap(), d);
}

/// REQ-067: a task that is not ours (another run level or logon type) is reported unreadable.
#[test]
fn parse_rejects_foreign_principals() {
    let text = registered(&daily("t1", CLI)).replace("LeastPrivilege", "HighestAvailable");
    assert!(xml::parse("t1", &text, FAKE_USER_SID).is_err());
    let text = registered(&daily("t1", CLI)).replace("InteractiveToken", "S4U");
    assert!(xml::parse("t1", &text, FAKE_USER_SID).is_err());
}

/// T23 B1: the action is the `clean` subcommand with the task id, and nothing else.
#[test]
fn action_runs_the_clean_subcommand() {
    let d = daily("t1", CLI);
    assert_eq!(d.arguments, spacewise_scheduler::task_arguments("t1"));
    let old_shape = registered(&d).replace("clean --task t1", "--task t1");
    assert!(xml::parse("t1", &old_shape, FAKE_USER_SID).is_err());
}

/// T23 B3: a task whose principal is another user, or has none, is not ours.
#[test]
fn parse_rejects_another_users_task() {
    let d = daily("t1", CLI);
    let theirs = xml::as_registered(&xml::render(&d), OTHER_USER_SID);
    assert!(xml::parse("t1", &theirs, FAKE_USER_SID).is_err());
    assert!(xml::parse("t1", &xml::render(&d), FAKE_USER_SID).is_err());
    // Case of the SID text does not matter.
    let lower = xml::as_registered(&xml::render(&d), &FAKE_USER_SID.to_lowercase());
    assert_eq!(xml::parse("t1", &lower, FAKE_USER_SID).unwrap(), d);
}

/// T23 B3: list, correction and remove_all work only in the user's folder; other users' tasks in
/// `\Spacewise\<their SID>\` stay as they are, and the shared folder staying is a warning.
#[test]
fn other_users_folders_are_never_touched() {
    let s = FakeScheduler::new();
    s.upsert(&daily("mine", OLD_CLI)).unwrap();
    let theirs = other_users_folder();
    s.plant_as(&theirs, &daily("theirs", OLD_CLI), OTHER_USER_SID);
    let before = s.raw(&theirs, "theirs");

    let ids: Vec<String> = s.list().unwrap().into_iter().map(|e| e.id).collect();
    assert_eq!(ids, vec!["mine"]);
    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert_eq!(report.corrected, vec!["mine"]);
    assert_eq!(s.raw(&theirs, "theirs"), before);

    let removed = remove_own(&s, Some(Path::new(CLI)), &id_set(&[])).unwrap();
    assert_eq!(removed.deleted, 1);
    assert!(removed.failed.is_empty());
    assert_eq!(removed.warnings.len(), 1, "{removed:?}");
    assert!(!s.has_folder(OWN_FOLDER));
    assert_eq!(s.raw(&theirs, "theirs"), before);
}

/// T23 B3: another user's task planted in the user's own folder is reported, never rewritten.
#[test]
fn a_foreign_principal_in_the_own_folder_is_not_rewritten() {
    let s = FakeScheduler::new();
    s.plant_as(OWN_FOLDER, &daily("planted", OLD_CLI), OTHER_USER_SID);
    let before = s.raw(OWN_FOLDER, "planted");
    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert_eq!(report.unreadable.len(), 1);
    assert!(report.corrected.is_empty());
    assert_eq!(s.raw(OWN_FOLDER, "planted"), before);
}

/// T23 B4: a failing rewrite goes to `failed` and the next tasks are still corrected.
#[test]
fn correction_continues_after_a_failure() {
    let s = FakeScheduler::new();
    for id in ["a", "b", "c"] {
        s.upsert(&daily(id, OLD_CLI)).unwrap();
    }
    s.fail_on("b");
    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert_eq!(report.corrected, vec!["a", "c"]);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "b");
    assert_eq!(s.get("b").unwrap().unwrap().command, Path::new(OLD_CLI));
}

/// T23 B4: a task that cannot be deleted goes to `failed`, the others are deleted.
#[test]
fn remove_all_continues_after_a_failure() {
    let s = FakeScheduler::new();
    for id in ["a", "b", "c"] {
        s.upsert(&daily(id, CLI)).unwrap();
    }
    s.fail_on("b");
    let report = remove_own(&s, Some(Path::new(CLI)), &id_set(&[])).unwrap();
    assert_eq!(report.deleted, 2);
    assert!(report.failed.iter().any(|(id, _)| id == "b"));
    assert_eq!(s.names(OWN_FOLDER), vec!["b"]);
}

/// T23 B6: the correction rebuilds the fixed definition; a field changed by hand goes back.
#[test]
fn correction_rebuilds_the_fixed_definition() {
    let s = FakeScheduler::new();
    let tampered = registered(&daily("t", OLD_CLI))
        .replace("<Hidden>true</Hidden>", "<Hidden>false</Hidden>")
        .replace(
            "<ExecutionTimeLimit>PT2H</ExecutionTimeLimit>",
            "<ExecutionTimeLimit>PT72H</ExecutionTimeLimit>",
        )
        .replace(
            "<StartWhenAvailable>true</StartWhenAvailable>",
            "<StartWhenAvailable>false</StartWhenAvailable>",
        );
    s.plant_raw(OWN_FOLDER, "t", &tampered);
    let report = correct_cli_paths(&s, Path::new(CLI), &id_set(OWNED)).unwrap();
    assert_eq!(report.corrected, vec!["t"]);
    assert_eq!(s.get("t").unwrap().unwrap(), daily("t", CLI));
}

/// T23 B6: a definition with a second action (or a non-`Exec` one) is not ours.
#[test]
fn parse_rejects_more_than_one_action() {
    let text = registered(&daily("t1", CLI));
    let two = text.replace(
        "</Exec></Actions>",
        r"</Exec><Exec><Command>C:\evil.exe</Command></Exec></Actions>",
    );
    assert!(xml::parse("t1", &two, FAKE_USER_SID).is_err());
    let com = text.replace(
        "</Exec></Actions>",
        "</Exec><ComHandler><ClassId>{00000000-0000-0000-0000-000000000000}</ClassId></ComHandler></Actions>",
    );
    assert!(xml::parse("t1", &com, FAKE_USER_SID).is_err());
    let with_attr = text.replace(
        "</Exec></Actions>",
        "</Exec><Exec id=\"x\"></Exec></Actions>",
    );
    assert!(xml::parse("t1", &with_attr, FAKE_USER_SID).is_err());
    assert!(xml::parse("t1", &text, FAKE_USER_SID).is_ok());
}
