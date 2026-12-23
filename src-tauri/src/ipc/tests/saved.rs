//! T2 (REQ-082 to REQ-085, REQ-041): a finished scan is saved per volume, listed, loaded into the
//! single tree slot as read-only, navigated at any depth, measured and deleted. Cancelled and
//! failed scans never touch the saved file, and nothing acts on a scan that is not the live one.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use spacewise_scanner::persist;
use spacewise_scanner::tree::NodeId;

use super::super::app;
use super::super::clean;
use super::super::cloud;
use super::super::error::ErrorCode;
use super::super::history;
use super::super::open;
use super::super::read;
use super::super::saved;
use super::super::scan::{self, EventSink, Outcome};
use super::{Fixture, WAIT, code, fixture, populate, recorder, scan_and_wait, state_over};
use crate::shell_open::testing::RecordingShell;

/// Where the test platform's volume at `letter` keeps its saved scan.
fn saved_path(f: &Fixture, letter: char) -> PathBuf {
    f.data
        .path()
        .join("scans")
        .join(persist::file_name(0x5EED_0000 + u64::from(letter)))
}

/// The node of `path` (names from the root down) in the tree in memory.
fn find(f: &Fixture, scan_id: u64, path: &[&str]) -> NodeId {
    let loaded = f.state.hub.loaded(scan_id).expect("loaded");
    let mut node: NodeId = 0;
    for name in path {
        node = loaded
            .tree
            .children(node)
            .find(|&c| loaded.tree.name_lossy(c) == *name)
            .unwrap_or_else(|| panic!("{name} not found"));
    }
    node
}

#[test]
fn a_finished_scan_is_saved_and_listed_per_drive() {
    let f = fixture();
    let total = populate(&f.tree);
    let (scan_id, finished, sink) = scan_and_wait(&f, "C");
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(sink.wait_saved(scan_id).save_error, None);
    assert!(saved_path(&f, 'C').is_file());
    assert!(!saved_path(&f, 'R').exists());

    let list = saved::list_saved_scans(&f.state);
    assert_eq!(list.len(), 1);
    let c = &list[0];
    assert_eq!(c.letter, "C");
    assert_eq!(c.logical_bytes, total);
    assert!(c.finished_at_ms > 0);
    assert_eq!((c.total_bytes, c.free_bytes), (1000, 400));
    assert_eq!(c.category_bytes.logical.iter().sum::<u64>(), total);
    assert!(c.file_bytes > 0);

    assert_eq!((c.cleaned_items, c.cleaned_bytes), (0, 0));

    let size = saved::get_saved_scans_size(&f.state);
    assert_eq!(size.files, 1);
    assert_eq!(size.bytes, c.file_bytes);

    // What was cleaned afterwards, in bytes when it is known and always in number.
    let log = f.state.backend.oplog().file_path(0);
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let time = spacewise_cleaner::oplog::format_utc(c.finished_at_ms / 1000 + 5);
    let line = |path: &str, result: &str| {
        serde_json::json!({"time": time, "rule": "r", "path": path, "size": 7,
            "action": "recycle", "result": result, "dry_run": false})
        .to_string()
    };
    let text = [
        line(r"C:\a", "moved_to_recycle_bin"),
        line(r"C:\b", "command_ran"),
    ];
    std::fs::write(log, text.join("\n")).unwrap();
    let c = &saved::list_saved_scans(&f.state)[0];
    assert_eq!((c.cleaned_items, c.cleaned_bytes), (2, 7));
}

