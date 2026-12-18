//! Parallel walk of a directory tree (T6): REQ-002, REQ-003, REQ-004, REQ-005
//! and the limits of REQ-061.
//!
//! - Metadata comes only from the directory enumeration
//!   (`FileIdExtdDirectoryInfo`, falling back to `FileIdBothDirectoryInfo` on
//!   FAT/exFAT): no file is ever opened.
//! - Each directory is one task on a `rayon` pool sized by [`ScanStrategy`];
//!   tasks are queued, not nested, so depth never grows the stack.
//! - Reparse points are decided by tag ([`crate::reparse::decide`]) and never
//!   followed; directories are opened with `FILE_OPEN_REPARSE_POINT` too.
//! - Depth, path length and entry count are bounded; cut subtrees are marked
//!   [`EntryStatus::Truncated`].
//! - Cancellation is checked before every directory and every batch.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fmt;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::cancel::CancelToken;
use crate::categorize::{self, Category};
use crate::chunked::Entries;
use crate::entry::{
    EntryId, EntryStatus, Layout, NO_PARENT, RawEntry, TruncateReason, parse_records,
};
use crate::ffi::dir::{self, DirHandle, InfoClass};
use crate::names::NameArena;
use crate::progress::{Clock, ProgressSink, Reporter};
use crate::reparse::{self, ATTR_DIRECTORY, ATTR_REPARSE_POINT, Decision, SkipReason};
use crate::strategy::ScanStrategy;

/// Win32 limit for an extended path, in UTF-16 units including the NUL.
pub const MAX_PATH_CHARS: usize = 32_767;
/// Default maximum folder depth below the root.
pub const DEFAULT_MAX_DEPTH: u32 = 512;
/// Default size of the enumeration buffer per call.
pub const DEFAULT_BUFFER_BYTES: usize = 64 * 1024;
/// Threads of the sequential strategy (seek-bound disks).
pub const SEQUENTIAL_THREADS: usize = 2;

/// Limits and tuning of one scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanConfig {
    /// Thread budget by disk type (REQ-006).
    pub strategy: ScanStrategy,
    /// Explicit thread count; `None` uses the strategy default.
    pub threads: Option<usize>,
    /// Folders deeper than this are listed but not entered.
    pub max_depth: u32,
    /// Folders whose path (with the NUL) would exceed this are not entered.
    pub max_path_chars: usize,
    /// Entry budget; the result never holds more (ids are `u32`).
    pub max_entries: u32,
    /// Minimum time between progress events (REQ-005 needs <= 1 s).
    pub progress_interval: Duration,
    /// Bytes per enumeration call.
    pub buffer_bytes: usize,
    /// Read the target of junctions and symlinks for display (REQ-003).
    pub resolve_reparse_targets: bool,
    /// Absolute folders that are listed but never opened ([`container_layers`]).
    pub never_enter: Vec<PathBuf>,
}

/// Folders where Windows keeps the layers of Windows Sandbox and of its containers.
///
/// Listing them, from any program, makes the Windows filter `wcifs.sys` keep one open file per
/// folder in the `System` process until the PC restarts: about 92 000 and 250 MB of kernel memory
/// for each pass over one layer (measured on Windows 11, 2026-12-18). There is no way of opening
/// them that avoids it, so the walk leaves them out. The MFT scan measures them: it opens no folder.
#[must_use]
pub fn container_layers() -> Vec<PathBuf> {
    let Some(data) = std::env::var_os("ProgramData") else {
        return Vec::new();
    };
    let containers = Path::new(&data).join(r"Microsoft\Windows\Containers");
    vec![containers.join("Layers"), containers.join("BaseImages")]
}

