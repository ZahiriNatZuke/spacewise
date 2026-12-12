//! REQ-094: the scan from folder listings and the rescan from the journal give the same tree as
//! the directory walk. The folders are listed by id, which needs no admin; the tests that open
//! the volume itself run only when the process is elevated (CI is) and say so otherwise.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::entry::{EntryStatus, RawEntry, TruncateReason};
use spacewise_scanner::ffi::dir::open_dir;
use spacewise_scanner::ffi::volume::VolumeHandle;
use spacewise_scanner::mft::{self, Assembler, DirListing};
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::reparse::{self, Decision};
use spacewise_scanner::tree::{PatchError, Tree};
use spacewise_scanner::usn::{self, Changes};
use spacewise_scanner::walk::to_extended;
use spacewise_testkit::tree::SyntheticTree;

/// Everything a tree says about each path, in path order.
type Row = (String, u64, u64, u8, String, Option<u32>);

fn rows(t: &Tree) -> Vec<Row> {
    let mut v: Vec<_> = (0..u32::try_from(t.len()).unwrap())
        .map(|id| {
            (
                t.path(id),
                t.logical(id),
                t.on_disk(id),
                t.flags(id).bits(),
                format!("{:?}", t.category(id)),
                t.scan_link_group(id).unwrap().map(|g| g.1),
            )
        })
        .collect();
    v.sort();
    v
}

fn letter(p: &Path) -> char {
    p.to_str().unwrap().chars().next().unwrap()
}

/// `(volume serial, file id)`.
fn ident(p: &Path) -> (u64, u64) {
    open_dir(&to_extended(p)).unwrap().id_info().unwrap()
}

/// Every folder below `root`, listed by id, parents first.
fn list_tree(volume: &VolumeHandle, root: u64) -> Vec<DirListing> {
    let mut out = Vec::new();
    let mut ids = vec![root];
    while let Some(id) = ids.pop() {
        let l = mft::list_folder(volume, id);
        ids.extend(
            l.entries
                .iter()
                .filter(|e| {
                    e.is_dir() && reparse::decide(e.attributes, e.reparse_tag) == Decision::Enter
                })
                .map(|e| u64::try_from(e.file_id()).unwrap()),
        );
        out.push(l);
    }
    out
}

fn assemble(root: &Path, listings: Vec<DirListing>) -> Tree {
    let (serial, id) = ident(root);
    let clock = SystemClock::new();
    let mut a = Assembler::new(
        root.to_str().unwrap(),
        serial,
        id,
        &NoProgress,
        &clock,
        Duration::from_millis(500),
    );
    for l in listings {
        a.add(l);
    }
    Tree::from_scan(a.finish(false))
}

fn fixture() -> SyntheticTree {
    let mut t = SyntheticTree::new().unwrap();
    let orig = t.file(r"r\b\orig.bin", &vec![1; 300_000]).unwrap();
    t.hardlink(r"r\c\link.bin", &orig).unwrap();
    t.file(r"r\a\Temp\junk.bin", &vec![2; 5_000]).unwrap();
    t.file(r"r\a\Documents\doc.bin", &vec![3; 70_000]).unwrap();
    t.file(r"r\move\deep\er\x.bin", &vec![4; 40_000]).unwrap();
    t.file(r"r\same\y.bin", &vec![5; 10_000]).unwrap();
    t.sparse(r"r\a\sparse.bin", 10_000_000).unwrap();
    t.compressed(r"r\a\packed.bin", 200_000).unwrap();
    let outside = t.dir("outside").unwrap();
    t.junction(r"r\a\junction", &outside).unwrap();
    t.denied_dir(r"r\denied").unwrap();
    t
}

#[test]
fn listings_give_the_tree_of_the_walk() {
    let t = fixture();
    let root = t.path("r");
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let mut bytes = Vec::new();
    for l in list_tree(&volume, ident(&root).1) {
        l.encode(&mut bytes);
    }
    let mut left = bytes.as_slice();
    let mut listings = Vec::new();
    while !left.is_empty() {
        listings.push(DirListing::decode(&mut left).unwrap());
    }
    let got = rows(&assemble(&root, listings));
    let want = rows(&Tree::from_scan(common::scan_default(&root)));
    assert!(want.len() > 15);
    assert_eq!(got, want);
}