#[test]
fn cancelled_and_failed_scans_never_touch_the_saved_file() {
    let f = fixture();
    populate(&f.tree);
    let (_, finished, _) = scan_and_wait(&f, "C");
    assert_eq!(finished.outcome, Outcome::Completed);
    let before = fs::read(saved_path(&f, 'C')).expect("saved");
    f.tree.file(r"nuevo\y.bin", &[1u8; 4_000]).expect("file");

    let (sink, rx) = recorder();
    f.platform.gate.set(false);
    let started = read::start_scan(&f.state, sink, "C").expect("start");
    read::cancel_scan(&f.state, started.scan_id).expect("cancel");
    f.platform.gate.set(true);
    assert_eq!(
        rx.recv_timeout(WAIT).expect("finished").outcome,
        Outcome::Cancelled
    );
    assert_eq!(fs::read(saved_path(&f, 'C')).expect("saved"), before);

    let (sink, rx) = recorder();
    f.platform.panic_on_rule_env.store(true, Ordering::SeqCst);
    read::start_scan(&f.state, sink, "C").expect("start");
    assert_eq!(
        rx.recv_timeout(WAIT).expect("finished").outcome,
        Outcome::Failed
    );
    assert_eq!(fs::read(saved_path(&f, 'C')).expect("saved"), before);
}

#[test]
fn loading_a_saved_scan_sets_the_live_tree_aside_and_keeps_its_file() {
    let f = fixture();
    populate(&f.tree);
    let (_, finished, _) = scan_and_wait(&f, "R");
    assert_eq!(finished.outcome, Outcome::Completed);
    let (live, finished, _) = scan_and_wait(&f, "C");
    assert_eq!(finished.outcome, Outcome::Completed);
    let c_file = fs::read(saved_path(&f, 'C')).expect("saved C");

    f.state.hub.drop_parked();
    let loaded = saved::load_saved_scan(&f.state, "r").expect("load R");
    assert!(loaded.read_only);
    assert_ne!(loaded.scan_id, live);
    // The live scan of C: is not the current one any more; its saved file is untouched.
    assert_eq!(
        f.state.hub.in_memory().map(|l| l.scan_id),
        Some(loaded.scan_id)
    );
    assert_eq!(fs::read(saved_path(&f, 'C')).expect("saved C"), c_file);

    // The saved tree answers through the same path as a live one, recommendations as estimates.
    let root = read::get_node(&f.state, loaded.scan_id, 0, None).expect("root");
    assert_eq!(root.root.kind, "dir");
    let page = read::get_recommendations(&f.state, loaded.scan_id, 0, 50).expect("page");
    assert_eq!(page.estimated_from_ms, Some(loaded.finished_at_ms));
    assert!(page.items.iter().any(|c| c.rule_id == "crashdumps"));

    // Nothing acts on it (REQ-084).
    let ids: Vec<u32> = page.items.iter().map(|c| c.id).collect();
    assert_eq!(
        code(clean::build_preview(&f.state, loaded.scan_id, &ids)),
        ErrorCode::Rejected
    );
    assert_eq!(code(open::open_settings(&f.state, 0)), ErrorCode::Rejected);
    assert_eq!(
        code(scan::require_live_scan(&f.state, loaded.scan_id).map(|l| l.scan_id)),
        ErrorCode::Rejected
    );

    // Loading the same saved scan again reuses the tree in memory.
    let again = saved::load_saved_scan(&f.state, "R").expect("load again");
    assert_eq!(again.scan_id, loaded.scan_id);
}

/// 0.4.2: going C: → R: → C: read the big drive again each time.
#[test]
fn going_back_to_a_drive_opened_before_does_not_read_it_again() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "R");
    let (live, _, _) = scan_and_wait(&f, "C");
    let r = saved::load_saved_scan(&f.state, "R").expect("load R");

    let c = saved::load_saved_scan(&f.state, "C").expect("back to C");
    assert_eq!(c.scan_id, live);
    assert!(!c.read_only, "the live scan is still live");
    assert!(scan::require_live_scan(&f.state, live).is_ok());
    let again = saved::load_saved_scan(&f.state, "R").expect("back to R");
    assert_eq!(again.scan_id, r.scan_id);
    // «Reintentar» of C: while R: is looked at: both were scanned now, so both still count.
    assert!(scan::require_live_scan(&f.state, live).is_ok());
    assert!(scan::require_live_scan(&f.state, r.scan_id).is_ok());

    // A new scan of C: replaces the one set aside.
    let (newer, _, _) = scan_and_wait(&f, "C");
    saved::load_saved_scan(&f.state, "R").expect("load R");
    let c = saved::load_saved_scan(&f.state, "C").expect("back to C");
    assert_eq!(c.scan_id, newer);
}

