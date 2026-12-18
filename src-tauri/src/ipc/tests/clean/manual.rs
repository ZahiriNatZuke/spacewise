//! T6, T8: expert mode and duplicates through the IPC (REQ-089 to REQ-091, REQ-095, REQ-096).
//! The orders are checked, resolved and confirmed for real over a temporary tree; the double
//! backend stops them at the engine, which has its own sandbox tests in `crates/cleaner`.

use super::*;
use crate::ipc::manual::{self, DuplicateSelection, DuplicatesProgressEvent, DuplicatesSink};
use spacewise_scanner::view::NodeView;

struct NoSink;

impl DuplicatesSink for NoSink {
    fn progress(&self, _event: &DuplicatesProgressEvent) {}
}

/// The node at `names` below the scan root, found in the live tree; the view is what
/// `get_node` answers for it (the node itself is always the root of its answer, whatever its
/// size).
fn node_at(cx: &Cx, scan_id: u64, names: &[&str]) -> NodeView {
    let loaded = cx.state.hub.loaded(scan_id).expect("live scan");
    let tree = &loaded.tree;
    let mut id = spacewise_scanner::tree::ROOT;
    for name in names {
        id = tree
            .children(id)
            .find(|&c| tree.name_lossy(c).eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("{name} under {}", tree.path(id)));
    }
    read::get_node(&cx.state, scan_id, id, None)
        .expect("node")
        .root
}

fn expert_on(cx: &Cx) {
    let before = cx.dialog.count();
    assert!(manual::set_expert_mode(&cx.state, true).expect("on"));
    assert_eq!(cx.dialog.count(), before + 1);
}

fn manual_calls(cx: &Cx) -> u32 {
    cx.backend.manual_calls.load(Ordering::SeqCst)
}

// ---- REQ-090: expert mode -----------------------------------------------------------------------

#[test]
fn req090_expert_mode_starts_off_and_needs_the_native_confirmation() {
    let cx = cx(vec![BUTTON_ONLY, DialogAnswer::CANCELLED, YES]);
    assert!(!manual::get_expert_mode(&cx.state));
    // The button without the box, then «Cancelar»: it stays off.
    for _ in 0..2 {
        assert_eq!(
            code(manual::set_expert_mode(&cx.state, true)),
            ErrorCode::Cancelled
        );
        assert!(!manual::get_expert_mode(&cx.state));
    }
    assert!(manual::set_expert_mode(&cx.state, true).expect("on"));
    assert!(manual::get_expert_mode(&cx.state));
    // Already on, or turning it off: no dialog.
    assert!(manual::set_expert_mode(&cx.state, true).expect("still on"));
    assert!(!manual::set_expert_mode(&cx.state, false).expect("off"));
    assert_eq!(cx.dialog.count(), 3);
    assert!(!manual::get_expert_mode(&cx.state));
}

#[test]
fn req090_a_new_start_of_the_app_begins_with_expert_mode_off() {
    let cx = cx(vec![YES]);
    expert_on(&cx);
    // The same data folder, read again: nothing about expert mode was written.
    let restarted = state_over(cx.data.path(), &TestPlatform::new(cx.tree.root()));
    assert!(!manual::get_expert_mode(&restarted));
    let settings =
        std::fs::read_to_string(cx.data.path().join("settings.json")).unwrap_or_default();
    assert!(!settings.contains("expert"));
}

// ---- REQ-018, REQ-089: what the explorer is told --------------------------------------------------

#[test]
fn req089_the_explorer_marks_the_tier_and_system_data_below() {
    let cx = cx(vec![]);
    cx.tree
        .file(r"Users\usuario\.ssh\id_ed25519", b"key")
        .expect("file");
    let scan_id = scan(&cx, "C");
    let profile = node_at(&cx, scan_id, &["Users", "usuario"]);
    assert!(!profile.protected);
    assert_eq!(profile.tier, None);
    assert!(profile.contains_system, "the profile holds .ssh");
    let docs = node_at(&cx, scan_id, &["Users", "usuario", "Documents"]);
    assert!(docs.protected);
    assert_eq!(docs.tier, Some("user_data"));
    assert!(!docs.contains_system);
    let ssh = node_at(&cx, scan_id, &["Users", "usuario", ".ssh"]);
    assert!(ssh.protected);
    assert_eq!(ssh.tier, Some("system"));
    let dumps = node_at(
        &cx,
        scan_id,
        &["Users", "usuario", "AppData", "Local", "CrashDumps"],
    );
    assert!(!dumps.protected && dumps.tier.is_none() && !dumps.contains_system);
}

