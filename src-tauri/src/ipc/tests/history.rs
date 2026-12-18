//! Scan history (REQ-086) and user exclusions (REQ-097) through the commands, over temporary
//! trees with the machine injected.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::Arc;

use spacewise_scanner::tree::{NodeId, ROOT, Tree};

use super::super::app;
use super::super::error::ErrorCode;
use super::super::history;
use super::super::read;
use super::super::scan::{EventSink, Outcome};
use super::{CRASH, code, fixture, populate, recorder, scan_and_wait};
use crate::settings::Settings;

const MIB: usize = 1024 * 1024;

fn settings_with(exclusions: Vec<String>) -> Settings {
    Settings {
        version: 1,
        markers: BTreeMap::new(),
        updates_enabled: true,
        language: spacewise_cleaner::language::Language::Es,
        theme: crate::settings::Theme::System,
        exclusions,
        ..Settings::default()
    }
}

/// The node at `rel` (relative to the scan root, `\`-separated), compared case-insensitively.
fn node_at(tree: &Tree, rel: &str) -> NodeId {
    let mut id = ROOT;
    for part in rel.split('\\') {
        id = tree
            .children(id)
            .find(|&c| tree.name_lossy(c).eq_ignore_ascii_case(part))
            .unwrap_or_else(|| panic!("no node {part} in {rel}"));
    }
    id
}

// ---- REQ-086: history -------------------------------------------------------------------------

#[test]
fn req086_a_completed_scan_appends_a_digest_and_the_second_one_shows_the_growth() {
    let f = fixture();
    f.tree
        .file(r"Games\big.bin", &vec![1u8; 3 * MIB])
        .expect("file");
    assert!(
        history::get_scan_history(&f.state)
            .expect("history")
            .volumes
            .is_empty()
    );

    let _ = scan_and_wait(&f, "C");
    let first = history::get_scan_history(&f.state).expect("history");
    assert_eq!(first.volumes.len(), 1);
    let c = &first.volumes[0];
    assert_eq!(c.letter, "C");
    assert!(!c.unreadable);
    assert_eq!(c.points.len(), 1);
    // The test drive has 1000 bytes and 400 free.
    assert_eq!((c.points[0].capacity, c.points[0].used), (1000, 600));
    assert!(c.points[0].categories.iter().sum::<u64>() >= 3 * MIB as u64);
    assert!(c.growth.is_none());
    assert!(f.data.path().join("history").join("C.json").is_file());

    std::fs::remove_dir_all(f.tree.root().join("Games")).expect("remove");
    f.tree
        .file(r"New\big.bin", &vec![2u8; 2 * MIB])
        .expect("file");
    let _ = scan_and_wait(&f, "C");
    let second = history::get_scan_history(&f.state).expect("history");
    let c = &second.volumes[0];
    assert_eq!(c.points.len(), 2);
    assert!(c.points[0].taken_at_ms <= c.points[1].taken_at_ms);
    let growth = c.growth.as_ref().expect("growth");
    assert_eq!(growth.grew.len(), 1, "{growth:?}");
    assert_eq!(growth.grew[0].path, "New");
    assert_eq!(growth.grew[0].before, 0);
    assert_eq!(growth.shrank.len(), 1, "{growth:?}");
    assert_eq!(growth.shrank[0].path, "Games");
    assert_eq!(growth.shrank[0].after, 0);

    // REQ-025 of 0.4: a folder of the scan in memory says where it is; one that is gone does not.
    let loaded = f.state.hub.in_memory().expect("scan");
    assert_eq!(c.scan_id, Some(loaded.scan_id));
    assert_eq!(
        growth.grew[0].nodes,
        Some(vec![node_at(&loaded.tree, "New")])
    );
    assert_eq!(growth.shrank[0].nodes, None);
}

#[test]
fn req086_an_unreadable_history_file_is_flagged_and_the_next_scan_starts_it_again() {
    let f = fixture();
    let dir = f.data.path().join("history");
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(
        dir.join("C.json"),
        br#"{"version":1,"digests":[{"evil":true}]}"#,
    )
    .expect("write");
    // Other names in the folder are never read.
    std::fs::write(dir.join("notes.json"), b"{}").expect("write");
    let shown = history::get_scan_history(&f.state).expect("history");
    assert_eq!(shown.volumes.len(), 1);
    assert!(shown.volumes[0].unreadable && shown.volumes[0].points.is_empty());

    let _ = scan_and_wait(&f, "C");
    let shown = history::get_scan_history(&f.state).expect("history");
    assert!(!shown.volumes[0].unreadable);
    assert_eq!(shown.volumes[0].points.len(), 1);
}