/// 0.4.2: with C: and R: opened in turns, the window still asked for the scan the engine had just
/// replaced and said «No se pudo leer qué se puede limpiar».
#[test]
fn the_scan_of_the_other_drive_is_still_readable_and_becomes_the_current_one() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "R");
    let (live, _, _) = scan_and_wait(&f, "C");
    let r = saved::load_saved_scan(&f.state, "R").expect("load R");

    assert!(read::get_recommendations(&f.state, live, 0, 50).is_ok());
    assert!(scan::require_live_scan(&f.state, live).is_ok());
    assert!(read::get_node(&f.state, r.scan_id, 0, None).is_ok());

    // Another scan does not drop the one of the drive looked at before.
    scan_and_wait(&f, "R");
    assert!(read::get_node(&f.state, live, 0, None).is_ok());
}

/// 0.4.2: what the user excludes is not offered either in a scan set aside (REQ-097).
#[test]
fn new_exclusions_reach_the_scans_set_aside() {
    let f = fixture();
    populate(&f.tree);
    let (live, _, _) = scan_and_wait(&f, "C");
    let before = read::get_recommendations(&f.state, live, 0, 50).expect("page");
    let path = before
        .items
        .iter()
        .find(|c| c.rule_id == "crashdumps")
        .expect("crashdumps")
        .path
        .clone();
    scan_and_wait(&f, "R");
    f.state.hub.set_exclusions(vec![path]);
    let changed = f
        .state
        .hub
        .apply_exclusions_to_loaded(f.state.platform.as_ref());
    // The window holds ids of that scan too: it has to know they changed.
    assert!(changed.iter().any(|event| event.scan_id == live));
    let after = read::get_recommendations(&f.state, live, 0, 50).expect("page");
    assert!(after.items.iter().all(|c| c.rule_id != "crashdumps"));
}

#[test]
fn deleting_the_saved_scans_drops_the_ones_set_aside_too() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "R");
    scan_and_wait(&f, "C");
    f.state.hub.drop_parked();
    let r = saved::load_saved_scan(&f.state, "R").expect("load R");
    saved::load_saved_scan(&f.state, "C").expect("back to C");
    saved::delete_saved_scans(&f.state).expect("delete");
    assert!(saved::load_saved_scan(&f.state, "R").is_err(), "{r:?}");
}

#[test]
fn loading_the_drive_of_the_live_scan_returns_the_live_scan() {
    let f = fixture();
    populate(&f.tree);
    let (live, _, _) = scan_and_wait(&f, "C");
    let loaded = saved::load_saved_scan(&f.state, "C").expect("load");
    assert_eq!(loaded.scan_id, live);
    assert!(!loaded.read_only);
    assert!(scan::require_live_scan(&f.state, live).is_ok());
    let page = read::get_recommendations(&f.state, live, 0, 50).expect("page");
    assert_eq!(page.estimated_from_ms, None);
}

