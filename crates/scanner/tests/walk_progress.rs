//! REQ-005: progress at least once per second (injected clock) and
//! cancellation that stops the workers in under 2 s. Also REQ-006 wiring.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use common::{no_errors, parents_consistent, scan_with};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::progress::{Clock, NoProgress, Progress, SystemClock};
use spacewise_scanner::strategy::ScanStrategy;
use spacewise_scanner::walk::{ScanConfig, scan};
use spacewise_testkit::tree::SyntheticTree;

/// Fake clock: every reading advances 20 ms.
struct StepClock(AtomicU64);
impl Clock for StepClock {
    fn now(&self) -> Duration {
        Duration::from_millis(self.0.fetch_add(20, Ordering::Relaxed))
    }
}

fn wide_tree(dirs: usize, files: usize) -> SyntheticTree {
    let t = SyntheticTree::new().unwrap();
    for d in 0..dirs {
        for f in 0..files {
            t.file(&format!("scan/g{}/d{d}/f{f}.bin", d % 10), &[1u8; 100])
                .unwrap();
        }
    }
    t
}

#[test]
fn progress_arrives_at_least_once_per_second_of_fake_time() {
    let t = wide_tree(200, 3);
    let events = Mutex::new(Vec::<Progress>::new());
    let sink = |p: &Progress| events.lock().unwrap().push(p.clone());
    let clock = StepClock(AtomicU64::new(0));
    let r = scan(
        &t.path("scan"),
        &ScanConfig {
            threads: Some(2),
            ..ScanConfig::default()
        },
        &CancelToken::new(),
        &sink,
        &clock,
    )
    .unwrap();

    let mut ev = events.into_inner().unwrap();
    assert!(ev.len() >= 3, "only {} events", ev.len());
    let last = ev.last().cloned().unwrap();
    assert!(last.done && !last.cancelled);
    assert_eq!(last.entries as usize, r.entries.len() - 1);
    assert_eq!(last.logical_bytes, 200 * 3 * 100);
    // Ten top-level groups, each with 20 folders of 3 files of 100 bytes.
    assert_eq!(last.top.len(), 10);
    ev.sort_by_key(|p| p.elapsed);
    assert!(ev[0].elapsed <= Duration::from_secs(1));
    for w in ev.windows(2) {
        let gap = w[1].elapsed - w[0].elapsed;
        assert!(gap <= Duration::from_secs(1), "gap of {gap:?}");
    }
}

#[test]
fn cancellation_stops_every_worker_within_two_seconds() {
    let t = wide_tree(1500, 1);
    let cancel = CancelToken::new();
    let cancelled_at = Mutex::new(None::<Instant>);
    let sink = |_: &Progress| {
        let mut at = cancelled_at.lock().unwrap();
        if at.is_none() {
            cancel.cancel();
            *at = Some(Instant::now());
        }
    };
    let r = scan(
        &t.path("scan"),
        &ScanConfig {
            progress_interval: Duration::ZERO,
            ..ScanConfig::default()
        },
        &cancel,
        &sink,
        &SystemClock::new(),
    )
    .unwrap();
    let stopped = cancelled_at.lock().unwrap().unwrap().elapsed();

    assert!(r.cancelled);
    assert!(r.threads_stopped, "worker threads still alive");
    assert!(stopped < Duration::from_secs(2), "took {stopped:?}");
    assert!(parents_consistent(&r));
}

#[test]
fn cancelled_before_start_returns_only_the_root() {
    let t = wide_tree(5, 1);
    let cancel = CancelToken::new();
    cancel.cancel();
    let r = scan(
        &t.path("scan"),
        &ScanConfig::default(),
        &cancel,
        &NoProgress,
        &SystemClock::new(),
    )
    .unwrap();
    assert!(r.cancelled && r.threads_stopped);
    assert_eq!(r.entries.len(), 1);
}

#[test]
fn sequential_and_parallel_strategies_list_the_same_tree() {
    let t = wide_tree(60, 2);
    let names = |s: ScanStrategy| {
        let r = scan_with(
            &t.path("scan"),
            &ScanConfig {
                strategy: s,
                ..ScanConfig::default()
            },
        );
        assert!(no_errors(&r) && parents_consistent(&r));
        let mut v: Vec<_> = r.entries.iter().skip(1).map(|e| r.name_os(e)).collect();
        v.sort();
        v
    };
    let seq = names(ScanStrategy::Sequential);
    assert_eq!(seq.len(), 10 + 60 + 120);
    assert_eq!(seq, names(ScanStrategy::Parallel));
}

#[test]
fn final_event_carries_bytes_per_category_and_the_category_of_each_top_node() {
    use spacewise_scanner::categorize::Category;
    let t = SyntheticTree::new().unwrap();
    t.file("scan/steamapps/a/x.bin", &[1u8; 5000]).unwrap();
    t.file("scan/Temp/y.bin", &[1u8; 3000]).unwrap();
    t.file("scan/misc/z.bin", &[1u8; 2000]).unwrap();
    let events = Mutex::new(Vec::<Progress>::new());
    let sink = |p: &Progress| events.lock().unwrap().push(p.clone());
    scan(
        &t.path("scan"),
        &ScanConfig::default(),
        &CancelToken::new(),
        &sink,
        &SystemClock::new(),
    )
    .unwrap();
    let ev = events.into_inner().unwrap();
    let last = ev.last().unwrap();
    assert!(last.done);
    let by = |c: Category| last.categories[c.bar_index()];
    assert!(by(Category::Games) >= 5000, "games {}", by(Category::Games));
    assert!(by(Category::Cache) >= 3000, "cache {}", by(Category::Cache));
    assert!(by(Category::Other) >= 2000, "other {}", by(Category::Other));
    assert_eq!(by(Category::Dev), 0);
    let cat_of = |name: &str| last.top.iter().find(|n| n.name == name).unwrap().category;
    assert_eq!(cat_of("steamapps"), Category::Games);
    assert_eq!(cat_of("Temp"), Category::Cache);
    assert_eq!(cat_of("misc"), Category::Other);
}
