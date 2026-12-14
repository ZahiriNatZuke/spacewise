//! Decisions of 2026-12-02 and T42 (REQ-022, REQ-079): `open_settings` reads the page from the
//! seed rule of the candidate, `open_releases_page` opens the compiled URL, and the portable
//! build exposes its mode. The shell is a recording double: nothing is ever opened.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use super::super::app;
use super::super::error::ErrorCode;
use super::super::open;
use super::super::read;
use super::{Fixture, code, fixture, populate, scan_and_wait};
use crate::data_dir::{DataDir, DataMode};
use crate::shell_open::testing::RecordingShell;

fn with_shell(f: &mut Fixture, fail: bool) -> Arc<RecordingShell> {
    let shell = Arc::new(RecordingShell {
        fail,
        ..RecordingShell::default()
    });
    f.state.shell = Arc::clone(&shell) as _;
    shell
}

fn scan_with_settings_rule(f: &Fixture) -> (u64, read::RecommendationsPage) {
    populate(&f.tree);
    f.tree
        .file(r"ProgramData\Package Cache\{x}\setup.exe", &[1u8; 5_000])
        .expect("package cache");
    let (scan_id, _, _) = scan_and_wait(f, "C");
    let page = read::get_recommendations(&f.state, scan_id, 0, 100).expect("page");
    (scan_id, page)
}

#[test]
fn a_candidate_with_a_settings_rule_opens_its_page_from_the_backend() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    let (_, page) = scan_with_settings_rule(&f);
    let pkg = page
        .items
        .iter()
        .find(|c| c.rule_id == "package-cache")
        .expect("package-cache candidate");
    assert!(pkg.has_settings_action);
    assert!(
        pkg.loss_es.as_deref().is_some_and(|t| !t.is_empty())
            && pkg.loss_en.as_deref().is_some_and(|t| !t.is_empty())
    );
    // The DTO carries no URI anywhere.
    let json = serde_json::to_string(pkg).expect("json");
    assert!(!json.contains("ms-settings"), "{json}");

    open::open_settings(&f.state, pkg.id).expect("open");
    assert_eq!(shell.calls(), ["ms-settings:appsfeatures"]);
}

#[test]
fn a_candidate_without_a_settings_page_is_rejected_and_nothing_opens() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    let (_, page) = scan_with_settings_rule(&f);
    let crash = page
        .items
        .iter()
        .find(|c| c.rule_id == "crashdumps")
        .expect("crashdumps candidate");
    assert!(!crash.has_settings_action);
    assert_eq!(
        code(open::open_settings(&f.state, crash.id)),
        ErrorCode::Rejected
    );
    assert!(shell.calls().is_empty());
}

#[test]
fn an_unknown_candidate_or_no_scan_is_a_typed_error() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    assert_eq!(code(open::open_settings(&f.state, 0)), ErrorCode::Rejected);
    let (_, page) = scan_with_settings_rule(&f);
    assert_eq!(
        code(open::open_settings(&f.state, page.total)),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(open::open_settings(&f.state, u32::MAX)),
        ErrorCode::NotFound
    );
    assert!(shell.calls().is_empty());
}

#[test]
fn a_shell_failure_is_reported_as_failed() {
    let mut f = fixture();
    with_shell(&mut f, true);
    let (_, page) = scan_with_settings_rule(&f);
    let pkg = page
        .items
        .iter()
        .find(|c| c.rule_id == "package-cache")
        .expect("candidate");
    assert_eq!(
        code(open::open_settings(&f.state, pkg.id)),
        ErrorCode::Failed
    );
}

#[test]
fn the_releases_page_opens_only_in_portable_mode_and_only_the_constant() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    assert_eq!(
        code(open::open_releases_page(&f.state)),
        ErrorCode::Rejected
    );
    assert!(shell.calls().is_empty());

    f.state.data_dir = DataDir::at_root(f.data.path().to_owned(), DataMode::Portable);
    open::open_releases_page(&f.state).expect("open");
    assert_eq!(shell.calls(), [crate::updater::RELEASES_PAGE]);
}

