//! T15: permanent delete on the revalidated handle (REQ-031, REQ-050), with the own folder walk
//! (REQ-032, REQ-033). Everything happens inside a `TempDir` of the synthetic tree; the handle
//! is opened the way the revalidation of T14 opens it (`FILE_FLAG_OPEN_REPARSE_POINT`,
//! `DELETE`), since T14 is not wired in yet.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::OnceLock;

use spacewise_cleaner::decide::{Decision, RejectReason, SkipReason};
use spacewise_cleaner::delete::{DeleteOutcome, Target, delete_permanently};
use spacewise_cleaner::revalidate::{Context, VolumeProbe};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_testkit::tree::SyntheticTree;

const DELETE: u32 = 0x0001_0000;
const SYNCHRONIZE: u32 = 0x0010_0000;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const SHARE_ALL: u32 = 0x7;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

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

/// The handle as the revalidation leaves it for a cleanup (`OpenMode::ForDelete`).
fn revalidated(path: &Path) -> Target {
    let file: File = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | SYNCHRONIZE | DELETE)
        .share_mode(SHARE_ALL)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .unwrap();
    Target::from_handle(file).unwrap()
}

fn tree_with_cache() -> SyntheticTree {
    let tree = SyntheticTree::new().unwrap();
    tree.file("cache/a.bin", b"a").unwrap();
    tree.file("cache/sub/b.bin", b"b").unwrap();
    tree.file("cache/sub/deep/c.bin", b"c").unwrap();
    tree
}

// REQ-050: any decision other than `PermanentDelete` is refused and nothing is touched.
#[test]
fn other_decisions_are_rejected_without_touching_the_tree() {
    let tree = tree_with_cache();
    let decisions = [
        Decision::Recycle,
        Decision::Skip(SkipReason::IdentityChanged),
        Decision::Rejected(RejectReason::PermanentNotAllowed),
        Decision::Rejected(RejectReason::PermanentNotConfirmed),
    ];
    for decision in decisions {
        let dir = revalidated(&tree.path("cache"));
        assert_eq!(
            delete_permanently(&ctx(), decision, dir, false),
            DeleteOutcome::Rejected
        );
        let file = revalidated(&tree.path("cache/a.bin"));
        assert_eq!(
            delete_permanently(&ctx(), decision, file, false),
            DeleteOutcome::Rejected
        );
    }
    assert_eq!(fs::read(tree.path("cache/a.bin")).unwrap(), b"a");
    assert_eq!(fs::read(tree.path("cache/sub/b.bin")).unwrap(), b"b");
    assert_eq!(fs::read(tree.path("cache/sub/deep/c.bin")).unwrap(), b"c");
}

// REQ-031: the delete acts on the object of the revalidated handle, not on whatever sits at the
// path now.
#[test]
fn deletes_the_object_of_the_handle_not_the_path() {
    let tree = SyntheticTree::new().unwrap();
    let original = tree.file("item.bin", b"original").unwrap();
    let target = revalidated(&original);
    // After the revalidation the object is renamed and another file takes its name.
    let moved = tree.path("moved.bin");
    fs::rename(&original, &moved).unwrap();
    fs::write(&original, b"impostor").unwrap();
    assert!(
        target.final_path().to_string_lossy().ends_with("item.bin"),
        "the final path was read when the target was built"
    );

    let outcome = delete_permanently(&ctx(), Decision::PermanentDelete, target, false);

    assert_eq!(outcome, DeleteOutcome::Deleted { entries: 1 });
    assert!(!moved.exists(), "the revalidated object is gone");
    assert_eq!(fs::read(&original).unwrap(), b"impostor");
}

// REQ-050: the user confirmed twice; the read-only attribute does not stop the delete.
#[test]
fn read_only_file_is_deleted() {
    let tree = SyntheticTree::new().unwrap();
    let path = tree.file("ro.bin", b"x").unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();

    let outcome = delete_permanently(&ctx(), Decision::PermanentDelete, revalidated(&path), false);

    assert_eq!(outcome, DeleteOutcome::Deleted { entries: 1 });
    assert!(!path.exists());
}

// REQ-031, REQ-032: a folder is emptied by the own walk and deleted on its handle; a junction
// inside is removed as an entry and its target is left alone.
#[test]
fn folder_is_deleted_and_links_inside_are_not_followed() {
    let tree = tree_with_cache();
    let ro = tree.file("cache/ro.bin", b"ro").unwrap();
    let mut perms = fs::metadata(&ro).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&ro, perms).unwrap();
    let outside = tree.file("outside/keep.bin", b"keep").unwrap();
    tree.junction("cache/link", &tree.path("outside")).unwrap();

    let outcome = delete_permanently(
        &ctx(),
        Decision::PermanentDelete,
        revalidated(&tree.path("cache")),
        false,
    );

    // 4 files + 2 subfolders + 1 junction + the folder itself.
    assert_eq!(outcome, DeleteOutcome::Deleted { entries: 8 });
    assert!(!tree.path("cache").exists());
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
}

