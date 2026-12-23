#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Integration test against the real Windows Task Scheduler (REQ-067, REQ-070, REQ-072).
//!
//! `#[ignore]` by default (plan T22). It works only in a throwaway folder
//! `\Spacewise-test-<unique>\` that a drop guard always deletes, even when an assertion fails.
//! It never touches `\Spacewise\` or any other task. Run with `--ignored`.

use spacewise_scheduler::{
    ComTaskScheduler, Schedule, TaskDefinition, TaskScheduler, correct_cli_paths,
};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Spacewise\spacewise-cli.exe";
const OLD_CLI: &str = r"C:\Users\usuario\AppData\Local\Programs\Old\spacewise-cli.exe";

/// Deletes the test folder (and its tasks) on drop.
struct Cleanup(ComTaskScheduler);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = self.0.remove_all();
    }
}

fn unique_scheduler() -> Cleanup {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let suffix = format!("{:x}-{:x}", std::process::id(), nanos);
    let s = ComTaskScheduler::for_test_folder(&suffix).unwrap();
    assert!(s.folder().starts_with("Spacewise-test-"));
    Cleanup(s)
}

fn def(id: &str, cli: &str) -> TaskDefinition {
    TaskDefinition::new(
        id,
        Path::new(cli),
        Schedule::Daily {
            hour: 3,
            minute: 15,
        },
    )
    .unwrap()
}

#[test]
#[ignore = "touches the real Task Scheduler (throwaway folder only); run with --ignored"]
fn real_task_has_the_required_definition_and_is_cleaned_up() {
    let guard = unique_scheduler();
    let s = &guard.0;
    let d = def("it-one", CLI);
    s.upsert(&d).unwrap();

    // Read back through the typed parser: LogonType, RunLevel, action, settings.
    assert_eq!(s.get("it-one").unwrap().unwrap(), d);

    // And in the raw XML Windows stores.
    let raw = s.raw_xml("it-one").unwrap().unwrap();
    for needle in [
        "InteractiveToken",
        "PT2H",
        "spacewise-cli.exe",
        "clean --task it-one",
    ] {
        assert!(raw.contains(needle), "missing {needle} in {raw}");
    }
    // LeastPrivilege is the schema default: Windows either omits it or writes it, never Highest.
    assert!(!raw.contains("S4U") && !raw.contains("HighestAvailable"));

    // T23 B3: the task lives in `\<test folder>\<SID>\`, its principal is the user, and the folder
    // is owned by the user with a protected DACL for the user, SYSTEM and Administrators only.
    let sid = s.user_sid().unwrap();
    assert!(raw.contains(&format!("<UserId>{sid}</UserId>")), "{raw}");
    let sddl = s.user_folder_sddl().unwrap().expect("user folder");
    assert!(sddl.starts_with(&format!("O:{sid}")), "{sddl}");
    assert!(sddl.contains("D:P"), "{sddl}");
    let aces = sddl.matches("(A;").count();
    assert_eq!(aces, 3, "{sddl}");
    for trustee in [sid.as_str(), "SY", "BA"] {
        assert!(
            sddl.contains(&format!(";;;{trustee})")),
            "{trustee} in {sddl}"
        );
    }

    // REQ-070: path correction through the real scheduler.
    s.upsert(&def("it-old", OLD_CLI)).unwrap();
    // T23 B6: a task with a second action is reported unreadable and never rewritten.
    let two_actions = spacewise_scheduler::xml::render(&def("it-two", OLD_CLI)).replace(
        "</Exec></Actions>",
        "</Exec><Exec><Command>C:\\Windows\\System32\\whoami.exe</Command></Exec></Actions>",
    );
    s.register_raw_for_test("it-two", &two_actions).unwrap();
    let owned = ["it-old", "it-two"].map(str::to_owned).into();
    let report = correct_cli_paths(s, Path::new(CLI), &owned).unwrap();
    assert_eq!(report.corrected, vec!["it-old"]);
    assert_eq!(report.unreadable.len(), 1, "{report:?}");
    assert_eq!(report.unreadable[0].0, "it-two");
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(s.get("it-old").unwrap().unwrap().command, Path::new(CLI));
    assert!(s.raw_xml("it-two").unwrap().unwrap().contains("whoami.exe"));

    // Delete one, then remove_all deletes the rest and the folder (REQ-072).
    assert!(s.delete("it-one").unwrap());
    assert!(s.get("it-one").unwrap().is_none());
    let removed = s.remove_all().unwrap();
    assert_eq!(removed.deleted, 2, "{removed:?}");
    assert!(
        removed.failed.is_empty() && removed.warnings.is_empty(),
        "{removed:?}"
    );
    assert!(s.list().unwrap().is_empty());
    // Idempotent on a missing folder.
    assert_eq!(s.remove_all().unwrap().deleted, 0);
}

#[test]
fn test_folder_suffix_cannot_address_the_real_folder() {
    for bad in [
        "",
        "short",
        "../Spacewise",
        "a b c d e f g h",
        "x\\y-12345678",
    ] {
        assert!(ComTaskScheduler::for_test_folder(bad).is_err(), "{bad}");
    }
}
