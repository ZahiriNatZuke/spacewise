//! Manual check of REQ-094 on a real machine: the MFT scan against the directory walk, in time
//! and path by path. Reading the volume needs an elevated console, so CI only compiles it.
//!
//! `mft_compare CD` compares both drives; `mft_compare C mft` only runs the MFT scan (to look at
//! its memory). Read-only. It prints paths of the drive: do not publish its output.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::mft::index::Index;
use spacewise_scanner::mft::{self, Assembler};
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::tree::Tree;
use spacewise_scanner::walk::{self, ScanConfig};

/// Differences printed of each kind.
const SHOWN: usize = 25;

fn from_mft(letter: char) -> Tree {
    let root = format!(r"{letter}:\");
    let start = Instant::now();
    let (serial, id) = mft::root_identity(letter).unwrap();
    let clock = SystemClock::new();
    let pace = Duration::from_millis(500);
    let mut assembler = Assembler::new(&root, serial, id, &NoProgress, &clock, pace);
    let mut first = None;
    let index = Index::read(letter, &CancelToken::new())
        .expect("MFT scan")
        .expect("not cancelled");
    let from = index.not_from_disk().map_or_else(
        || "disk".to_owned(),
        |reason| format!("volume, because {reason}"),
    );
    index.send(&CancelToken::new(), &mut |l| {
        first.get_or_insert_with(|| start.elapsed());
        assembler.add(l);
        true
    });
    let listed = start.elapsed();
    let tree = Tree::from_scan(assembler.finish(false));
    println!(
        "{letter} MFT : {:.2} s (index {:.2}, listings {:.2}, tree {:.2}), {} entries, {} logical, {} on disk, read from the {from}",
        start.elapsed().as_secs_f64(),
        first.unwrap().as_secs_f64(),
        (listed - first.unwrap()).as_secs_f64(),
        (start.elapsed() - listed).as_secs_f64(),
        tree.len(),
        tree.logical(0),
        tree.on_disk(0),
    );
    tree
}

fn from_walk(letter: char) -> Tree {
    let start = Instant::now();
    let scan = walk::scan(
        format!(r"{letter}:\").as_ref(),
        &ScanConfig::default(),
        &CancelToken::new(),
        &NoProgress,
        &SystemClock::new(),
    )
    .unwrap();
    let listed = start.elapsed();
    let tree = Tree::from_scan(scan);
    println!(
        "{letter} walk: {:.2} s (listings {:.2}), {} entries, {} logical, {} on disk",
        start.elapsed().as_secs_f64(),
        listed.as_secs_f64(),
        tree.len(),
        tree.logical(0),
        tree.on_disk(0),
    );
    tree
}

#[derive(Default)]
struct Kind {
    count: u64,
    bytes: u64,
    shown: Vec<(u64, String)>,
}

impl Kind {
    fn add(&mut self, bytes: u64, text: impl FnOnce() -> String) {
        self.count += 1;
        self.bytes += bytes;
        if self.shown.len() < 4 * SHOWN || self.shown.iter().any(|s| s.0 < bytes) {
            self.shown.push((bytes, text()));
            if self.shown.len() > 8 * SHOWN {
                self.shown.sort_by(|a, b| b.cmp(a));
                self.shown.truncate(4 * SHOWN);
            }
        }
    }
}

/// Walks both trees side by side, matching children by name.
fn compare(mft: &Tree, walk: &Tree) {
    let mut kinds: HashMap<&str, Kind> = HashMap::new();
    let mut pairs = vec![(0u32, 0u32)];
    let mut same = 0u64;
    while let Some((m, w)) = pairs.pop() {
        let mut left: HashMap<_, u32> = walk.children(w).map(|c| (walk.name(c), c)).collect();
        for c in mft.children(m) {
            let Some(d) = left.remove(&mft.name(c)) else {
                let kind = kinds.entry("only in the MFT scan").or_default();
                kind.add(mft.on_disk(c), || mft.path(c));
                continue;
            };
            if mft.flags(c) != walk.flags(d) {
                let kind = kinds.entry("other flags").or_default();
                kind.add(mft.on_disk(c).abs_diff(walk.on_disk(d)), || {
                    format!("{} {:?} / {:?}", mft.path(c), mft.flags(c), walk.flags(d))
                });
            }
            if mft.is_dir(c) {
                pairs.push((c, d));
                continue;
            }
            for (what, a, b) in [
                ("other size on disk", mft.on_disk(c), walk.on_disk(d)),
                ("other logical size", mft.logical(c), walk.logical(d)),
            ] {
                if a != b {
                    let kind = kinds.entry(what).or_default();
                    kind.add(a.abs_diff(b), || format!("{} {a} / {b}", mft.path(c)));
                }
            }
            same += 1;
        }
        for &d in left.values() {
            let kind = kinds.entry("only in the walk").or_default();
            kind.add(walk.on_disk(d), || walk.path(d));
        }
    }
    println!("  {same} files in both");
    for (what, mut kind) in kinds {
        println!("  {what}: {} ({} bytes)", kind.count, kind.bytes);
        kind.shown.sort_by(|a, b| b.cmp(a));
        for (bytes, text) in kind.shown.iter().take(SHOWN) {
            println!("    {bytes} {text}");
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let drives = args.next().expect("the drives, like CD");
    let only_mft = args.next().is_some();
    for letter in drives.chars() {
        if only_mft {
            from_mft(letter);
            continue;
        }
        // Each one twice, taking turns: the first reads warm the caches for the other.
        drop(from_walk(letter));
        drop(from_mft(letter));
        let walk = from_walk(letter);
        let mft = from_mft(letter);
        compare(&mft, &walk);
    }
}
