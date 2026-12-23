//! Recycle Bin for one revalidated item, never a silent permanent delete (REQ-028, REQ-031;
//! T15).
//!
//! [`Recycler`] owns a thread with its own single-threaded COM apartment and a queue: every
//! item goes through `IFileOperation` with `FOFX_RECYCLEONDELETE`, one operation per item, with
//! the progress sink of [`crate::ffi::shell_recycle`] that cancels the item when Windows was
//! about to delete it for good (too big for the Recycle Bin quota, or a volume without a
//! Recycle Bin). Then the result is checked on the object itself: before the shell runs, the
//! revalidated handle is swapped for an attributes-only handle on the same object (it follows
//! the object through the move and holds no right that would get in the shell's way). The item
//! counts as recycled only when that handle now points inside `$Recycle.Bin`.
//!
//! The path given to the shell is the final path read from the revalidated handle right
//! before the operation, never a path from the plan (REQ-031).
//!
//! A folder goes whole only when nothing below it is protected or a cloud file and it is not
//! the root of its rule ([`recycle_item`]). Otherwise it is walked by handle, like the
//! permanent delete: protected entries and cloud files stay where they are, every other entry
//! goes to the Recycle Bin on its own, and the folder itself stays (REQ-030, REQ-033).

#![cfg(windows)]

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use spacewise_rules::recent::KeepRecent;

use crate::decide::Decision;
use crate::delete::Target;
use crate::ffi::shell_recycle::{self, ComApartment, ShellReport};
use crate::ffi::{dispose, final_path};
use crate::revalidate::Context;
use crate::walk_delete::{self, entry_path, is_cloud_entry, is_plain_dir};

/// `E_ABORT`, reported when the shell says an operation was aborted without a code.
const E_ABORT: i32 = 0x8000_4004_u32.cast_signed();

/// Why an item stayed where it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotRecycledReason {
    /// Windows would have deleted it for good (too big for the Recycle Bin, or no Recycle Bin
    /// on the volume); the sink cancelled it.
    WouldDeletePermanently,
    /// The shell failed; `HRESULT`.
    ShellFailed(i32),
    /// The shell reported no error but the item did not move.
    NoEffect,
    /// The final path is not a drive-letter path the shell can take (UNC, device path).
    UnsupportedPath,
    /// The revalidated handle could not be queried or reopened; Win32 error.
    HandleUnreadable(i32),
    /// The item is a cloud file (REQ-033).
    Cloud,
    /// The Recycle Bin thread is not running (COM could not start).
    WorkerUnavailable,
}

/// Result of sending one item to the Recycle Bin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecycleOutcome {
    /// The object is now in the Recycle Bin, at `bin_path`.
    Recycled { bin_path: PathBuf },
    /// The object is still where it was; nothing was deleted.
    NotRecycled(NotRecycledReason),
    /// The object left its place but is not in the Recycle Bin, or its handle can no longer be
    /// read. Must be logged and shown as an error, never as freed space.
    Unverified { shell: ShellReport },
    /// The decision is not [`Decision::Recycle`]; not touched.
    Rejected,
    /// The folder stayed and its entries were sent one by one (REQ-030, REQ-033): it is the
    /// root of its rule, or something inside is protected or a cloud file.
    Contents(ContentsReport),
}

