//! `spacewise-cli scan <unit>`: read-only scan on the real engine, JSON report on stdout (REQ-066).

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::Args;
use serde::Serialize;
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::categorize::Category;
use spacewise_scanner::entry::EntryStatus;
use spacewise_scanner::progress::{Progress, SystemClock};
use spacewise_scanner::strategy::{ScanStrategy, SystemProbe, select_strategy};
use spacewise_scanner::tree::{ROOT, Tree};
use spacewise_scanner::walk::{ScanConfig, scan};

use crate::bench::{drive_letter, normalize_target};

#[derive(Debug, Args)]
pub struct ScanArgs {
    /// Drive (`C:`, `D:\`) or folder to scan. Read-only.
    pub target: String,
    /// How many of the largest direct children of the target to list.
    #[arg(long, default_value_t = 20)]
    pub top: usize,
}

#[derive(Debug, Serialize)]
pub struct Child {
    pub name: String,
    pub is_dir: bool,
    pub logical_bytes: u64,
    pub on_disk_bytes: u64,
    /// Category of the node (a folder takes the dominant one by bytes).
    pub category: Category,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub target: String,
    pub entries: u64,
    pub directories: u64,
    pub logical_bytes: u64,
    pub on_disk_bytes: u64,
    pub access_denied: u64,
    pub cancelled: bool,
    /// Largest direct children of the target, by size on disk.
    pub top: Vec<Child>,
    /// On-disk bytes of files per bar category (the first eight segments).
    pub categories: BTreeMap<String, u64>,
}

/// Runs the scan. Errors are plain messages for stderr.
pub fn run(args: &ScanArgs) -> Result<Report, String> {
    let root: PathBuf = normalize_target(&args.target);
    if !root.is_dir() {
        return Err(format!("not a readable folder or drive: {}", args.target));
    }
    let strategy = match drive_letter(&root) {
        Some(letter) => select_strategy(&SystemProbe, letter),
        None => ScanStrategy::Parallel,
    };
    let config = ScanConfig {
        strategy,
        ..ScanConfig::default()
    };
    let result = scan(
        &root,
        &config,
        &CancelToken::new(),
        &|_: &Progress| {},
        &SystemClock::new(),
    )
    .map_err(|e| e.to_string())?;

    let cancelled = result.cancelled;
    let access_denied = result
        .entries
        .iter()
        .filter(|e| e.status == EntryStatus::AccessDenied)
        .count() as u64;
    let tree = Tree::from_scan(result);

    let mut top: Vec<Child> = tree
        .children(ROOT)
        .map(|id| Child {
            name: tree.name_lossy(id),
            is_dir: tree.is_dir(id),
            logical_bytes: tree.logical(id),
            on_disk_bytes: tree.on_disk(id),
            category: tree.category(id),
        })
        .collect();
    top.sort_by(|a, b| {
        b.on_disk_bytes
            .cmp(&a.on_disk_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    top.truncate(args.top);

    let directories = (0..tree.len())
        .filter(|&i| u32::try_from(i).is_ok_and(|id| tree.is_dir(id)))
        .count() as u64;
    Ok(Report {
        target: args.target.clone(),
        entries: tree.len() as u64,
        directories,
        logical_bytes: tree.logical(ROOT),
        on_disk_bytes: tree.on_disk(ROOT),
        access_denied,
        cancelled,
        top,
        categories: Category::BAR_ORDER
            .iter()
            .zip(tree.category_totals())
            .map(|(c, b)| (format!("{c:?}").to_lowercase(), b))
            .collect(),
    })
}
