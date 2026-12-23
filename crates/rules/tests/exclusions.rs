//! REQ-097 and REQ-030 (rewritten): user exclusions. The matcher (`*`, `?`, `**`, case like
//! NTFS, known variables), the validation on save, that an excluded path leaves the candidates
//! and that no pattern can take protection away.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use spacewise_rules::candidates::{Candidate, CandidateReport};
use spacewise_rules::estimate::{Estimate, LinkSource};
use spacewise_rules::exclusions::{
    ExclusionErrorKind, ExclusionSet, MAX_EXCLUSIONS, MAX_PATTERN_CHARS, apply_to_report,
    normalize_patterns, read_from_settings,
};
use spacewise_rules::ffi::links::LinkInfo;
use spacewise_rules::model::{Method, Risk};
use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase, normalize_basic};
use spacewise_rules::policy::{Actionability, InformativeReason};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet, Tier};
use spacewise_scanner::tree::{NodeFlags, NodeId, NodeInfo, Tree, TreeBuilder};

fn env() -> MapEnv {
    MapEnv::new(&[
        ("SystemRoot", r"C:\Windows"),
        ("SystemDrive", "C:"),
        ("ProgramFiles", r"C:\Program Files"),
        ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
        ("ProgramData", r"C:\ProgramData"),
        ("USERPROFILE", r"C:\Users\usuario"),
        ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
        ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
        ("TEMP", r"C:\Users\usuario\AppData\Local\Temp"),
    ])
}

fn strings(patterns: &[&str]) -> Vec<String> {
    patterns.iter().map(|p| (*p).to_owned()).collect()
}

fn set(patterns: &[&str]) -> ExclusionSet {
    ExclusionSet::compile(&strings(patterns), &env(), &UnicodeUpCase, &NoShortNames).unwrap()
}

fn excluded(s: &ExclusionSet, path: &str) -> bool {
    s.is_excluded(&normalize_basic(path).unwrap())
}

// ---- matcher -------------------------------------------------------------------------------

#[test]
fn a_plain_folder_excludes_itself_and_everything_below() {
    let s = set(&[r"D:\Projects\keep"]);
    assert!(excluded(&s, r"D:\Projects\keep"));
    assert!(excluded(&s, r"D:\Projects\keep\target\debug"));
    assert!(!excluded(&s, r"D:\Projects\keeper"));
    assert!(!excluded(&s, r"D:\Projects"));
    assert!(!excluded(&s, r"E:\Projects\keep"));
}

#[test]
fn matching_ignores_case_like_ntfs() {
    let s = set(&[r"d:\projects\KEEP\*.Log"]);
    assert!(excluded(&s, r"D:\PROJECTS\keep\Build.LOG"));
    assert!(excluded(&s, r"d:\Projects\Keep\build.log\inner"));
    assert!(!excluded(&s, r"D:\Projects\keep\build.txt"));
    // Non-ASCII letters fold too.
    let s = set(&[r"D:\Música\Ñandú"]);
    assert!(excluded(&s, r"D:\MÚSICA\ñANDÚ\x"));
}

#[test]
fn star_and_question_mark_stay_inside_one_component() {
    let s = set(&[r"D:\work\*\dist", r"D:\v?\cache"]);
    assert!(excluded(&s, r"D:\work\app\dist"));
    assert!(!excluded(&s, r"D:\work\a\b\dist"));
    assert!(!excluded(&s, r"D:\work\dist"));
    assert!(excluded(&s, r"D:\v1\cache"));
    assert!(!excluded(&s, r"D:\v10\cache"));
    assert!(!excluded(&s, r"D:\v\cache"));
}

