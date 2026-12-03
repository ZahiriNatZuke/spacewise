//! Progress events during a scan (REQ-005) with an injectable clock.
//!
//! Workers count what they list in atomics and, after each enumeration batch,
//! emit an event when the interval has elapsed. One `compare_exchange` picks a
//! single emitter per interval, so the sink is never flooded.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::categorize::Category;

/// Monotonic clock; injectable for tests.
pub trait Clock: Send + Sync {
    /// Time since an arbitrary fixed origin.
    fn now(&self) -> Duration;
}

/// Real monotonic clock.
#[derive(Debug)]
pub struct SystemClock(Instant);

impl SystemClock {
    /// A clock whose origin is now.
    #[must_use]
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

/// A direct child of the scan root and the bytes found under it so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopNode {
    /// Name (lossy, for display).
    pub name: String,
    /// Allocated bytes found so far.
    pub allocated_bytes: u64,
    /// Category of the child by the name rules.
    pub category: Category,
}

/// Snapshot sent to the sink.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// Entries listed so far (files and folders).
    pub entries: u64,
    /// Folders listed so far.
    pub directories: u64,
    /// Sum of logical sizes of non-folder entries.
    pub logical_bytes: u64,
    /// Sum of allocated sizes of non-folder entries.
    pub allocated_bytes: u64,
    /// Folders reported «sin acceso».
    pub access_denied: u64,
    /// Allocated bytes of non-folder entries per category so far (the first
    /// eight segments of `Category::BAR_ORDER`).
    pub categories: [u64; 8],
    /// Time since the scan started, by the injected clock.
    pub elapsed: Duration,
    /// Largest direct children of the root so far (descending, at most
    /// [`TOP_NODES`]).
    pub top: Vec<TopNode>,
    /// Last event of the scan.
    pub done: bool,
    /// The scan was cancelled.
    pub cancelled: bool,
    /// Folder one worker was reading when the event was emitted («Leyendo D:\...»), without the
    /// extended-length prefix. Only the interval ticks sample it: `None` in the first and the
    /// final events.
    pub current_path: Option<String>,
}

/// Display form of an extended-length path: drops the `\\?\` prefix (and turns `\\?\UNC\` back
/// into `\\`).
#[must_use]
pub fn display_path(wide: &[u16]) -> String {
    let text = String::from_utf16_lossy(wide);
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text
    }
}

/// How many top nodes an event carries.
pub const TOP_NODES: usize = 20;

/// Receives progress events. Called from worker threads.
pub trait ProgressSink: Send + Sync {
    /// One event.
    fn on_progress(&self, progress: &Progress);
}

impl<F: Fn(&Progress) + Send + Sync> ProgressSink for F {
    fn on_progress(&self, progress: &Progress) {
        self(progress);
    }
}

/// Sink that drops every event.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoProgress;

impl ProgressSink for NoProgress {
    fn on_progress(&self, _: &Progress) {}
}

/// Counters shared by the workers of one scan.
pub(crate) struct Reporter<'a> {
    sink: &'a dyn ProgressSink,
    clock: &'a dyn Clock,
    start: Duration,
    interval_ms: u64,
    last_emit_ms: AtomicU64,
    entries: AtomicU64,
    directories: AtomicU64,
    logical: AtomicU64,
    allocated: AtomicU64,
    denied: AtomicU64,
    categories: [AtomicU64; 8],
    top: Mutex<Vec<(String, Category, std::sync::Arc<AtomicU64>)>>,
}

impl<'a> Reporter<'a> {
    pub(crate) fn new(
        sink: &'a dyn ProgressSink,
        clock: &'a dyn Clock,
        interval: Duration,
    ) -> Self {
        Self {
            sink,
            clock,
            start: clock.now(),
            interval_ms: u64::try_from(interval.as_millis()).unwrap_or(u64::MAX),
            last_emit_ms: AtomicU64::new(0),
            entries: AtomicU64::new(0),
            directories: AtomicU64::new(0),
            logical: AtomicU64::new(0),
            allocated: AtomicU64::new(0),
            denied: AtomicU64::new(0),
            categories: std::array::from_fn(|_| AtomicU64::new(0)),
            top: Mutex::new(Vec::new()),
        }
    }

    /// Adds one batch of listed entries.
    pub(crate) fn add(&self, entries: u64, dirs: u64, logical: u64, allocated: u64) {
        self.entries.fetch_add(entries, Ordering::Relaxed);
        self.directories.fetch_add(dirs, Ordering::Relaxed);
        self.logical.fetch_add(logical, Ordering::Relaxed);
        self.allocated.fetch_add(allocated, Ordering::Relaxed);
    }