#[test]
fn a_damaged_listing_is_refused() {
    let t = fixture();
    let root = t.path("r");
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let mut bytes = Vec::new();
    mft::list_folder(&volume, ident(&root).1).encode(&mut bytes);
    for cut in 0..bytes.len() {
        assert!(DirListing::decode(&mut &bytes[..cut]).is_none(), "{cut}");
    }
    let mut huge = bytes.clone();
    huge[13..17].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(DirListing::decode(&mut huge.as_slice()).is_none());
}

#[test]
fn records_are_parsed_and_malformed_ones_refused() {
    let mut b = 77u64.to_le_bytes().to_vec();
    let mut rec = vec![0u8; 64];
    rec[0..4].copy_from_slice(&64u32.to_le_bytes());
    rec[4..6].copy_from_slice(&2u16.to_le_bytes());
    rec[8..16].copy_from_slice(&10u64.to_le_bytes());
    rec[16..24].copy_from_slice(&5u64.to_le_bytes());
    rec[40..44].copy_from_slice(&0x100u32.to_le_bytes());
    rec[52..56].copy_from_slice(&0x10u32.to_le_bytes());
    b.extend(&rec);
    let (next, records) = mft::parse_usn(&b).unwrap();
    assert_eq!((next, records.len()), (77, 1));
    let r = records[0];
    assert_eq!((r.file_id, r.parent_id, r.reason), (10, 5, 0x100));
    assert!(r.is_dir());

    assert!(mft::parse_usn(&b[..7]).is_err(), "no header");
    assert!(mft::parse_usn(&b[..40]).is_err(), "cut record");
    let mut zero = b.clone();
    zero[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert!(mft::parse_usn(&zero).is_err(), "a zero length cannot loop");
    let mut v3 = b;
    v3[12] = 3;
    assert!(mft::parse_usn(&v3).is_err(), "unknown version");
}

#[test]
fn too_deep_a_folder_is_cut_like_in_the_walk() {
    let clock = SystemClock::new();
    let mut a = Assembler::new(r"C:\", 1, 5, &NoProgress, &clock, Duration::ZERO);
    for i in 0..520u64 {
        let mut e = RawEntry::new(0, 0, 1, 0x10);
        e.set_file_id(u128::from(6 + i));
        a.add(DirListing {
            dir: 5 + i,
            entries: vec![e],
            names: vec![u16::from(b'd')],
            ..DirListing::default()
        });
    }
    let r = a.finish(false);
    assert_eq!(r.entries.len(), 514);
    assert_eq!(
        r.entries.iter().last().unwrap().status,
        EntryStatus::Truncated(TruncateReason::MaxDepth)
    );
}

/// The changes the patch tests make. Returns the folders with a record and the fresh ones.
fn change(t: &SyntheticTree) -> (Vec<&'static str>, Vec<&'static str>) {
    // Write through one name of a hardlinked file: the size changes under both.
    fs::write(t.path(r"r\b\orig.bin"), vec![9u8; 500_000]).unwrap();
    // A folder moved into a new one, with what it holds.
    t.dir(r"r\new").unwrap();
    fs::rename(t.path(r"r\move"), t.path(r"r\new\moved")).unwrap();
    // A folder replaced by another with the same name.
    fs::remove_dir_all(t.path(r"r\same")).unwrap();
    t.file(r"r\same\z.bin", &[6; 3_000]).unwrap();
    // A new hardlink to a file that had one name, a deleted file and a grown one.
    t.hardlink(r"r\new\doc2.bin", &t.path(r"r\a\Documents\doc.bin"))
        .unwrap();
    fs::remove_file(t.path(r"r\a\Temp\junk.bin")).unwrap();
    fs::write(t.path(r"r\a\Temp\fresh.bin"), vec![7u8; 90_000]).unwrap();
    let touched = vec!["r", r"r\a", r"r\a\Temp", r"r\a\Documents", r"r\b", r"r\c"];
    let fresh = vec![
        r"r\new",
        r"r\new\moved",
        r"r\new\moved\deep",
        r"r\new\moved\deep\er",
        r"r\same",
    ];
    (touched, fresh)
}

#[test]
fn changed_folders_bring_the_tree_up_to_date() {
    let t = fixture();
    let root = t.path("r");
    let before = Tree::from_scan(common::scan_default(&root));
    let (touched, fresh) = change(&t);
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let list = |rel: &str, fresh| DirListing {
        fresh,
        ..mft::list_folder(&volume, ident(&t.path(rel)).1)
    };
    let mut listings: Vec<_> = touched.iter().map(|r| list(r, false)).collect();
    listings.extend(fresh.iter().map(|r| list(r, true)));

    let got = before.clone().patched(ident(&root).1, listings).unwrap();
    let want = Tree::from_scan(common::scan_default(&root));
    assert_ne!(rows(&before), rows(&want));
    assert_eq!(rows(&got), rows(&want));
    // The result can be patched again.
    let again = got.patched(ident(&root).1, vec![list("r", false)]).unwrap();
    assert_eq!(rows(&again), rows(&want));
}

#[test]
fn a_folder_the_scan_could_not_read_stays_closed() {
    let t = fixture();
    let root = t.path("r");
    let before = Tree::from_scan(common::scan_default(&root));
    let want = rows(&before);
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let top = mft::list_folder(&volume, ident(&root).1);
    let denied = top
        .entries
        .iter()
        .find(|e| String::from_utf16_lossy(top.name(e)) == "denied")
        .unwrap();
    // What the helper would see inside with admin.
    let inside = DirListing {
        dir: u64::try_from(denied.file_id()).unwrap(),
        entries: vec![RawEntry::new(0, 0, 1, 0)],
        names: vec![u16::from(b'x')],
        ..DirListing::default()
    };
    let got = before.patched(ident(&root).1, vec![top, inside]).unwrap();
    assert_eq!(rows(&got), want);
}

#[test]
fn unexplained_changes_ask_for_a_whole_scan() {
    let t = fixture();
    let root = t.path("r");
    let scan = || Tree::from_scan(common::scan_default(&root));
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let id = ident(&root).1;
    assert_eq!(scan().patched(id, vec![]).err(), Some(PatchError::NoRoot));
    let mut unknown = common::scan_default(&root);
    unknown.volume_serial = None;
    let listing = mft::list_folder(&volume, id);
    assert_eq!(
        Tree::from_scan(unknown).patched(id, vec![listing]).err(),
        Some(PatchError::LinksUnknown)
    );
    // One name of a hardlinked file is gone and the folder of the other was not listed.
    let before = scan();
    fs::remove_file(t.path(r"r\c\link.bin")).unwrap();
    let listings = [r"r", r"r\c"].map(|r| mft::list_folder(&volume, ident(&t.path(r)).1));
    assert_eq!(
        before.patched(id, listings.to_vec()).err(),
        Some(PatchError::LinksUnclear)
    );
}

/// The real thing on the volume of the temporary folder: MFT, journal and patch.
#[test]
fn the_journal_gives_the_changed_folders() {
    let t = fixture();
    let root = t.path("r");
    let drive = letter(&root);
    let volume = match VolumeHandle::open_volume(drive) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("skipped, not elevated: {e}");
            return;
        }
    };
    if let Err(e) = volume.query_journal() {
        eprintln!("skipped, the volume has no journal: {e}");
        return;
    }
    let from = usn::cursor(drive).expect("there is a journal: it can be asked without admin");
    let before = Tree::from_scan(common::scan_default(&root));
    change(&t);
    let mut listings = Vec::new();
    let end = usn::changes(drive, from, &CancelToken::new(), &mut |l| {
        listings.push(l);
        true
    })
    .unwrap();
    let Changes::Done(next) = end else {
        panic!("{end:?}");
    };
    assert!(next.next_usn > from.next_usn);
    let got = before.patched(ident(&root).1, listings).unwrap();
    assert_eq!(
        rows(&got),
        rows(&Tree::from_scan(common::scan_default(&root)))
    );

    let stale = usn::JournalCursor {
        journal_id: from.journal_id ^ 1,
        ..from
    };
    let end = usn::changes(drive, stale, &CancelToken::new(), &mut |_| true).unwrap();
    assert_eq!(end, Changes::Gap(usn::Gap::JournalChanged));
}

