//! T8: duplicate files over a real scan of a `TempDir` (REQ-095, REQ-096, REQ-031, REQ-033).
//! The profile is simulated inside the `TempDir` (`USERPROFILE`), so its `Downloads` is user
//! data. The one copy that really goes to the Recycle Bin is this test's own, and its entry is
//! removed from the bin.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use spacewise_cleaner::decide::SkipReason;
use spacewise_cleaner::dry_run::ItemResult;
use spacewise_cleaner::dupes::{FindConfig, Group, RemovalRejected, Report, find, prepare_removal};
use spacewise_cleaner::engine::CancelToken;
use spacewise_cleaner::lock::CleanupLock;
use spacewise_cleaner::manual::{ExpertMode, ManualKind, ManualReport, ReadyItem, run};
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::recycle::Recycler;
use spacewise_cleaner::revalidate::{Context, VolumeProbe};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet, Tier};
use spacewise_scanner::cancel::CancelToken as ScanCancel;
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::tree::Tree;
use spacewise_scanner::volumes::VolumeClass;
use spacewise_scanner::walk::{ScanConfig, scan};
use spacewise_testkit::tree::SyntheticTree;

const KIB: usize = 1024;

struct Fixed;

impl VolumeProbe for Fixed {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        Some(VolumeClass::Fixed)
    }
}

fn s(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

fn protected(profile: &Path) -> ProtectedSet {
    ProtectedSet::build(
        &MapEnv::new(&[("SystemRoot", r"C:\Windows"), ("USERPROFILE", &s(profile))]),
        &FixedSyncRoots::default(),
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
    )
}

fn scan_tree(root: &Path) -> Tree {
    let result = scan(
        root,
        &ScanConfig::default(),
        &ScanCancel::new(),
        &NoProgress,
        &SystemClock::new(),
    )
    .unwrap();
    Tree::from_scan(result)
}

/// `len` bytes that depend on `seed`.
fn content(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from(i % 251).unwrap() ^ seed)
        .collect()
}

const SMALL: FindConfig = FindConfig {
    min_size: 64 * 1024,
};

fn search(tree: &Tree, set: &ProtectedSet) -> Report {
    find(
        tree,
        set,
        SMALL,
        &|_| false,
        &CancelToken::new(),
        &mut |_| {},
    )
}