// ---- REQ-091: «Enviar a la Papelera» -------------------------------------------------------------

#[test]
fn req091_with_expert_mode_off_the_order_is_refused_without_a_dialog() {
    let cx = cx(vec![YES]);
    let scan_id = scan(&cx, "C");
    let docs = node_at(&cx, scan_id, &["Users", "usuario", "Documents"]);
    assert_eq!(
        code(manual::expert_recycle(&cx.state, scan_id, &[docs.id])),
        ErrorCode::Rejected
    );
    assert_eq!(cx.dialog.count(), 0);
    assert_eq!(manual_calls(&cx), 0);
}

#[test]
fn req091_a_personal_folder_is_listed_in_the_dialog_and_reaches_the_engine_only_on_yes() {
    let cx = cx(vec![YES, DialogAnswer::CANCELLED, BUTTON_ONLY]);
    expert_on(&cx);
    let scan_id = scan(&cx, "C");
    let docs = node_at(&cx, scan_id, &["Users", "usuario", "Documents"]);
    assert_eq!(
        code(manual::expert_recycle(&cx.state, scan_id, &[docs.id])),
        ErrorCode::Cancelled
    );
    assert_eq!(manual_calls(&cx), 0);
    {
        let shown = cx.dialog.shown.lock().unwrap();
        let spec = shown.last().unwrap();
        assert!(
            spec.content.contains(r"usuario\Documents"),
            "{}",
            spec.content
        );
        assert!(spec.content.contains("1 elemento(s)"));
    }
    // Accepted: the order goes to the engine (the double stops it there).
    assert_eq!(
        code(manual::expert_recycle(&cx.state, scan_id, &[docs.id])),
        ErrorCode::Failed
    );
    assert_eq!(manual_calls(&cx), 1);
}

#[test]
fn req091_system_data_and_folders_that_hold_it_are_refused() {
    let cx = cx(vec![YES, YES]);
    cx.tree
        .file(r"Users\usuario\Documents\proyecto\.ssh\id_ed25519", b"key")
        .expect("file");
    expert_on(&cx);
    let scan_id = scan(&cx, "C");
    let profile = node_at(&cx, scan_id, &["Users", "usuario"]);
    let docs = node_at(&cx, scan_id, &["Users", "usuario", "Documents"]);
    let ssh = node_at(
        &cx,
        scan_id,
        &["Users", "usuario", "Documents", "proyecto", ".ssh"],
    );
    // The profile, a folder whose descendant is `.ssh`, `.ssh` itself; the scan root.
    for id in [profile.id, docs.id, ssh.id, 0] {
        assert_eq!(
            code(manual::expert_recycle(&cx.state, scan_id, &[id])),
            ErrorCode::Rejected,
            "node {id}"
        );
    }
    // A file inside another item of the same order.
    let crash = node_at(
        &cx,
        scan_id,
        &["Users", "usuario", "AppData", "Local", "CrashDumps"],
    );
    let dump = node_at(
        &cx,
        scan_id,
        &[
            "Users",
            "usuario",
            "AppData",
            "Local",
            "CrashDumps",
            "a.dmp",
        ],
    );
    assert_eq!(
        code(manual::expert_recycle(
            &cx.state,
            scan_id,
            &[crash.id, dump.id]
        )),
        ErrorCode::Rejected
    );
    assert_eq!(
        cx.dialog.count(),
        1,
        "only the dialog that turned the mode on"
    );
    assert_eq!(manual_calls(&cx), 0);
}

