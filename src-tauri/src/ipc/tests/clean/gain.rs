//! T1 and T2 of 0.4 (REQ-009, REQ-010, REQ-012): the progress of a cleanup, what the drive really
//! won, and the Recycle Bin of one drive.

use super::*;

/// The free space the platform answers, one value per question.
fn free(cx: &Cx, values: &[Option<u64>]) {
    *cx.backend.platform.free.lock().unwrap() = values.iter().copied().collect();
}

/// The free space of the whole cleanup, `before` and `after`, with `items` items in between: each
/// one is measured before and after it runs (0.4.1), and here those questions get no answer.
fn free_around(cx: &Cx, values: [Option<u64>; 2], items: usize) {
    let mut all = vec![values[0]];
    all.extend(std::iter::repeat_n(None, items * 2));
    all.push(values[1]);
    free(cx, &all);
}

fn run(cx: &Cx, rules: &[&str], permanent: &[&str]) -> clean::CleanReportDto {
    let scan_id = scan(cx, "C");
    let p = preview(cx, scan_id, rules);
    let permanent: Vec<u32> = permanent.iter().map(|r| id_of(&p, r)).collect();
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &permanent).expect("run")
}

#[test]
fn req009_each_item_is_announced_before_it_starts() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(
        &cx,
        scan_id,
        &["crashdumps", "pnpm-store-prune", "d3d-shader-cache"],
    );
    let heard = Mutex::new(Vec::new());
    clean::run_cleanup_notify(
        &cx.state,
        &p.plan_id,
        &all_ids(&p),
        &[],
        &|event| {
            heard.lock().unwrap().push(event.clone());
        },
        &|_| {},
    )
    .expect("run");
    let heard = heard.into_inner().unwrap();
    let seen: Vec<_> = heard
        .iter()
        .map(|e| (e.done, e.total, e.id, e.rule_id.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            (0, 3, 0, "crashdumps"),
            (1, 3, 1, "pnpm-store-prune"),
            (2, 3, 2, "d3d-shader-cache")
        ]
    );
    assert!(heard.iter().all(|e| e.plan_id == p.plan_id));
}

#[test]
fn req010_all_to_the_recycle_bin_wins_nothing_even_if_the_free_space_moved() {
    let cx = cx(vec![]);
    free(&cx, &[Some(1_000), Some(9_000)]);
    let report = run(&cx, &["crashdumps"], &[]);
    assert!(report.moved_to_recycle_bin_bytes > 0);
    assert_eq!((report.gain.kind, report.gain.bytes), ("none", 0));
}

#[test]
fn req010_a_tool_is_measured_or_said_to_be_unmeasured() {
    for (values, kind, bytes, tool) in [
        ([Some(1_000), Some(5_000)], "measured", 4_000, false),
        ([Some(5_000), Some(1_000)], "unknown", 0, true),
        ([None, Some(1_000)], "unknown", 0, true),
        ([Some(1_000), None], "unknown", 0, true),
    ] {
        let cx = cx(vec![]);
        free_around(&cx, values, 2);
        let gain = run(&cx, &["pnpm-store-prune", "crashdumps"], &[]).gain;
        assert_eq!(
            (gain.kind, gain.bytes, gain.incomplete),
            (kind, bytes, tool),
            "{values:?}"
        );
    }
}

/// 0.4.2: `uv cache prune` freed 2 GB in six minutes, was stopped, and the screen said that
/// nothing had been deleted.
#[test]
fn a_tool_stopped_half_way_says_what_it_had_freed_and_is_heard_while_it_runs() {
    const MIB: u64 = 1024 * 1024;
    for (won, kind) in [(2_000 * MIB, "measured"), (MIB / 2, "none")] {
        let cx = cx(vec![]);
        cx.backend.stopped_tool.store(true, Ordering::SeqCst);
        let scan_id = scan(&cx, "C");
        let p = preview(&cx, scan_id, &["pnpm-store-prune"]);
        // Run, item, start of the tool, its line, item, run.
        let at = |extra: u64| Some(5_000 * MIB + extra);
        free(&cx, &[at(0), at(0), at(0), at(won), at(won), at(won)]);
        let heard = Mutex::new(Vec::new());
        let report = clean::run_cleanup_notify(
            &cx.state,
            &p.plan_id,
            &all_ids(&p),
            &[],
            &|_| {},
            &|event| heard.lock().unwrap().push(event.clone()),
        )
        .expect("run");
        assert_eq!(report.items[0].result, "command_not_run:cancelled");
        assert_eq!(report.items[0].disk_freed, Some(won));
        assert_eq!(report.gain.kind, kind);
        let heard = heard.into_inner().unwrap();
        assert_eq!(heard.len(), 2);
        assert_eq!((heard[0].lines.len(), heard[0].freed), (0, Some(0)));
        assert_eq!(heard[1].lines, ["Pruning cache"]);
        assert_eq!(heard[1].freed, Some(won));
        assert_eq!((heard[1].id, &heard[1].plan_id), (0, &p.plan_id));
    }
}