#[test]
fn double_star_spans_any_number_of_components() {
    let s = set(&[r"D:\work\**\dist"]);
    assert!(excluded(&s, r"D:\work\dist"));
    assert!(excluded(&s, r"D:\work\a\dist"));
    assert!(excluded(&s, r"D:\work\a\b\c\dist\x.js"));
    assert!(!excluded(&s, r"D:\work\a\distx"));
    assert!(!excluded(&s, r"D:\other\a\dist"));

    let any = set(&[r"**\node_modules\.cache"]);
    assert!(excluded(&any, r"C:\a\node_modules\.cache"));
    assert!(excluded(&any, r"E:\x\y\z\node_modules\.cache\b"));
    assert!(!excluded(&any, r"C:\a\node_modules\other"));

    let middle = set(&[r"D:\**\logs\**\*.old"]);
    assert!(excluded(&middle, r"D:\logs\a.old"));
    assert!(excluded(&middle, r"D:\a\logs\b\c\d.old"));
    assert!(!excluded(&middle, r"D:\a\logs\b\c\d.new"));
}

#[test]
fn known_variables_expand_from_the_environment() {
    let s = set(&[r"%LOCALAPPDATA%\npm-cache\_cacache", r"%temp%\keep*"]);
    assert!(excluded(
        &s,
        r"C:\Users\usuario\AppData\Local\npm-cache\_cacache\index"
    ));
    assert!(excluded(&s, r"C:\Users\usuario\AppData\Local\Temp\keepme"));
    assert!(!excluded(&s, r"C:\Users\usuario\AppData\Local\Temp\other"));
}

#[test]
fn a_variable_missing_on_this_machine_matches_nothing() {
    let s = set(&[r"%ONEDRIVE%\keep", r"D:\keep"]);
    assert_eq!(s.unresolved(), [r"%ONEDRIVE%\keep".to_owned()]);
    assert_eq!(s.len(), 1);
    assert!(excluded(&s, r"D:\keep"));
    assert!(!excluded(&s, r"C:\keep"));
}

#[test]
fn unc_shares_and_whole_drives_can_be_excluded() {
    let s = set(&[r"\\srv\share\keep", "E:"]);
    assert!(excluded(&s, r"\\SRV\Share\keep\a"));
    assert!(!excluded(&s, r"\\srv\share\other"));
    assert!(excluded(&s, r"E:\anything\at\all"));
}

#[test]
fn an_empty_set_excludes_nothing_even_unnormalizable_paths() {
    let s = ExclusionSet::empty();
    assert!(s.is_empty());
    assert!(!excluded(&s, r"C:\x"));
    assert!(!s.is_excluded_path("relative", &UnicodeUpCase, &NoShortNames));
    // With patterns, a path that cannot be normalized counts as excluded (fails closed).
    let s = set(&[r"D:\keep"]);
    assert!(s.is_excluded_path(r"C:\x:stream", &UnicodeUpCase, &NoShortNames));
}

// ---- validation on save --------------------------------------------------------------------

#[test]
fn patterns_are_normalized_and_deduplicated_without_case() {
    let out = normalize_patterns(&strings(&[
        " d:/Projects//keep/ ",
        r"D:\PROJECTS\KEEP",
        r"%localappdata%\x\**\**",
        r"**\**\node_modules",
    ]))
    .unwrap();
    assert_eq!(
        out,
        strings(&[
            r"D:\Projects\keep",
            r"%LOCALAPPDATA%\x\**",
            r"**\node_modules"
        ])
    );
}