#[test]
fn req091_only_the_live_scan_and_at_most_50_ids() {
    let cx = cx(vec![YES]);
    expert_on(&cx);
    // No scan, or an older one: only the live scan of this session is acted on (REQ-084).
    assert_eq!(
        code(manual::expert_recycle(&cx.state, 1, &[1])),
        ErrorCode::Rejected
    );
    let old = scan(&cx, "C");
    let docs = node_at(&cx, old, &["Users", "usuario", "Documents"]);
    let live = scan(&cx, "C");
    assert_ne!(old, live);
    assert_eq!(
        code(manual::expert_recycle(&cx.state, old, &[docs.id])),
        ErrorCode::Rejected
    );
    let many: Vec<u32> = (1..=51).collect();
    assert_eq!(
        code(manual::expert_recycle(&cx.state, live, &many)),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        code(manual::expert_recycle(&cx.state, live, &[])),
        ErrorCode::Rejected
    );
    assert_eq!(
        code(manual::expert_recycle(&cx.state, live, &[u32::MAX])),
        ErrorCode::Rejected
    );
    assert_eq!(cx.dialog.count(), 1);
    assert_eq!(manual_calls(&cx), 0);
}

// REQ-057, REQ-091, REQ-096: the commands take ids, never a path.
#[test]
fn req091_the_commands_take_ids_and_never_a_path() {
    const COMMANDS_RS: &str = include_str!("../../commands.rs");
    for name in ["expert_recycle", "recycle_duplicates", "find_duplicates"] {
        let signature = COMMANDS_RS
            .split(&format!("pub fn {name}"))
            .nth(1)
            .and_then(|t| t.split(") ->").next())
            .unwrap_or_else(|| panic!("{name} in commands.rs"));
        assert!(!signature.contains("String"), "{name}: {signature}");
        assert!(!signature.contains("Path"), "{name}: {signature}");
    }
    let with_path = serde_json::json!({ "group": 0, "copies": [1], "path": r"C:\x" });
    assert!(serde_json::from_value::<DuplicateSelection>(with_path).is_err());
}

// ---- REQ-095, REQ-096: duplicates ----------------------------------------------------------------

const DUP: usize = 70_000;

fn with_duplicates(cx: &Cx) {
    let content: Vec<u8> = (0..DUP).map(|i| (i % 251) as u8).collect();
    for rel in [
        r"otros\a.bin",
        r"otros\b.bin",
        r"Users\usuario\Documents\c.bin",
    ] {
        cx.tree.file(rel, &content).expect("file");
    }
    // Same size, other content: never in a group.
    let mut other = content.clone();
    other[DUP - 1] ^= 0xFF;
    cx.tree.file(r"otros\d.bin", &other).expect("file");
}

fn index_of(group: &manual::DuplicateGroupDto, suffix: &str) -> u32 {
    let i = group
        .copies
        .iter()
        .position(|c| c.path.ends_with(suffix))
        .unwrap_or_else(|| panic!("{suffix}"));
    u32::try_from(i).unwrap()
}

#[test]
fn req095_the_search_finds_the_group_and_marks_personal_copies() {
    let cx = cx(vec![]);
    with_duplicates(&cx);
    let scan_id = scan(&cx, "C");
    assert_eq!(
        code(manual::find_duplicates(&cx.state, &NoSink, scan_id, 1024)),
        ErrorCode::InvalidArgument
    );
    let found = manual::find_duplicates(&cx.state, &NoSink, scan_id, 64 * 1024).expect("search");
    assert!(!found.cancelled);
    assert_eq!(found.groups.len(), 1);
    let group = &found.groups[0];
    assert_eq!(group.size, DUP as u64);
    assert_eq!(group.copies.len(), 3);
    let docs = &group.copies[index_of(group, r"Documents\c.bin") as usize];
    assert_eq!(docs.tier, Some("user_data"));
    assert!(group.copies.iter().all(|c| !c.path.ends_with("d.bin")));
    assert_eq!(
        code(manual::cancel_duplicates(&cx.state)),
        ErrorCode::NotFound
    );
}

