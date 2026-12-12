//! T14: revalidation of each item right before cleaning (REQ-031, REQ-032, REQ-033, REQ-050).
//! Every tree lives in a `TempDir` from `testkit`; the engine deletes nothing here (T14 only
//! decides), and the tests change only entries inside their own `TempDir`.

#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use spacewise_cleaner::decide::{
    Decision, Order, Refusal, RejectReason, Requested, SkipReason, decide,
};
use spacewise_cleaner::revalidate::{
    ConfirmedRemovable, Context, Expected, FileIdentity, Observed, OpenMode, RemovableGrant,
    RemovableProbe, SystemVolumes, VolumeProbe, check_observed, identify, precheck, prepare,
    revalidate,
};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::load::load_embedded;
use spacewise_rules::model::{Method, Risk};
use spacewise_rules::normalize::normalize;
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_scanner::volumes::VolumeClass;
use spacewise_testkit::tree::{NodeKind, SyntheticTree, classify};

struct Volumes(Option<VolumeClass>);

impl VolumeProbe for Volumes {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        self.0
    }
}

const FIXED: Volumes = Volumes(Some(VolumeClass::Fixed));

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

fn ctx<'a>(set: &'a ProtectedSet, volumes: &'a dyn VolumeProbe) -> Context<'a> {
    Context {
        protected: set,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes,
    }
}

fn s(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

fn expected<'a>(path: &'a str, root: &'a str, identity: FileIdentity) -> Expected<'a> {
    Expected {
        path,
        rule_root: root,
        identity,
        is_link: false,
    }
}

const RECYCLE: Order<'static> = Order {
    rule_id: "user-temp",
    requested: Requested::Recycle,
    permanent_confirmed: false,
};

/// Every relative path and content length under `root`, without following links.
fn snapshot(root: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let md = fs::symlink_metadata(entry.path()).unwrap();
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.push((rel, md.len()));
            if md.is_dir() && !md.file_type().is_symlink() {
                stack.push(entry.path());
            }
        }
    }
    out.sort();
    out
}

fn external_with_files() -> SyntheticTree {
    let ext = SyntheticTree::new().unwrap();
    ext.file("valioso\\a.txt", b"no se borra").unwrap();
    ext.file("valioso\\sub\\b.txt", b"tampoco").unwrap();
    ext
}