#[test]
fn invalid_patterns_are_rejected_with_their_position() {
    let cases: Vec<(String, ExclusionErrorKind)> = vec![
        ("   ".to_owned(), ExclusionErrorKind::Empty),
        (
            format!(r"D:\{}", "a".repeat(MAX_PATTERN_CHARS)),
            ExclusionErrorKind::TooLong,
        ),
        (r"Projects\keep".to_owned(), ExclusionErrorKind::NotAbsolute),
        (r"\keep".to_owned(), ExclusionErrorKind::NotAbsolute),
        (r"D:keep".to_owned(), ExclusionErrorKind::NotAbsolute),
        (
            r"D:\a\b.txt:stream".to_owned(),
            ExclusionErrorKind::InvalidChar,
        ),
        ("D:\\a\u{7}".to_owned(), ExclusionErrorKind::InvalidChar),
        (r"D:\a|b".to_owned(), ExclusionErrorKind::InvalidChar),
        (
            r"%PATH%\x".to_owned(),
            ExclusionErrorKind::UnknownVariable("PATH".to_owned()),
        ),
        (r"%TEMP\x".to_owned(), ExclusionErrorKind::UnclosedVariable),
        (r"%TEMP%x".to_owned(), ExclusionErrorKind::NotAbsolute),
        (
            r"D:\%TEMP%".to_owned(),
            ExclusionErrorKind::VariableNotAtStart,
        ),
        (r"D:\a\..\b".to_owned(), ExclusionErrorKind::DotComponent),
        (r"D:\.\b".to_owned(), ExclusionErrorKind::DotComponent),
        (r"D:\a**\b".to_owned(), ExclusionErrorKind::BadDoubleStar),
        (r"***\b".to_owned(), ExclusionErrorKind::BadDoubleStar),
        (
            format!(r"D:{}", r"\a".repeat(65)),
            ExclusionErrorKind::TooDeep,
        ),
    ];
    for (pattern, kind) in cases {
        let list = vec![r"D:\fine".to_owned(), pattern.clone()];
        let error = normalize_patterns(&list).expect_err(&pattern);
        assert_eq!(error.index, Some(1), "{pattern}");
        assert_eq!(error.kind, kind, "{pattern}");
        assert!(error.to_string().starts_with("exclusión 2: "), "{error}");
        // `compile` applies the same validation to a list read from disk.
        assert!(
            ExclusionSet::compile(&list, &env(), &UnicodeUpCase, &NoShortNames).is_err(),
            "{pattern}"
        );
    }
}

#[test]
fn more_than_the_maximum_is_rejected() {
    let ok: Vec<String> = (0..MAX_EXCLUSIONS).map(|i| format!(r"D:\k{i}")).collect();
    assert_eq!(normalize_patterns(&ok).unwrap().len(), MAX_EXCLUSIONS);
    let mut too_many = ok;
    too_many.push(r"D:\one-more".to_owned());
    let error = normalize_patterns(&too_many).unwrap_err();
    assert_eq!(error.index, None);
    assert_eq!(
        error.kind,
        ExclusionErrorKind::TooMany {
            count: MAX_EXCLUSIONS + 1
        }
    );
}

