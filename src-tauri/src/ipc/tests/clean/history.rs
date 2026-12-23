//! T5 of 0.4 (REQ-025): the log as cleanups, and what was cleaned with and without run ids.

use serde_json::{Value, json};

use super::super::super::oplog::OplogPage;
use super::*;

fn page(cx: &Cx, letter: Option<&str>, offset: u32, limit: u32) -> OplogPage {
    get_oplog(&cx.state, letter, offset, limit).expect("page")
}

/// A line as 0.3.2 writes it.
fn old(time: &str, path: &str) -> Value {
    json!({
        "time": time, "rule": "crashdumps", "path": path, "size": 100,
        "action": "recycle", "result": "moved_to_recycle_bin", "dry_run": false,
    })
}

fn new(run: &str, path: &str) -> Value {
    let mut line = old("2026-12-10T12:00:00Z", path);
    line["run_id"] = json!(run);
    line
}

#[test]
fn req025_each_cleanup_is_an_entry_newest_first_and_pages_do_not_split_it() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let rules = ["crashdumps", "d3d-shader-cache", "pnpm-store-prune"];
    let p = preview(&cx, scan_id, &rules);
    clean::dry_run(&cx.state, &p.plan_id).expect("dry");
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    let all = page(&cx, None, 0, 100);
    assert_eq!((all.total, all.next, all.runs.len()), (2, None, 2));
    for (run, dry_run) in all.runs.iter().zip([false, true]) {
        assert!(!run.day);
        assert_eq!(run.records.len(), 3);
        for line in &run.records {
            assert_eq!(line["dry_run"], dry_run);
            assert_eq!(line["run_id"], run.id);
        }
    }
    let first = page(&cx, None, 0, 1);
    assert_eq!((first.total, first.next), (2, Some(1)));
    assert_eq!(first.runs, all.runs[..1]);
    let second = page(&cx, None, 1, 1);
    assert_eq!((second.next, &second.runs[..]), (None, &all.runs[1..]));
    let past = page(&cx, None, 50, 10);
    assert!(past.runs.is_empty() && past.next.is_none() && past.total == 2);
}

#[test]
fn req025_the_log_of_0_3_2_is_read_whole_by_days() {
    let cx = cx(vec![]);
    // Noon UTC: the local day is the same one for the lines of each day, in any time zone.
    let mut lines = vec![
        old("2026-12-01T12:00:00Z", r"C:\a"),
        old("2026-12-03T12:00:00Z", r"C:\b"),
        old("2026-12-03T12:00:01Z", r"C:\c"),
        old("sin hora", r"C:\d"),
        new("x", r"C:\e"),
    ];
    let mut long = new("x", r"C:\f");
    long["run_id"] = json!("x".repeat(65));
    lines.push(long);
    log_lines(&cx, &lines);
    let all = page(&cx, None, 0, 100);
    let shape: Vec<(bool, usize)> = all.runs.iter().map(|r| (r.day, r.records.len())).collect();
    // An id that is too long is not trusted: its line goes by its day.
    assert_eq!(
        shape,
        [(true, 1), (false, 1), (true, 1), (true, 2), (true, 1)]
    );
    let kept: Vec<&Value> = all.runs.iter().flat_map(|r| &r.records).collect();
    assert_eq!(kept, lines.iter().rev().collect::<Vec<_>>());
    assert_eq!(all.runs[2].id, "", "a time that is not valid has no day");
}

#[test]
fn req025_a_big_cleanup_is_never_split_and_closes_the_page() {
    let cx = cx(vec![]);
    let mut lines = vec![new("a", r"C:\viejo")];
    lines.extend((0..2500).map(|n| new("b", &format!(r"C:\x\{n}"))));
    lines.push(new("c", r"C:\nuevo"));
    log_lines(&cx, &lines);
    let first = page(&cx, None, 0, 100);
    let sizes: Vec<usize> = first.runs.iter().map(|r| r.records.len()).collect();
    assert_eq!(
        (sizes, first.next, first.total),
        (vec![1, 2500], Some(2), 3)
    );
    let rest = page(&cx, None, 2, 100);
    assert_eq!((rest.runs.len(), rest.next), (1, None));
}

#[test]
fn an_entry_too_big_is_cut_and_says_how_many_lines_are_missing() {
    let cx = cx(vec![]);
    let lines: Vec<Value> = (0..20_003)
        .map(|n| new("b", &format!(r"C:\x\{n}")))
        .collect();
    log_lines(&cx, &lines);
    let all = page(&cx, None, 0, 100);
    assert_eq!(all.runs[0].records.len(), 20_000);
    assert_eq!((all.runs[0].omitted, all.total), (Some(3), 1));

    let big = "y".repeat(1024 * 1024);
    let lines: Vec<Value> = (0..9).map(|_| new("c", &format!(r"C:\{big}"))).collect();
    log_lines(&cx, &lines);
    let all = page(&cx, None, 0, 1);
    assert_eq!(
        all.runs[0].records.len() + all.runs[0].omitted.unwrap_or(0) as usize,
        9
    );
    assert!(all.runs[0].omitted.is_some());
}