/// REQ-031: an item that did not change passes, with its handle open, its final path below the
/// root, and goes to the Recycle Bin; nothing is touched.
#[test]
fn unchanged_items_pass_and_go_to_the_recycle_bin() {
    let tree = SyntheticTree::new().unwrap();
    let root = tree.dir("cache").unwrap();
    let dir = tree.dir("cache\\carpeta").unwrap();
    let file = tree.file("cache\\carpeta\\dato.bin", &[7; 4096]).unwrap();
    let before = snapshot(tree.root());
    let set = protected();
    let c = ctx(&set, &FIXED);
    let root_s = s(&root);
    for item in [&dir, &file, &root] {
        let item_s = s(item);
        let id = identify(item).unwrap();
        let ok = revalidate(&c, &expected(&item_s, &root_s, id), OpenMode::ForDelete).unwrap();
        assert_eq!(ok.identity(), id);
        assert_eq!(ok.volume(), VolumeClass::Fixed);
        assert_eq!(ok.is_dir(), item.is_dir());
        assert!(!ok.is_link());
        let want = normalize(&item_s, &SystemUpCase, &SystemShortNames).unwrap();
        assert_eq!(ok.normalized(), &want);
        assert!(ok.final_path().to_string_lossy().starts_with(r"\\?\"));
        let prepared = prepare(
            &c,
            &expected(&item_s, &root_s, id),
            &RECYCLE,
            OpenMode::ForDelete,
        );
        assert_eq!(prepared.decision, Decision::Recycle);
        assert!(prepared.item.is_some());
    }
    assert_eq!(snapshot(tree.root()), before);
}

/// The real volume probe classifies the drive of the `TempDir` (a fixed disk on the test
/// machine) the same way the scanner does.
#[test]
fn system_volume_probe_reads_the_temp_drive() {
    let tree = SyntheticTree::new().unwrap();
    let letter = s(tree.root()).chars().next().unwrap();
    assert_eq!(SystemVolumes.class(letter), Some(VolumeClass::Fixed));
}

/// REQ-031 / REQ-032: between preview and confirmation a candidate folder is replaced by a
/// junction to another folder with files: it is skipped and the target stays complete.
#[test]
fn folder_replaced_by_junction_is_skipped_and_target_intact() {
    let tree = SyntheticTree::new().unwrap();
    let ext = external_with_files();
    let ext_before = snapshot(ext.root());
    let root = tree.dir("cache").unwrap();
    let cand = tree.dir("cache\\carpeta").unwrap();
    tree.file("cache\\carpeta\\x.tmp", b"basura").unwrap();
    let id = identify(&cand).unwrap();

    // The swap, done by the test inside its own `TempDir`.
    assert!(cand.starts_with(tree.root()));
    fs::remove_dir_all(&cand).unwrap();
    tree.junction("cache\\carpeta", &ext.path("valioso"))
        .unwrap();
    assert_eq!(classify(&cand).unwrap(), NodeKind::Junction);

    let set = protected();
    let c = ctx(&set, &FIXED);
    let (cand_s, root_s) = (s(&cand), s(&root));
    let exp = expected(&cand_s, &root_s, id);
    assert_eq!(
        revalidate(&c, &exp, OpenMode::ForDelete).map(|_| ()),
        Err(Refusal::Skip(SkipReason::ReparseItem))
    );
    let p = prepare(&c, &exp, &RECYCLE, OpenMode::ForDelete);
    assert_eq!(p.decision, Decision::Skip(SkipReason::ReparseItem));
    assert!(p.item.is_none());
    assert_eq!(snapshot(ext.root()), ext_before);
}

/// REQ-031: a candidate file replaced by another with the same name (another `FileId`) is
/// skipped.
#[test]
fn file_replaced_by_another_is_skipped() {
    let tree = SyntheticTree::new().unwrap();
    let root = tree.dir("cache").unwrap();
    let file = tree.file("cache\\dato.bin", b"original").unwrap();
    let id = identify(&file).unwrap();
    fs::remove_file(&file).unwrap();
    tree.file("cache\\dato.bin", b"otro archivo, mismo nombre")
        .unwrap();
    assert_ne!(identify(&file).unwrap(), id);

    let set = protected();
    let c = ctx(&set, &FIXED);
    let (file_s, root_s) = (s(&file), s(&root));
    let p = prepare(
        &c,
        &expected(&file_s, &root_s, id),
        &RECYCLE,
        OpenMode::ForDelete,
    );
    assert_eq!(p.decision, Decision::Skip(SkipReason::IdentityChanged));
    assert!(p.item.is_none());
    assert_eq!(fs::read(&file).unwrap(), b"otro archivo, mismo nombre");
}

/// REQ-031: an item that disappeared is skipped.
#[test]
fn vanished_item_is_skipped() {
    let tree = SyntheticTree::new().unwrap();
    let root = tree.dir("cache").unwrap();
    let file = tree.file("cache\\dato.bin", b"x").unwrap();
    let id = identify(&file).unwrap();
    fs::remove_file(&file).unwrap();
    let set = protected();
    let c = ctx(&set, &FIXED);
    let (file_s, root_s) = (s(&file), s(&root));
    assert_eq!(
        revalidate(&c, &expected(&file_s, &root_s, id), OpenMode::Inspect).map(|_| ()),
        Err(Refusal::Skip(SkipReason::Vanished))
    );
}

/// REQ-031 / REQ-032: an item reached through a junction below the rule root (an internal link
/// to an external folder, or a folder of another volume mounted there) is skipped and the
/// external folder stays complete.
#[test]
fn item_behind_an_inner_junction_is_skipped() {
    let tree = SyntheticTree::new().unwrap();
    let ext = external_with_files();
    let ext_before = snapshot(ext.root());
    let root = tree.dir("cache").unwrap();
    tree.junction("cache\\enlace", &ext.path("valioso"))
        .unwrap();
    let inner = tree.path("cache\\enlace\\a.txt");
    // The preview could only have this identity if it followed the link; use the real one so
    // the only difference is the reparse component.
    let id = identify(&inner).unwrap();
    let set = protected();
    let c = ctx(&set, &FIXED);
    let (inner_s, root_s) = (s(&inner), s(&root));
    let p = prepare(
        &c,
        &expected(&inner_s, &root_s, id),
        &RECYCLE,
        OpenMode::ForDelete,
    );
    assert_eq!(p.decision, Decision::Skip(SkipReason::ReparseComponent));
    assert_eq!(snapshot(ext.root()), ext_before);
}

/// REQ-031: a folder of another volume under the root (here a junction to a `TempDir` in the
/// Cargo target directory, which is on another drive on the test machine when the system temp
/// is on another one) is skipped. The pure volume check is covered by
/// `another_volume_or_moved_final_path_is_skipped`.
#[test]
fn folder_of_another_volume_under_the_root_is_skipped() {
    let tree = SyntheticTree::new().unwrap();
    let other = tempfile::Builder::new()
        .prefix("spacewise-other-volume-")
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap();
    fs::write(other.path().join("dato.bin"), b"de otro volumen").unwrap();
    let root = tree.dir("cache").unwrap();
    tree.junction("cache\\montada", other.path()).unwrap();
    let item = tree.path("cache\\montada\\dato.bin");
    let id = identify(&item).unwrap();
    let set = protected();
    let c = ctx(&set, &FIXED);
    let (item_s, root_s) = (s(&item), s(&root));
    let r = revalidate(&c, &expected(&item_s, &root_s, id), OpenMode::ForDelete);
    assert!(
        matches!(
            r,
            Err(Refusal::Skip(
                SkipReason::ReparseComponent | SkipReason::OtherVolume
            ))
        ),
        "{r:?}"
    );
    assert_eq!(
        fs::read(other.path().join("dato.bin")).unwrap(),
        b"de otro volumen"
    );
}

/// REQ-031: the checks on the handle, with simulated readings: another volume serial than the
/// root, another `FileId`, a final path that moved or left the root, and a final path that is
/// protected are all refused.
#[test]
fn another_volume_or_moved_final_path_is_skipped() {
    let set = protected();
    let c = ctx(&set, &FIXED);
    let id = FileIdentity {
        volume_serial: 0xABCD,
        file_id: 42,
    };
    let path = r"D:\datos\cache\sub\x.bin";
    let root = r"D:\datos\cache";
    let exp = expected(path, root, id);
    let pre = precheck(&c, &exp).unwrap();
    let base = Observed {
        attributes: 0x20,
        reparse_tag: 0,
        identity: id,
        root_volume_serial: 0xABCD,
        root_final: r"\\?\D:\datos\cache",
        item_final: r"\\?\D:\datos\cache\sub\x.bin",
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &base),
        Ok(VolumeClass::Fixed)
    );
    // Root redirected elsewhere on the same volume: the final root counts.
    let redirected = Observed {
        root_final: r"\\?\D:\real\cache",
        item_final: r"\\?\d:\REAL\cache\SUB\x.bin",
        ..base
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &redirected),
        Ok(VolumeClass::Fixed)
    );
    let cases = [
        (
            Observed {
                root_volume_serial: 0x1111,
                ..base
            },
            Refusal::Skip(SkipReason::OtherVolume),
        ),
        (
            Observed {
                identity: FileIdentity {
                    volume_serial: 0xABCD,
                    file_id: 43,
                },
                ..base
            },
            Refusal::Skip(SkipReason::IdentityChanged),
        ),
        (
            Observed {
                item_final: r"\\?\D:\datos\cache\otra\x.bin",
                ..base
            },
            Refusal::Skip(SkipReason::PathChanged),
        ),
        (
            Observed {
                item_final: r"\\?\D:\fuera\x.bin",
                ..base
            },
            Refusal::Skip(SkipReason::PathChanged),
        ),
        (
            Observed {
                item_final: r"\\?\Volume{00000000-0000-0000-0000-000000000000}\x.bin",
                ..base
            },
            Refusal::Skip(SkipReason::PathChanged),
        ),
        (
            Observed {
                attributes: 0x20 | 0x400,
                reparse_tag: 0xA000_0003,
                ..base
            },
            Refusal::Skip(SkipReason::ReparseItem),
        ),
        (
            Observed {
                attributes: 0x20 | 0x40_0000,
                ..base
            },
            Refusal::Skip(SkipReason::Cloud),
        ),
        (
            Observed {
                attributes: 0x20 | 0x400,
                reparse_tag: 0x9000_101A,
                ..base
            },
            Refusal::Skip(SkipReason::Cloud),
        ),
    ];
    for (seen, want) in cases {
        assert_eq!(check_observed(&c, &exp, &pre, &seen), Err(want), "{seen:?}");
    }
    // The final root turned out to be a protected folder (for example redirected to the
    // Documents folder): rejected.
    let into_documents = Observed {
        root_final: r"\\?\C:\Users\usuario\Documents\cache",
        item_final: r"\\?\C:\Users\usuario\Documents\cache\sub\x.bin",
        ..base
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &into_documents),
        Err(Refusal::Reject(RejectReason::Protected))
    );
}