/// Listings of the folders below `root` from the MFT of its whole volume. `None` without admin.
fn from_mft(root: &Path) -> Option<Vec<DirListing>> {
    let drive = letter(root);
    if VolumeHandle::open_volume(drive).is_err() {
        eprintln!("skipped, not elevated");
        return None;
    }
    let mut below: std::collections::HashSet<u64> = std::iter::once(ident(root).1).collect();
    let mut out = Vec::new();
    let done = mft::produce(drive, &CancelToken::new(), &mut |l| {
        if below.contains(&l.dir) {
            below.extend(
                l.entries
                    .iter()
                    .filter(|e| e.is_dir())
                    .map(|e| e.file_id() as u64),
            );
            out.push(l);
        }
        true
    })
    .unwrap();
    assert!(done);
    Some(out)
}

/// The MFT says the same as the walk, also of files changed an instant before: they may not be on
/// the disk yet.
#[test]
fn the_mft_gives_the_tree_of_the_walk() {
    let t = fixture();
    let root = t.path("r");
    // So many names that they need more than one record.
    let many = t.file(r"r\many\orig.bin", &vec![9; 20_000]).unwrap();
    for i in 0..200 {
        let name = format!(r"r\many\{i:03}-{}.bin", "a long name ".repeat(8));
        t.hardlink(&name, &many).unwrap();
    }
    t.file(r"r\tiny\in the record ñ 字.txt", b"hello").unwrap();
    t.file(r"r\tiny\empty", b"").unwrap();
    t.file(r"r\tiny\gone.bin", &vec![7; 30_000]).unwrap();
    fs::remove_file(t.path(r"r\tiny\gone.bin")).unwrap();
    t.file(r"r\tiny\grown.bin", b"small").unwrap();
    fs::write(t.path(r"r\tiny\grown.bin"), vec![8; 90_000]).unwrap();
    fs::rename(t.path(r"r\same"), t.path(r"r\renamed")).unwrap();

    let Some(listings) = from_mft(&root) else {
        return;
    };
    let file = listings
        .iter()
        .flat_map(|l| l.entries.iter().map(move |e| (l.name(e), e)))
        .find(|(name, _)| String::from_utf16_lossy(name) == "grown.bin")
        .unwrap()
        .1;
    let meta = fs::metadata(t.path(r"r\tiny\grown.bin")).unwrap();
    assert_eq!(
        file.last_write,
        i64::try_from(meta.last_write_time()).unwrap()
    );

    // The walk cannot enter the folder without permissions; the MFT has it, empty.
    let drop_status = |rows: Vec<Row>| -> Vec<Row> {
        rows.into_iter()
            .filter(|r| !r.0.ends_with(r"\denied"))
            .collect()
    };
    let got = drop_status(rows(&assemble(&root, listings)));
    let want = drop_status(rows(&Tree::from_scan(common::scan_default(&root))));
    assert!(got.len() > 220, "{}", got.len());
    assert_eq!(got, want);
}