/// `path` (extended) is one of `folders` (extended) or is inside one; ASCII case is ignored.
fn is_within_any(path: &[u16], folders: &[Vec<u16>]) -> bool {
    let lower = |c: &u16| match u8::try_from(*c) {
        Ok(b) => u16::from(b.to_ascii_lowercase()),
        Err(_) => *c,
    };
    folders.iter().any(|folder| {
        path.get(..folder.len())
            .is_some_and(|head| head.iter().map(lower).eq(folder.iter().map(lower)))
            && matches!(path.get(folder.len()), None | Some(&0x5C))
    })
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            strategy: ScanStrategy::Parallel,
            threads: None,
            max_depth: DEFAULT_MAX_DEPTH,
            max_path_chars: MAX_PATH_CHARS,
            max_entries: NO_PARENT - 1,
            progress_interval: Duration::from_millis(500),
            buffer_bytes: DEFAULT_BUFFER_BYTES,
            resolve_reparse_targets: true,
            never_enter: container_layers(),
        }
    }
}

/// Output of [`scan`]. `entries[0]` is the root; every other entry points at
/// its parent by index.
#[derive(Debug, Default)]
pub struct ScanResult {
    /// All listed entries.
    pub entries: Entries,
    /// Names of the entries (each entry holds its offset and length).
    pub names: NameArena,
    /// Target of each name-surrogate reparse point that could be read.
    pub reparse_targets: Vec<(EntryId, PathBuf)>,
    /// Serial of the scanned volume (for `(VolumeSerial, FileId)` keys).
    pub volume_serial: Option<u64>,
    /// The scan stopped because of the [`CancelToken`].
    pub cancelled: bool,
    /// The volume lacked `FileIdExtdDirectoryInfo` (64-bit ids only).
    pub used_fallback_layout: bool,
    /// Every worker thread had exited when `scan` returned.
    pub threads_stopped: bool,
}

impl ScanResult {
    /// Name of `e` (UTF-16, may be unpaired; the root holds its full path).
    #[must_use]
    pub fn name(&self, e: &RawEntry) -> &[u16] {
        self.names.get(e.name_off, e.name_len)
    }

    /// Name of `e` as an `OsString` (lossless).
    #[must_use]
    pub fn name_os(&self, e: &RawEntry) -> OsString {
        self.names.os(e.name_off, e.name_len)
    }
}

/// Errors that prevent a scan from starting.
#[derive(Debug)]
pub enum ScanError {
    /// The root cannot be made absolute.
    InvalidRoot(std::io::Error),
    /// The thread pool could not be built.
    ThreadPool(String),
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoot(e) => write!(f, "invalid scan root: {e}"),
            Self::ThreadPool(e) => write!(f, "cannot start scan threads: {e}"),
        }
    }
}

impl std::error::Error for ScanError {}

struct Shared<'a> {
    cfg: &'a ScanConfig,
    /// [`ScanConfig::never_enter`] as extended paths.
    never_enter: Vec<Vec<u16>>,
    cancel: &'a CancelToken,
    reporter: Reporter<'a>,
    store: Mutex<Store>,
    targets: Mutex<Vec<(EntryId, PathBuf)>>,
    fallback: AtomicBool,
    volume_serial: OnceLock<u64>,
}

/// Everything the walk has found so far.
struct Store {
    entries: Entries,
    names: NameArena,
}

struct DirTask {
    id: EntryId,
    path: Vec<u16>,
    depth: u32,
    slot: Option<Arc<crate::progress::TopSlot>>,
    /// Category inherited down the tree, for the live bar of the progress events.
    category: Category,
}