fn names(group: &Group) -> Vec<String> {
    let mut v: Vec<String> = group
        .copies
        .iter()
        .map(|c| {
            Path::new(&c.path)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    v.sort();
    v
}

fn lock() -> CleanupLock {
    static N: AtomicU32 = AtomicU32::new(0);
    CleanupLock::with_name(&format!(
        r"Local\Spacewise-test-dupes-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
    .unwrap()
}

/// Runs a duplicate removal as the app does: full list without expert mode, System-only with
/// it.
fn run_removal(
    profile: &Path,
    log_dir: &Path,
    (items, tree): (&[ReadyItem], &Tree),
    mode: ExpertMode,
) -> ManualReport {
    let set = if mode.is_on() {
        protected(profile).system_tier_only()
    } else {
        protected(profile)
    };
    let ctx = Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &Fixed,
    };
    let recycler = Recycler::start().unwrap();
    run(
        &lock(),
        &OpLog::new(log_dir),
        &ctx,
        &recycler,
        (items, tree),
        ManualKind::Duplicates {
            expert: mode.is_on(),
        },
        &CancelToken::new(),
    )
    .unwrap()
}

fn forget_bin_entry(bin_path: &Path) {
    fs::remove_file(bin_path).unwrap();
    let name = bin_path.file_name().unwrap().to_string_lossy();
    if let Some(rest) = name.strip_prefix("$R") {
        let info: PathBuf = bin_path.with_file_name(format!("$I{rest}"));
        if info.exists() {
            fs::remove_file(info).unwrap();
        }
    }
}

// REQ-095: equal files form a group; same size with other content, hard links, cloud files,
// system data and small files do not.
#[test]
fn only_real_duplicates_form_groups() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let same = content(200 * KIB, 1);
    t.file(r"data\a\same.bin", &same).unwrap();
    t.file(r"data\b\same-copy.bin", &same).unwrap();
    t.file(r"data\c\same-third.bin", &same).unwrap();
    // Same size and the same first 64 KiB, different end.
    let mut other = same.clone();
    *other.last_mut().unwrap() ^= 0xFF;
    t.file(r"data\d\other.bin", &other).unwrap();
    // Two hard links of one file: one object, nothing to free.
    let linked = t
        .file(r"data\e\linked.bin", &content(150 * KIB, 2))
        .unwrap();
    t.hardlink(r"data\f\linked-2.bin", &linked).unwrap();
    // Cloud placeholders with equal content are never opened.
    let cloud = content(120 * KIB, 3);
    t.cloud_placeholder(r"data\g\cloud.bin", &cloud).unwrap();
    t.cloud_placeholder(r"data\h\cloud-2.bin", &cloud).unwrap();
    // A system-tier copy (`secrets`) is left out; its twin has no partner then.
    let secret = content(90 * KIB, 4);
    t.file(r"data\secrets\key.bin", &secret).unwrap();
    t.file(r"data\i\key-copy.bin", &secret).unwrap();
    // Under the threshold.
    let tiny = content(10 * KIB, 5);
    t.file(r"data\j\tiny.bin", &tiny).unwrap();
    t.file(r"data\k\tiny-2.bin", &tiny).unwrap();

    let tree = scan_tree(t.root());
    let report = search(&tree, &protected(&profile));

    assert!(!report.cancelled);
    assert_eq!(report.groups.len(), 1, "{:#?}", report.groups);
    let group = &report.groups[0];
    assert_eq!(
        names(group),
        ["same-copy.bin", "same-third.bin", "same.bin"]
    );
    assert_eq!(group.size, 200 * 1024);
    assert_eq!(group.recoverable(), 2 * tree.on_disk(group.copies[0].node));
    assert!(report.skipped.hardlinks >= 1, "{:?}", report.skipped);
    assert!(report.skipped.cloud >= 2, "{:?}", report.skipped);
    assert!(report.skipped.system >= 1, "{:?}", report.skipped);
}

// REQ-095: a search can be cancelled halfway and says so.
#[test]
fn the_search_can_be_cancelled_halfway() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    for i in 0..6 {
        let data = content(300 * KIB, 9);
        t.file(&format!(r"data\{i}\copy.bin"), &data).unwrap();
    }
    let tree = scan_tree(t.root());
    let cancel = CancelToken::new();
    let stop = cancel.clone();
    let mut calls = 0;
    let report = find(
        &tree,
        &protected(&profile),
        SMALL,
        &|_| false,
        &cancel,
        &mut |p| {
            calls += 1;
            if p.files_done >= 2 {
                stop.cancel();
            }
        },
    );
    assert!(report.cancelled);
    assert!(report.groups.is_empty());
    assert!(calls >= 2);
}

// The exclusions of the user are applied at a single call site (REQ-097).
#[test]
fn excluded_paths_are_never_candidates() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let data = content(100 * KIB, 6);
    t.file(r"data\keep\a.bin", &data).unwrap();
    t.file(r"data\skip\b.bin", &data).unwrap();
    let tree = scan_tree(t.root());
    let report = find(
        &tree,
        &protected(&profile),
        SMALL,
        &|p: &str| p.to_lowercase().contains(r"\skip\"),
        &CancelToken::new(),
        &mut |_| {},
    );
    assert!(report.groups.is_empty());
    assert_eq!(report.skipped.excluded, 1);
}

// REQ-096: choosing every copy of a group is refused; unknown and repeated copies too.
#[test]
fn removing_every_copy_is_refused() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let data = content(100 * KIB, 7);
    let a = t.file(r"data\a\x.bin", &data).unwrap();
    let b = t.file(r"data\b\x.bin", &data).unwrap();
    let tree = scan_tree(t.root());
    let set = protected(&profile);
    let report = search(&tree, &set);
    assert_eq!(report.groups.len(), 1);
    assert_eq!(
        prepare_removal(&report, &[(0, vec![0, 1])], &set, ExpertMode::On),
        Err(RemovalRejected::NoCopyLeft(0))
    );
    assert_eq!(
        prepare_removal(&report, &[(0, vec![0, 0])], &set, ExpertMode::Off),
        Err(RemovalRejected::RepeatedCopy(0, 0))
    );
    assert_eq!(
        prepare_removal(&report, &[(0, vec![5])], &set, ExpertMode::Off),
        Err(RemovalRejected::UnknownCopy(0, 5))
    );
    assert_eq!(
        prepare_removal(&report, &[(3, vec![0])], &set, ExpertMode::Off),
        Err(RemovalRejected::UnknownGroup(3))
    );
    assert_eq!(
        prepare_removal(&report, &[], &set, ExpertMode::Off),
        Err(RemovalRejected::Empty)
    );
    assert!(a.exists() && b.exists());
}