#[test]
fn req086_delete_local_data_clears_the_history() {
    let f = fixture();
    populate(&f.tree);
    let _ = scan_and_wait(&f, "C");
    assert!(f.data.path().join("history").join("C.json").is_file());
    app::delete_local_data(&f.state).expect("delete");
    // Pending deletion while the antivirus holds a new file; written again, it would stay.
    let history = f.data.path().join("history");
    for _ in 0..40 {
        if !history.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!history.exists());
    assert!(
        history::get_scan_history(&f.state)
            .expect("history")
            .volumes
            .is_empty()
    );
}

// ---- REQ-097: exclusions ----------------------------------------------------------------------

#[test]
fn req097_an_excluded_folder_is_measured_marked_and_never_a_candidate() {
    let f = fixture();
    let total = populate(&f.tree);
    app::set_settings(
        &f.state,
        &settings_with(vec![r"%localappdata%/crashdumps/".to_owned()]),
    )
    .expect("save");
    // Saved in its normalized form.
    assert_eq!(
        app::get_settings(&f.state).settings.exclusions,
        vec![r"%LOCALAPPDATA%\crashdumps".to_owned()]
    );

    let (scan_id, _, _) = scan_and_wait(&f, "C");
    // Still measured.
    let root = read::get_node(&f.state, scan_id, ROOT, None).expect("root");
    assert_eq!(root.root.logical, total);
    assert!(!root.root.excluded);
    // Never a candidate.
    let page = read::get_recommendations(&f.state, scan_id, 0, 500).expect("page");
    assert!(page.items.iter().all(|c| c.rule_id != "crashdumps"));
    // Marked in the Explorer, with what is inside it; its neighbours are not.
    let loaded = f.state.hub.loaded(scan_id).expect("loaded");
    let crash = node_at(&loaded.tree, CRASH);
    let way = history::folders_to(&loaded.tree, CRASH).expect("way");
    assert_eq!(way.len(), CRASH.split('\\').count());
    assert_eq!(way.last(), Some(&crash));
    assert_eq!(history::folders_to(&loaded.tree, r"Users\nobody"), None);
    let docs = node_at(&loaded.tree, r"Users\usuario\Documents");
    let view = read::get_node(&f.state, scan_id, crash, None).expect("crash");
    assert!(view.root.excluded);
    assert!(
        !read::get_node(&f.state, scan_id, docs, None)
            .expect("docs")
            .root
            .excluded
    );

    // The marks follow the saved list: removing the exclusion removes the mark.
    app::set_settings(&f.state, &settings_with(Vec::new())).expect("save");
    let view = read::get_node(&f.state, scan_id, crash, None).expect("crash");
    assert!(!view.root.excluded);
}

#[test]
fn req097_bad_exclusion_lists_are_rejected_and_nothing_is_written() {
    let f = fixture();
    let file = f.state.data_dir.settings_file();
    let bad: Vec<Vec<String>> = vec![
        (0..101).map(|i| format!(r"D:\keep{i}")).collect(),
        vec![String::new()],
        vec!["relative\\path".to_owned()],
        vec![r"%NOT_A_KNOWN_VAR%\x".to_owned()],
        vec![format!(r"C:\{}", "a".repeat(600))],
        vec!["C:\\bad\u{0007}".to_owned()],
        vec![r"C:\a\..\b".to_owned()],
    ];
    for list in bad {
        let shown = format!("{:?}", list.first());
        assert_eq!(
            code(app::set_settings(&f.state, &settings_with(list))),
            ErrorCode::InvalidArgument,
            "{shown}"
        );
        assert!(!file.exists(), "{shown}");
    }
    assert!(app::get_settings(&f.state).settings.exclusions.is_empty());
}

// An exclusion saved while a scan runs counts in its result: the scan applies it before it says
// it finished, with no rescan.
#[test]
fn req097_an_exclusion_saved_while_a_scan_runs_counts_when_it_ends() {
    let f = fixture();
    populate(&f.tree);
    // Holds the scan after the walk, before the rules: it read the settings when it started.
    f.platform.gate.set(false);
    let (sink, rx) = recorder();
    let started =
        read::start_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, "C").expect("start");
    app::set_settings(
        &f.state,
        &settings_with(vec![r"%LOCALAPPDATA%\CrashDumps".to_owned()]),
    )
    .expect("save");
    f.platform.gate.set(true);
    let finished = sink.wait_done(&rx);
    assert_eq!(finished.outcome, Outcome::Completed);
    let page = read::get_recommendations(&f.state, started.scan_id, 0, 500).expect("page");
    assert!(
        page.items.iter().all(|c| c.rule_id != "crashdumps"),
        "{page:?}"
    );
}