#[test]
fn a_saved_scan_is_navigated_at_any_depth_after_a_restart() {
    let f = fixture();
    populate(&f.tree);
    let levels: Vec<String> = (1..=12).map(|i| format!("n{i}")).collect();
    let deep = levels.join("\\");
    f.tree
        .file(&format!(r"hondo\{deep}\f.bin"), &[3u8; 6_000])
        .expect("deep file");
    let (_, finished, _) = scan_and_wait(&f, "C");
    assert_eq!(finished.outcome, Outcome::Completed);

    // A new session over the same data folder: nothing in memory, the saved scan on disk.
    let mut restarted = Fixture {
        state: state_over(f.data.path(), &f.platform),
        ..f
    };
    let shell = Arc::new(RecordingShell::default());
    restarted.state.shell = Arc::clone(&shell) as _;
    let f = restarted;
    assert_eq!(saved::list_saved_scans(&f.state).len(), 1);
    let loaded = saved::load_saved_scan(&f.state, "C").expect("load");
    assert!(loaded.read_only);

    let mut path = vec!["hondo"];
    path.extend(levels.iter().map(String::as_str));
    for depth in 1..=path.len() {
        let id = find(&f, loaded.scan_id, &path[..depth]);
        let view = read::get_node(&f.state, loaded.scan_id, id, Some(3)).expect("node");
        assert_eq!(view.root.logical, 6_000, "level {depth}");
    }
    let leaf = find(&f, loaded.scan_id, &path);
    let file = find(
        &f,
        loaded.scan_id,
        &path.iter().copied().chain(["f.bin"]).collect::<Vec<_>>(),
    );
    assert_eq!(
        f.state
            .hub
            .loaded(loaded.scan_id)
            .unwrap()
            .tree
            .parent(file),
        Some(leaf)
    );

    // Open in Explorer works while the path exists, and not once it is gone (REQ-083).
    open::open_in_explorer(&f.state, loaded.scan_id, leaf).expect("reveal");
    assert_eq!(shell.calls().len(), 1);
    fs::remove_dir_all(f.tree.root().join("hondo")).expect("remove");
    assert_eq!(
        code(open::open_in_explorer(&f.state, loaded.scan_id, leaf)),
        ErrorCode::NotFound
    );
    assert_eq!(shell.calls().len(), 1);
}

#[test]
fn a_saved_scan_that_fails_its_checks_is_discarded() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "C");
    let path = saved_path(&f, 'C');
    let mut bytes = fs::read(&path).expect("saved");
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    fs::write(&path, &bytes).expect("tamper");

    // A fresh session: the tamper is caught when the file is read.
    let state = state_over(f.data.path(), &f.platform);
    assert_eq!(
        code(saved::load_saved_scan(&state, "C")),
        ErrorCode::NotFound
    );
    assert!(!path.exists());
    assert!(saved::list_saved_scans(&state).is_empty());
    assert_eq!(code(read::get_node(&state, 1, 0, None)), ErrorCode::NoScan);
}

#[test]
fn a_drive_without_a_saved_scan_is_not_found() {
    let f = fixture();
    assert!(saved::list_saved_scans(&f.state).is_empty());
    assert_eq!(
        code(saved::load_saved_scan(&f.state, "C")),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(saved::load_saved_scan(&f.state, "Q")),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(saved::load_saved_scan(&f.state, "C:\\")),
        ErrorCode::InvalidArgument
    );
}

#[test]
fn loading_while_a_scan_runs_is_busy() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "R");
    let (sink, rx) = recorder();
    f.platform.gate.set(false);
    read::start_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, "C").expect("start");
    assert_eq!(code(saved::load_saved_scan(&f.state, "R")), ErrorCode::Busy);
    assert_eq!(code(saved::delete_saved_scans(&f.state)), ErrorCode::Busy);
    f.platform.gate.set(true);
    assert_eq!(
        rx.recv_timeout(WAIT).expect("finished").outcome,
        Outcome::Completed
    );
}

#[test]
fn deleting_saved_scans_frees_them_and_drops_a_saved_tree() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "R");
    let (live, _, _) = scan_and_wait(&f, "C");
    let size = saved::get_saved_scans_size(&f.state);
    assert_eq!(size.files, 2);

    // The live scan stays in memory.
    let deleted = saved::delete_saved_scans(&f.state).expect("delete");
    assert_eq!(deleted, size);
    assert!(read::get_node(&f.state, live, 0, None).is_ok());
    let list = || -> Vec<_> {
        std::fs::read_dir(f.state.data_dir.scans_dir())
            .map(|d| d.flatten().map(|e| e.file_name()).collect())
            .unwrap_or_default()
    };
    let first = list();
    let mut later = first.clone();
    for _ in 0..40 {
        if later.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        later = list();
    }
    // A file the antivirus still has open is only pending deletion: it leaves the listing when
    // the scanner lets go. One written again would stay.
    assert!(
        later.is_empty(),
        "quedaron: {first:?}; 2 s después: {later:?}"
    );
    assert!(saved::list_saved_scans(&f.state).is_empty());

    // A saved tree in memory goes with its file.
    scan_and_wait(&f, "R");
    scan_and_wait(&f, "C");
    f.state.hub.drop_parked();
    let loaded = saved::load_saved_scan(&f.state, "R").expect("load");
    saved::delete_saved_scans(&f.state).expect("delete");
    assert_eq!(
        code(read::get_node(&f.state, loaded.scan_id, 0, None)),
        ErrorCode::NoScan
    );
}