#[test]
fn the_recycle_bin_opens_by_its_constant_and_a_failure_is_told() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    open::open_recycle_bin(&f.state).expect("open");
    assert_eq!(shell.calls(), ["shell:RecycleBinFolder"]);

    with_shell(&mut f, true);
    assert_eq!(code(open::open_recycle_bin(&f.state)), ErrorCode::Failed);
}

#[test]
fn settings_tell_the_ui_about_portable_mode_and_the_kept_scheduled_folder() {
    let mut f = fixture();
    let installed = app::get_settings(&f.state);
    assert!(!installed.portable && !installed.keeps_scheduled);

    f.state.data_dir = DataDir::at_root(f.data.path().to_owned(), DataMode::Portable);
    let portable = app::get_settings(&f.state);
    assert!(portable.portable && portable.keeps_scheduled);
    let saved = app::set_settings(&f.state, &portable.settings).expect("save");
    assert!(saved.portable && saved.keeps_scheduled);
}

#[test]
fn a_portable_copy_never_gets_the_installed_cli_even_beside_it() {
    let dir = tempfile::tempdir().expect("dir");
    let portable = DataDir::at_root(dir.path().to_owned(), DataMode::Portable);
    let platform = super::TestPlatform::new(dir.path());
    let state = crate::state::AppState::with_data_dir(portable, None, platform);
    assert!(state.cli_path.is_none());
}

#[test]
fn deleting_local_data_in_portable_mode_leaves_the_task_scheduler_alone() {
    use spacewise_scheduler::fake::{FakeScheduler, OWN_FOLDER};
    let mut f = fixture();
    let fake = Arc::new(FakeScheduler::new());
    f.state.scheduler = Arc::clone(&fake) as _;
    f.state.data_dir = DataDir::at_root(f.data.path().to_owned(), DataMode::Portable);
    // An own task of the installed build must survive a portable "Borrar datos locales".
    let definition = spacewise_scheduler::TaskDefinition::new(
        "one",
        std::path::Path::new(r"C:\Users\user\AppData\Local\Programs\Spacewise\spacewise-cli.exe"),
        spacewise_scheduler::Schedule::Daily { hour: 3, minute: 0 },
    )
    .expect("definition");
    fake.plant(OWN_FOLDER, &definition);
    let report = app::delete_local_data(&f.state).expect("delete");
    assert_eq!(report.tasks_removed, 0);
    assert!(fake.has_folder(OWN_FOLDER));
}

#[test]
fn open_in_explorer_resolves_the_path_from_the_scan_tree() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    populate(&f.tree);
    let (scan_id, _, _) = scan_and_wait(&f, "C");
    open::open_in_explorer(&f.state, scan_id, 0).expect("reveal");
    let calls = shell.calls();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].starts_with("reveal:"), "{calls:?}");
}

#[test]
fn open_in_explorer_refuses_what_is_not_in_the_scan() {
    let mut f = fixture();
    let shell = with_shell(&mut f, false);
    assert_eq!(
        code(open::open_in_explorer(&f.state, 1, 0)),
        ErrorCode::NoScan
    );
    populate(&f.tree);
    let (scan_id, _, _) = scan_and_wait(&f, "C");
    assert_eq!(
        code(open::open_in_explorer(&f.state, scan_id, u32::MAX)),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(open::open_in_explorer(&f.state, scan_id + 99, 0)),
        ErrorCode::NotFound
    );
    assert!(shell.calls().is_empty());
}

#[test]
fn open_in_explorer_reports_a_shell_failure_as_failed() {
    let mut f = fixture();
    with_shell(&mut f, true);
    populate(&f.tree);
    let (scan_id, _, _) = scan_and_wait(&f, "C");
    assert_eq!(
        code(open::open_in_explorer(&f.state, scan_id, 0)),
        ErrorCode::Failed
    );
}