/// Every file of the volume, not only ours: what differs has to be what changes meanwhile.
#[test]
fn the_mft_gives_the_size_of_the_volume() {
    let drive = letter(&std::env::temp_dir());
    let root = format!(r"{drive}:\");
    let Some(listings) = from_mft(Path::new(&root)) else {
        return;
    };
    let mft = assemble(Path::new(&root), listings);
    let walk = Tree::from_scan(common::scan_default(Path::new(&root)));
    // What to look at if it fails: the large things the MFT scan lacks.
    let large = |t: &Tree| -> std::collections::HashMap<String, u64> {
        (0..u32::try_from(t.len()).unwrap())
            .filter(|&n| t.on_disk(n) > 50_000_000)
            .map(|n| (t.path(n), t.on_disk(n)))
            .collect()
    };
    let have = large(&mft);
    for (path, size) in large(&walk) {
        let got = have.get(&path).copied().unwrap_or(0);
        if got + 50_000_000 < size {
            eprintln!("{path}: {got} of {size}");
        }
    }
    // The walk lacks the folders nobody may open, so only the other direction is bounded.
    assert!(
        mft.len() as f64 > walk.len() as f64 * 0.999,
        "{} {}",
        mft.len(),
        walk.len()
    );
    assert!(
        mft.on_disk(0) as f64 > walk.on_disk(0) as f64 * 0.999,
        "{} {}",
        mft.on_disk(0),
        walk.on_disk(0)
    );
}

/// The listing of a folder may say that these files take nothing; the MFT knows.
#[test]
fn the_mft_gives_what_a_file_compressed_by_windows_takes() {
    let t = SyntheticTree::new().unwrap();
    let data: Vec<u8> = (0..2_000_000u32).map(|i| (i / 7 % 13) as u8).collect();
    let file = t.file(r"r\packed.exe", &data).unwrap();
    let done = std::process::Command::new("compact.exe")
        .args(["/c", "/exe:xpress4k"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(done.status.success());
    let takes = spacewise_scanner::ffi::size::compressed_file_size(&file).unwrap();
    assert!(takes > 0 && takes < 1_000_000, "{takes}");
    let Some(listings) = from_mft(&t.path("r")) else {
        return;
    };
    let e = &listings[0].entries[0];
    assert_eq!((e.logical_size, e.allocation_size), (2_000_000, takes));
    assert_eq!((e.is_reparse_point(), e.attributes & 0x200), (false, 0));
}

#[test]
fn the_mft_scan_stops_when_asked() {
    let drive = letter(&std::env::temp_dir());
    if VolumeHandle::open_volume(drive).is_err() {
        eprintln!("skipped, not elevated");
        return;
    }
    let cancel = CancelToken::new();
    let mut seen = 0;
    let done = mft::produce(drive, &cancel, &mut |_| {
        seen += 1;
        seen < 3
    });
    assert!(!done.unwrap());
    assert_eq!(seen, 3);
    cancel.cancel();
    assert!(!mft::produce(drive, &cancel, &mut |_| panic!("cancelled")).unwrap());
}

/// What is asked by id of the files whose record is not enough.
#[test]
fn a_file_asked_by_id_gives_its_names_and_sizes() {
    let t = fixture();
    let root = t.path("r");
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let many = t.file(r"r\many\orig.bin", &vec![9; 20_000]).unwrap();
    let mut want = vec!["orig.bin".to_owned()];
    for i in 0..200 {
        want.push(format!("{i:03}-{}ñ.bin", "a long name ".repeat(8)));
        t.hardlink(&format!(r"r\many\{}", want[i + 1]), &many)
            .unwrap();
    }
    let folder = ident(&t.path(r"r\many")).1;
    let listing = mft::list_folder(&volume, folder);
    let entry = &listing.entries[0];
    let now = volume.file_now(entry.file_id() as u64).unwrap();
    assert_eq!(now.logical, 20_000);
    assert_eq!(now.allocated, entry.allocation_size);
    assert_eq!(now.reparse_tag, 0);
    assert!(now.links.iter().all(|l| l.parent == folder));
    let mut got: Vec<_> = now
        .links
        .iter()
        .map(|l| String::from_utf16(&l.name).unwrap())
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want);

    let parent = mft::list_folder(&volume, ident(&t.path(r"r\a")).1);
    let junction = parent.entries.iter().find(|e| e.reparse_tag != 0).unwrap();
    let now = volume.file_now(junction.file_id() as u64).unwrap();
    assert_eq!(now.reparse_tag, junction.reparse_tag);
}

/// Names of a file's folders through its id: what finds the other names of a changed file.
#[test]
fn every_folder_of_a_hardlinked_file_is_found() {
    let t = fixture();
    let root = t.path("r");
    let volume = VolumeHandle::open_root(letter(&root)).unwrap();
    let b = mft::list_folder(&volume, ident(&t.path(r"r\b")).1);
    let file = u64::try_from(b.entries[0].file_id()).unwrap();
    let mut got = volume.parents_of(file).unwrap();
    got.sort_unstable();
    let mut want = vec![ident(&t.path(r"r\b")).1, ident(&t.path(r"r\c")).1];
    want.sort_unstable();
    assert_eq!(got, want);
    assert_eq!(
        volume.parents_of(ident(&t.path(r"r\b")).1).unwrap(),
        vec![ident(&root).1],
        "folders too"
    );
}
