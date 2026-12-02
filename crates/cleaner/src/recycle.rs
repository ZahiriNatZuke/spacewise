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

#![cfg(windows)]

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use crate::decide::Decision;
use crate::delete::Target;
use crate::ffi::shell_recycle::{self, ComApartment, ShellReport};
use crate::ffi::{dispose, final_path};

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
    fn recycle_bin_is_the_first_folder_below_the_drive() {
        assert!(in_recycle_bin(Path::new(
            r"\\?\D:\$RECYCLE.BIN\S-1-5-21\$R1.tmp"
        )));
        assert!(!in_recycle_bin(Path::new(r"\\?\D:\data\$Recycle.Bin\x")));
    }
}