// REQ-032: a link given as the item is removed as an entry; its target stays.
#[test]
fn junction_as_the_item_removes_only_the_link() {
    let tree = SyntheticTree::new().unwrap();
    let kept = tree.file("target/keep.bin", b"keep").unwrap();
    let link = tree.junction("link", &tree.path("target")).unwrap();
    let target = revalidated(&link);
    assert!(target.is_link());
    assert!(!target.is_dir());

    let outcome = delete_permanently(&ctx(), Decision::PermanentDelete, target, false);

    assert_eq!(outcome, DeleteOutcome::Deleted { entries: 1 });
    assert!(fs::symlink_metadata(&link).is_err());
    assert_eq!(fs::read(&kept).unwrap(), b"keep");
}

// REQ-033: a cloud file inside the folder is never deleted; the folder stays with it.
#[test]
fn cloud_file_inside_is_kept_and_the_folder_stays() {
    let tree = SyntheticTree::new().unwrap();
    tree.file("cache/plain.bin", b"p").unwrap();
    let cloud = tree.cloud_placeholder("cache/sub/cloud.bin", b"c").unwrap();

    let outcome = delete_permanently(
        &ctx(),
        Decision::PermanentDelete,
        revalidated(&tree.path("cache")),
        false,
    );

    let DeleteOutcome::Partial(report) = outcome else {
        panic!("expected a partial delete, got {outcome:?}");
    };
    assert_eq!(report.kept_cloud, 1);
    assert_eq!(report.failed, 0);
    assert_eq!(report.deleted, 1, "only the plain file");
    assert!(cloud.exists());
    assert!(!tree.path("cache/plain.bin").exists());
}

// REQ-033: a cloud file given as the item is not touched.
#[test]
fn cloud_file_as_the_item_is_not_touched() {
    let tree = SyntheticTree::new().unwrap();
    let cloud = tree.cloud_placeholder("cloud.bin", b"c").unwrap();

    let outcome = delete_permanently(
        &ctx(),
        Decision::PermanentDelete,
        revalidated(&cloud),
        false,
    );

    assert_eq!(outcome, DeleteOutcome::Cloud);
    assert!(cloud.exists());
}

// A file open elsewhere without delete sharing makes the folder partial, never a silent loss.
#[test]
fn file_in_use_inside_leaves_the_folder_partial() {
    let tree = tree_with_cache();
    let busy = tree.path("cache/sub/b.bin");
    let _lock = OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&busy)
        .unwrap();

    let outcome = delete_permanently(
        &ctx(),
        Decision::PermanentDelete,
        revalidated(&tree.path("cache")),
        false,
    );

    let DeleteOutcome::Partial(report) = outcome else {
        panic!("expected a partial delete, got {outcome:?}");
    };
    assert_eq!(report.failed, 1);
    assert!(report.first_error.is_some());
    assert!(busy.exists());
    assert!(!tree.path("cache/a.bin").exists());
    assert!(!tree.path("cache/sub/deep").exists());
}

mod walk {
    use super::*;
    use spacewise_cleaner::walk_delete::delete_contents;

    // REQ-033: in a folder with a cloud descendant only the local entries go; the cloud file
    // and the folders above it stay intact.
    #[test]
    fn walk_keeps_the_cloud_descendant_and_deletes_the_locals() {
        let tree = SyntheticTree::new().unwrap();
        tree.file("cache/local.bin", b"l").unwrap();
        tree.file("cache/other/local2.bin", b"l2").unwrap();
        let cloud = tree
            .cloud_placeholder("cache/sync/deep/cloud.bin", b"cloud")
            .unwrap();
        let root = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | SYNCHRONIZE)
            .share_mode(SHARE_ALL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(tree.path("cache"))
            .unwrap();

        let report = delete_contents(&root, &ctx());

        assert_eq!(report.kept_cloud, 1);
        assert_eq!(report.failed, 0);
        // local.bin, other/local2.bin and the emptied `other`.
        assert_eq!(report.deleted, 3);
        assert!(!report.is_complete());
        assert!(cloud.exists());
        assert!(tree.path("cache/sync/deep").is_dir());
        assert!(!tree.path("cache/other").exists());
    }

    // REQ-030 (defense in depth, checkpoint T19 H1): the walk itself never deletes a protected
    // entry, whatever the plan said; the folders above it stay.
    #[test]
    fn walk_keeps_protected_entries_and_the_folders_above_them() {
        let tree = SyntheticTree::new().unwrap();
        tree.file("cache/local.bin", b"l").unwrap();
        let head = tree.file("cache/repo/.git/HEAD", b"ref").unwrap();
        let env = tree.file("cache/repo/.env.local", b"X=1").unwrap();
        let key = tree.file("cache/secrets/key.txt", b"k").unwrap();
        let root = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | SYNCHRONIZE)
            .share_mode(SHARE_ALL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(tree.path("cache"))
            .unwrap();

        let report = delete_contents(&root, &ctx());

        assert_eq!(report.kept_protected, 3, "{report:?}");
        assert_eq!(report.failed, 0);
        assert_eq!(report.deleted, 1, "only local.bin");
        assert!(!report.is_complete());
        assert_eq!(fs::read(&head).unwrap(), b"ref");
        assert_eq!(fs::read(&env).unwrap(), b"X=1");
        assert_eq!(fs::read(&key).unwrap(), b"k");
    }

