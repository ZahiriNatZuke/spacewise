//! REQ-003 and REQ-006: what is looked at again when the cleanup runs. Recent entries of `%TEMP%`
//! stay, and so does a Steam download whose game is in the library.
//!
//! Every tree lives in the `TempDir` of a [`SandboxRoot`]. The Recycle Bin tests use the real one,
//! only with entries of their own, and remove them afterwards.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, FileTimes, OpenOptions};
use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use spacewise_cleaner::decide::{Order, Requested, SkipReason};
use spacewise_cleaner::delete::{CleanOutcome, DeleteOutcome, clean_item};
use spacewise_cleaner::dry_run::ItemResult;
use spacewise_cleaner::engine::{Executor, SystemExecutor};
use spacewise_cleaner::env::CleanEnv;
use spacewise_cleaner::plan::PlannedItem;
use spacewise_cleaner::recycle::{RecycleOutcome, Recycler};
use spacewise_cleaner::revalidate::{Context, Expected, VolumeProbe, identify};
use spacewise_cleaner::scheduled_store::ScheduledStore;
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::model::Method;
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_testkit::sandbox::SandboxRoot;

const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
const HOUR: Duration = Duration::from_secs(3600);

struct FixedVolumes;

impl VolumeProbe for FixedVolumes {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        Some(VolumeClass::Fixed)
    }
}

/// Sets the dates of a file or folder, in hours before now.
fn date(path: &Path, created: u32, written: u32) {
    let now = SystemTime::now();
    OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .unwrap()
        .set_times(
            FileTimes::new()
                .set_created(now - HOUR * created)
                .set_modified(now - HOUR * written),
        )
        .unwrap();
}

fn file(sandbox: &SandboxRoot, rel: &str) -> PathBuf {
    let path = sandbox.guard(&sandbox.path().join(rel));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, vec![7u8; 5000]).unwrap();
    path
}

/// Ages everything below `root`, contents first.
fn age(root: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            age(&path);
        }
        date(&path, 48, 48);
    }
}

/// `temp\` with two old entries and three that stay.
fn temp(sandbox: &SandboxRoot) -> PathBuf {
    file(sandbox, r"temp\old.tmp");
    file(sandbox, r"temp\old-folder\a\b\c.tmp");
    let now = file(sandbox, r"temp\new.tmp");
    let copied = file(sandbox, r"temp\copied.tmp");
    let deep = file(sandbox, r"temp\live-folder\a\b\c.tmp");
    let root = sandbox.guard(&sandbox.path().join("temp"));
    age(&root);
    date(&now, 0, 0);
    date(&copied, 0, 900);
    date(&deep, 1, 1);
    // The folders above it still look old.
    root
}

