//! Audit 0.8.1: chosen candidates that stay out of the plan with their reason (REQ-001, REQ-008).

use super::super::super::clean::PreviewSkippedDto;
use super::*;

const NUGET: &str = r"Users\usuario\.nuget\packages";

fn skipped(candidate_id: u32, rule: &str, reason: &'static str) -> PreviewSkippedDto {
    PreviewSkippedDto {
        candidate_id,
        rule_id: rule.to_owned(),
        reason,
        tool: String::new(),
    }
}

fn with_nuget(extra: &[&str]) -> (Cx, u64) {
    let cx = cx(vec![]);
    for rel in [r"mipaquete\1.0.0\a.dll"].iter().chain(extra) {
        cx.tree
            .file(&format!(r"{NUGET}\{rel}"), &[7u8; 20_000])
            .expect("file");
    }
    let scan_id = scan(&cx, "C");
    (cx, scan_id)
}

/// Turns the folder of a package into the OneDrive folder: protected for where it is.
fn move_one_drive_into(cx: &Cx, package: &str) {
    let folder = cx.tree.root().join(NUGET).join(package);
    *cx.backend.platform.one_drive.lock().expect("one drive") = Some(folder);
}

fn preview_ids(cx: &Cx, scan_id: u64) -> (clean::PreviewDto, u32) {
    let nuget = candidate(cx, scan_id, "nuget-cache");
    let crash = candidate(cx, scan_id, "crashdumps");
    let p = clean::build_preview(&cx.state, scan_id, &[nuget, crash]).expect("preview");
    (p, nuget)
}

fn only_crashdumps(cx: &Cx, p: &clean::PreviewDto) {
    let rules: Vec<&str> = p.items.iter().map(|i| i.rule_id.as_str()).collect();
    assert_eq!(rules, ["crashdumps"]);
    clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(p), &[]).expect("run");
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn req001_a_tool_with_nothing_kept_inside_enters_the_plan() {
    let (cx, scan_id) = with_nuget(&[]);
    let (p, _) = preview_ids(&cx, scan_id);
    assert_eq!(p.items.len(), 2);
    assert!(p.skipped.is_empty());
}

// The exclusion is saved after the scan: what counts is the list at the time of the preview.
#[test]
fn req001_a_tool_with_an_exclusion_inside_stays_out_with_its_reason() {
    let (cx, scan_id) = with_nuget(&[r"otro\1.0.0\b.dll"]);
    let package = cx.tree.root().join(NUGET).join("mipaquete");
    save_exclusions(&cx, vec![package.to_string_lossy().into_owned()]);
    let (p, nuget) = preview_ids(&cx, scan_id);
    assert_eq!(
        p.skipped,
        [skipped(nuget, "nuget-cache", "excluded_inside")]
    );
    only_crashdumps(&cx, &p);
}

// A `.git`, a `secrets` or a `.env` that a package brings is the content of the cache.
#[test]
fn req001_the_names_its_packages_bring_do_not_hold_a_tool_back() {
    let (cx, scan_id) = with_nuget(&[r"otro\.git\HEAD", r"otro\secrets\k.js", r"otro\.env.local"]);
    let (p, _) = preview_ids(&cx, scan_id);
    assert_eq!(p.items.len(), 2);
    assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    assert_eq!(run_nuget(&cx, scan_id, || {}), "command_ran");
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn req001_a_folder_of_a_tool_that_holds_a_protected_place_is_not_offered() {
    let cx = cx(vec![]);
    cx.tree
        .file(&format!(r"{NUGET}\nube\a.txt"), &[7u8; 20_000])
        .expect("file");
    move_one_drive_into(&cx, "nube");
    let scan_id = scan(&cx, "C");
    let page = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    assert!(page.items.iter().all(|c| c.rule_id != "nuget-cache"));
}

// If a protected place ever reaches the preview inside the folder of a tool, it says so.
#[test]
fn req001_a_protected_place_in_the_candidate_of_a_tool_leaves_it_out() {
    let (cx, scan_id) = with_nuget(&[]);
    let id = candidate(&cx, scan_id, "nuget-cache");
    let loaded = cx.state.hub.loaded(scan_id).expect("scan");
    let mut nuget = loaded.report().candidates[id as usize].clone();
    let rules = spacewise_rules::load::load_embedded().expect("rules");
    let rule = rules
        .active()
        .find(|r| r.id == "nuget-cache")
        .expect("rule");
    assert_eq!(clean::left_out_reason(&nuget, rule), None);
    nuget.protected_entries.push(nuget.node);
    assert_eq!(
        clean::left_out_reason(&nuget, rule),
        Some("protected_inside")
    );
}

// An exclusion is what the person can change: it is the reason shown when there are both.
#[test]
fn req001_an_exclusion_is_named_before_a_protected_entry() {
    let (cx, scan_id) = with_nuget(&[]);
    // Created after the scan: only the check before the launch sees them.
    for package in ["excluido", "nube"] {
        cx.tree
            .file(&format!(r"{NUGET}\{package}\a.dll"), &[7u8; 100])
            .expect("file");
    }
    let package = cx.tree.root().join(NUGET).join("excluido");
    save_exclusions(&cx, vec![package.to_string_lossy().into_owned()]);
    let result = run_nuget(&cx, scan_id, || move_one_drive_into(&cx, "nube"));
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
    assert_eq!(result, "command_not_run:excluded_inside");
}

#[test]
fn req008_a_candidate_deleted_after_the_scan_leaves_the_rest_of_the_preview() {
    let cx = cx(vec![]);
    let scan_id = scan(&cx, "C");
    let crash = candidate(&cx, scan_id, "crashdumps");
    let d3d = candidate(&cx, scan_id, "d3d-shader-cache");
    fs::remove_dir_all(cx.tree.root().join(D3D)).expect("remove");
    let p = clean::build_preview(&cx.state, scan_id, &[d3d, crash]).expect("preview");
    assert_eq!(p.skipped, [skipped(d3d, "d3d-shader-cache", "missing")]);
    only_crashdumps(&cx, &p);
}

#[test]
fn req008_a_path_over_260_characters_is_not_taken_for_a_missing_one() {
    let tree = SyntheticTree::new().expect("tree");
    let file = tree.long_path_file(400).expect("long path");
    let path = file.to_string_lossy();
    let path = path.trim_start_matches(r"\\?\");
    assert!(path.len() > 260);
    assert!(!clean::is_gone(path));
    assert!(clean::is_gone(&format!("{path}.other")));
}

/// Runs a plan with only `nuget-cache` and returns the result of its item.
fn run_nuget(cx: &Cx, scan_id: u64, before_run: impl FnOnce()) -> String {
    let p = preview(cx, scan_id, &["nuget-cache"]);
    assert_eq!(p.items.len(), 1, "the scan did not see it: {:?}", p.skipped);
    before_run();
    let report = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]).expect("run");
    report.items[0].result.clone()
}

