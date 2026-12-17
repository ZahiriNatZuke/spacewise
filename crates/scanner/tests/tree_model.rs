//! REQ-011, REQ-012, REQ-013, REQ-041: pruning, volume bar, UI messages and
//! the memory of the compact tree, on synthetic trees (no disk access).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use spacewise_scanner::categorize::{Category, VolumeBreakdown};
use spacewise_scanner::prune::{PruneConfig, prune};
use spacewise_scanner::tree::{NODE_BYTES, NodeFlags, NodeInfo, Tree, TreeBuilder};
use spacewise_scanner::view;

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn dir() -> NodeInfo {
    NodeInfo {
        flags: NodeFlags::DIR,
        ..NodeInfo::default()
    }
}

fn file(bytes: u64) -> NodeInfo {
    NodeInfo {
        flags: NodeFlags::NONE,
        logical: bytes,
        on_disk: bytes,
    }
}

/// Root with `n` children of `bytes(i)` each, named `f0..`.
fn flat(n: usize, bytes: impl Fn(usize) -> u64) -> Tree {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\big"), dir()).unwrap();
    for i in 0..n {
        b.add(Some(root), &w(&format!("f{i}")), file(bytes(i)))
            .unwrap();
    }
    b.finish()
}

#[test]
fn req012_about_one_gib_with_200_small_and_3_large_gives_3_plus_others() {
    // 3 x 250 MiB + 200 x 1 MiB = 950 MiB: threshold is the 64 MiB floor.
    let t = flat(203, |i| if i < 3 { 250 * MIB } else { MIB });
    let p = prune(&t, 0, &PruneConfig::default()).unwrap();

    assert_eq!(p.children.len(), 3);
    let others = p.others.unwrap();
    assert_eq!(others.count, 200);
    assert_eq!(others.on_disk, 200 * MIB);
    assert_eq!(others.logical, 200 * MIB);
    assert!(
        p.children.iter().all(|c| t.on_disk(c.id) == 250 * MIB),
        "the three large ones are the detailed ones"
    );
}

#[test]
fn req012_fraction_wins_on_huge_parents() {
    // Parent ~1 TiB: 0.5 % is about 5 GiB, so a 1 GiB child is grouped.
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w("r"), dir()).unwrap();
    b.add(Some(root), &w("huge"), file(1000 * GIB)).unwrap();
    b.add(Some(root), &w("mid"), file(GIB)).unwrap();
    let t = b.finish();
    let p = prune(&t, root, &PruneConfig::default()).unwrap();
    assert_eq!(p.children.len(), 1);
    assert_eq!(p.others.unwrap().count, 1);
}

#[test]
fn req012_on_a_100_gib_disk_a_big_folder_groups_what_is_small_against_the_disk() {
    // Parent about 20 GiB: the disk term (1 GiB) is capped at 2 % of the parent (about
    // 405 MiB), so a 300 MiB child is grouped and a 500 MiB one is shown.
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w("r"), dir()).unwrap();
    b.add(Some(root), &w("a"), file(300 * MIB)).unwrap();
    b.add(Some(root), &w("b"), file(500 * MIB)).unwrap();
    b.add(Some(root), &w("rest"), file(19 * GIB)).unwrap();
    let t2 = b.finish();
    let p = prune(&t2, root, &PruneConfig::for_capacity(100 * GIB)).unwrap();
    assert_eq!(p.children.len(), 2, "the big one and the 500 MiB one");
    assert_eq!(p.others.unwrap().count, 1);
    // Without disk capacity (0) the 0.5 % of the parent (about 100 MiB) shows all three.
    let plain = prune(&t2, root, &PruneConfig::default()).unwrap();
    assert_eq!(plain.children.len(), 3);
}

#[test]
fn a_5_9_gib_folder_on_a_1_tb_disk_lists_its_hundreds_of_mib_children_one_by_one() {
    // The Roaming case: 1 % of a 1 TB disk is about 9.3 GiB, more than the folder itself.
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w("Roaming"), dir()).unwrap();
    for (n, mib) in [3000u64, 1500, 800, 300, 250].iter().enumerate() {
        b.add(Some(root), &w(&format!("d{n}")), file(mib * MIB))
            .unwrap();
    }
    for n in 0..58 {
        b.add(Some(root), &w(&format!("s{n}")), file(MIB)).unwrap();
    }
    let t = b.finish();
    let p = prune(&t, root, &PruneConfig::for_capacity(1000 * GIB)).unwrap();
    assert_eq!(p.children.len(), 5, "the five big ones are listed");
    assert_eq!(p.others.unwrap().count, 58);
}

