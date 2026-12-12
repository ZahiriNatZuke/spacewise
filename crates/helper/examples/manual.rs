//! Manual check of the helper on a real machine: it needs a person to accept the UAC prompt, so
//! CI only compiles it.
//!
//! The helper only answers to the app of its own folder. Put the two release binaries together,
//! this one renamed to `Spacewise.exe`, and run `Spacewise.exe <drives> [rule ids...]`,
//! for example `Spacewise.exe CD windows-temp`.
//!
//! One session, one prompt: the MFT scan against the normal one, a rescan after creating and
//! deleting files in the temporary folder, the rules given (THEY REALLY CLEAN), and
//! the exit after a minute without orders.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::time::{Duration, Instant};

use spacewise_helper::client::Session;
use spacewise_helper::launch;
use spacewise_helper::protocol::Scope;
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::mft::{self, Assembler};
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::tree::Tree;
use spacewise_scanner::usn::{self, Changes};
use spacewise_scanner::walk::{self, ScanConfig};

fn show(name: &str, t: &Tree, since: Instant) {
    println!(
        "{name}: {} entries, {} logical, {} on disk, {:.2} s",
        t.len(),
        t.logical(0),
        t.on_disk(0),
        since.elapsed().as_secs_f64()
    );
}

fn walk(root: &str) -> Tree {
    let scan = walk::scan(
        root.as_ref(),
        &ScanConfig::default(),
        &CancelToken::new(),
        &NoProgress,
        &SystemClock::new(),
    );
    Tree::from_scan(scan.unwrap())
}

fn from_mft(session: &mut Session, letter: char, serial: u64, root_id: u64) -> Tree {
    let clock = SystemClock::new();
    let start = Instant::now();
    let mut assembler = Assembler::new(
        &format!(r"{letter}:\"),
        serial,
        root_id,
        &NoProgress,
        &clock,
        Duration::from_millis(500),
    );
    session
        .scan_mft(letter, &CancelToken::new(), &mut |l| assembler.add(l))
        .expect("MFT scan");
    let tree = Tree::from_scan(assembler.finish(false));
    show("MFT", &tree, start);
    tree
}

fn scan(session: &mut Session, letter: char) {
    let root = format!(r"{letter}:\");
    let cancel = CancelToken::new();
    // A drive may have no journal: then there is nothing to rescan from.
    let before = usn::cursor(letter);
    println!("{root} journal: {before:?}");
    let (serial, id) = mft::root_identity(letter).unwrap();
    // Taking turns, so that what one leaves in the caches helps both.
    let start = Instant::now();
    show("walk", &walk(&root), start);
    drop(from_mft(session, letter, serial, id));
    let start = Instant::now();
    show("walk", &walk(&root), start);
    let base = from_mft(session, letter, serial, id);
    let Some(before) = before else { return };

    let folder = std::env::temp_dir().join(format!("spacewise-manual-{}", std::process::id()));
    if !folder.to_string_lossy().starts_with(&root) {
        println!("the temporary folder is in another drive: no rescan");
        return;
    }
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("gone.bin"), vec![1; 5_000_000]).unwrap();
    std::fs::write(folder.join("stays.bin"), vec![1; 7_000_000]).unwrap();
    std::fs::remove_file(folder.join("gone.bin")).unwrap();
    let start = Instant::now();
    let mut listings = Vec::new();
    let end = session
        .read_usn(letter, before, &cancel, &mut |l| listings.push(l))
        .expect("rescan");
    println!("rescan: {} changed folders, {end:?}", listings.len());
    if matches!(end, Changes::Done(_)) {
        match base.patched(id, listings) {
            Ok(tree) => {
                show("rescan", &tree, start);
                let name = folder.file_name().unwrap().to_string_lossy().into_owned();
                let found: Vec<_> = (0..u32::try_from(tree.len()).unwrap())
                    .filter(|&n| tree.path(n).contains(&name))
                    .map(|n| (tree.name_lossy(n), tree.logical(n)))
                    .collect();
                println!("the new folder in the tree: {found:?}");
            }
            Err(e) => println!("not applied, a full scan would follow: {e:?}"),
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
    let start = Instant::now();
    show("walk", &walk(&root), start);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let volumes: Vec<char> = args.next().expect("the drives, like CD").chars().collect();
    let rules: Vec<String> = args.collect();
    let scope = Scope {
        volumes: volumes.clone(),
        rules: rules.clone(),
    };
    let mut session = launch::start(&scope).expect("the helper");
    println!("connected");
    for &letter in &volumes {
        scan(&mut session, letter);
    }
    for rule in rules {
        let start = Instant::now();
        let report = session.run_rule(&rule);
        println!("{rule}: {report:?}, {:.1} s", start.elapsed().as_secs_f64());
    }
    println!("waiting 65 s without orders");
    std::thread::sleep(Duration::from_secs(65));
    let late = session.scan_mft(volumes[0], &CancelToken::new(), &mut |_| {});
    println!("an order after that: {:?}", late.err());
}