/// REQ-031 / REQ-001: a volume of class removable (simulated) at the time of cleaning:
/// `Rejected` and the tree intact.
#[test]
fn removable_volume_is_rejected_and_tree_intact() {
    let tree = SyntheticTree::new().unwrap();
    let root = tree.dir("cache").unwrap();
    let file = tree.file("cache\\dato.bin", b"x").unwrap();
    let id = identify(&file).unwrap();
    let before = snapshot(tree.root());
    let set = protected();
    let removable = Volumes(Some(VolumeClass::Removable));
    let c = ctx(&set, &removable);
    let (file_s, root_s) = (s(&file), s(&root));
    for requested in [Requested::Recycle, Requested::PermanentDelete] {
        let p = prepare(
            &c,
            &expected(&file_s, &root_s, id),
            &Order {
                rule_id: "user-temp",
                requested,
                permanent_confirmed: true,
            },
            OpenMode::ForDelete,
        );
        assert_eq!(
            p.decision,
            Decision::Rejected(RejectReason::RemovableVolume)
        );
        assert!(p.item.is_none());
    }
    assert_eq!(snapshot(tree.root()), before);
}

/// REQ-033: a file with cloud attributes (simulated) inside a candidate folder is skipped
/// without being opened, and stays as it was.
#[test]
fn cloud_file_is_skipped_and_intact() {
    let tree = SyntheticTree::new().unwrap();
    let root = tree.dir("cache").unwrap();
    let cloud = tree
        .cloud_placeholder("cache\\nube.docx", b"contenido en la nube")
        .unwrap();
    let attrs_before =
        std::os::windows::fs::MetadataExt::file_attributes(&fs::symlink_metadata(&cloud).unwrap());
    let set = protected();
    let c = ctx(&set, &FIXED);
    let (cloud_s, root_s) = (s(&cloud), s(&root));
    // The preview never opens a cloud file either.
    assert!(identify(&cloud).is_err());
    let exp = expected(
        &cloud_s,
        &root_s,
        FileIdentity {
            volume_serial: 0,
            file_id: 0,
        },
    );
    let p = prepare(&c, &exp, &RECYCLE, OpenMode::ForDelete);
    assert_eq!(p.decision, Decision::Skip(SkipReason::Cloud));
    let md = fs::symlink_metadata(&cloud).unwrap();
    assert_eq!(
        std::os::windows::fs::MetadataExt::file_attributes(&md),
        attrs_before
    );
    assert_eq!(md.len(), 20);
}