#[test]
fn req096_removal_orders_keep_a_copy_and_need_expert_mode_for_personal_ones() {
    let cx = cx(vec![DialogAnswer::CANCELLED, BUTTON_ONLY]);
    with_duplicates(&cx);
    let scan_id = scan(&cx, "C");
    let found = manual::find_duplicates(&cx.state, &NoSink, scan_id, 64 * 1024).expect("search");
    let group = &found.groups[0];
    let (a, b, docs) = (
        index_of(group, "a.bin"),
        index_of(group, "b.bin"),
        index_of(group, "c.bin"),
    );
    let order = |copies: Vec<u32>| vec![DuplicateSelection { group: 0, copies }];
    let run = |search_id: u64, copies: Vec<u32>| {
        manual::recycle_duplicates(&cx.state, scan_id, search_id, &order(copies))
    };
    // Every copy: refused. A personal copy without expert mode: refused.
    assert_eq!(
        code(run(found.search_id, vec![a, b, docs])),
        ErrorCode::Rejected
    );
    assert_eq!(code(run(found.search_id, vec![docs])), ErrorCode::Rejected);
    // Another search id: not found. Another scan: not the live one (REQ-084).
    assert_eq!(code(run(found.search_id + 1, vec![a])), ErrorCode::NotFound);
    assert_eq!(
        code(manual::recycle_duplicates(
            &cx.state,
            scan_id + 1,
            found.search_id,
            &order(vec![a])
        )),
        ErrorCode::Rejected
    );
    assert_eq!(cx.dialog.count(), 0);
    // An allowed order: the dialog lists it; «Cancelar» touches nothing, yes reaches the engine.
    assert_eq!(code(run(found.search_id, vec![a])), ErrorCode::Cancelled);
    assert_eq!(manual_calls(&cx), 0);
    {
        let shown = cx.dialog.shown.lock().unwrap();
        assert!(
            shown[0].content.contains(r"otros\a.bin"),
            "{}",
            shown[0].content
        );
    }
    assert_eq!(code(run(found.search_id, vec![a, b])), ErrorCode::Failed);
    assert_eq!(manual_calls(&cx), 1);
}

// ---- REQ-084: a saved scan is read-only ----------------------------------------------------------

/// Scans `R:` and then `C:` (both are saved), then loads the saved scan of `R:` into memory in
/// place of the live scan of `C:`. Returns the id of the live scan of `C:` that was dropped and
/// the id of the saved scan.
fn load_saved_r(cx: &Cx) -> (u64, u64) {
    scan(cx, "R");
    let live = scan(cx, "C");
    cx.state.hub.drop_parked();
    let loaded = crate::ipc::saved::load_saved_scan(&cx.state, "R").expect("load R");
    assert!(loaded.read_only);
    assert_ne!(loaded.scan_id, live);
    (live, loaded.scan_id)
}

#[test]
fn req084_expert_recycle_on_a_saved_scan_is_rejected_without_a_dialog() {
    let cx = cx(vec![YES]);
    expert_on(&cx);
    let (_, saved) = load_saved_r(&cx);
    let docs = node_at(&cx, saved, &["Users", "usuario", "Documents"]);
    assert_eq!(
        code(manual::expert_recycle(&cx.state, saved, &[docs.id])),
        ErrorCode::Rejected
    );
    assert_eq!(
        cx.dialog.count(),
        1,
        "only the dialog that turned the mode on"
    );
    assert_eq!(manual_calls(&cx), 0);
}

#[test]
fn req084_duplicates_are_never_searched_or_recycled_on_a_saved_scan() {
    let cx = cx(vec![YES]);
    with_duplicates(&cx);
    scan(&cx, "R");
    let live = scan(&cx, "C");
    let found = manual::find_duplicates(&cx.state, &NoSink, live, 64 * 1024).expect("search");
    let a = index_of(&found.groups[0], "a.bin");
    cx.state.hub.drop_parked();
    let saved = crate::ipc::saved::load_saved_scan(&cx.state, "R").expect("load R");
    assert!(saved.read_only);
    assert_eq!(
        code(manual::find_duplicates(
            &cx.state,
            &NoSink,
            saved.scan_id,
            64 * 1024
        )),
        ErrorCode::Rejected
    );
    let order = vec![DuplicateSelection {
        group: 0,
        copies: vec![a],
    }];
    // Neither the saved scan nor the live scan the search ran on, no longer in memory.
    cx.state.hub.drop_parked();
    for scan_id in [saved.scan_id, live] {
        assert_eq!(
            code(manual::recycle_duplicates(
                &cx.state,
                scan_id,
                found.search_id,
                &order
            )),
            ErrorCode::Rejected
        );
    }
    assert_eq!(cx.dialog.count(), 0);
    assert_eq!(manual_calls(&cx), 0);
}