#[test]
fn req010_a_permanent_delete_is_measured_or_estimated_from_what_was_deleted() {
    for (values, measured) in [
        ([Some(1_000), Some(7_000)], Some(6_000)),
        ([Some(7_000), Some(1_000)], None),
        ([None, None], None),
    ] {
        let cx = cx(vec![YES]);
        cx.backend.real_engine.store(true, Ordering::SeqCst);
        free_around(&cx, values, 1);
        let report = run(&cx, &["crashdumps"], &["crashdumps"]);
        assert!(report.freed_bytes > 0, "{report:?}");
        let (kind, bytes) = match measured {
            Some(bytes) => ("measured", bytes),
            None => ("estimated", report.freed_bytes),
        };
        assert_eq!((report.gain.kind, report.gain.bytes), (kind, bytes));
        assert!(!report.gain.incomplete);
    }
}

#[test]
fn req010_a_simulation_wins_nothing() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["pnpm-store-prune"]);
    free(&cx, &[Some(1), Some(9)]);
    let gain = clean::dry_run(&cx.state, &p.plan_id).expect("dry run").gain;
    assert_eq!((gain.kind, gain.bytes), ("none", 0));
}

#[test]
fn req012_the_bin_of_a_drive_is_read_without_a_dialog_and_only_where_there_is_one() {
    let cx = cx(vec![]);
    let bin = clean::get_recycle_bin(&cx.state, "c")
        .expect("ok")
        .expect("a bin");
    assert_eq!((bin.bytes, bin.items), (4096, 3));
    assert_eq!(cx.dialog.count(), 0);
    // A removable drive without a bin, a network one and a letter that is not mounted: none.
    cx.backend.platform.network.store(true, Ordering::SeqCst);
    for letter in ["R", "N", "Z"] {
        assert_eq!(clean::get_recycle_bin(&cx.state, letter), Ok(None));
        assert_eq!(
            code(clean::empty_recycle_bin(&cx.state, letter)),
            ErrorCode::Rejected
        );
    }
    // Nothing the window sends can mean "every drive".
    for bad in ["", " ", "*", "C:", r"C:\", "\0", "CD", "ñ"] {
        assert_eq!(
            code(clean::get_recycle_bin(&cx.state, bad)),
            ErrorCode::InvalidArgument
        );
        assert_eq!(
            code(clean::empty_recycle_bin(&cx.state, bad)),
            ErrorCode::InvalidArgument
        );
    }
    // A query that fails is not an empty bin.
    cx.backend.bin.broken.store(true, Ordering::SeqCst);
    assert_eq!(clean::get_recycle_bin(&cx.state, "C"), Ok(None));
    assert_eq!(cx.backend.bin.emptied.load(Ordering::SeqCst), 0);
    assert_eq!(cx.dialog.count(), 0);
}