/// REQ-032: a candidate that the preview listed as a link is revalidated as the link itself
/// (never followed); its target stays complete.
#[test]
fn listed_link_is_revalidated_as_an_entry() {
    let tree = SyntheticTree::new().unwrap();
    let ext = external_with_files();
    let ext_before = snapshot(ext.root());
    let root = tree.dir("cache").unwrap();
    let link = tree
        .junction("cache\\enlace", &ext.path("valioso"))
        .unwrap();
    let id = identify(&link).unwrap();
    assert_ne!(id, identify(&ext.path("valioso")).unwrap());
    let set = protected();
    let c = ctx(&set, &FIXED);
    let (link_s, root_s) = (s(&link), s(&root));
    let exp = Expected {
        is_link: true,
        ..expected(&link_s, &root_s, id)
    };
    let ok = revalidate(&c, &exp, OpenMode::ForDelete).unwrap();
    assert!(ok.is_link());
    assert!(
        ok.final_path()
            .to_string_lossy()
            .to_uppercase()
            .ends_with("\\CACHE\\ENLACE")
    );
    drop(ok);
    assert_eq!(snapshot(ext.root()), ext_before);
}

fn review_rule() -> String {
    load_embedded()
        .unwrap()
        .active()
        .find(|r| {
            r.risk == Risk::Review
                && matches!(r.method, Method::Delete | Method::Recycle)
                && !r.requires_admin
        })
        .unwrap()
        .id
        .clone()
}

