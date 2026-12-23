//! T24 of 0.4 (REQ-031): a cleanup inside another one counts once and runs once.

use super::*;

const TEMP: &str = r"Users\usuario\AppData\Local\Temp";
const STORE: &str = r"Users\usuario\AppData\Local\pnpm\store";

/// A tree with three nested folders (`Temp` > `node_modules` > `.angular\cache`) when `projects`
/// is inside `Temp`, or folders inside what pnpm cleans when it is its store.
fn nested(projects: &str, files: &[(&str, usize)]) -> (Cx, u64) {
    let cx = cx(vec![]);
    for (rel, len) in files {
        cx.tree
            .file(&format!(r"{projects}\{rel}"), &vec![7u8; *len])
            .expect("file");
    }
    let dir = cx.tree.root().join(projects);
    make_old(&dir);
    cx.state
        .lock_settings()
        .settings
        .markers
        .insert("Projects".to_owned(), dir.to_string_lossy().into_owned());
    *cx.backend.platform.known_dir.lock().unwrap() = Some(dir);
    let scan_id = scan(&cx, "C");
    (cx, scan_id)
}

fn three_levels() -> (Cx, u64) {
    nested(
        TEMP,
        &[
            ("suelto.tmp", 100_000),
            (r"app\package.json", 10),
            (r"app\node_modules\angular.json", 10),
            (r"app\node_modules\lib.js", 60_000),
            (r"app\node_modules\.angular\cache\x.bin", 40_000),
        ],
    )
}

/// `v11` is what the tool cleans; inside it there is a folder of another rule.
fn inside_a_tool() -> (Cx, u64) {
    nested(
        STORE,
        &[
            (r"v11\package.json", 10),
            (r"v11\node_modules\lib.js", 300_000),
        ],
    )
}

fn size(cx: &Cx, scan_id: u64, rule: &str) -> u64 {
    read::get_recommendations(&cx.state, scan_id, 0, 500)
        .expect("page")
        .items
        .iter()
        .find(|c| c.rule_id == rule)
        .expect("candidate")
        .freeable_bytes
}

fn rules(p: &clean::PreviewDto) -> Vec<&str> {
    p.items.iter().map(|i| i.rule_id.as_str()).collect()
}

fn contained(cx: &Cx, scan_id: u64, pairs: &[(&str, &str)]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = pairs
        .iter()
        .map(|(inner, outer)| (candidate(cx, scan_id, inner), candidate(cx, scan_id, outer)))
        .collect();
    out.sort_unstable();
    out
}

fn contained_of(p: &clean::PreviewDto) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = p
        .contained
        .iter()
        .map(|c| (c.candidate_id, c.inside))
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn req031_a_cleanup_inside_a_chosen_folder_is_in_the_plan_once() {
    let (cx, scan_id) = three_levels();
    let temp = size(&cx, scan_id, "user-temp");
    let modules = size(&cx, scan_id, "node-modules-projects");
    let cache = size(&cx, scan_id, "angular-cache");
    assert!(temp > modules && modules > cache && cache > 0);

    // Each one alone: its own size, nothing inside anything.
    for (rule, bytes) in [
        ("user-temp", temp),
        ("node-modules-projects", modules),
        ("angular-cache", cache),
    ] {
        let p = preview(&cx, scan_id, &[rule]);
        assert_eq!((rules(&p), p.total_bytes), (vec![rule], bytes));
        assert!(p.contained.is_empty());
    }

    // Two levels, in any order.
    for chosen in [
        ["angular-cache", "node-modules-projects"],
        ["node-modules-projects", "angular-cache"],
    ] {
        let p = preview(&cx, scan_id, &chosen);
        assert_eq!(rules(&p), ["node-modules-projects"]);
        assert_eq!((p.items[0].size_on_disk, p.total_bytes), (modules, modules));
        assert_eq!(
            contained_of(&p),
            contained(&cx, scan_id, &[("angular-cache", "node-modules-projects")])
        );
    }

    // Three levels: everything is inside the outermost; a gap in the middle changes nothing.
    let p = preview(
        &cx,
        scan_id,
        &["angular-cache", "node-modules-projects", "user-temp"],
    );
    assert_eq!((rules(&p), p.total_bytes), (vec!["user-temp"], temp));
    assert_eq!(
        contained_of(&p),
        contained(
            &cx,
            scan_id,
            &[
                ("angular-cache", "user-temp"),
                ("node-modules-projects", "user-temp")
            ]
        )
    );
    let p = preview(&cx, scan_id, &["angular-cache", "user-temp"]);
    assert_eq!((rules(&p), p.total_bytes), (vec!["user-temp"], temp));
}

