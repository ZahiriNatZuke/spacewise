//! Checkpoint T19 (H1, H2, H3): what lies inside a candidate folder and must stay.
//!
//! - REQ-030: protected entries (`.git`, `.env*`...) inside a candidate stay, whether the
//!   folder goes to the Recycle Bin or is deleted for good.
//! - REQ-030 / REQ-028: the root of a rule (`%TEMP%` for `user-temp`) is emptied, never removed.
//! - REQ-033: a folder with a cloud descendant is not sent whole to the Recycle Bin.
//!
//! Every tree lives in the `TempDir` of a [`SandboxRoot`] and every item is checked with its
//! guard before it is cleaned. The Recycle Bin tests use the real Recycle Bin (the
//! `IFileOperation` path of T15), only with entries of their own, and remove those entries
//! (`$R` and `$I`) afterwards; nothing else in the Recycle Bin is read or touched.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use spacewise_cleaner::decide::{Order, RejectReason, Requested};
use spacewise_cleaner::delete::{CleanOutcome, DeleteOutcome, clean_item};
use spacewise_cleaner::recycle::{ContentsReport, RecycleOutcome, Recycler};
use spacewise_cleaner::revalidate::{Context, Expected, VolumeProbe, identify};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_testkit::sandbox::SandboxRoot;
use spacewise_testkit::tree::SyntheticTree;

struct FixedVolumes;

impl VolumeProbe for FixedVolumes {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        Some(VolumeClass::Fixed)
    }
}

/// Protected list from a simulated profile, so the `TempDir` is not inside it; the component
/// rules (`.git`, `.env*`, `secrets`...) apply anywhere.
fn protected_set() -> &'static ProtectedSet {
    static SET: OnceLock<ProtectedSet> = OnceLock::new();
    SET.get_or_init(|| {
        ProtectedSet::build(
            &MapEnv::new(&[
                ("SystemRoot", r"C:\Windows"),
                ("USERPROFILE", r"C:\Users\usuario"),
                ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
            ]),
            &FixedSyncRoots::default(),
            Box::new(SystemUpCase),
            Box::new(SystemShortNames),
        )
    })
}

fn ctx() -> Context<'static> {
    Context {
        protected: protected_set(),
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &FixedVolumes,
    }
}

fn write(sandbox: &SandboxRoot, rel: &str, content: &[u8]) -> PathBuf {
    let path = sandbox.guard(&sandbox.path().join(rel));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

/// `cache\` with local entries next to a `.git\` folder and a `.env` file.
fn project_cache(sandbox: &SandboxRoot) -> PathBuf {
    write(sandbox, r"cache\a.bin", b"a");
    write(sandbox, r"cache\sub\b.bin", b"b");
    write(sandbox, r"cache\proyecto\build.log", b"log");
    write(
        sandbox,
        r"cache\proyecto\.git\HEAD",
        b"ref: refs/heads/main",
    );
    write(sandbox, r"cache\proyecto\.git\objects\pack.bin", b"pack");
    write(sandbox, r"cache\.env", b"TOKEN=placeholder");
    sandbox.guard(&sandbox.path().join("cache"))
}

fn assert_protected_intact(sandbox: &SandboxRoot) {
    let root = sandbox.path();
    assert_eq!(
        fs::read(root.join(r"cache\proyecto\.git\HEAD")).unwrap(),
        b"ref: refs/heads/main"
    );
    assert_eq!(
        fs::read(root.join(r"cache\proyecto\.git\objects\pack.bin")).unwrap(),
        b"pack"
    );
    assert_eq!(
        fs::read(root.join(r"cache\.env")).unwrap(),
        b"TOKEN=placeholder"
    );
}

fn order(requested: Requested) -> Order<'static> {
    Order {
        // A rule that does not look at dates: the files of these tests are new.
        rule_id: "crashdumps",
        requested,
        permanent_confirmed: requested == Requested::PermanentDelete,
    }
}