#[test]
fn req012_on_a_2_gib_disk_the_64_mib_floor_rules() {
    // 1 % of 2 GiB is about 20 MiB: the 64 MiB floor decides.
    let t = flat(2, |i| if i == 0 { 100 * MIB } else { 60 * MIB });
    let p = prune(&t, 0, &PruneConfig::for_capacity(2 * GIB)).unwrap();
    assert_eq!(p.children.len(), 1);
    assert_eq!(p.others.unwrap().count, 1);
}

#[test]
fn req012_the_parent_fraction_still_applies_on_a_small_disk() {
    // 1 TiB parent on a 2 GiB disk (inconsistent but possible with sparse
    // data): 0.5 % of the parent (about 5 GiB) groups a 1 GiB child.
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w("r"), dir()).unwrap();
    b.add(Some(root), &w("huge"), file(1000 * GIB)).unwrap();
    b.add(Some(root), &w("mid"), file(GIB)).unwrap();
    let t = b.finish();
    let p = prune(&t, root, &PruneConfig::for_capacity(2 * GIB)).unwrap();
    assert_eq!(p.children.len(), 1);
    assert_eq!(p.others.unwrap().count, 1);
}

#[test]
fn req013_500_large_children_give_40_plus_others_with_exact_sum() {
    // With 500 children no one can reach 0.5 % of the parent, so the 64 MiB
    // floor alone decides here (fraction off): all 500 are "large".
    let cfg = PruneConfig {
        min_fraction_ppm: 0,
        ..PruneConfig::default()
    };
    let t = flat(500, |i| (500 + i as u64) * MIB);
    let p = prune(&t, 0, &cfg).unwrap();

    assert_eq!(p.children.len(), 40);
    let others = p.others.unwrap();
    assert_eq!(others.count, 460);
    let listed: u64 = p.children.iter().map(|c| t.on_disk(c.id)).sum();
    assert_eq!(listed + others.on_disk, t.on_disk(0), "nothing lost");
    let sizes: Vec<u64> = p.children.iter().map(|c| t.on_disk(c.id)).collect();
    assert!(sizes.windows(2).all(|x| x[0] >= x[1]));
    assert_eq!(sizes[0], 999 * MIB);
    assert_eq!(sizes[39], 960 * MIB);

    let msg = view::explorer(&t, 0, &cfg).unwrap();
    assert_eq!(msg.root.children.len(), 40);
    assert_eq!(msg.root.others.unwrap().count, 460);
}

#[test]
fn req013_cap_also_applies_with_the_default_thresholds() {
    // 100 children of 1 % each pass the 0.5 % threshold; only 40 are sent.
    let t = flat(100, |_| GIB);
    let msg = view::explorer(&t, 0, &PruneConfig::default()).unwrap();
    assert_eq!(msg.root.children.len(), 40);
    let o = msg.root.others.unwrap();
    assert_eq!((o.count, o.on_disk), (60, 60 * GIB));
}

#[test]
fn design_correction_three_levels_stay_visible_with_big_folders() {
    // root > a > b > c > file, every level 1 GiB: all levels are detailed.
    let mut b = TreeBuilder::new();
    let mut parent = b.add(None, &w("r"), dir()).unwrap();
    for name in ["a", "b", "c"] {
        parent = b.add(Some(parent), &w(name), dir()).unwrap();
    }
    b.add(Some(parent), &w("file"), file(GIB)).unwrap();
    let t = b.finish();

    let msg = view::explorer(&t, 0, &PruneConfig::default()).unwrap();
    let a = &msg.root.children[0];
    let bb = &a.children[0];
    let c = &bb.children[0];
    assert_eq!(c.children.len(), 1, "four levels below the root");
    assert!(!c.children[0].more);
}

// REQ-021: a folder says what it is full of even where the view is cut, and a trace of something
// else does not count.
#[test]
fn a_folder_says_its_categories_at_the_last_level_sent() {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), dir()).unwrap();
    let top = b.add(Some(root), &w("stuff"), dir()).unwrap();
    let win = b.add(Some(top), &w("Windows"), dir()).unwrap();
    b.add(Some(win), &w("a.dll"), file(20 * GIB)).unwrap();
    let docs = b.add(Some(top), &w("Documents"), dir()).unwrap();
    b.add(Some(docs), &w("b.bin"), file(30 * GIB)).unwrap();
    let games = b.add(Some(top), &w("SteamLibrary"), dir()).unwrap();
    let games = b.add(Some(games), &w("steamapps"), dir()).unwrap();
    b.add(Some(games), &w("c.pak"), file(GIB / 10)).unwrap();
    let t = b.finish();

    let cfg = PruneConfig {
        max_depth: 1,
        ..PruneConfig::default()
    };
    let msg = view::explorer(&t, 0, &cfg).unwrap();
    let folder = &msg.root.children[0];
    assert!(folder.more && folder.children.is_empty());
    let want = [t.category(docs), t.category(win)];
    assert_eq!(folder.inside, want);
    assert_eq!(msg.root.inside, want, "the same from above");
}