/// What sending the contents of a folder entry by entry did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentsReport {
    /// Where each entry sent landed in the Recycle Bin (a folder sent whole counts once).
    pub recycled: Vec<PathBuf>,
    /// Paths those entries had before, as the walk saw them: what the report sizes from the scan
    /// to tell how much went.
    pub sent_paths: Vec<PathBuf>,
    /// Protected entries left in place, with everything inside them (REQ-030).
    pub kept_protected: u64,
    /// Cloud files left in place (REQ-033).
    pub kept_cloud: u64,
    /// Entries left in place for being too recent, with everything inside them.
    pub kept_recent: u64,
    /// Entries that stayed because the Recycle Bin could not take them, or that could not be
    /// opened or listed.
    pub not_recycled: u64,
    /// Entries that left their place but are not verifiably in the Recycle Bin.
    pub unverified: u64,
    /// Win32 error or `HRESULT` of the first failure.
    pub first_error: Option<i32>,
    /// Paths of the entries left in place on purpose (protected, excluded, cloud or
    /// recent), as the
    /// walk saw them: what the report can size from the scan to tell what stayed.
    pub kept_paths: Vec<PathBuf>,
    /// Paths of the entries that stayed or are not verifiably in the Recycle Bin: never counted
    /// as sent.
    pub failed_paths: Vec<PathBuf>,
}

impl ContentsReport {
    /// Everything that was meant to go is in the Recycle Bin (protected entries and cloud files
    /// stay on purpose).
    #[must_use]
    pub const fn all_sent(&self) -> bool {
        self.not_recycled == 0 && self.unverified == 0
    }

    fn fail(&mut self, path: PathBuf, code: i32) {
        self.not_recycled += 1;
        self.failed_paths.push(path);
        if self.first_error.is_none() {
            self.first_error = Some(code);
        }
    }

    fn keep_protected(&mut self, path: PathBuf) {
        self.kept_protected += 1;
        self.kept_paths.push(path);
    }

    fn keep_cloud(&mut self, path: PathBuf) {
        self.kept_cloud += 1;
        self.kept_paths.push(path);
    }

    fn keep_recent(&mut self, path: PathBuf) {
        self.kept_recent += 1;
        self.kept_paths.push(path);
    }

    /// Counts what happened to the entry at `path`.
    fn tally(&mut self, path: PathBuf, outcome: RecycleOutcome) {
        match outcome {
            RecycleOutcome::Recycled { bin_path } => {
                self.recycled.push(bin_path);
                self.sent_paths.push(path);
            }
            RecycleOutcome::NotRecycled(reason) => self.fail(path, reason_code(reason)),
            RecycleOutcome::Unverified { shell } => {
                self.unverified += 1;
                self.failed_paths.push(path);
                if self.first_error.is_none() {
                    self.first_error = Some(shell.perform_hr);
                }
            }
            RecycleOutcome::Rejected => self.fail(path, -1),
            RecycleOutcome::Contents(inner) => {
                self.recycled.extend(inner.recycled);
                self.sent_paths.extend(inner.sent_paths);
                self.kept_protected += inner.kept_protected;
                self.kept_cloud += inner.kept_cloud;
                self.kept_recent += inner.kept_recent;
                self.not_recycled += inner.not_recycled;
                self.unverified += inner.unverified;
                self.kept_paths.extend(inner.kept_paths);
                self.failed_paths.extend(inner.failed_paths);
                if self.first_error.is_none() {
                    self.first_error = inner.first_error;
                }
            }
        }
    }
}

const fn reason_code(reason: NotRecycledReason) -> i32 {
    match reason {
        NotRecycledReason::ShellFailed(hr) => hr,
        NotRecycledReason::HandleUnreadable(code) => code,
        NotRecycledReason::WouldDeletePermanently
        | NotRecycledReason::NoEffect
        | NotRecycledReason::UnsupportedPath
        | NotRecycledReason::Cloud
        | NotRecycledReason::WorkerUnavailable => -1,
    }
}

/// Decides the outcome from what the shell reported and where the object is now. Pure.
///
/// `before` is the final path of the object before the operation; `after` its final path now
/// (`None` when the handle can no longer be read).
#[must_use]
pub fn classify(report: &ShellReport, before: &Path, after: Option<&Path>) -> RecycleOutcome {
    match after {
        Some(now) if in_recycle_bin(now) => RecycleOutcome::Recycled {
            bin_path: now.to_path_buf(),
        },
        Some(now) if same_path(now, before) => {
            RecycleOutcome::NotRecycled(not_recycled_reason(report))
        }
        _ => RecycleOutcome::Unverified { shell: *report },
    }
}

