//! `spacewise-cli bench <unit>`: T9 performance gate (REQ-040 to REQ-043).
//!
//! Strictly read-only: one full scan, the compact tree and the first explorer
//! view. Phase times, entry counts and the process peak working set are
//! printed as JSON on stdout.
//!
//! Plan B knobs (`--threads`, `--buffer-kb`, `--strategy`) only override the
//! scanner configuration when given; the defaults are the scanner defaults.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use clap::{Args, ValueEnum};
use serde::Serialize;
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::entry::EntryStatus;
use spacewise_scanner::progress::{Progress, SystemClock};
use spacewise_scanner::prune::PruneConfig;
use spacewise_scanner::strategy::{ScanStrategy, SystemProbe, select_strategy};
use spacewise_scanner::tree::{ROOT, Tree};
use spacewise_scanner::view;
use spacewise_scanner::walk::{ScanConfig, scan};

use crate::ffi;

/// Sentinel of "no progress event yet" in the shared atomic.
const NO_EVENT: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StrategyArg {
    /// Chosen from the disk type (seek penalty probe).
    Auto,
    /// Per-directory parallelism (SSD).
    Parallel,
    /// Few threads (rotating disk).
    Sequential,
}

#[derive(Debug, Args)]
pub struct BenchArgs {
    /// Drive (`C:`, `D:\`) or folder to scan. Read-only.
    pub target: String,
    /// Thread count; overrides the strategy default (plan B).
    #[arg(long)]
    pub threads: Option<usize>,
    /// Enumeration buffer in KiB per call; overrides the default of 64 (plan B, use 256 or more).
    #[arg(long = "buffer-kb")]
    pub buffer_kb: Option<usize>,
    /// Scan strategy.
    #[arg(long, value_enum, default_value_t = StrategyArg::Auto)]
    pub strategy: StrategyArg,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub target: String,
    pub strategy: &'static str,
    /// `null` means the strategy default.
    pub threads: Option<usize>,
    pub buffer_kb: usize,
    pub entries: u64,
    pub directories: u64,
    pub logical_bytes: u64,
    pub on_disk_bytes: u64,
    /// `allocated_bytes` of the last progress event: must not exceed `on_disk_bytes` by more
    /// than the hash-slot undercount (hardlinks are not counted twice).
    pub live_allocated_bytes: u64,
    pub access_denied: u64,
    pub cancelled: bool,
    pub used_fallback_layout: bool,
    pub scan_ms: f64,
    pub tree_ms: f64,
    pub view_ms: f64,
    pub total_ms: f64,
    /// Time from scan start to the first progress event; `null` if none was emitted.
    pub first_progress_ms: Option<f64>,
    pub tree_memory_bytes: u64,
    /// `PeakWorkingSetSize` of this process; `null` if the query failed.
    pub peak_working_set_bytes: Option<u64>,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// `C:` alone means "current dir of C:" for Win32; make it the drive root.
pub(crate) fn normalize_target(raw: &str) -> PathBuf {
    let b = raw.as_bytes();
    if b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        PathBuf::from(format!("{raw}\\"))
    } else {
        PathBuf::from(raw)
    }
}

pub(crate) fn drive_letter(path: &Path) -> Option<char> {
    let abs = std::path::absolute(path).ok()?;
    let s = abs.to_string_lossy().into_owned();
    let mut chars = s.chars();
    let letter = chars.next()?;
    (letter.is_ascii_alphabetic() && chars.next() == Some(':')).then_some(letter)
}

/// Runs the benchmark. Errors are plain messages for stderr.
pub fn run(args: &BenchArgs) -> Result<Report, String> {
    let root = normalize_target(&args.target);
    if !root.is_dir() {
        return Err(format!("not a readable folder or drive: {}", args.target));
    }
    if args.threads == Some(0) || args.buffer_kb == Some(0) {
        return Err("--threads and --buffer-kb must be greater than 0".to_owned());
    }

    let strategy = match args.strategy {
        StrategyArg::Parallel => ScanStrategy::Parallel,
        StrategyArg::Sequential => ScanStrategy::Sequential,
        StrategyArg::Auto => match drive_letter(&root) {
            Some(letter) => select_strategy(&SystemProbe, letter),
            None => ScanStrategy::Parallel,
        },
    };
    let mut config = ScanConfig {
        strategy,
        threads: args.threads,
        ..ScanConfig::default()
    };
    if let Some(kb) = args.buffer_kb {
        config.buffer_bytes = kb.saturating_mul(1024);
    }

    let started = Instant::now();
    let first_event = AtomicU64::new(NO_EVENT);
    let live_allocated = AtomicU64::new(0);
    let sink = |p: &Progress| {
        live_allocated.store(p.allocated_bytes, Ordering::Release);
        let micros = u64::try_from(started.elapsed().as_micros()).unwrap_or(NO_EVENT - 1);
        // Keep only the earliest event.
        let _ = first_event.compare_exchange(NO_EVENT, micros, Ordering::AcqRel, Ordering::Acquire);
    };

    let result = scan(
        &root,
        &config,
        &CancelToken::new(),
        &sink,
        &SystemClock::new(),
    )
    .map_err(|e| e.to_string())?;
    let scan_time = started.elapsed();

    let cancelled = result.cancelled;
    let used_fallback_layout = result.used_fallback_layout;
    let access_denied = result
        .entries
        .iter()
        .filter(|e| e.status == EntryStatus::AccessDenied)
        .count() as u64;

    let tree_start = Instant::now();
    let tree = Tree::from_scan(result);
    let tree_time = tree_start.elapsed();

    let view_start = Instant::now();
    let _view = view::explorer(&tree, ROOT, &PruneConfig::default());
    let view_time = view_start.elapsed();

    let entries = tree.len() as u64;
    let directories = (0..tree.len())
        .filter(|&i| u32::try_from(i).is_ok_and(|id| tree.is_dir(id)))
        .count() as u64;
    let first = first_event.load(Ordering::Acquire);

    Ok(Report {
        target: args.target.clone(),
        strategy: match strategy {
            ScanStrategy::Parallel => "parallel",
            ScanStrategy::Sequential => "sequential",
        },
        threads: config.threads,
        buffer_kb: config.buffer_bytes / 1024,
        entries,
        directories,
        logical_bytes: tree.logical(ROOT),
        on_disk_bytes: tree.on_disk(ROOT),
        live_allocated_bytes: live_allocated.load(Ordering::Acquire),
        access_denied,
        cancelled,
        used_fallback_layout,
        scan_ms: ms(scan_time),
        tree_ms: ms(tree_time),
        view_ms: ms(view_time),
        total_ms: ms(started.elapsed()),
        first_progress_ms: (first != NO_EVENT).then(|| first as f64 / 1000.0),
        tree_memory_bytes: tree.memory_bytes() as u64,
        peak_working_set_bytes: ffi::peak_working_set_bytes(),
    })
}