#[test]
fn req011_bar_adds_up_and_difference_is_unaccounted() {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), dir()).unwrap();
    let win = b.add(Some(root), &w("Windows"), dir()).unwrap();
    b.add(Some(win), &w("a.dll"), file(30 * GIB)).unwrap();
    let docs = b.add(Some(root), &w("Documents"), dir()).unwrap();
    b.add(Some(docs), &w("b.bin"), file(10 * GIB)).unwrap();
    let t = b.finish();

    let totals = t.category_totals();
    assert_eq!(totals[Category::System.bar_index()], 30 * GIB);
    assert_eq!(totals[Category::Personal.bar_index()], 10 * GIB);

    let bar = VolumeBreakdown::compute(&totals, 100 * GIB, 60 * GIB);
    assert_eq!(bar.get(Category::Unaccounted), 20 * GIB);
    assert_eq!(bar.get(Category::Free), 40 * GIB);
    assert_eq!(bar.total(), 100 * GIB);
}

// The bar of the Summary counts each file in its own category: a top folder that mixes
// documents, app data and caches is not painted in one colour (`Users` as «Otros»).
#[test]
fn root_view_carries_the_bytes_per_category_of_the_whole_scan() {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), dir()).unwrap();
    let users = b.add(Some(root), &w("Users"), dir()).unwrap();
    let me = b.add(Some(users), &w("me"), dir()).unwrap();
    let docs = b.add(Some(me), &w("Documents"), dir()).unwrap();
    b.add(Some(docs), &w("a.bin"), file(10 * GIB)).unwrap();
    let appdata = b.add(Some(me), &w("AppData"), dir()).unwrap();
    let local = b.add(Some(appdata), &w("Local"), dir()).unwrap();
    let app = b.add(Some(local), &w("SomeApp"), dir()).unwrap();
    b.add(Some(app), &w("data.db"), file(20 * GIB)).unwrap();
    let temp = b.add(Some(local), &w("Temp"), dir()).unwrap();
    b.add(Some(temp), &w("x.bin"), file(5 * GIB)).unwrap();
    let other = b.add(Some(me), &w("stuff"), dir()).unwrap();
    b.add(Some(other), &w("y.bin"), file(GIB)).unwrap();
    let t = b.finish();

    let msg = view::explorer(&t, 0, &PruneConfig::default()).unwrap();
    let bytes = msg
        .category_bytes
        .expect("the root view carries the totals");
    assert_eq!(bytes.on_disk[Category::Personal.bar_index()], 10 * GIB);
    assert_eq!(bytes.on_disk[Category::Apps.bar_index()], 20 * GIB);
    assert_eq!(bytes.on_disk[Category::Cache.bar_index()], 5 * GIB);
    assert_eq!(bytes.on_disk[Category::Other.bar_index()], GIB);
    assert_eq!(bytes.logical, bytes.on_disk);
    assert_eq!(
        bytes.on_disk.iter().sum::<u64>(),
        t.on_disk(0),
        "every byte once"
    );

    // Any other node: no totals.
    let sub = view::explorer(&t, users, &PruneConfig::default()).unwrap();
    assert!(sub.category_bytes.is_none());
}

#[test]
fn volume_message_always_has_ten_segments_in_bar_order() {
    let bar = VolumeBreakdown::compute(&[0; 8], 10 * GIB, 0);
    let v = view::volume(&bar);
    assert_eq!(v.segments.len(), 10);
    assert_eq!(v.segments[8].id, Category::Unaccounted);
    assert_eq!(v.segments[9].bytes, 10 * GIB);
}