fn names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn with_ctx<T>(run: impl FnOnce(&Context<'_>) -> T) -> T {
    let set = ProtectedSet::build(
        &MapEnv::new(&[
            ("SystemRoot", r"C:\Windows"),
            ("USERPROFILE", r"C:\Users\usuario"),
        ]),
        &FixedSyncRoots::default(),
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
    );
    run(&Context {
        protected: &set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &FixedVolumes,
    })
}

fn clean(rule: &str, item: &Path, root: &Path, requested: Requested) -> CleanOutcome {
    let expected = Expected {
        path: item.to_str().unwrap(),
        rule_root: root.to_str().unwrap(),
        identity: identify(item).unwrap(),
        is_link: false,
    };
    let order = Order {
        rule_id: rule,
        requested,
        permanent_confirmed: requested == Requested::PermanentDelete,
    };
    let recycler = Recycler::start().unwrap();
    with_ctx(|ctx| clean_item(ctx, &expected, &order, &recycler))
}

/// Removes this test's own entry from the Recycle Bin (`$R` and its `$I` twin).
fn remove_from_bin(bin_path: &Path) {
    let text = bin_path.to_string_lossy().to_ascii_uppercase();
    assert!(text.contains(r"\$RECYCLE.BIN\"), "{}", bin_path.display());
    let name = bin_path.file_name().unwrap().to_str().unwrap().to_owned();
    if bin_path.is_dir() {
        fs::remove_dir_all(bin_path).unwrap();
    } else {
        fs::remove_file(bin_path).unwrap();
    }
    let info = bin_path.with_file_name(name.replacen("$R", "$I", 1));
    if info.exists() {
        fs::remove_file(info).unwrap();
    }
}

const KEPT: [&str; 3] = ["copied.tmp", "live-folder", "new.tmp"];

#[test]
fn req003_a_permanent_delete_keeps_what_is_recent() {
    let sandbox = SandboxRoot::new();
    let temp = temp(&sandbox);
    let outcome = clean("user-temp", &temp, &temp, Requested::PermanentDelete);
    let CleanOutcome::Deleted(DeleteOutcome::Partial(report)) = outcome else {
        panic!("expected a partial delete, got {outcome:?}");
    };
    assert_eq!((report.kept_recent, report.failed), (3, 0), "{report:?}");
    // What stays on purpose is no failure: it worked, and it says how much stayed.
    let result = ItemResult::from_clean(outcome);
    assert_eq!(result.token(), "freed");
    assert_eq!(result.detail().as_deref(), Some("entries=5 kept=3"));
    assert_eq!(names(&temp), KEPT);
    assert!(temp.join(r"live-folder\a\b\c.tmp").exists());
}

/// With something that really could not be deleted, it is still in part and says so.
#[test]
fn req003_a_real_failure_next_to_what_is_recent_is_still_a_failure() {
    let sandbox = SandboxRoot::new();
    let temp = temp(&sandbox);
    let in_use = temp.join("old.tmp");
    let _open = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&in_use)
        .unwrap();
    let outcome = clean("user-temp", &temp, &temp, Requested::PermanentDelete);
    assert_eq!(
        ItemResult::from_clean(outcome),
        ItemResult::PartiallyFreed {
            deleted: 4,
            failed: 1
        }
    );
    assert!(in_use.exists());
}

#[test]
fn req003_the_recycle_bin_does_not_get_what_is_recent() {
    let sandbox = SandboxRoot::new();
    let temp = temp(&sandbox);
    let outcome = clean("user-temp", &temp, &temp, Requested::Recycle);
    let CleanOutcome::Recycled(RecycleOutcome::Contents(report)) = &outcome else {
        panic!("expected the contents one by one, got {outcome:?}");
    };
    report.recycled.iter().for_each(|p| remove_from_bin(p));
    assert_eq!(report.recycled.len(), 2, "{report:?}");
    assert_eq!(report.kept_recent, 3, "{report:?}");
    assert_eq!(report.kept_paths.len(), 3, "{report:?}");
    assert!(report.all_sent(), "{report:?}");
    assert_eq!(names(&temp), KEPT);
    assert!(matches!(
        ItemResult::from_clean(outcome),
        ItemResult::ContentsMovedToRecycleBin {
            recycled: 2,
            kept: 3,
            failed: 0,
            ..
        }
    ));
}

/// An old folder with a file, three levels down, that a program opened long ago sharing delete and
/// is still writing: only the file itself knows it was written now.
#[test]
fn req003_a_file_being_written_inside_an_old_folder_stays() {
    use std::io::Write;

    for requested in [Requested::PermanentDelete, Requested::Recycle] {
        let sandbox = SandboxRoot::new();
        let log = file(&sandbox, r"temp\app\a\b\log.txt");
        let temp = sandbox.guard(&sandbox.path().join("temp"));
        age(&temp);
        let mut open = OpenOptions::new()
            .append(true)
            .share_mode(7)
            .open(&log)
            .unwrap();
        open.write_all(b"still here").unwrap();

        let outcome = clean("user-temp", &temp, &temp, requested);
        if let CleanOutcome::Recycled(RecycleOutcome::Contents(report)) = &outcome {
            report.recycled.iter().for_each(|p| remove_from_bin(p));
        }
        assert!(log.exists(), "{requested:?}: {outcome:?}");
        drop(open);
    }
}

/// Denies listing a folder to Everyone, so the dates of what is inside cannot be read. The deny is
/// removed on drop, so the sandbox can be deleted.
struct Unlistable(PathBuf);

impl Unlistable {
    fn new(folder: PathBuf) -> Self {
        assert!(icacls(&folder, "/deny", "*S-1-1-0:(RD)"), "icacls failed");
        Self(folder)
    }
}

impl Drop for Unlistable {
    fn drop(&mut self) {
        // No assert: after a failed test the folder may be gone, and a panic here would abort.
        icacls(&self.0, "/remove:d", "*S-1-1-0");
    }
}

fn icacls(folder: &Path, action: &str, who: &str) -> bool {
    let system = std::env::var_os("SystemRoot").unwrap();
    std::process::Command::new(Path::new(&system).join(r"System32\icacls.exe"))
        .arg(folder)
        .args([action, who])
        .output()
        .is_ok_and(|out| out.status.success())
}

/// An old entry whose dates cannot all be read when the cleanup runs stays, and the rest goes.
#[test]
fn req003_an_entry_whose_dates_cannot_be_read_stays() {
    for requested in [Requested::PermanentDelete, Requested::Recycle] {
        let sandbox = SandboxRoot::new();
        file(&sandbox, r"temp\old.tmp");
        file(&sandbox, r"temp\app\sub\data.tmp");
        let temp = sandbox.guard(&sandbox.path().join("temp"));
        age(&temp);
        let locked = Unlistable::new(temp.join(r"app\sub"));
        assert!(
            fs::read_dir(&locked.0).is_err(),
            "the folder must be unreadable"
        );

        let outcome = clean("user-temp", &temp, &temp, requested);
        let kept = match &outcome {
            CleanOutcome::Deleted(DeleteOutcome::Partial(report)) => {
                assert_eq!(report.failed, 0, "{report:?}");
                report.kept_recent
            }
            CleanOutcome::Recycled(RecycleOutcome::Contents(report)) => {
                report.recycled.iter().for_each(|p| remove_from_bin(p));
                assert!(report.all_sent(), "{report:?}");
                report.kept_recent
            }
            _ => panic!("{requested:?}: expected the contents one by one, got {outcome:?}"),
        };
        assert_eq!(kept, 1, "{requested:?}: {outcome:?}");
        assert_eq!(names(&temp), ["app"], "{requested:?}");
        drop(locked);
        assert!(temp.join(r"app\sub\data.tmp").exists(), "{requested:?}");
    }
}

/// The simulation looks again: an entry that became recent after the preview does not count.
#[test]
fn req003_the_simulation_counts_only_what_would_go_now() {
    let sandbox = SandboxRoot::new();
    let temp = temp(&sandbox);
    let item = PlannedItem {
        id: 0,
        rule_id: "user-temp".to_owned(),
        path: temp.to_str().unwrap().to_owned(),
        rule_root: temp.to_str().unwrap().to_owned(),
        size_on_disk: 1 << 30,
        identity: Some(identify(&temp).unwrap()),
        is_link: false,
        method: Method::Delete,
        permanent_allowed: true,
        command: None,
    };
    let recycler = Recycler::start().unwrap();
    with_ctx(|ctx| {
        let exec = SystemExecutor {
            ctx,
            recycler: &recycler,
            runner: None,
        };
        let two = exec.simulated_bytes(&item).unwrap();
        assert!(two >= 10_000, "{two}");
        date(&temp.join("old.tmp"), 48, 0);
        assert_eq!(exec.simulated_bytes(&item), Some(two / 2));
        let other = PlannedItem {
            rule_id: "crashdumps".to_owned(),
            ..item.clone()
        };
        assert_eq!(exec.simulated_bytes(&other), None);
    });
    assert_eq!(names(&temp).len(), 5, "nothing was touched");
}

#[test]
fn req006_a_steam_download_with_its_game_back_stays() {
    let sandbox = SandboxRoot::new();
    file(&sandbox, r"steamapps\downloading\570\a.bin");
    file(&sandbox, r"steamapps\downloading\temp\a.bin");
    let steamapps = sandbox.guard(&sandbox.path().join("steamapps"));
    let root = steamapps.join("downloading");
    let run = |name: &str| {
        clean(
            "steam-downloading",
            &root.join(name),
            &root,
            Requested::Recycle,
        )
    };

    // The manifest appeared between the analysis and the cleanup.
    let manifest = file(&sandbox, r"steamapps\appmanifest_570.acf");
    let kept = CleanOutcome::Skipped(SkipReason::ContentChanged);
    assert_eq!(run("570"), kept);
    assert_eq!(run("temp"), kept, "not an app id");
    assert_eq!(names(&root), ["570", "temp"]);

    fs::remove_file(manifest).unwrap();
    let CleanOutcome::Recycled(RecycleOutcome::Recycled { bin_path }) = run("570") else {
        panic!("a download without a game goes to the bin");
    };
    remove_from_bin(&bin_path);
    assert_eq!(names(&root), ["temp"]);
}

/// REQ-007, REQ-012: a task file saved by 0.8.1 with the trimmed rules loads whole.
#[test]
fn a_task_file_of_0_8_1_with_the_trimmed_rules_loads_whole() {
    let dir = SandboxRoot::new();
    let store = ScheduledStore::new(&CleanEnv::new(dir.path()));
    fs::create_dir_all(store.dir()).unwrap();
    fs::write(
        store.tasks_path(),
        r#"{"tasks":[
            {"id":"weekly","mode":"clean","target":"C:\\",
             "rules":["vscode-cache","chat-app-caches","user-temp"],
             "brake":{"factor":3,"min_bytes":1073741824,"runs":5},
             "preview_bytes":{"vscode-cache":1000,"chat-app-caches":2000,"user-temp":3000},
             "approval":{"id":"0a1b2c","items":3,"bytes":6000}},
            {"id":"scan","mode":"scan_only","target":"D:\\","rules":[]}]}"#,
    )
    .unwrap();
    let tasks = store.load_tasks().unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].rules.len(), 3);
    assert!(tasks[0].approval.is_some());
}