fn not_recycled_reason(report: &ShellReport) -> NotRecycledReason {
    if report.sink.blocked_permanent {
        NotRecycledReason::WouldDeletePermanently
    } else if report.perform_hr < 0 {
        NotRecycledReason::ShellFailed(report.perform_hr)
    } else if let Some(hr) = report.sink.post_delete_hr.filter(|hr| *hr < 0) {
        NotRecycledReason::ShellFailed(hr)
    } else if report.any_aborted {
        NotRecycledReason::ShellFailed(E_ABORT)
    } else {
        NotRecycledReason::NoEffect
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// `X:\rest` from `\\?\X:\rest`; `None` for anything else (UNC, device or volume GUID paths).
fn shell_path(final_path: &Path) -> Option<String> {
    let text = final_path.to_str()?;
    // Windows would alter `x.` to `x` and the shell would send an unchecked item to the bin.
    if crate::win_names::is_altered_by_windows(final_path) {
        return None;
    }
    let rest = text.strip_prefix(r"\\?\").unwrap_or(text);
    let mut chars = rest.chars();
    let drive = chars.next()?;
    let colon = chars.next()?;
    let slash = chars.next()?;
    (drive.is_ascii_alphabetic() && colon == ':' && slash == '\\').then(|| rest.to_owned())
}

/// The first folder below the drive is `$Recycle.Bin`.
fn in_recycle_bin(path: &Path) -> bool {
    shell_path(path).is_some_and(|p| {
        p.split('\\')
            .nth(1)
            .is_some_and(|c| c.eq_ignore_ascii_case("$Recycle.Bin"))
    })
}

fn code(e: &io::Error) -> i32 {
    e.raw_os_error().unwrap_or(-1)
}

fn recycle_one(apartment: &ComApartment, target: Target) -> RecycleOutcome {
    if target.is_cloud() {
        return RecycleOutcome::NotRecycled(NotRecycledReason::Cloud);
    }
    let before = match final_path::final_path(target.file()) {
        Ok(p) => p,
        Err(e) => {
            return RecycleOutcome::NotRecycled(NotRecycledReason::HandleUnreadable(code(&e)));
        }
    };
    let Some(path) = shell_path(&before) else {
        return RecycleOutcome::NotRecycled(NotRecycledReason::UnsupportedPath);
    };
    let tracker = match dispose::reopen_attributes_only(target.file()) {
        Ok(f) => f,
        Err(e) => {
            return RecycleOutcome::NotRecycled(NotRecycledReason::HandleUnreadable(code(&e)));
        }
    };
    // The handle with `DELETE` is closed before the shell moves the item.
    drop(target);
    let wide: Vec<u16> = OsStr::new(&path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let report = match shell_recycle::recycle_path(apartment, &wide) {
        Ok(r) => r,
        Err(hr) => return RecycleOutcome::NotRecycled(NotRecycledReason::ShellFailed(hr)),
    };
    let after = final_path::final_path(&tracker).ok();
    classify(&report, &before, after.as_deref())
}

/// Sends a revalidated item to the Recycle Bin when `decision` is [`Decision::Recycle`]
/// (otherwise [`RecycleOutcome::Rejected`], untouched). A file, a link or a folder with nothing
/// protected or cloud below it goes whole. A folder that is the root of its rule
/// (`contents_only`) or that holds protected entries or cloud files stays, and its other
/// entries go one by one ([`RecycleOutcome::Contents`]; REQ-030, REQ-033).
#[must_use]
pub fn recycle_item(
    ctx: &Context<'_>,
    recycler: &Recycler,
    decision: Decision,
    target: Target,
    contents_only: bool,
) -> RecycleOutcome {
    recycle_item_keeping(ctx, recycler, decision, target, contents_only, None)
}

/// [`recycle_item`] that also leaves the entries right below the folder that `keep` keeps; the
/// folder then never goes whole.
pub(crate) fn recycle_item_keeping(
    ctx: &Context<'_>,
    recycler: &Recycler,
    decision: Decision,
    target: Target,
    contents_only: bool,
    keep: Option<KeepRecent>,
) -> RecycleOutcome {
    if decision != Decision::Recycle {
        return RecycleOutcome::Rejected;
    }
    if target.is_cloud() {
        return RecycleOutcome::NotRecycled(NotRecycledReason::Cloud);
    }
    if !target.is_dir() {
        return recycler.recycle(decision, target);
    }
    if !contents_only
        && keep.is_none()
        && !walk_delete::has_protected_or_cloud(ctx, target.file(), target.final_path())
    {
        return recycler.recycle(decision, target);
    }
    RecycleOutcome::Contents(recycle_contents(ctx, recycler, &target, keep))
}

struct Frame {
    dir: File,
    /// Final path of `dir`, read from its handle.
    path: PathBuf,
    entries: std::vec::IntoIter<dispose::DirEntry>,
}

/// Sends the entries of the open folder `dir` to the Recycle Bin one by one, by handle. A
/// subfolder with nothing protected or cloud below it goes whole; one with something goes
/// entry by entry, and stays. Protected entries and cloud files are never opened for delete.
fn recycle_contents(
    ctx: &Context<'_>,
    recycler: &Recycler,
    dir: &Target,
    keep: Option<KeepRecent>,
) -> ContentsReport {
    let mut report = ContentsReport::default();
    let root = match dispose::reopen_for_walk(dir.file()) {
        Ok(f) => f,
        Err(e) => {
            report.fail(dir.final_path().to_path_buf(), code(&e));
            return report;
        }
    };
    let entries = match dispose::list_dir(&root) {
        Ok(v) => v,
        Err(e) => {
            report.fail(dir.final_path().to_path_buf(), code(&e));
            return report;
        }
    };
    let mut stack = vec![Frame {
        dir: root,
        path: dir.final_path().to_path_buf(),
        entries: entries.into_iter(),
    }];
    loop {
        let first_level = stack.len() == 1;
        let Some(top) = stack.last_mut() else {
            break;
        };
        let Some(entry) = top.entries.next() else {
            stack.pop();
            continue;
        };
        if entry.is_dot() {
            continue;
        }
        let listed_path = entry_path(&top.path, &entry);
        if is_cloud_entry(entry.attributes, entry.reparse_tag) {
            report.keep_cloud(listed_path);
            continue;
        }
        // REQ-030: a protected entry is not even opened.
        if ctx.protects(&listed_path) {
            report.keep_protected(listed_path);
            continue;
        }
        if first_level && walk_delete::is_recent(keep, &listed_path) {
            report.keep_recent(listed_path);
            continue;
        }
        let listed_dir = is_plain_dir(entry.attributes);
        let child = match dispose::open_child(&top.dir, &entry.name, listed_dir) {
            Ok(f) => f,
            Err(e) => {
                report.fail(listed_path, code(&e));
                continue;
            }
        };
        let target = match Target::from_handle(child) {
            Ok(t) => t,
            Err(e) => {
                report.fail(listed_path, code(&e));
                continue;
            }
        };
        if target.is_cloud() {
            report.keep_cloud(listed_path);
            continue;
        }
        // REQ-030, REQ-031: the final path of the handle, checked again before acting on it.
        if ctx.protects(target.final_path()) {
            report.keep_protected(listed_path);
            continue;
        }
        // It may be newer than what was looked at, at any depth. An inner folder is not asked:
        // emptying it changes its own date.
        if (first_level || !target.is_dir())
            && keep.is_some_and(|keep| keep.keeps_open(target.file()))
        {
            report.keep_recent(listed_path);
            continue;
        }
        if !target.is_dir()
            || !walk_delete::has_protected_or_cloud(ctx, target.file(), target.final_path())
        {
            // A file, a link, or a folder that can go whole.
            report.tally(listed_path, recycler.recycle(Decision::Recycle, target));
            continue;
        }
        let path = target.final_path().to_path_buf();
        let folder = if listed_dir {
            target.into_file()
        } else {
            // It became a folder after the listing: open it again with the listing right.
            match dispose::reopen_for_walk(target.file()) {
                Ok(f) => f,
                Err(e) => {
                    report.fail(listed_path, code(&e));
                    continue;
                }
            }
        };
        match dispose::list_dir(&folder) {
            Ok(v) => stack.push(Frame {
                dir: folder,
                path,
                entries: v.into_iter(),
            }),
            Err(e) => report.fail(listed_path, code(&e)),
        }
    }
    report
}

struct Job {
    target: Target,
    reply: mpsc::Sender<RecycleOutcome>,
}

/// The Recycle Bin thread: one COM apartment, items one after another.
#[derive(Debug)]
pub struct Recycler {
    queue: Option<mpsc::Sender<Job>>,
    worker: Option<JoinHandle<()>>,
}

impl Recycler {
    /// Starts the thread.
    ///
    /// # Errors
    /// The thread cannot be created.
    pub fn start() -> io::Result<Self> {
        let (queue, jobs) = mpsc::channel::<Job>();
        let worker = thread::Builder::new()
            .name("spacewise-recycle".to_owned())
            .spawn(move || {
                let apartment = ComApartment::enter_sta();
                for job in jobs {
                    let outcome = match &apartment {
                        Ok(a) => recycle_one(a, job.target),
                        Err(_) => RecycleOutcome::NotRecycled(NotRecycledReason::WorkerUnavailable),
                    };
                    let _ = job.reply.send(outcome);
                }
            })?;
        Ok(Self {
            queue: Some(queue),
            worker: Some(worker),
        })
    }

    /// Sends `target` to the Recycle Bin when `decision` is [`Decision::Recycle`]; otherwise
    /// returns [`RecycleOutcome::Rejected`] without touching it. Blocks until the item is
    /// done. Never deletes for good: an item Windows cannot recycle stays where it is.
    #[must_use]
    pub fn recycle(&self, decision: Decision, target: Target) -> RecycleOutcome {
        if decision != Decision::Recycle {
            return RecycleOutcome::Rejected;
        }
        let unavailable = RecycleOutcome::NotRecycled(NotRecycledReason::WorkerUnavailable);
        let Some(queue) = &self.queue else {
            return unavailable;
        };
        let (reply, answer) = mpsc::channel();
        if queue.send(Job { target, reply }).is_err() {
            return unavailable;
        }
        answer.recv().unwrap_or(unavailable)
    }
}

impl Drop for Recycler {
    fn drop(&mut self) {
        // Closing the queue ends the thread's loop; then wait for it.
        self.queue.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_path_strips_verbatim_and_refuses_unc() {
        assert_eq!(
            shell_path(Path::new(r"\\?\C:\Users\usuario\x.tmp")).as_deref(),
            Some(r"C:\Users\usuario\x.tmp")
        );
        assert_eq!(shell_path(Path::new(r"\\?\UNC\server\share\x")), None);
        assert_eq!(shell_path(Path::new(r"\\?\Volume{1234}\x")), None);
    }

    #[test]
    fn shell_path_refuses_names_windows_would_alter() {
        assert_eq!(shell_path(Path::new(r"\\?\C:\a\x.")), None);
        assert_eq!(shell_path(Path::new(r"\\?\C:\a\x \y")), None);
        assert_eq!(shell_path(Path::new(r"\\?\C:\a\nul.txt")), None);
    }

    #[test]
    fn recycle_bin_is_the_first_folder_below_the_drive() {
        assert!(in_recycle_bin(Path::new(
            r"\\?\D:\$RECYCLE.BIN\S-1-5-21\$R1.tmp"
        )));
        assert!(!in_recycle_bin(Path::new(r"\\?\D:\data\$Recycle.Bin\x")));
    }
}