// REQ-096: a copy that changed between the analysis and the order is skipped and logged.
#[test]
fn a_copy_changed_after_the_analysis_is_skipped() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let data = content(100 * KIB, 8);
    t.file(r"data\a\x.bin", &data).unwrap();
    t.file(r"data\b\x.bin", &data).unwrap();
    let tree = scan_tree(t.root());
    let set = protected(&profile);
    let report = search(&tree, &set);
    let items = prepare_removal(&report, &[(0, vec![1])], &set, ExpertMode::Off).unwrap();

    // Same size and same object, other content and another modification time.
    let target = PathBuf::from(&items[0].item.path);
    fs::write(&target, content(100 * KIB, 99)).unwrap();
    let file = OpenOptions::new().write(true).open(&target).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    drop(file);

    let logs = t.dir("logs").unwrap();
    let done = run_removal(&profile, &logs, (&items, &tree), ExpertMode::Off);
    assert_eq!(
        done.items[0].result,
        ItemResult::Skipped(SkipReason::ContentChanged)
    );
    assert!(target.exists());
    let log = fs::read_to_string(logs.join("operations.jsonl")).unwrap();
    assert!(log.contains(r#""rule":"duplicates""#), "{log}");
    assert!(log.contains(r#""result":"skipped""#), "{log}");
}

// REQ-096: when the copy that stays is gone, the other one is not removed.
#[test]
fn a_copy_is_kept_when_the_one_that_stays_is_gone() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let data = content(100 * KIB, 10);
    t.file(r"data\a\x.bin", &data).unwrap();
    t.file(r"data\b\x.bin", &data).unwrap();
    let tree = scan_tree(t.root());
    let set = protected(&profile);
    let report = search(&tree, &set);
    let items = prepare_removal(&report, &[(0, vec![1])], &set, ExpertMode::Off).unwrap();
    let kept = &report.groups[0].copies[0].path;
    fs::remove_file(kept).unwrap();

    let logs = t.dir("logs").unwrap();
    let done = run_removal(&profile, &logs, (&items, &tree), ExpertMode::Off);
    assert_eq!(
        done.items[0].result,
        ItemResult::Skipped(SkipReason::KeptCopyMissing)
    );
    assert!(Path::new(&items[0].item.path).exists());
}

// The copy that stays was edited in place (same object) after the analysis: it is no longer the
// same content, so the other one is the last of it and stays too.
#[test]
fn a_copy_is_kept_when_the_one_that_stays_changed() {
    let rewritten = |path: &Path, len: usize, same_date: bool| {
        let before = fs::metadata(path).unwrap().modified().unwrap();
        fs::write(path, content(len, 99)).unwrap();
        let date = if same_date {
            before
        } else {
            before + Duration::from_secs(3600)
        };
        let file = OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(date).unwrap();
    };
    // Another date with the same size, and another size with the same date.
    for (len, same_date) in [(100 * KIB, false), (90 * KIB, true)] {
        let t = SyntheticTree::new().unwrap();
        let profile = t.dir("profile").unwrap();
        let data = content(100 * KIB, 13);
        t.file(r"data\a\x.bin", &data).unwrap();
        t.file(r"data\b\x.bin", &data).unwrap();
        let tree = scan_tree(t.root());
        let set = protected(&profile);
        let report = search(&tree, &set);
        let items = prepare_removal(&report, &[(0, vec![1])], &set, ExpertMode::Off).unwrap();
        rewritten(Path::new(&report.groups[0].copies[0].path), len, same_date);

        let logs = t.dir("logs").unwrap();
        let done = run_removal(&profile, &logs, (&items, &tree), ExpertMode::Off);
        if let ItemResult::MovedToRecycleBin { bin_path } = &done.items[0].result {
            forget_bin_entry(bin_path);
        }
        assert_eq!(
            done.items[0].result,
            ItemResult::Skipped(SkipReason::KeptCopyMissing)
        );
        assert!(Path::new(&items[0].item.path).exists());
    }
}

// REQ-096: a copy in `Downloads` (user data) needs expert mode; with it, it goes to the Recycle
// Bin and the other copy stays.
#[test]
fn a_downloads_copy_needs_expert_mode() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let data = content(100 * KIB, 11);
    let unique = format!("dupe-{}.bin", std::process::id());
    t.file(&format!(r"data\{unique}"), &data).unwrap();
    t.file(&format!(r"profile\Downloads\{unique}"), &data)
        .unwrap();
    let tree = scan_tree(t.root());
    let set = protected(&profile);
    let report = search(&tree, &set);
    assert_eq!(report.groups.len(), 1);
    let group = &report.groups[0];
    let in_downloads = u32::try_from(
        group
            .copies
            .iter()
            .position(|c| c.tier == Some(Tier::UserData))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        prepare_removal(&report, &[(0, vec![in_downloads])], &set, ExpertMode::Off),
        Err(RemovalRejected::NeedsExpert(0, in_downloads))
    );

    let items = prepare_removal(&report, &[(0, vec![in_downloads])], &set, ExpertMode::On).unwrap();
    let logs = t.dir("logs").unwrap();
    let done = run_removal(&profile, &logs, (&items, &tree), ExpertMode::On);
    let ItemResult::MovedToRecycleBin { bin_path } = &done.items[0].result else {
        panic!("expected the Recycle Bin, got {:?}", done.items[0].result);
    };
    assert!(!t.path(&format!(r"profile\Downloads\{unique}")).exists());
    assert!(t.path(&format!(r"data\{unique}")).exists());
    let log = fs::read_to_string(logs.join("operations.jsonl")).unwrap();
    assert!(log.contains(r#""mode":"expert""#), "{log}");
    forget_bin_entry(bin_path);
}

// REQ-096: without expert mode the same copy, if it is not user data, still goes through the
// full list: a user-data copy reached after the analysis is refused by the revalidation.
#[test]
fn without_expert_mode_the_revalidation_enforces_both_tiers() {
    let t = SyntheticTree::new().unwrap();
    let profile = t.dir("profile").unwrap();
    let data = content(100 * KIB, 12);
    t.file(r"profile\Downloads\a.bin", &data).unwrap();
    t.file(r"data\a.bin", &data).unwrap();
    let tree = scan_tree(t.root());
    let set = protected(&profile);
    let report = search(&tree, &set);
    let group = &report.groups[0];
    let idx = group
        .copies
        .iter()
        .position(|c| c.tier == Some(Tier::UserData))
        .unwrap();
    // Forge the order past `prepare_removal`: the context of a run without expert mode still
    // refuses the user-data copy.
    let mut items = prepare_removal(
        &report,
        &[(0, vec![u32::try_from(idx).unwrap()])],
        &set,
        ExpertMode::On,
    )
    .unwrap();
    items[0].keep.clear();
    let logs = t.dir("logs").unwrap();
    let done = run_removal(&profile, &logs, (&items, &tree), ExpertMode::Off);
    assert!(
        matches!(done.items[0].result, ItemResult::Rejected(_)),
        "{:?}",
        done.items[0].result
    );
    assert!(t.path(r"profile\Downloads\a.bin").exists());
}