/// REQ-050: a permanent order for a `revisar` rule is `Rejected` with the item unchanged on
/// disk; an eligible rule needs the native confirmation, and only then hands over the
/// revalidated handle for the permanent delete (T15).
#[test]
fn permanent_order_decided_by_the_seed() {
    let tree = SyntheticTree::new().unwrap();
    let root = tree.dir("cache").unwrap();
    let file = tree.file("cache\\dato.bin", &[1; 1000]).unwrap();
    let id = identify(&file).unwrap();
    let before = snapshot(tree.root());
    let set = protected();
    let c = ctx(&set, &FIXED);
    let (file_s, root_s) = (s(&file), s(&root));
    let exp = expected(&file_s, &root_s, id);

    let review = review_rule();
    let p = prepare(
        &c,
        &exp,
        &Order {
            rule_id: &review,
            requested: Requested::PermanentDelete,
            permanent_confirmed: true,
        },
        OpenMode::ForDelete,
    );
    assert_eq!(
        p.decision,
        Decision::Rejected(RejectReason::PermanentNotAllowed)
    );
    assert!(p.item.is_none());

    let unconfirmed = Order {
        rule_id: "user-temp",
        requested: Requested::PermanentDelete,
        permanent_confirmed: false,
    };
    let p = prepare(&c, &exp, &unconfirmed, OpenMode::ForDelete);
    assert_eq!(
        p.decision,
        Decision::Rejected(RejectReason::PermanentNotConfirmed)
    );
    assert!(p.item.is_none());

    let confirmed = Order {
        permanent_confirmed: true,
        ..unconfirmed
    };
    let p = prepare(&c, &exp, &confirmed, OpenMode::ForDelete);
    assert_eq!(p.decision, Decision::PermanentDelete);
    assert_eq!(p.item.as_ref().map(|i| i.identity()), Some(id));
    drop(p);
    assert_eq!(snapshot(tree.root()), before);
    // A pure decision with the same facts agrees.
    assert_eq!(
        decide(&confirmed, Ok(VolumeClass::Fixed)),
        Decision::PermanentDelete
    );
}

/// A removable drive read now: its file system, whether its Recycle Bin is active and its
/// serial.
struct Usb {
    filesystem: &'static str,
    bin: bool,
    serial: u64,
}

impl RemovableProbe for Usb {
    fn filesystem(&self, _letter: char) -> Option<String> {
        Some(self.filesystem.to_owned())
    }
    fn recycle_bin_active(&self, _letter: char) -> bool {
        self.bin
    }
    fn volume_serial(&self, _letter: char) -> Option<u64> {
        Some(self.serial)
    }
}