fn clean(item: &Path, rule_root: &Path, requested: Requested) -> CleanOutcome {
    let item_s = item.to_str().unwrap().to_owned();
    let root_s = rule_root.to_str().unwrap().to_owned();
    let expected = Expected {
        path: &item_s,
        rule_root: &root_s,
        identity: identify(item).unwrap(),
        is_link: false,
    };
    let recycler = Recycler::start().unwrap();
    clean_item(&ctx(), &expected, &order(requested), &recycler)
}

/// Removes this test's own entries from the Recycle Bin (each `$R` entry and its `$I` twin).
fn remove_from_bin(report: &ContentsReport) {
    for bin_path in &report.recycled {
        let text = bin_path.to_string_lossy().to_ascii_uppercase();
        assert!(text.contains(r"\$RECYCLE.BIN\"), "{}", bin_path.display());
        let name = bin_path.file_name().unwrap().to_string_lossy().into_owned();
        let rest = name.strip_prefix("$R").unwrap();
        if bin_path.is_dir() {
            fs::remove_dir_all(bin_path).unwrap();
        } else {
            fs::remove_file(bin_path).unwrap();
        }
        let info = bin_path.with_file_name(format!("$I{rest}"));
        if info.exists() {
            fs::remove_file(&info).unwrap();
        }
    }
}

fn contents(outcome: CleanOutcome) -> ContentsReport {
    match outcome {
        CleanOutcome::Recycled(RecycleOutcome::Contents(report)) => report,
        other => panic!("expected the contents sent one by one, got {other:?}"),
    }
}

// H1, REQ-030: Recycle Bin. The folder is not sent whole: `.git\` and `.env` stay, the rest goes.
#[test]
fn recycle_keeps_git_and_env_inside_the_candidate() {
    let sandbox = SandboxRoot::new();
    let item = project_cache(&sandbox);

    let report = contents(clean(&item, sandbox.path(), Requested::Recycle));
    remove_from_bin(&report);

    assert!(report.all_sent(), "{report:?}");
    assert_eq!(report.kept_protected, 2, "`.git` and `.env`");
    // a.bin, sub (whole) and proyecto\build.log.
    assert_eq!(report.recycled.len(), 3, "{report:?}");
    // What stayed is named, so the report can size it from the scan and not count it as sent.
    let mut kept: Vec<String> = report
        .kept_paths
        .iter()
        .map(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase()
        })
        .collect();
    kept.sort();
    assert_eq!(kept, [".env", ".git"], "{report:?}");
    assert!(report.failed_paths.is_empty(), "{report:?}");
    assert_protected_intact(&sandbox);
    let root = sandbox.path();
    assert!(!root.join(r"cache\a.bin").exists());
    assert!(!root.join(r"cache\sub").exists());
    assert!(!root.join(r"cache\proyecto\build.log").exists());
}

// H1, REQ-030: permanent delete. `.git\` and `.env` stay, with the folders above them.
#[test]
fn permanent_delete_keeps_git_and_env_inside_the_candidate() {
    let sandbox = SandboxRoot::new();
    let item = project_cache(&sandbox);

    let outcome = clean(&item, sandbox.path(), Requested::PermanentDelete);

    let CleanOutcome::Deleted(DeleteOutcome::Partial(report)) = outcome else {
        panic!("expected a partial delete, got {outcome:?}");
    };
    assert_eq!(report.kept_protected, 2, "{report:?}");
    assert_eq!(report.failed, 0, "{report:?}");
    // a.bin, sub\b.bin, sub, proyecto\build.log.
    assert_eq!(report.deleted, 4, "{report:?}");
    assert_protected_intact(&sandbox);
    let root = sandbox.path();
    assert!(!root.join(r"cache\a.bin").exists());
    assert!(!root.join(r"cache\sub").exists());
    assert!(!root.join(r"cache\proyecto\build.log").exists());
}

// H2, REQ-030: the root of the rule (`%TEMP%` for `user-temp`) is emptied, never deleted.
#[test]
fn permanent_delete_of_the_rule_root_keeps_the_root() {
    let sandbox = SandboxRoot::new();
    write(&sandbox, r"temp\old.tmp", b"o");
    write(&sandbox, r"temp\pytest-of-x\data.bin", b"d");
    let temp = sandbox.guard(&sandbox.path().join("temp"));

    let outcome = clean(&temp, &temp, Requested::PermanentDelete);

    assert_eq!(
        outcome,
        CleanOutcome::Deleted(DeleteOutcome::Deleted { entries: 3 })
    );
    assert!(temp.is_dir(), "the root stays");
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
}

// H2, REQ-030, REQ-028: the Recycle Bin gets the entries of the rule root, never the root.
#[test]
fn recycle_of_the_rule_root_keeps_the_root() {
    let sandbox = SandboxRoot::new();
    write(&sandbox, r"temp\old.tmp", b"o");
    write(&sandbox, r"temp\pytest-of-x\data.bin", b"d");
    let temp = sandbox.guard(&sandbox.path().join("temp"));

    let report = contents(clean(&temp, &temp, Requested::Recycle));
    remove_from_bin(&report);

    assert!(report.all_sent(), "{report:?}");
    assert_eq!(report.recycled.len(), 2, "old.tmp and pytest-of-x (whole)");
    assert!(temp.is_dir(), "the root stays");
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
}

// H3, REQ-033: a folder with a cloud descendant is walked; the cloud file and the folders
// above it stay, the local entries go to the Recycle Bin.
#[test]
fn recycle_keeps_a_cloud_descendant_and_sends_the_locals() {
    let sandbox = SandboxRoot::new();
    write(&sandbox, r"cache\local.bin", b"l");
    write(&sandbox, r"cache\other\local2.bin", b"l2");
    write(&sandbox, r"cache\sync\note.txt", b"n");
    let cloud = cloud_placeholder(&sandbox, r"cache\sync\deep\cloud.bin");
    let item = sandbox.guard(&sandbox.path().join("cache"));

    let report = contents(clean(&item, sandbox.path(), Requested::Recycle));
    remove_from_bin(&report);

    assert!(report.all_sent(), "{report:?}");
    assert_eq!(report.kept_cloud, 1, "{report:?}");
    assert_eq!(report.kept_protected, 0);
    // local.bin, other (whole), sync\note.txt.
    assert_eq!(report.recycled.len(), 3, "{report:?}");
    assert!(cloud.exists());
    let root = sandbox.path();
    assert!(root.join(r"cache\sync\deep").is_dir());
    assert!(!root.join(r"cache\local.bin").exists());
    assert!(!root.join(r"cache\other").exists());
    assert!(!root.join(r"cache\sync\note.txt").exists());
}

/// A simulated cloud placeholder: a file created with the offline attribute (REQ-010).
fn cloud_placeholder(sandbox: &SandboxRoot, rel: &str) -> PathBuf {
    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
    let path = sandbox.guard(&sandbox.path().join(rel));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes(FILE_ATTRIBUTE_OFFLINE)
        .open(&path)
        .unwrap();
    file.write_all(b"cloud").unwrap();
    drop(file);
    let attributes = fs::symlink_metadata(&path).unwrap().file_attributes();
    assert_ne!(
        attributes & FILE_ATTRIBUTE_OFFLINE,
        0,
        "offline attribute set"
    );
    path
}

// REQ-028: a folder with nothing protected or cloud inside, and not the rule root, still goes
// whole (one entry in the Recycle Bin).
#[test]
fn recycle_of_a_clean_folder_still_sends_it_whole() {
    let sandbox = SandboxRoot::new();
    write(&sandbox, r"cache\a.bin", b"a");
    write(&sandbox, r"cache\sub\b.bin", b"b");
    let item = sandbox.guard(&sandbox.path().join("cache"));

    let outcome = clean(&item, sandbox.path(), Requested::Recycle);

    let CleanOutcome::Recycled(RecycleOutcome::Recycled { bin_path }) = outcome else {
        panic!("expected the folder sent whole, got {outcome:?}");
    };
    remove_from_bin(&ContentsReport {
        recycled: vec![bin_path],
        ..ContentsReport::default()
    });
    assert!(!item.exists());
}

// --- T19 round 3: spellings of a protected name, links inside, and the unattended run -----------

/// `cache\` with local entries and a `.GIT\` folder spelled in capitals.
fn uppercase_git_cache(sandbox: &SandboxRoot) -> PathBuf {
    write(sandbox, r"cache\a.bin", b"a");
    write(sandbox, r"cache\proyecto\build.log", b"log");
    write(
        sandbox,
        r"cache\proyecto\.GIT\HEAD",
        b"ref: refs/heads/main",
    );
    sandbox.guard(&sandbox.path().join("cache"))
}

// REQ-030: the protected name is compared without case, in the Recycle Bin walk.
#[test]
fn recycle_keeps_an_uppercase_dot_git() {
    let sandbox = SandboxRoot::new();
    let item = uppercase_git_cache(&sandbox);

    let report = contents(clean(&item, sandbox.path(), Requested::Recycle));
    remove_from_bin(&report);

    assert!(report.all_sent(), "{report:?}");
    assert_eq!(report.kept_protected, 1, "`.GIT`");
    let root = sandbox.path();
    assert_eq!(
        fs::read(root.join(r"cache\proyecto\.GIT\HEAD")).unwrap(),
        b"ref: refs/heads/main"
    );
    assert!(!root.join(r"cache\a.bin").exists());
    assert!(!root.join(r"cache\proyecto\build.log").exists());
}

// REQ-030: the same, in the permanent-delete walk.
#[test]
fn permanent_delete_keeps_an_uppercase_dot_git() {
    let sandbox = SandboxRoot::new();
    let item = uppercase_git_cache(&sandbox);

    let outcome = clean(&item, sandbox.path(), Requested::PermanentDelete);

    let CleanOutcome::Deleted(DeleteOutcome::Partial(report)) = outcome else {
        panic!("expected a partial delete, got {outcome:?}");
    };
    assert_eq!(report.kept_protected, 1, "{report:?}");
    assert_eq!(report.failed, 0, "{report:?}");
    let root = sandbox.path();
    assert_eq!(
        fs::read(root.join(r"cache\proyecto\.GIT\HEAD")).unwrap(),
        b"ref: refs/heads/main"
    );
    assert!(!root.join(r"cache\a.bin").exists());
}

/// The 8.3 name of `parent\long`, read with `dir /x`; `None` when the volume has none.
fn short_name_of(parent: &Path, long: &str) -> Option<String> {
    let out = std::process::Command::new("cmd.exe")
        .args(["/C", "dir", "/x", "/a:d"])
        .arg(parent)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines().find_map(|line| {
        let head = line.strip_suffix(long)?;
        let short = head.split_whitespace().last()?;
        (short.contains('~') && short.len() <= 12).then(|| short.to_owned())
    })
}

// REQ-030, REQ-031: a protected folder named by its 8.3 name is still protected, and a clean
// of a candidate reached by the short name of its folder still keeps the `.git` inside.
#[test]
fn a_short_name_does_not_hide_a_protected_folder() {
    let sandbox = SandboxRoot::new();
    write(
        &sandbox,
        r"cache\.env-production-settings\a.bin",
        b"secret-ish",
    );
    write(&sandbox, r"long-candidate-folder\x.bin", b"x");
    write(
        &sandbox,
        r"long-candidate-folder\proyecto\.git\HEAD",
        b"ref",
    );
    let cache = sandbox.guard(&sandbox.path().join("cache"));
    let Some(short_env) = short_name_of(&cache, ".env-production-settings") else {
        eprintln!("skipped: the test volume does not generate 8.3 names");
        return;
    };
    let Some(short_candidate) = short_name_of(sandbox.path(), "long-candidate-folder") else {
        eprintln!("skipped: the test volume does not generate 8.3 names");
        return;
    };

    // The protected folder itself, spelled with its short name, is rejected.
    let by_short = sandbox.guard(&cache.join(&short_env));
    let outcome = clean(&by_short, sandbox.path(), Requested::PermanentDelete);
    assert_eq!(
        outcome,
        CleanOutcome::Rejected(RejectReason::Protected),
        "{outcome:?}"
    );
    assert_eq!(
        fs::read(cache.join(r".env-production-settings\a.bin")).unwrap(),
        b"secret-ish"
    );

    // A candidate reached by a short name: the `.git` inside stays.
    let candidate = sandbox.guard(&sandbox.path().join(&short_candidate));
    let outcome = clean(&candidate, sandbox.path(), Requested::PermanentDelete);
    let CleanOutcome::Deleted(DeleteOutcome::Partial(report)) = outcome else {
        panic!("expected a partial delete, got {outcome:?}");
    };
    assert_eq!(report.kept_protected, 1, "{report:?}");
    let root = sandbox.path();
    assert_eq!(
        fs::read(root.join(r"long-candidate-folder\proyecto\.git\HEAD")).unwrap(),
        b"ref"
    );
    assert!(!root.join(r"long-candidate-folder\x.bin").exists());
}

#[derive(Clone, Copy, Debug)]
enum LinkKind {
    Junction,
    Symlink,
}

/// A link inside the candidate points at a protected folder outside it: the link goes as an
/// entry (REQ-032), the folder it points at is never entered or touched (REQ-030).
fn link_to_a_protected_folder(requested: Requested, kind: LinkKind) {
    let tree = SyntheticTree::new().unwrap();
    tree.file(r"cache\a.bin", b"a").unwrap();
    let head = tree
        .file(r"outside\.git\HEAD", b"ref: refs/heads/main")
        .unwrap();
    let target = tree.path(r"outside\.git");
    let link = match kind {
        LinkKind::Junction => Some(tree.junction(r"cache\link", &target).unwrap()),
        LinkKind::Symlink => tree.symlink_dir(r"cache\link", &target).unwrap(),
    };
    let Some(link) = link else {
        eprintln!("skipped: symlink privilege not available (developer mode off)");
        return;
    };
    let item = tree.path("cache");

    let outcome = clean(&item, tree.root(), requested);

    match outcome {
        CleanOutcome::Recycled(RecycleOutcome::Recycled { bin_path }) => {
            // The folder went whole, link included. Take the link out first so that clearing
            // the Recycle Bin entry cannot follow it, then remove the entry.
            let moved = bin_path.join("link");
            if moved.exists() {
                fs::remove_dir(&moved).unwrap();
            }
            remove_from_bin(&ContentsReport {
                recycled: vec![bin_path],
                ..ContentsReport::default()
            });
        }
        CleanOutcome::Recycled(RecycleOutcome::Contents(report)) => remove_from_bin(&report),
        CleanOutcome::Deleted(DeleteOutcome::Deleted { .. }) => {}
        other => panic!("{kind:?}: unexpected outcome {other:?}"),
    }
    assert!(!link.exists(), "{kind:?}: the link is gone as an entry");
    assert!(!item.join("a.bin").exists());
    assert_eq!(
        fs::read(&head).unwrap(),
        b"ref: refs/heads/main",
        "{kind:?}: the target stays intact"
    );
}

// REQ-030, REQ-032: junction and symlink inside the candidate, permanent delete.
#[test]
fn permanent_delete_removes_a_link_to_a_protected_folder_and_keeps_the_target() {
    link_to_a_protected_folder(Requested::PermanentDelete, LinkKind::Junction);
    link_to_a_protected_folder(Requested::PermanentDelete, LinkKind::Symlink);
}

// REQ-030, REQ-032: junction and symlink inside the candidate, Recycle Bin.
#[test]
fn recycle_removes_a_link_to_a_protected_folder_and_keeps_the_target() {
    link_to_a_protected_folder(Requested::Recycle, LinkKind::Junction);
    link_to_a_protected_folder(Requested::Recycle, LinkKind::Symlink);
}