    /// Adds the bytes of one batch per category.
    pub(crate) fn add_categories(&self, bytes: &[u64; 8]) {
        for (slot, &b) in self.categories.iter().zip(bytes) {
            if b != 0 {
                slot.fetch_add(b, Ordering::Relaxed);
            }
        }
    }

    pub(crate) fn add_denied(&self) {
        self.denied.fetch_add(1, Ordering::Relaxed);
    }

    /// Registers a direct child of the root and returns its counter.
    pub(crate) fn register_top(
        &self,
        name: String,
        initial: u64,
        category: Category,
    ) -> std::sync::Arc<AtomicU64> {
        let slot = std::sync::Arc::new(AtomicU64::new(initial));
        self.top
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((name, category, slot.clone()));
        slot
    }

    fn elapsed(&self) -> Duration {
        self.clock.now().saturating_sub(self.start)
    }

    /// Emits if the interval has elapsed since the last event. `current` builds the folder being
    /// read and runs only when an event is emitted, so the other calls cost nothing extra.
    pub(crate) fn tick(&self, current: impl FnOnce() -> String) {
        let now = u64::try_from(self.elapsed().as_millis()).unwrap_or(u64::MAX);
        let last = self.last_emit_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last) >= self.interval_ms
            && self
                .last_emit_ms
                .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            self.emit_with(false, false, Some(current()));
        }
    }

    /// Emits unconditionally (first event and the final one).
    pub(crate) fn emit(&self, done: bool, cancelled: bool) {
        self.emit_with(done, cancelled, None);
    }

    fn emit_with(&self, done: bool, cancelled: bool, current_path: Option<String>) {
        let elapsed = self.elapsed();
        let now = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        self.last_emit_ms.fetch_max(now, Ordering::Relaxed);
        let mut top: Vec<TopNode> = self
            .top
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|(name, category, bytes)| TopNode {
                name: name.clone(),
                allocated_bytes: bytes.load(Ordering::Relaxed),
                category: *category,
            })
            .collect();
        top.sort_by_key(|n| std::cmp::Reverse(n.allocated_bytes));
        top.truncate(TOP_NODES);
        self.sink.on_progress(&Progress {
            entries: self.entries.load(Ordering::Relaxed),
            directories: self.directories.load(Ordering::Relaxed),
            logical_bytes: self.logical.load(Ordering::Relaxed),
            allocated_bytes: self.allocated.load(Ordering::Relaxed),
            access_denied: self.denied.load(Ordering::Relaxed),
            categories: std::array::from_fn(|i| self.categories[i].load(Ordering::Relaxed)),
            elapsed,
            top,
            done,
            cancelled,
            current_path,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StepClock(AtomicU64);
    impl Clock for StepClock {
        fn now(&self) -> Duration {
            Duration::from_millis(self.0.fetch_add(100, Ordering::Relaxed))
        }
    }

    #[test]
    fn ticks_emit_once_per_interval_with_sorted_top() {
        let events = Mutex::new(Vec::new());
        let sink = |p: &Progress| events.lock().unwrap().push(p.clone());
        let clock = StepClock(AtomicU64::new(0));
        let r = Reporter::new(&sink, &clock, Duration::from_millis(500));
        r.register_top("small".into(), 1, Category::Other);
        r.register_top("big".into(), 9, Category::Games)
            .fetch_add(1, Ordering::Relaxed);
        for _ in 0..20 {
            r.add(1, 0, 10, 4096);
            r.add_categories(&[0, 0, 0, 0, 100, 0, 0, 0]);
            r.tick(|| r"\\?\D:\Juegos".to_owned());
        }
        r.emit(true, false);
        let ev = events.lock().unwrap();
        // 20 ticks of 100 ms of fake time -> one event per 500 ms, plus the final.
        assert!((4..=6).contains(&ev.len()), "{}", ev.len());
        let last = ev.last().unwrap();
        assert!(last.done);
        assert_eq!(last.entries, 20);
        assert_eq!(last.top[0].name, "big");
        assert_eq!(last.top[0].allocated_bytes, 10);
        assert_eq!(last.top[0].category, Category::Games);
        assert_eq!(last.categories[Category::Other.bar_index()], 2000);
        assert_eq!(last.categories[Category::Games.bar_index()], 0);
        // The final event carries no path; the interval ticks do.
        assert_eq!(last.current_path, None);
        assert!(ev.iter().any(|e| e.current_path.is_some()));
        for w in ev.windows(2) {
            assert!(w[1].elapsed - w[0].elapsed <= Duration::from_secs(1));
        }
    }

    #[test]
    fn display_path_drops_the_extended_prefix() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(display_path(&w(r"\\?\D:\Juegos\Steam")), r"D:\Juegos\Steam");
        assert_eq!(display_path(&w(r"\\?\UNC\srv\share\x")), r"\\srv\share\x");
        assert_eq!(display_path(&w(r"D:\plain")), r"D:\plain");
    }
}
