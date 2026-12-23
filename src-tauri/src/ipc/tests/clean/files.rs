//! T4 of 0.4 (REQ-008): the files behind each figure of the confirmation.

use super::super::super::plan_files::{PlanFilesPage, get_plan_files};
use super::*;

const TEMP: &str = r"Users\usuario\AppData\Local\Temp";

fn files(cx: &Cx, p: &clean::PreviewDto, rule: &str, query: &str) -> PlanFilesPage {
    get_plan_files(&cx.state, &p.plan_id, id_of(p, rule), query, 0, 500).expect("files")
}

fn size_of(p: &clean::PreviewDto, rule: &str) -> u64 {
    p.items
        .iter()
        .find(|i| i.rule_id == rule)
        .expect("item")
        .size_on_disk
}

/// `Temp` with a protected folder, a file with another name outside and one with two names inside.
fn fixture() -> (Cx, u64) {
    let cx = cx(vec![]);
    let put = |rel: &str, len: usize| {
        cx.tree
            .file(&format!(r"{TEMP}\{rel}"), &vec![7u8; len])
            .expect("file");
        cx.tree.root().join(TEMP).join(rel)
    };
    put(r"b\grande.bin", 90_000);
    put(r"b\chico.bin", 20_000);
    put(r"a\otro.TMP", 30_000);
    put("suelto.tmp", 40_000);
    put(r"repo\.git\objeto", 50_000);
    let shared = put(r"a\compartido.bin", 60_000);
    let outside = cx.tree.root().join(r"Users\usuario\Documents\copia.bin");
    fs::hard_link(shared, outside).expect("link");
    let twin = put(r"b\doble.bin", 70_000);
    fs::hard_link(&twin, twin.with_file_name("doble-2.bin")).expect("link");
    make_old(&cx.tree.root().join(TEMP));
    let scan_id = scan(&cx, "C");
    (cx, scan_id)
}

#[test]
fn req008_the_list_adds_up_to_the_figure_and_says_why_a_file_is_zero() {
    let (cx, scan_id) = fixture();
    let p = preview(&cx, scan_id, &["user-temp", "crashdumps"]);
    for rule in ["user-temp", "crashdumps"] {
        let page = files(&cx, &p, rule, "");
        let sum: u64 = page.items.iter().map(|f| f.bytes).sum();
        assert_eq!((sum, page.bytes), (size_of(&p, rule), size_of(&p, rule)));
        assert_eq!(page.total, page.items.len() as u64);
        assert!(page.scanned_at_ms > 0);
    }
    let page = files(&cx, &p, "user-temp", "");
    let row = |name: &str| page.items.iter().find(|f| f.name == name).expect(name);
    assert_eq!(row("compartido.bin").why, Some("shared"));
    let twins = [row("doble.bin"), row("doble-2.bin")];
    let again = twins.iter().filter(|f| f.why == Some("same_file")).count();
    assert_eq!(again, 1);
    assert!(twins.iter().any(|f| f.why.is_none() && f.bytes >= 70_000));
    let git = row(".git");
    assert_eq!((git.why, git.dir, git.bytes), (Some("protected"), true, 0));
    assert!(!page.items.iter().any(|f| f.name == "objeto"));

    // By folder, and the largest first inside each one.
    let order: Vec<(&str, &str)> = page
        .items
        .iter()
        .filter(|f| f.why.is_none() && !f.name.starts_with("doble"))
        .map(|f| (f.folder.as_str(), f.name.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            ("", "suelto.tmp"),
            ("a", "otro.TMP"),
            ("b", "grande.bin"),
            ("b", "chico.bin")
        ]
    );
}

#[test]
fn req008_the_search_is_literal_and_the_pages_follow_each_other() {
    let (cx, scan_id) = fixture();
    let p = preview(&cx, scan_id, &["user-temp"]);
    let names = |query: &str| -> Vec<String> {
        files(&cx, &p, "user-temp", query)
            .items
            .into_iter()
            .map(|f| f.name)
            .collect()
    };
    assert_eq!(names(r"B\GR"), ["grande.bin"]);
    assert_eq!(names(".tmp"), ["suelto.tmp", "otro.TMP"]);
    for nothing in ["*.tmp", ".*", "[a-z]", "Users"] {
        assert!(names(nothing).is_empty(), "{nothing}");
    }
    let found = files(&cx, &p, "user-temp", ".tmp");
    assert_eq!(found.matched, 2);
    assert!(found.matched < found.total && found.matched_bytes < found.bytes);

    let id = id_of(&p, "user-temp");
    let all = files(&cx, &p, "user-temp", "").items;
    let mut paged = Vec::new();
    for offset in (0..10).step_by(3) {
        let page = get_plan_files(&cx.state, &p.plan_id, id, "", offset, 3).expect("page");
        paged.extend(page.items);
    }
    assert_eq!(paged, all);
}

#[test]
fn req008_only_a_folder_of_a_stored_plan_of_the_live_scan_has_a_list() {
    let (cx, scan_id) = fixture();
    let p = preview(&cx, scan_id, &["user-temp", "pnpm-store-prune"]);
    let ask = |plan: &str, id: u32, query: &str, limit: u32| {
        code(get_plan_files(&cx.state, plan, id, query, 0, limit))
    };
    let temp = id_of(&p, "user-temp");
    assert_eq!(
        ask(&p.plan_id, id_of(&p, "pnpm-store-prune"), "", 10),
        ErrorCode::Rejected
    );
    assert_eq!(ask(&p.plan_id, 9, "", 10), ErrorCode::Rejected);
    assert_eq!(ask("otro", temp, "", 10), ErrorCode::Rejected);
    let long = "a".repeat(201);
    for (query, limit) in [("", 0), ("", 501), ("a\nb", 10), (long.as_str(), 10)] {
        assert_eq!(
            ask(&p.plan_id, temp, query, limit),
            ErrorCode::InvalidArgument
        );
    }
    // Another scan: the plan is of one that is no longer there.
    scan(&cx, "C");
    assert_eq!(ask(&p.plan_id, temp, "", 10), ErrorCode::Rejected);
}

// Audit 0.8.1, REQ-003: a file from today stays, is not in the figure and says why.
#[test]
fn req003_what_is_too_recent_is_listed_as_kept() {
    let (cx, _) = fixture();
    cx.tree
        .file(&format!(r"{TEMP}\hoy.bin"), &[7u8; 80_000])
        .expect("file");
    let scan_id = scan(&cx, "C");
    let p = preview(&cx, scan_id, &["user-temp"]);
    let page = files(&cx, &p, "user-temp", "");
    let today = page
        .items
        .iter()
        .find(|f| f.name == "hoy.bin")
        .expect("row");
    assert_eq!((today.why, today.bytes), (Some("recent"), 0));
    let sum: u64 = page.items.iter().map(|f| f.bytes).sum();
    assert!(sum > 0);
    assert_eq!((sum, page.bytes), (size_of(&p, "user-temp"), sum));
}