// Security review: the plan comes from the scan in memory; the folder is read again right before
// the tool is launched.
#[test]
fn req001_a_folder_created_after_the_scan_and_excluded_stops_the_tool() {
    let (cx, scan_id) = with_nuget(&[]);
    cx.tree
        .file(&format!(r"{NUGET}\nuevo\a.dll"), &[7u8; 100])
        .expect("file");
    let package = cx.tree.root().join(NUGET).join("nuevo");
    save_exclusions(&cx, vec![package.to_string_lossy().into_owned()]);
    let result = run_nuget(&cx, scan_id, || {});
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
    assert_eq!(result, "command_not_run:excluded_inside");
}

#[test]
fn req001_something_protected_created_after_the_preview_stops_the_tool() {
    let (cx, scan_id) = with_nuget(&[]);
    let result = run_nuget(&cx, scan_id, || {
        cx.tree
            .file(&format!(r"{NUGET}\nube\a.txt"), b"x")
            .expect("file");
        move_one_drive_into(&cx, "nube");
    });
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
    assert_eq!(result, "command_not_run:protected_inside");
}

// Security review: `dotnet nuget locals all --clear` empties more folders than the one of the rule.
#[test]
fn req001_an_exclusion_in_another_folder_a_tool_empties_stops_it() {
    let other = r"Users\usuario\AppData\Local\NuGet\v3-cache\feed";
    let save = |cx: &Cx| {
        let folder = cx.tree.root().join(other);
        save_exclusions(cx, vec![folder.to_string_lossy().into_owned()]);
    };
    let (cx, scan_id) = with_nuget(&[]);
    save(&cx);
    // Created after the preview: only the check before the launch sees it.
    let result = run_nuget(&cx, scan_id, || {
        cx.tree
            .file(&format!(r"{other}\a.dat"), b"x")
            .expect("file");
    });
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
    assert_eq!(result, "command_not_run:excluded_inside");
    // Now the preview says it.
    let (p, nuget) = preview_ids(&cx, scan_id);
    assert_eq!(
        p.skipped,
        [skipped(nuget, "nuget-cache", "excluded_inside")]
    );
    save_exclusions(&cx, vec![]);
    assert_eq!(run_nuget(&cx, scan_id, || {}), "command_ran");
}

#[test]
fn req001_with_nothing_kept_on_the_disk_the_tool_runs() {
    let (cx, scan_id) = with_nuget(&[]);
    assert_eq!(run_nuget(&cx, scan_id, || {}), "command_ran");
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 1);
}

// Security review: a plan built with the old list cannot run while the trees are recomputed.
#[test]
fn a_plan_is_gone_before_the_new_exclusions_are_applied_to_the_trees() {
    let (cx, scan_id) = with_nuget(&[]);
    let p = preview(&cx, scan_id, &["nuget-cache"]);
    let platform = Arc::clone(&cx.backend.platform);
    let calls = platform.rule_env_calls.load(Ordering::SeqCst);
    platform.gate.set(false);
    let result = thread::scope(|s| {
        let saving = s.spawn(|| save_exclusions(&cx, vec![r"D:\other".to_owned()]));
        let start = std::time::Instant::now();
        while platform.rule_env_calls.load(Ordering::SeqCst) == calls && start.elapsed() < WAIT {
            thread::sleep(std::time::Duration::from_millis(5));
        }
        let result = clean::run_cleanup(&cx.state, &p.plan_id, &all_ids(&p), &[]);
        platform.gate.set(true);
        saving.join().expect("save");
        result
    });
    assert_eq!(code(result), ErrorCode::Rejected);
    assert_eq!(cx.backend.command_calls.load(Ordering::SeqCst), 0);
}