#[test]
fn json_snapshot_of_the_explorer_and_volume_messages() {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w(r"C:\"), dir()).unwrap();
    let games = b.add(Some(root), &w("steamapps"), dir()).unwrap();
    b.add(Some(games), &w("g.pak"), file(200 * MIB)).unwrap();
    for i in 0..3 {
        b.add(Some(root), &w(&format!("s{i}.txt")), file(MIB))
            .unwrap();
    }
    let t = b.finish();

    let msg = view::explorer(&t, 0, &PruneConfig::default()).unwrap();
    let json = serde_json::to_string(&msg).unwrap();
    let expected = r#"{"version":1,"root":{"id":0,"name":"C:\\","kind":"dir","category":"other","logical":212860928,"on_disk":212860928,"children":[{"id":1,"name":"steamapps","kind":"dir","category":"games","logical":209715200,"on_disk":209715200,"children":[{"id":2,"name":"g.pak","kind":"file","category":"games","logical":209715200,"on_disk":209715200,"protected":false}],"protected":false}],"others":{"count":3,"logical":3145728,"on_disk":3145728},"protected":false,"inside":["games","personal"]},"category_bytes":{"logical":[209715200,0,0,0,0,0,3145728,0],"on_disk":[209715200,0,0,0,0,0,3145728,0]}}"#;
    assert_eq!(json, expected);

    let bar = VolumeBreakdown::compute(&t.category_totals(), 1000 * MIB, 500 * MIB);
    let vjson = serde_json::to_string(&view::volume(&bar)).unwrap();
    let vexpected = r#"{"version":1,"capacity":1048576000,"segments":[{"id":"games","bytes":209715200},{"id":"apps","bytes":0},{"id":"system","bytes":0},{"id":"dev","bytes":0},{"id":"other","bytes":0},{"id":"cache","bytes":0},{"id":"personal","bytes":3145728},{"id":"cloud","bytes":0},{"id":"unaccounted","bytes":311427072},{"id":"free","bytes":524288000}]}"#;
    assert_eq!(vjson, vexpected);
}

#[test]
fn flags_travel_to_the_ui() {
    let mut b = TreeBuilder::new();
    let root = b.add(None, &w("r"), dir()).unwrap();
    b.add(
        Some(root),
        &w("locked"),
        NodeInfo {
            flags: NodeFlags::DIR.with(NodeFlags::UNREADABLE),
            ..NodeInfo::default()
        },
    )
    .unwrap();
    b.add(Some(root), &w("big"), file(GIB)).unwrap();
    let t = b.finish();
    // Keep every child so the empty unreadable folder is listed.
    let cfg = PruneConfig {
        min_bytes: 0,
        min_fraction_ppm: 0,
        ..PruneConfig::default()
    };
    let msg = view::explorer(&t, root, &cfg).unwrap();
    let locked = msg
        .root
        .children
        .iter()
        .find(|c| c.name == "locked")
        .unwrap();
    assert_eq!(locked.flags, vec!["unreadable"]);
}

#[test]
fn one_million_synthetic_nodes_fit_in_under_200_mb() {
    const N: usize = 1_000_000;
    let mut b = TreeBuilder::with_capacity(N + 1, N * 14);
    let root = b.add(None, &w(r"C:\"), dir()).unwrap();
    let mut parent = root;
    for i in 0..N {
        // A directory every 50 entries, so the tree has breadth and depth.
        let name = w(&format!("entry_{i:07}"));
        if i % 50 == 0 {
            parent = b.add(Some(root), &name, dir()).unwrap();
        } else {
            b.add(Some(parent), &name, file(1000 + (i as u64 % 977)))
                .unwrap();
        }
    }
    let t = b.finish();

    assert_eq!(t.len(), N + 1);
    let bytes = t.memory_bytes();
    assert!(bytes < 200 * 1000 * 1000, "{bytes} bytes");
    assert_eq!(NODE_BYTES, 40);
    let per_node = bytes / t.len();
    // Names are 13 UTF-16 units; the chunked arena adds under 1 B/node.
    assert!(per_node <= 40 + 2 * 13 + 1, "{per_node} B/node");
}

#[test]
fn req018_explorer_with_marks_the_protected_nodes_and_explorer_marks_none() {
    let t = flat(3, |_| 100 * MIB);
    let cfg = PruneConfig::default();
    let plain = view::explorer(&t, 0, &cfg).unwrap();
    assert!(!plain.root.protected && plain.root.children.iter().all(|c| !c.protected));
    let marked = view::explorer_with(&t, 0, &cfg, &|id| t.name_lossy(id) == "f1").unwrap();
    assert!(!marked.root.protected);
    let flags: Vec<(String, bool)> = marked
        .root
        .children
        .iter()
        .map(|c| (c.name.clone(), c.protected))
        .collect();
    assert_eq!(flags.len(), 3);
    assert!(flags.iter().all(|(n, p)| *p == (n == "f1")), "{flags:?}");
}

#[test]
fn req097_explorer_marked_flags_the_excluded_nodes_only() {
    let t = flat(3, |_| 100 * MIB);
    let cfg = PruneConfig::default();
    let plain = view::explorer_with(&t, 0, &cfg, &|_| false).unwrap();
    assert!(!plain.root.excluded && plain.root.children.iter().all(|c| !c.excluded));
    let marked = view::explorer_marked(&t, 0, &cfg, &|id| view::NodeMark {
        excluded: t.name_lossy(id) == "f2",
        ..view::NodeMark::default()
    })
    .unwrap();
    let marks: Vec<(String, bool, bool)> = marked
        .root
        .children
        .iter()
        .map(|c| (c.name.clone(), c.excluded, c.protected))
        .collect();
    assert_eq!(marks.len(), 3);
    assert!(
        marks.iter().all(|(n, e, p)| *e == (n == "f2") && !*p),
        "{marks:?}"
    );
}