thread_local! {
    static BUFFER: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Scans the tree under `root`. Never follows reparse points, never opens a
/// file, and returns partial results when cancelled.
///
/// # Errors
/// Only when the scan cannot start ([`ScanError`]); problems inside the tree
/// become entry statuses.
pub fn scan(
    root: &Path,
    config: &ScanConfig,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
    clock: &dyn Clock,
) -> Result<ScanResult, ScanError> {
    let absolute = std::path::absolute(root).map_err(ScanError::InvalidRoot)?;
    let path = to_extended(&absolute);
    let mut names = NameArena::new();
    let root_name: Vec<u16> = absolute.as_os_str().encode_wide().collect();
    let (name_off, name_len) = names.push(&root_name).unwrap_or((0, 0));
    let mut root_entry = RawEntry {
        parent: NO_PARENT,
        name_off,
        name_len,
        attributes: ATTR_DIRECTORY,
        reparse_tag: 0,
        logical_size: 0,
        allocation_size: 0,
        file_id_lo: 0,
        file_id_hi: 0,
        last_write: 0,
        status: EntryStatus::Ok,
    };
    let mut targets = Vec::new();
    if let Ok(meta) = std::fs::symlink_metadata(&absolute) {
        root_entry.attributes = meta.file_attributes();
        root_entry.last_write = i64::try_from(meta.last_write_time()).unwrap_or(0);
        if root_entry.attributes & ATTR_REPARSE_POINT != 0 {
            match std::fs::read_link(&absolute) {
                Ok(t) => {
                    root_entry.status = EntryStatus::Skipped(SkipReason::NameSurrogate);
                    targets.push((0, t));
                }
                Err(_) => {
                    if let Decision::Skip(r) = reparse::decide(root_entry.attributes, 0) {
                        root_entry.status = EntryStatus::Skipped(r);
                    }
                }
            }
        } else if let Decision::Skip(r) = reparse::decide(root_entry.attributes, 0) {
            root_entry.status = EntryStatus::Skipped(r);
        }
    }
    let never_enter: Vec<Vec<u16>> = config.never_enter.iter().map(|p| to_extended(p)).collect();
    if root_entry.status == EntryStatus::Ok && is_within_any(&path, &never_enter) {
        root_entry.status = EntryStatus::Skipped(SkipReason::ContainerLayers);
    }
    let enter_root = root_entry.status == EntryStatus::Ok;

    let threads = config.threads.unwrap_or(match config.strategy {
        ScanStrategy::Sequential => SEQUENTIAL_THREADS,
        ScanStrategy::Parallel => std::thread::available_parallelism().map_or(4, |n| n.get()),
    });
    let live = Arc::new(AtomicUsize::new(0));
    let (on_start, on_exit) = (live.clone(), live.clone());
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .thread_name(|i| format!("spacewise-scan-{i}"))
        .start_handler(move |_| {
            on_start.fetch_add(1, Ordering::SeqCst);
        })
        .exit_handler(move |_| {
            on_exit.fetch_sub(1, Ordering::SeqCst);
        })
        .build()
        .map_err(|e| ScanError::ThreadPool(e.to_string()))?;

    let shared = Shared {
        cfg: config,
        never_enter,
        cancel,
        reporter: Reporter::new(progress, clock, config.progress_interval),
        store: Mutex::new(Store {
            entries: std::iter::once(root_entry).collect(),
            names,
        }),
        targets: Mutex::new(targets),
        fallback: AtomicBool::new(false),
        volume_serial: OnceLock::new(),
    };
    if enter_root {
        let task = DirTask {
            id: 0,
            path,
            depth: 0,
            slot: None,
            category: categorize::classify_root(&root_name),
        };
        let sh = &shared;
        pool.scope(move |s| process(s, sh, task));
    }
    drop(pool);
    let threads_stopped = wait_for_exit(&live, Duration::from_millis(1500));

    let cancelled = cancel.is_cancelled();
    shared.reporter.emit(true, cancelled);
    let Store {
        mut entries,
        mut names,
    } = shared
        .store
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    names.shrink_to_fit();
    entries.shrink_to_fit();
    Ok(ScanResult {
        entries,
        names,
        reparse_targets: shared
            .targets
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
        volume_serial: shared.volume_serial.get().copied(),
        cancelled,
        used_fallback_layout: shared.fallback.load(Ordering::Relaxed),
        threads_stopped,
    })
}

/// Waits (bounded) until every pool thread has run its exit handler.
fn wait_for_exit(live: &AtomicUsize, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if live.load(Ordering::SeqCst) == 0 {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// `C:\x` -> `\\?\C:\x`, `\\srv\share` -> `\\?\UNC\srv\share`; extended
/// paths are kept as they are.
#[must_use]
pub fn to_extended(absolute: &Path) -> Vec<u16> {
    let w: Vec<u16> = absolute.as_os_str().encode_wide().collect();
    let bs = u16::from(b'\\');
    let q = u16::from(b'?');
    let dot = u16::from(b'.');
    match w.as_slice() {
        [a, b, c, d, ..] if *a == bs && *b == bs && (*c == q || *c == dot) && *d == bs => w,
        [a, b, rest @ ..] if *a == bs && *b == bs => {
            let mut out: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
            out.extend_from_slice(rest);
            out
        }
        _ => {
            let mut out: Vec<u16> = r"\\?\".encode_utf16().collect();
            out.extend_from_slice(&w);
            out
        }
    }
}

/// `parent\name`, or `None` when the result (with its NUL) would exceed `max`.
#[must_use]
pub fn join_within(parent: &[u16], name: &[u16], max: usize) -> Option<Vec<u16>> {
    let sep = usize::from(parent.last() != Some(&u16::from(b'\\')));
    let len = parent.len() + sep + name.len();
    if len + 1 > max {
        return None;
    }
    let mut p = Vec::with_capacity(len + 1);
    p.extend_from_slice(parent);
    if sep == 1 {
        p.push(u16::from(b'\\'));
    }
    p.extend_from_slice(name);
    Some(p)
}

fn wide_path(w: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(w))
}

const FALLBACK_ERRORS: [u32; 4] = [1, 50, dir::ERROR_INVALID_PARAMETER, 124];

fn process<'s>(scope: &rayon::Scope<'s>, sh: &'s Shared<'s>, task: DirTask) {
    if sh.cancel.is_cancelled() {
        return;
    }
    let handle = match dir::open_dir(&task.path) {
        Ok(h) => h,
        Err(code) => {
            let status = if code == dir::ERROR_ACCESS_DENIED {
                sh.reporter.add_denied();
                EntryStatus::AccessDenied
            } else if code == dir::ERROR_FILENAME_EXCED_RANGE {
                EntryStatus::Truncated(TruncateReason::PathTooLong)
            } else {
                EntryStatus::Error(code)
            };
            set_status(sh, task.id, status);
            return;
        }
    };
    if task.id == 0
        && let Some(serial) = handle.volume_serial()
    {
        let _ = sh.volume_serial.set(serial);
    }
    let mut local = Batch::default();
    let listed = BUFFER.with(|cell| match cell.try_borrow_mut() {
        Ok(mut buf) => enumerate(sh, &handle, &task, &mut buf, &mut local),
        Err(_) => enumerate(sh, &handle, &task, &mut Vec::new(), &mut local),
    });
    drop(handle);
    if let Err(code) = listed {
        set_status(sh, task.id, EntryStatus::Error(code));
    }
    publish(scope, sh, &task, local);
}

/// The children of one directory with their names, before they join the
/// shared result.
#[derive(Default)]
struct Batch {
    entries: Vec<RawEntry>,
    names: Vec<u16>,
}

fn enumerate(
    sh: &Shared<'_>,
    handle: &DirHandle,
    task: &DirTask,
    buf: &mut Vec<u64>,
    local: &mut Batch,
) -> Result<(), u32> {
    let words = sh.cfg.buffer_bytes.max(4096) / 8;
    if buf.len() != words {
        buf.resize(words, 0);
    }
    let mut layout = if sh.fallback.load(Ordering::Relaxed) {
        Layout::Both
    } else {
        Layout::Extd
    };
    let mut first = true;
    loop {
        if sh.cancel.is_cancelled() {
            return Ok(());
        }
        let class = match (layout, first) {
            (Layout::Extd, _) => InfoClass::IdExtdDirectory,
            (Layout::Both, true) => InfoClass::IdBothDirectoryRestart,
            (Layout::Both, false) => InfoClass::IdBothDirectory,
        };
        match handle.read_batch(class, buf) {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(code) if first && layout == Layout::Extd && FALLBACK_ERRORS.contains(&code) => {
                sh.fallback.store(true, Ordering::Relaxed);
                layout = Layout::Both;
                continue;
            }
            Err(code) => return Err(code),
        }
        first = false;
        let before = local.entries.len();
        let Batch { entries, names } = local;
        parse_records(dir::as_bytes(buf), layout, names, |mut e| {
            e.parent = task.id;
            entries.push(e);
        });
        let (mut dirs, mut logical, mut allocated) = (0u64, 0u64, 0u64);
        let mut by_category = [0u64; 8];
        for e in entries.get(before..).unwrap_or_default() {
            if e.is_dir() {
                dirs += 1;
            } else if sh.reporter.first_sight(e.file_id()) {
                // A repeated FileId is a hardlink: its bytes were already counted live.
                logical = logical.saturating_add(e.logical_size);
                allocated = allocated.saturating_add(e.allocation_size);
                let start = e.name_off as usize;
                let name = names
                    .get(start..start + usize::from(e.name_len))
                    .unwrap_or(&[]);
                let cat = categorize::classify_file(task.category, name);
                if let Some(slot) = by_category.get_mut(cat.bar_index()) {
                    *slot = slot.saturating_add(e.allocation_size);
                }
            }
        }
        let count = (entries.len() - before) as u64;
        sh.reporter.add(count, dirs, logical, allocated);
        sh.reporter.add_categories(&by_category);
        if let Some(slot) = &task.slot {
            slot.add(allocated, &by_category);
        }
        sh.reporter
            .tick(|| crate::progress::display_path(&task.path));
    }
}

/// Decides each child, appends the batch to the result and queues the
/// folders to enter.
fn publish<'s>(scope: &rayon::Scope<'s>, sh: &'s Shared<'s>, task: &DirTask, batch: Batch) {
    let cfg = sh.cfg;
    let child_depth = task.depth.saturating_add(1);
    let mut children: Vec<(usize, Vec<u16>, Category)> = Vec::new();
    let mut targets: Vec<(usize, PathBuf)> = Vec::new();
    let Batch {
        entries: mut local,
        names: local_names,
    } = batch;
    let name_in = |e: &RawEntry| {
        let s = e.name_off as usize;
        local_names
            .get(s..s + usize::from(e.name_len))
            .unwrap_or(&[])
    };
    for (i, e) in local.iter_mut().enumerate() {
        let surrogate = e.is_reparse_point() && reparse::is_name_surrogate(e.reparse_tag);
        if surrogate
            && cfg.resolve_reparse_targets
            && let Some(p) = join_within(&task.path, name_in(e), usize::MAX)
            && let Ok(t) = std::fs::read_link(wide_path(&p))
        {
            targets.push((i, t));
        }
        if !e.is_dir() {
            continue;
        }
        match reparse::decide(e.attributes, e.reparse_tag) {
            Decision::Skip(r) => e.status = EntryStatus::Skipped(r),
            Decision::Enter if child_depth > cfg.max_depth => {
                e.status = EntryStatus::Truncated(TruncateReason::MaxDepth);
            }
            Decision::Enter => match join_within(&task.path, name_in(e), cfg.max_path_chars) {
                Some(p) if is_within_any(&p, &sh.never_enter) => {
                    e.status = EntryStatus::Skipped(SkipReason::ContainerLayers);
                }
                Some(p) => {
                    let cat = categorize::classify_dir(task.category, name_in(e));
                    children.push((i, p, cat));
                }
                None => e.status = EntryStatus::Truncated(TruncateReason::PathTooLong),
            },
        }
    }
    let slots: Vec<Arc<crate::progress::TopSlot>> = if task.depth == 0 {
        local
            .iter()
            .map(|e| {
                let (initial, cat, fixed) = if e.is_dir() {
                    match categorize::top_level_dir_label(name_in(e)) {
                        Some(label) => (0, label, true),
                        None => (
                            0,
                            categorize::classify_dir(task.category, name_in(e)),
                            false,
                        ),
                    }
                } else {
                    (
                        e.allocation_size,
                        categorize::classify_file(task.category, name_in(e)),
                        false,
                    )
                };
                sh.reporter
                    .register_top(String::from_utf16_lossy(name_in(e)), initial, cat, fixed)
            })
            .collect()
    } else {
        Vec::new()
    };

    let base = {
        let mut guard = sh.store.lock().unwrap_or_else(PoisonError::into_inner);
        let Store {
            entries: all,
            names,
        } = &mut *guard;
        let budget = cfg.max_entries.min(NO_PARENT - 1) as usize;
        let mut room = budget.saturating_sub(all.len());
        let base = all.len();
        // Move the names into the shared arena (fixing each entry's offset);
        // an exhausted arena cuts the batch like the entry budget does.
        let mut moved = 0;
        for e in local.iter_mut().take(room) {
            let Some((off, len)) = names.push(name_in(e)) else {
                break;
            };
            e.name_off = off;
            e.name_len = len;
            moved += 1;
        }
        if moved < local.len() {
            room = moved;
            local.truncate(room);
            children.retain(|(i, _, _)| *i < room);
            targets.retain(|(i, _)| *i < room);
            if let Some(me) = all.get_mut(task.id as usize) {
                me.status = EntryStatus::Truncated(TruncateReason::TooManyEntries);
            }
        }
        all.extend_vec(local);
        base
    };
    let id_of = |i: usize| EntryId::try_from(base + i).unwrap_or(NO_PARENT);
    if !targets.is_empty() {
        let mut t = sh.targets.lock().unwrap_or_else(PoisonError::into_inner);
        t.extend(targets.into_iter().map(|(i, p)| (id_of(i), p)));
    }
    if task.depth == 0 {
        sh.reporter.emit(false, false);
    }
    if sh.cancel.is_cancelled() {
        return;
    }
    for (i, path, category) in children {
        let child = DirTask {
            id: id_of(i),
            path,
            depth: child_depth,
            slot: slots.get(i).cloned().or_else(|| task.slot.clone()),
            category,
        };
        scope.spawn(move |s| process(s, sh, child));
    }
}