#[test]
fn deleting_local_data_deletes_the_saved_scans() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "C");
    // A new session with the saved scan of C: loaded.
    let saved_state = state_over(f.data.path(), &f.platform);
    let id = saved::load_saved_scan(&saved_state, "C")
        .expect("load")
        .scan_id;
    app::delete_local_data(&saved_state).expect("delete");
    assert!(!saved_path(&f, 'C').exists());
    assert_eq!(saved::get_saved_scans_size(&saved_state).files, 0);
    assert_eq!(
        code(read::get_node(&saved_state, id, 0, None)),
        ErrorCode::NoScan
    );
}

#[test]
fn free_up_is_rejected_on_a_saved_scan() {
    let f = fixture();
    populate(&f.tree);
    let (_, finished, _) = scan_and_wait(&f, "R");
    assert_eq!(finished.outcome, Outcome::Completed);
    let (_, finished, _) = scan_and_wait(&f, "C");
    assert_eq!(finished.outcome, Outcome::Completed);
    f.state.hub.drop_parked();
    let loaded = saved::load_saved_scan(&f.state, "R").expect("load R");
    assert!(loaded.read_only);
    // REQ-084, REQ-088: «Liberar espacio» needs the live scan; nothing is listed or freed.
    assert_eq!(
        code(cloud::get_free_up(&f.state, loaded.scan_id)),
        ErrorCode::Rejected
    );
    assert_eq!(
        code(cloud::run_free_up(&f.state, loaded.scan_id, &[0])),
        ErrorCode::Rejected
    );
    assert!(f.state.lock_free_up().is_none());
}

// The scan is reported finished as soon as its tree and report are ready: the `.sws` file and the
// history digest are written afterwards, in the background, and announced by the saved event.
#[test]
fn the_scan_is_finished_before_it_is_saved_and_saves_never_go_back_in_time() {
    let f = fixture();
    populate(&f.tree);
    let held = f.state.hub.hold_saves();

    let (first_sink, first_rx) = recorder();
    let first = read::start_scan(&f.state, Arc::clone(&first_sink) as Arc<dyn EventSink>, "C")
        .expect("start");
    let finished = first_rx.recv_timeout(WAIT).expect("finished");
    assert_eq!(finished.outcome, Outcome::Completed);
    // The result is usable at once; nothing is written yet.
    assert!(read::get_node(&f.state, first.scan_id, 0, None).is_ok());
    assert!(!saved_path(&f, 'C').exists());
    assert!(f.state.hub.is_saving());
    assert!(first_sink.saved_events().is_empty());
    // A pending save does not hold the next scan back, but nothing deletes the files under it.
    assert_eq!(code(saved::delete_saved_scans(&f.state)), ErrorCode::Busy);
    assert_eq!(code(app::delete_local_data(&f.state)), ErrorCode::Busy);

    f.tree.file(r"nuevo\y.bin", &[1u8; 4_000]).expect("file");
    let (second_sink, second_rx) = recorder();
    let second = read::start_scan(
        &f.state,
        Arc::clone(&second_sink) as Arc<dyn EventSink>,
        "C",
    )
    .expect("start while the first one saves");
    let newest = second_rx.recv_timeout(WAIT).expect("finished");
    assert_eq!(newest.outcome, Outcome::Completed);
    assert!(!saved_path(&f, 'C').exists());

    drop(held);
    assert_eq!(first_sink.wait_saved(first.scan_id).save_error, None);
    assert_eq!(second_sink.wait_saved(second.scan_id).save_error, None);
    assert!(!f.state.hub.is_saving());
    // Whichever save ran first, the file is the newest scan's.
    let header = persist::read_header(&saved_path(&f, 'C')).expect("header");
    assert_eq!(header.meta.finished_at_ms, newest.finished_at_ms);
    // Both scans left their history point.
    let history = history::get_scan_history(&f.state).expect("history");
    assert_eq!(history.volumes[0].points.len(), 2);
    assert!(saved::delete_saved_scans(&f.state).is_ok());
}