#[test]
fn the_settings_file_is_read_strictly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    assert_eq!(read_from_settings(&path).unwrap(), Vec::<String>::new());
    std::fs::write(&path, br#"{"version":4}"#).unwrap();
    assert_eq!(read_from_settings(&path).unwrap(), Vec::<String>::new());
    std::fs::write(&path, br#"{"version":5,"exclusions":["d:/keep"]}"#).unwrap();
    assert_eq!(read_from_settings(&path).unwrap(), strings(&[r"D:\keep"]));
    for bad in [
        &br#"{"exclusions":["relative"]}"#[..],
        br#"{"exclusions":"D:\\keep"}"#,
        br#"{"exclusions":[1]}"#,
        b"not json",
    ] {
        std::fs::write(&path, bad).unwrap();
        assert!(read_from_settings(&path).is_err());
    }
    std::fs::write(&path, vec![b' '; 300 * 1024]).unwrap();
    assert!(read_from_settings(&path).is_err());
}

// ---- REQ-030: exclusions only add protection -------------------------------------------------

#[test]
fn no_pattern_can_unprotect_anything() {
    let plain = ProtectedSet::build_basic(&env(), &FixedSyncRoots::default());
    let roots: Vec<String> = plain.roots().iter().map(|r| r.to_string()).collect();
    assert!(roots.len() > 20);
    let pattern_lists: Vec<Vec<&str>> = vec![
        vec![],
        vec!["**"],
        vec![r"C:\Windows", r"%USERPROFILE%\Documents"],
        vec![r"**\.git", r"C:\Program Files\**\*"],
        vec![r"D:\unrelated"],
    ];
    let mut probes: Vec<String> = Vec::new();
    for r in &roots {
        probes.push(r.clone());
        probes.push(format!(r"{r}\child\file.txt"));
    }
    probes.extend(strings(&[
        r"D:\Projects\app\.git\objects",
        r"D:\SteamLibrary\steamapps\common\Game",
        r"D:\Projects\app\.env.local",
        r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Default\Cookies",
        r"C:\x:stream",
        "relative",
    ]));
    for list in pattern_lists {
        let layered = ProtectedSet::build_basic(&env(), &FixedSyncRoots::default())
            .with_exclusions(set(&list));
        for p in &probes {
            if plain.is_protected(p) {
                assert!(layered.is_protected(p), "{list:?} unprotected {p}");
            }
        }
        // `covers_protected` (rule root validation) never shrinks either.
        for r in &roots {
            assert!(layered.covers_protected(r));
        }
    }
}

#[test]
fn layered_exclusions_add_protection() {
    let layered = ProtectedSet::build_basic(&env(), &FixedSyncRoots::default())
        .with_exclusions(set(&[r"%TEMP%\keep", r"D:\Projects\**\dist"]));
    assert!(layered.is_protected(r"C:\Users\usuario\AppData\Local\Temp\keep\a.txt"));
    assert!(layered.is_protected(r"D:\Projects\web\app\dist"));
    assert!(!layered.is_protected(r"C:\Users\usuario\AppData\Local\Temp\other"));
    assert!(!layered.is_protected(r"D:\Projects\web\app\src"));
    assert_eq!(layered.exclusions().len(), 2);
}

#[test]
fn layered_exclusions_hold_in_the_expert_scope_and_keep_the_tiers() {
    // The expert-mode and duplicates removals enforce only the System tier (REQ-091, REQ-096);
    // the user's exclusions still protect there (REQ-097), and the tiers are unchanged.
    let layered = ProtectedSet::build_basic(&env(), &FixedSyncRoots::default())
        .with_exclusions(set(&[r"%USERPROFILE%\Downloads\keep"]))
        .system_tier_only();
    assert!(layered.is_protected(r"C:\Users\usuario\Downloads\keep\a.txt"));
    assert!(!layered.is_protected(r"C:\Users\usuario\Downloads\setup.exe"));
    assert!(layered.is_protected(r"C:\Windows\notepad.exe"));
    assert_eq!(
        layered.tier_of(r"C:\Users\usuario\Downloads"),
        Some(Tier::UserData)
    );
    // The same order of construction as the app's: exclusions layered after the scope.
    let other = ProtectedSet::build_basic(&env(), &FixedSyncRoots::default())
        .system_tier_only()
        .with_exclusions(set(&[r"%USERPROFILE%\Downloads\keep"]));
    assert!(other.is_protected(r"C:\Users\usuario\Downloads\keep"));
    assert!(!other.is_protected(r"C:\Users\usuario\Downloads\other"));
}

// ---- candidates (REQ-097: never a candidate of any rule) -------------------------------------

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

struct OneLink;

impl LinkSource for OneLink {
    fn link_info(&self, path: &str) -> Option<LinkInfo> {
        let index = path.bytes().fold(1u64, |h, b| {
            h.wrapping_mul(1_099_511_628_211).wrapping_add(u64::from(b))
        });
        Some(LinkInfo {
            volume_serial: 7,
            file_index: index,
            links: 1,
        })
    }
}

/// `C:\` with `Temp\keep\a` (100), `Temp\b` (50), `Cache\c` (30) and `Cache\inner\d` (20).
fn tree() -> (Tree, [NodeId; 4]) {
    let mut b = TreeBuilder::new();
    let dir = NodeInfo {
        flags: NodeFlags::DIR,
        ..NodeInfo::default()
    };
    let file = |n: u64| NodeInfo {
        flags: NodeFlags::NONE,
        logical: n,
        on_disk: n,
    };
    let root = b.add(None, &w(r"C:\"), dir).unwrap();
    let temp = b.add(Some(root), &w("Temp"), dir).unwrap();
    let keep = b.add(Some(temp), &w("keep"), dir).unwrap();
    b.add(Some(keep), &w("a"), file(100)).unwrap();
    b.add(Some(temp), &w("b"), file(50)).unwrap();
    let cache = b.add(Some(root), &w("Cache"), dir).unwrap();
    b.add(Some(cache), &w("c"), file(30)).unwrap();
    let inner = b.add(Some(cache), &w("inner"), dir).unwrap();
    b.add(Some(inner), &w("d"), file(20)).unwrap();
    (b.finish(), [temp, keep, cache, inner])
}

fn candidate(tree: &Tree, rule: &str, node: NodeId, actionability: Actionability) -> Candidate {
    Candidate {
        rule_id: rule.to_owned(),
        node,
        path: tree.path(node),
        risk: Risk::Safe,
        method: Method::Recycle,
        regenerates: true,
        actionability,
        preselected: true,
        permanent_delete_allowed: false,
        estimate: Estimate {
            on_disk: tree.on_disk(node),
            logical: tree.logical(node),
            files: 1,
            ..Estimate::default()
        },
        contents_only: false,
        protected_inside: false,
        protected_entries: Vec::new(),
        excluded_entries: Vec::new(),
        recent_entries: Vec::new(),
        nested_in: None,
    }
}

fn report(tree: &Tree, nodes: [NodeId; 4]) -> CandidateReport {
    let [temp, _keep, cache, inner] = nodes;
    let mut inner_c = candidate(tree, "inner", inner, Actionability::Executable);
    inner_c.nested_in = Some(1);
    CandidateReport {
        candidates: vec![
            candidate(tree, "temp", temp, Actionability::Executable),
            candidate(tree, "cache", cache, Actionability::Executable),
            inner_c,
            candidate(
                tree,
                "info",
                cache,
                Actionability::Informative(InformativeReason::RequiresAdmin),
            ),
        ],
        disabled: Vec::new(),
    }
}

fn apply(tree: &Tree, report: CandidateReport, patterns: &[&str]) -> CandidateReport {
    apply_to_report(
        report,
        tree,
        &set(patterns),
        &UnicodeUpCase,
        &NoShortNames,
        &OneLink,
    )
}

#[test]
fn an_empty_set_leaves_the_report_alone() {
    let (tree, nodes) = tree();
    let before = report(&tree, nodes);
    assert_eq!(apply(&tree, before.clone(), &[]), before);
}

#[test]
fn an_excluded_path_leaves_the_candidates_whatever_its_rule() {
    let (tree, nodes) = tree();
    let out = apply(&tree, report(&tree, nodes), &[r"C:\cache"]);
    let rules: Vec<&str> = out.candidates.iter().map(|c| c.rule_id.as_str()).collect();
    // The executable, the nested and the informative candidates on `C:\Cache` are all gone.
    assert_eq!(rules, ["temp"]);
    assert!(out.candidates.iter().all(|c| c.nested_in.is_none()));
}

#[test]
fn excluded_entries_inside_a_candidate_are_kept_and_free_nothing() {
    let (tree, nodes) = tree();
    let out = apply(&tree, report(&tree, nodes), &[r"C:\Temp\keep"]);
    let temp = out.candidates.iter().find(|c| c.rule_id == "temp").unwrap();
    assert!(temp.protected_inside);
    assert!(temp.contents_only);
    assert_eq!(temp.estimate.on_disk, 50);
    // Re-sorted: `Cache` (50) ties on size, then by rule id; `inner` still points at `cache`.
    let cache_pos = out
        .candidates
        .iter()
        .position(|c| c.rule_id == "cache")
        .unwrap();
    let inner = out
        .candidates
        .iter()
        .find(|c| c.rule_id == "inner")
        .unwrap();
    assert_eq!(inner.nested_in, Some(cache_pos));
}

#[test]
fn an_excluded_folder_takes_its_nested_candidates_with_it() {
    let (tree, nodes) = tree();
    let [_, _, cache, inner] = nodes;
    let mut r = report(&tree, nodes);
    // `Cache` holds `inner`, which holds a third candidate on the same folder.
    let mut third = candidate(&tree, "third", inner, Actionability::Executable);
    third.nested_in = Some(2);
    r.candidates.push(third);
    let out = apply(&tree, r, &[r"C:\Cache\inner"]);
    let rules: Vec<&str> = out.candidates.iter().map(|c| c.rule_id.as_str()).collect();
    assert!(!rules.contains(&"inner") && !rules.contains(&"third"));
    let cache_c = out
        .candidates
        .iter()
        .find(|c| c.node == cache && c.rule_id == "cache");
    assert!(cache_c.is_some_and(|c| c.protected_inside && c.estimate.on_disk == 30));
}