#[test]
fn req031_a_contained_cleanup_does_not_run_apart_nor_shows_as_failed() {
    let (cx, scan_id) = three_levels();
    let p = preview(&cx, scan_id, &["angular-cache", "user-temp"]);
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].rule_id, "user-temp");
    assert_eq!(cx.backend.file_calls().len(), 1);
    assert_eq!(report.moved_to_recycle_bin_bytes, p.total_bytes);
}

#[test]
fn req050_what_is_inside_keeps_its_folder_out_of_the_permanent_delete() {
    let (cx, scan_id) = three_levels();
    let alone = preview(&cx, scan_id, &["user-temp"]);
    assert!(alone.items[0].permanent_allowed);
    // `node-modules-projects` only goes to the bin, so neither does the folder that holds it.
    let p = preview(&cx, scan_id, &["user-temp", "node-modules-projects"]);
    assert_eq!(rules(&p), ["user-temp"]);
    assert!(!p.items[0].permanent_allowed);
    assert_eq!(
        code(clean::run_cleanup(
            &cx.state,
            &p.plan_id,
            &all_ids(&p),
            &all_ids(&p)
        )),
        ErrorCode::Rejected
    );
    assert!(cx.backend.file_calls().is_empty());
}

#[test]
fn req031_a_tool_never_absorbs_what_is_inside_its_folder() {
    let (cx, scan_id) = inside_a_tool();
    let tool = size(&cx, scan_id, "pnpm-store-prune");
    let modules = size(&cx, scan_id, "node-modules-projects");
    assert!(tool > modules && modules > 0);

    // With permission, without it, and with the tool chosen first: what is inside goes first.
    for launch in [verified_tool_launch(), unknown_tool_launch("x")] {
        *cx.backend.preview.lock().unwrap() = Some(launch);
        let p = preview(&cx, scan_id, &["pnpm-store-prune", "node-modules-projects"]);
        assert_eq!(rules(&p), ["node-modules-projects", "pnpm-store-prune"]);
        assert_eq!(p.items[0].size_on_disk, modules);
        assert_eq!(p.items[1].size_on_disk, tool - modules);
        assert_eq!(p.total_bytes, tool);
        assert!(p.contained.is_empty());
        for (index, item) in p.items.iter().enumerate() {
            assert_eq!(item.id as usize, index);
        }
        assert_eq!(
            p.items[1].candidate_id,
            candidate(&cx, scan_id, "pnpm-store-prune")
        );
    }

    // Alone, the tool keeps its whole figure.
    let p = preview(&cx, scan_id, &["pnpm-store-prune"]);
    assert_eq!(p.total_bytes, tool);

    // Not installed: it is left out and takes nothing with it.
    *cx.backend.preview.lock().unwrap() = Some(Preview::Guide(
        spacewise_cleaner::command::GuideReason("no está".to_owned()),
    ));
    let p = preview(&cx, scan_id, &["pnpm-store-prune", "node-modules-projects"]);
    assert_eq!(rules(&p), ["node-modules-projects"]);
    assert_eq!((p.total_bytes, p.skipped.len()), (modules, 1));
}

#[test]
fn req031_what_went_with_the_outer_folder_is_not_offered_again() {
    let (cx, scan_id) = three_levels();
    let (temp, modules, cache) = (
        candidate(&cx, scan_id, "user-temp"),
        candidate(&cx, scan_id, "node-modules-projects"),
        candidate(&cx, scan_id, "angular-cache"),
    );
    let log = |detail: &str| {
        let path = cx.tree.root().join(TEMP);
        let line = serde_json::json!({
            "time": "2999-01-01T00:00:00Z", "rule": "user-temp", "path": path, "size": 100,
            "action": "recycle", "result": "contents_moved_to_recycle_bin",
            "detail": detail, "dry_run": false,
        });
        let file = cx.backend.oplog.file_path(0);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("{line}\n")).unwrap();
        let mut ids = cleaned::get_cleaned_since(&cx.state, scan_id).unwrap().ids;
        ids.sort_unstable();
        ids
    };
    let sorted = |mut ids: Vec<u32>| {
        ids.sort_unstable();
        ids
    };
    // It failed: neither the outer one nor what is inside was cleaned.
    assert_eq!(log("recycled=0 kept=0 failed=3"), Vec::<u32>::new());
    // Everything went.
    assert_eq!(
        log("recycled=3 kept=0 failed=0"),
        sorted(vec![temp, modules, cache])
    );
    // Something stayed: only what is no longer on the disk counts.
    assert_eq!(log("recycled=3 kept=0 failed=1"), vec![temp]);
    fs::remove_dir_all(
        cx.tree
            .root()
            .join(TEMP)
            .join(r"app\node_modules\.angular\cache"),
    )
    .unwrap();
    assert_eq!(log("recycled=3 kept=0 failed=1"), sorted(vec![temp, cache]));
}