#[test]
fn req012_emptying_names_the_drive_measures_it_and_logs_it() {
    let cx = cx(vec![BUTTON_ONLY]);
    free(&cx, &[Some(10_000), Some(14_000)]);
    let done = clean::empty_recycle_bin(&cx.state, "C").expect("emptied");
    assert_eq!((done.bytes, done.items), (4096, 3));
    assert_eq!((done.gain.kind, done.gain.bytes), ("measured", 4_000));
    assert_eq!(*cx.backend.bin.letters.lock().unwrap(), ['C']);
    let shown = cx.dialog.shown.lock().unwrap();
    assert!(shown[0].instruction.contains("C: (Windows)"), "{shown:?}");
    assert_eq!(oplog_lines(&cx)[0]["path"], r"C:\");
}

#[test]
fn req012_a_letter_that_passed_to_another_disk_is_not_emptied() {
    let cx = cx(vec![BUTTON_ONLY]);
    cx.backend.bin.swapped.store(true, Ordering::SeqCst);
    assert_eq!(
        code(clean::empty_recycle_bin(&cx.state, "C")),
        ErrorCode::Rejected
    );
    assert_eq!(
        cx.dialog.count(),
        1,
        "the user was asked about the first one"
    );
    assert_eq!(cx.backend.bin.emptied.load(Ordering::SeqCst), 0);
    assert!(oplog_lines(&cx).is_empty());
}

#[test]
fn a_bin_that_grew_while_the_dialog_was_open_is_not_emptied() {
    let cx = cx(vec![BUTTON_ONLY]);
    cx.backend.bin.grows.store(true, Ordering::SeqCst);
    assert_eq!(
        code(clean::empty_recycle_bin(&cx.state, "C")),
        ErrorCode::Rejected
    );
    assert_eq!(cx.dialog.count(), 1);
    assert_eq!(cx.backend.bin.emptied.load(Ordering::SeqCst), 0);

    // Without figures to show, nothing is asked.
    cx.backend.bin.broken.store(true, Ordering::SeqCst);
    assert_eq!(
        code(clean::empty_recycle_bin(&cx.state, "C")),
        ErrorCode::Failed
    );
    assert_eq!(cx.dialog.count(), 1);
}

// ---- T3 (REQ-013): permissions of tools ------------------------------------------------------

#[test]
fn req013_a_permission_is_listed_with_its_path_and_date_and_can_be_withdrawn() {
    let cx = cx(vec![BUTTON_ONLY]);
    *cx.backend.preview.lock().unwrap() = Some(unknown_tool_launch("x"));
    assert_eq!(clean::list_approved_tools(&cx.state), Ok(vec![]));
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["pnpm-store-prune"]);
    clean::confirm_unknown_tool(&cx.state, &p.plan_id, 0).expect("approved");
    let list = clean::list_approved_tools(&cx.state).expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, SHA);
    assert_eq!(list[0].path.as_deref(), Some(r"C:\Herramientas\uv.exe"));
    assert!(list[0].approved_at_ms.is_some_and(|ms| ms > 0));

    for bad in ["", "x", "../approved-tools.txt", &"a".repeat(65)] {
        assert_eq!(
            code(clean::revoke_approved_tool(&cx.state, bad)),
            ErrorCode::InvalidArgument,
            "{bad}"
        );
    }
    assert_eq!(clean::revoke_approved_tool(&cx.state, SHA), Ok(()));
    assert_eq!(clean::list_approved_tools(&cx.state), Ok(vec![]));
    assert!(!cx.backend.approvals.is_approved(&parse_hex(SHA).unwrap()));
    assert_eq!(
        code(clean::revoke_approved_tool(&cx.state, SHA)),
        ErrorCode::NotFound
    );
}

#[test]
fn req013_permissions_that_cannot_be_read_are_said_and_never_erased() {
    let cx = cx(vec![BUTTON_ONLY]);
    *cx.backend.preview.lock().unwrap() = Some(unknown_tool_launch("x"));
    let file = cx.data.path().join("approved-tools.txt");
    fs::write(&file, [0xFF, 0xFE, 0x00]).unwrap();
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["pnpm-store-prune"]);
    for result in [
        clean::list_approved_tools(&cx.state).map(|_| ()),
        clean::revoke_approved_tool(&cx.state, SHA),
        clean::confirm_unknown_tool(&cx.state, &p.plan_id, 0),
    ] {
        assert_eq!(code(result), ErrorCode::Failed);
    }
    assert_eq!(fs::read(&file).unwrap(), [0xFF, 0xFE, 0x00]);
}

#[test]
fn req010_a_folder_in_use_counts_only_what_went_to_the_recycle_bin() {
    let cx = cx(vec![]);
    *cx.backend.in_use.lock().unwrap() = vec!["b.dmp"];
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps"]);
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    assert_eq!(report.items[0].contents_failed, Some(1));
    // `a.dmp` (100,000 bytes) went and `b.dmp` (50,000) stayed.
    let sent = report.moved_to_recycle_bin_bytes;
    assert!(
        sent >= 100_000 && sent < p.total_bytes,
        "{sent} of {}",
        p.total_bytes
    );
    assert!(
        p.total_bytes - sent >= 50_000,
        "{sent} of {}",
        p.total_bytes
    );
    // The log, and with it the history and what was cleaned since the scan, say the same.
    let since = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert_eq!(since.bytes, sent);
    assert_eq!(since.ids, vec![candidate(&cx, scan_id, "crashdumps")]);

    // What stayed goes in a second pass: it says only that, and the total adds both.
    *cx.backend.in_use.lock().unwrap() = vec!["a.dmp"];
    let again = preview(&cx, scan_id, &["crashdumps"]);
    let second = clean::run_cleanup(&cx.state, &again.plan_id, &all_ids(&again), &[]).expect("run");
    let rest = second.moved_to_recycle_bin_bytes;
    assert!((50_000..100_000).contains(&rest), "{rest}");
    assert_eq!(second.items[0].contents_bytes, Some(rest));
    let since = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap();
    assert_eq!(since.bytes, sent + rest);
}