// ---- REQ-097: excluded paths are never items of expert mode or duplicates ------------------------

/// The absolute path of `rel` in the synthetic tree, as an exclusion pattern.
fn exclusion(cx: &Cx, rel: &str) -> String {
    cx.tree.root().join(rel).to_string_lossy().into_owned()
}

fn manual_exclusions(cx: &Cx) -> usize {
    cx.backend.manual_exclusions.load(Ordering::SeqCst)
}

#[test]
fn req097_expert_mode_refuses_an_excluded_node_and_keeps_excluded_entries_inside_a_folder() {
    let cx = cx(vec![YES, YES]);
    expert_on(&cx);
    let scan_id = scan(&cx, "C");
    let docs = node_at(&cx, scan_id, &["Users", "usuario", "Documents"]);
    // Excluded after the scan: refused before any dialog.
    cx.state.lock_settings().settings.exclusions = vec![exclusion(&cx, r"Users\usuario\Documents")];
    assert_eq!(
        code(manual::expert_recycle(&cx.state, scan_id, &[docs.id])),
        ErrorCode::Rejected
    );
    assert_eq!(
        cx.dialog.count(),
        1,
        "only the dialog that turned the mode on"
    );
    assert_eq!(manual_calls(&cx), 0);
    // An excluded file inside the folder: the folder may go, and the revalidation gets the
    // exclusion so that the file stays where it is.
    cx.state.lock_settings().settings.exclusions =
        vec![exclusion(&cx, r"Users\usuario\Documents\nota.txt")];
    assert_eq!(
        code(manual::expert_recycle(&cx.state, scan_id, &[docs.id])),
        ErrorCode::Failed,
        "the fake backend stops at the engine"
    );
    assert_eq!(manual_calls(&cx), 1);
    assert_eq!(manual_exclusions(&cx), 1);
}

#[test]
fn req097_duplicates_skip_excluded_files_and_refuse_copies_excluded_after_the_search() {
    let cx = cx(vec![YES]);
    with_duplicates(&cx);
    let scan_id = scan(&cx, "C");
    // Excluded before the search: never compared nor offered.
    cx.state.lock_settings().settings.exclusions = vec![exclusion(&cx, r"otros\b.bin")];
    let found = manual::find_duplicates(&cx.state, &NoSink, scan_id, 64 * 1024).expect("search");
    assert_eq!(found.skipped.excluded, 1);
    assert_eq!(found.groups.len(), 1);
    let group = &found.groups[0];
    assert!(
        group.copies.iter().all(|c| !c.path.ends_with("b.bin")),
        "{group:?}"
    );
    let a = index_of(group, "a.bin");
    let order = vec![DuplicateSelection {
        group: 0,
        copies: vec![a],
    }];
    // Excluded after the search: refused before the dialog.
    cx.state.lock_settings().settings.exclusions = vec![
        exclusion(&cx, r"otros\b.bin"),
        exclusion(&cx, r"otros\a.bin"),
    ];
    assert_eq!(
        code(manual::recycle_duplicates(
            &cx.state,
            scan_id,
            found.search_id,
            &order
        )),
        ErrorCode::Rejected
    );
    assert_eq!(cx.dialog.count(), 0);
    assert_eq!(manual_calls(&cx), 0);
    // Without that exclusion the order reaches the engine with the exclusions layered on.
    cx.state.lock_settings().settings.exclusions = vec![exclusion(&cx, r"otros\b.bin")];
    assert_eq!(
        code(manual::recycle_duplicates(
            &cx.state,
            scan_id,
            found.search_id,
            &order
        )),
        ErrorCode::Failed
    );
    assert_eq!(manual_calls(&cx), 1);
    assert_eq!(manual_exclusions(&cx), 1);
}