fn set_status(sh: &Shared<'_>, id: EntryId, status: EntryStatus) {
    let mut all = sh.store.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(e) = all.entries.get_mut(id as usize) {
        e.status = status;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn extended_prefix_forms() {
        assert_eq!(to_extended(Path::new(r"C:\")), w(r"\\?\C:\"));
        assert_eq!(to_extended(Path::new(r"C:\a\b")), w(r"\\?\C:\a\b"));
        assert_eq!(to_extended(Path::new(r"\\?\C:\a")), w(r"\\?\C:\a"));
        assert_eq!(
            to_extended(Path::new(r"\\srv\share\x")),
            w(r"\\?\UNC\srv\share\x")
        );
    }

    #[test]
    fn join_respects_the_win32_limit() {
        let root = w(r"\\?\C:\");
        assert_eq!(
            join_within(&root, &w("a"), MAX_PATH_CHARS),
            Some(w(r"\\?\C:\a"))
        );
        let parent = w(r"\\?\C:\x");
        assert_eq!(
            join_within(&parent, &w("y"), MAX_PATH_CHARS),
            Some(w(r"\\?\C:\x\y"))
        );
        // A child path of exactly 32 766 units (+ NUL = 32 767) fits; one more does not.
        let long_parent = vec![u16::from(b'a'); 32_764];
        assert!(join_within(&long_parent, &w("b"), MAX_PATH_CHARS).is_some());
        assert!(join_within(&long_parent, &w("bc"), MAX_PATH_CHARS).is_none());
    }
}