#[test]
fn cancelled_and_failed_scans_send_no_saved_event() {
    let f = fixture();
    populate(&f.tree);
    let (sink, rx) = recorder();
    f.platform.gate.set(false);
    let started =
        read::start_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, "C").expect("start");
    read::cancel_scan(&f.state, started.scan_id).expect("cancel");
    f.platform.gate.set(true);
    assert_eq!(
        rx.recv_timeout(WAIT).expect("finished").outcome,
        Outcome::Cancelled
    );
    f.platform.panic_on_rule_env.store(true, Ordering::SeqCst);
    read::start_scan(&f.state, Arc::clone(&sink) as Arc<dyn EventSink>, "C").expect("start");
    assert_eq!(
        rx.recv_timeout(WAIT).expect("finished").outcome,
        Outcome::Failed
    );
    assert!(!f.state.hub.is_saving());
    assert!(sink.saved_events().is_empty());
    assert!(!saved_path(&f, 'C').exists());
}

// REQ-097 on a saved scan: its estimates follow the exclusions saved now, and it stays read-only.
#[test]
fn a_saved_scan_follows_the_exclusions_saved_after_it_loaded() {
    let f = fixture();
    populate(&f.tree);
    let _ = scan_and_wait(&f, "R");
    let _ = scan_and_wait(&f, "C");
    f.state.hub.drop_parked();
    let loaded = saved::load_saved_scan(&f.state, "R").expect("load R");
    assert!(loaded.read_only);
    let page = read::get_recommendations(&f.state, loaded.scan_id, 0, 50).expect("page");
    assert!(page.items.iter().any(|c| c.rule_id == "crashdumps"));

    let mut settings = app::get_settings(&f.state).settings;
    settings.exclusions = vec![r"%LOCALAPPDATA%\CrashDumps".to_owned()];
    app::set_settings(&f.state, &settings).expect("save");
    let page = read::get_recommendations(&f.state, loaded.scan_id, 0, 50).expect("page");
    assert!(page.items.iter().all(|c| c.rule_id != "crashdumps"));
    assert_eq!(page.estimated_from_ms, Some(loaded.finished_at_ms));
    let ids: Vec<u32> = page.items.iter().map(|c| c.id).collect();
    if !ids.is_empty() {
        assert_eq!(
            code(clean::build_preview(&f.state, loaded.scan_id, &ids)),
            ErrorCode::Rejected
        );
    }

    settings.exclusions = Vec::new();
    app::set_settings(&f.state, &settings).expect("save");
    let page = read::get_recommendations(&f.state, loaded.scan_id, 0, 50).expect("page");
    assert!(page.items.iter().any(|c| c.rule_id == "crashdumps"));
}

// Audit 0.8.1, REQ-025: the drives are read once, not again for every saved scan.
#[test]
fn listing_the_saved_scans_reads_the_drives_once() {
    let f = fixture();
    populate(&f.tree);
    scan_and_wait(&f, "C");
    scan_and_wait(&f, "R");
    f.platform.volumes_calls.store(0, Ordering::SeqCst);
    assert_eq!(saved::list_saved_scans(&f.state).len(), 2);
    assert_eq!(f.platform.volumes_calls.load(Ordering::SeqCst), 1);
}