const GRANT: RemovableGrant = RemovableGrant {
    letter: 'E',
    volume_serial: 0xABCD,
};

/// REQ-098: only the confirmed drive, with the serial of the preview, NTFS and an active Recycle
/// Bin, is cleanable; anything else stays `Removable` and is refused.
#[test]
fn req098_only_the_confirmed_removable_drive_is_cleanable() {
    let removable = Volumes(Some(VolumeClass::Removable));
    let same = Usb {
        filesystem: "NTFS",
        bin: true,
        serial: 0xABCD,
    };
    let confirmed = ConfirmedRemovable {
        inner: &removable,
        probe: &same,
        grant: GRANT,
    };
    assert_eq!(confirmed.class('E'), Some(VolumeClass::RemovableWithBin));
    assert_eq!(confirmed.class('F'), Some(VolumeClass::Removable));
    for usb in [
        Usb {
            filesystem: "NTFS",
            bin: true,
            serial: 0x1234,
        },
        Usb {
            filesystem: "exFAT",
            bin: true,
            serial: 0xABCD,
        },
        Usb {
            filesystem: "NTFS",
            bin: false,
            serial: 0xABCD,
        },
    ] {
        let c = ConfirmedRemovable {
            inner: &removable,
            probe: &usb,
            grant: GRANT,
        };
        assert_eq!(c.class('E'), Some(VolumeClass::Removable));
    }
    // A fixed drive is not affected by the grant.
    let fixed = ConfirmedRemovable {
        inner: &FIXED,
        probe: &same,
        grant: GRANT,
    };
    assert_eq!(fixed.class('E'), Some(VolumeClass::Fixed));
}

/// REQ-098 / F4-14: revalidation on a removable drive refuses an item whose volume serial is not
/// the one of the preview, and a drive that answers under another letter.
#[test]
fn req098_changed_serial_or_letter_is_rejected() {
    let set = protected();
    let usb = Volumes(Some(VolumeClass::RemovableWithBin));
    let c = ctx(&set, &usb);
    let id = FileIdentity {
        volume_serial: 0xABCD,
        file_id: 42,
    };
    let exp = expected(r"E:\datos\cache\x.bin", r"E:\datos\cache", id);
    let pre = precheck(&c, &exp).unwrap();
    let base = Observed {
        attributes: 0x20,
        reparse_tag: 0,
        identity: id,
        root_volume_serial: 0xABCD,
        root_final: r"\\?\E:\datos\cache",
        item_final: r"\\?\E:\datos\cache\x.bin",
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &base),
        Ok(VolumeClass::RemovableWithBin)
    );
    let swapped = Observed {
        identity: FileIdentity {
            volume_serial: 0x9999,
            file_id: 42,
        },
        root_volume_serial: 0x9999,
        ..base
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &swapped),
        Err(Refusal::Reject(RejectReason::VolumeChanged))
    );
    let other_letter = Observed {
        root_final: r"\\?\F:\datos\cache",
        item_final: r"\\?\F:\datos\cache\x.bin",
        ..base
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &other_letter),
        Err(Refusal::Reject(RejectReason::VolumeChanged))
    );
}

/// REQ-099: nothing on a network drive is ever cleaned.
#[test]
fn req099_network_volume_is_rejected() {
    let set = protected();
    let network = Volumes(Some(VolumeClass::Network));
    let c = ctx(&set, &network);
    let id = FileIdentity {
        volume_serial: 0xABCD,
        file_id: 42,
    };
    let exp = expected(r"Z:\datos\cache\x.bin", r"Z:\datos\cache", id);
    let pre = precheck(&c, &exp).unwrap();
    let seen = Observed {
        attributes: 0x20,
        reparse_tag: 0,
        identity: id,
        root_volume_serial: 0xABCD,
        root_final: r"\\?\Z:\datos\cache",
        item_final: r"\\?\Z:\datos\cache\x.bin",
    };
    assert_eq!(
        check_observed(&c, &exp, &pre, &seen),
        Err(Refusal::Reject(RejectReason::NetworkVolume))
    );
}