    // REQ-032: the full walk removes an internal junction as an entry; the external folder it
    // points to stays intact.
    #[test]
    fn walk_removes_an_internal_junction_without_entering_it() {
        let tree = tree_with_cache();
        let outside = tree.file("outside/keep.bin", b"keep").unwrap();
        tree.file("outside/sub/keep2.bin", b"keep2").unwrap();
        tree.junction("cache/sub/link", &tree.path("outside"))
            .unwrap();
        let root = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | SYNCHRONIZE)
            .share_mode(SHARE_ALL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(tree.path("cache"))
            .unwrap();

        let report = delete_contents(&root, &ctx());

        assert!(report.is_complete(), "{report:?}");
        // a, b, c + sub, deep + link.
        assert_eq!(report.deleted, 6);
        assert_eq!(fs::read_dir(tree.path("cache")).unwrap().count(), 0);
        assert_eq!(fs::read(&outside).unwrap(), b"keep");
        assert_eq!(
            fs::read(tree.path("outside/sub/keep2.bin")).unwrap(),
            b"keep2"
        );
    }
}

mod wired {
    use super::*;
    use spacewise_cleaner::decide::{Order, Requested};
    use spacewise_cleaner::delete::{CleanOutcome, clean_item};
    use spacewise_cleaner::recycle::Recycler;
    use spacewise_cleaner::revalidate::{Context, Expected, VolumeProbe, identify};
    use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
    use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
    use spacewise_scanner::volumes::VolumeClass;

    struct Fixed;

    impl VolumeProbe for Fixed {
        fn class(&self, _letter: char) -> Option<VolumeClass> {
            Some(VolumeClass::Fixed)
        }
    }

    /// Protected list from a simulated profile, so the `TempDir` is not inside it.
    fn protected() -> ProtectedSet {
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
    }

    fn order(confirmed: bool) -> Order<'static> {
        Order {
            // A rule that does not look at dates: the files of these tests are new.
            rule_id: "crashdumps",
            requested: Requested::PermanentDelete,
            permanent_confirmed: confirmed,
        }
    }

    // REQ-031, REQ-050: revalidated, decided and deleted for good on the checked handle.
    #[test]
    fn confirmed_permanent_delete_goes_through_the_revalidation() {
        let tree = tree_with_cache();
        let set = protected();
        let ctx = Context {
            protected: &set,
            upcase: &SystemUpCase,
            short: &SystemShortNames,
            volumes: &Fixed,
        };
        let root = tree.root().to_str().unwrap().to_owned();
        let item = tree.path("cache");
        let item_s = item.to_str().unwrap().to_owned();
        let expected = Expected {
            path: &item_s,
            rule_root: &root,
            identity: identify(&item).unwrap(),
            is_link: false,
        };
        let recycler = Recycler::start().unwrap();

        let refused = clean_item(&ctx, &expected, &order(false), &recycler);
        assert_eq!(
            refused,
            CleanOutcome::Rejected(RejectReason::PermanentNotConfirmed)
        );
        assert!(item.exists(), "REQ-050: refused without touching the tree");

        let done = clean_item(&ctx, &expected, &order(true), &recycler);
        assert_eq!(
            done,
            CleanOutcome::Deleted(DeleteOutcome::Deleted { entries: 6 })
        );
        assert!(!item.exists());
    }

    // REQ-031: an item replaced after the preview is skipped, never deleted.
    #[test]
    fn replaced_item_is_skipped() {
        let tree = SyntheticTree::new().unwrap();
        let item = tree.file("old.bin", b"old").unwrap();
        let identity = identify(&item).unwrap();
        fs::remove_file(&item).unwrap();
        fs::write(&item, b"new").unwrap();
        let set = protected();
        let ctx = Context {
            protected: &set,
            upcase: &SystemUpCase,
            short: &SystemShortNames,
            volumes: &Fixed,
        };
        let root = tree.root().to_str().unwrap().to_owned();
        let item_s = item.to_str().unwrap().to_owned();
        let expected = Expected {
            path: &item_s,
            rule_root: &root,
            identity,
            is_link: false,
        };
        let recycler = Recycler::start().unwrap();

        let outcome = clean_item(&ctx, &expected, &order(true), &recycler);

        assert_eq!(outcome, CleanOutcome::Skipped(SkipReason::IdentityChanged));
        assert_eq!(fs::read(&item).unwrap(), b"new");
    }
}