#[test]
fn req025_a_drive_shows_only_the_cleanups_that_touched_it() {
    let cx = cx(vec![]);
    let mut bin = old("2026-12-02T12:00:00Z", "");
    bin["action"] = json!("empty_recycle_bin");
    let mut note = new("b", "");
    note["action"] = json!("note");
    log_lines(
        &cx,
        &[
            old("2026-12-01T12:00:00Z", r"C:\a"),
            old("2026-12-01T12:00:01Z", r"D:\b"),
            bin,
            new("a", r"C:\c"),
            new("b", r"\\?\D:\d"),
            note,
        ],
    );
    let runs = |letter: &str| -> Vec<usize> {
        let page = page(&cx, Some(letter), 0, 100);
        assert_eq!(page.total, page.runs.len() as u64);
        page.runs.iter().map(|r| r.records.len()).collect()
    };
    // Before 0.4 emptying the bin was for every drive, so each one shows it.
    assert_eq!(runs("D"), [2, 1, 1]);
    assert_eq!(runs("c"), [1, 1, 1]);
    assert_eq!(runs("E"), [1]);
    assert_eq!(page(&cx, Some("D"), 1, 1).next, Some(2));
    assert_eq!(
        code(get_oplog(&cx.state, Some(r"C:\"), 0, 10)),
        ErrorCode::InvalidArgument
    );
}

#[test]
fn req025_what_was_cleaned_since_the_scan_is_the_same_without_run_ids() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["crashdumps", "d3d-shader-cache"]);
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    let with = cleaned::get_cleaned_since(&cx.state, scan_id).expect("with ids");
    assert!(with.bytes > 0 && with.ids.len() == 2, "{with:?}");
    let mut lines = oplog_lines(&cx);
    for line in &mut lines {
        assert!(line.as_object_mut().unwrap().remove("run_id").is_some());
    }
    log_lines(&cx, &lines);
    let without = cleaned::get_cleaned_since(&cx.state, scan_id).expect("without ids");
    assert_eq!(with, without);
}

/// 0.4.2: without a scan in memory every row read «Otra limpieza».
#[test]
fn the_page_names_its_rules_without_a_scan() {
    let cx = cx(vec![]);
    let mut gone = new("a", r"C:\b");
    gone["rule"] = json!("rule-of-another-version");
    log_lines(&cx, &[new("a", r"C:\a"), gone]);
    let rules = page(&cx, None, 0, 10).rules;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].rule_id, "crashdumps");
    assert!(!rules[0].name_es.is_empty() && !rules[0].name_en.is_empty());
}

// Audit 0.8.1, REQ-019: the start of an admin rule is a trace, not something cleaned.
#[test]
fn the_start_of_an_admin_rule_is_not_an_entry_of_the_history() {
    let cx = cx(vec![]);
    let mut start = new("a", r"C:\x");
    start["result"] = json!("elevated_rule_started");
    start["action"] = json!("note");
    let mut alone = start.clone();
    alone["run_id"] = json!("b");
    let end = new("a", r"C:\x");
    log_lines(&cx, &[start, end.clone(), alone]);
    let all = page(&cx, None, 0, 100);
    assert_eq!((all.total, all.runs.len()), (1, 1));
    assert_eq!(all.runs[0].records, [end]);
}

// Audit 0.8.1, REQ-027: a line cut in the middle of a letter (the disk filled up) costs that line
// and nothing else: neither the history, nor what was cleaned, nor the export.
#[test]
fn a_line_with_broken_bytes_only_loses_itself() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let crash = cx.tree.root().join(CRASH);
    let mut good = new("a", &crash.to_string_lossy());
    good["time"] = json!("2999-01-01T00:00:00Z");
    let mut bytes = format!("{good}\n").into_bytes();
    let broken = new("b", "C:\\caf\u{e9}").to_string().into_bytes();
    let cut = broken.iter().position(|b| *b == 0xC3).expect("two bytes") + 1;
    bytes.extend(&broken[..cut]);
    let path = cx.backend.oplog().file_path(0);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, &bytes).unwrap();

    let all = page(&cx, None, 0, 100);
    assert_eq!(all.total, 1);
    assert_eq!(all.runs[0].records, [good]);
    let since = cleaned::get_cleaned_since(&cx.state, scan_id).expect("since");
    assert_eq!(since.ids, [candidate(&cx, scan_id, "crashdumps")]);

    let target = cx.data.path().join("export.jsonl");
    *cx.save.target.lock().unwrap() = Some(target.clone());
    let exported = clean::export_oplog(&cx.state).expect("export");
    assert_eq!((exported.exported, exported.lines), (true, 2));
    assert!(
        fs::read(target)
            .unwrap()
            .starts_with(&bytes[..bytes.len() - cut])
    );
}
