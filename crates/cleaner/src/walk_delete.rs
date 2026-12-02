//! Own walk that empties a folder for the permanent delete (REQ-031, REQ-032, REQ-050; T15).
//!
//! Every entry is opened relative to the handle of its parent with `FILE_OPEN_REPARSE_POINT`
//! ([`crate::ffi::dispose`]): a junction, symbolic link or mount point inside the folder is
//! removed as an entry and never entered, so the walk cannot leave the folder, not even if a
//! subfolder is swapped for a link while it runs. Cloud files are never opened for delete
//! (REQ-033): they stay, and so does every folder above them.
//!
//! The folder itself is not deleted here: the caller deletes it on the handle the revalidation
//! checked (REQ-031).

#![cfg(windows)]

use std::fs::File;
use std::io;

use spacewise_scanner::cloud::is_cloud_only;
use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT, is_cloud};

use crate::ffi::dispose::{self, DirEntry};
use crate::ffi::file_info;

/// What the walk did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WalkReport {
    /// Entries deleted (files, links and emptied subfolders).
    pub deleted: u64,
    /// Cloud files left in place.
    pub kept_cloud: u64,
    /// Entries that could not be opened, listed or deleted.
    pub failed: u64,
    /// Win32 error of the first failure.
    pub first_error: Option<i32>,
}

impl WalkReport {
    /// Nothing was left inside the folder.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.kept_cloud == 0 && self.failed == 0
    }

    fn fail(&mut self, e: &io::Error) {
        self.failed += 1;
        if self.first_error.is_none() {
            self.first_error = Some(e.raw_os_error().unwrap_or(-1));
        }
    }
}

/// A cloud file or placeholder: never opened for delete.
const fn is_cloud_entry(attributes: u32, reparse_tag: u32) -> bool {
    is_cloud_only(attributes) || (attributes & ATTR_REPARSE_POINT != 0 && is_cloud(reparse_tag))
}

/// A real folder (not a link to one).
const fn is_plain_dir(attributes: u32) -> bool {
    attributes & ATTR_DIRECTORY != 0 && attributes & ATTR_REPARSE_POINT == 0
}

struct Frame {
    dir: File,
    entries: std::vec::IntoIter<DirEntry>,
    /// Something inside stays, so this folder stays too.
    kept: bool,
}

/// Deletes everything inside the open folder `dir` (any rights: it is opened again, as the
/// same object, with the rights to list and delete). Keeps going after a failure and reports
/// it.
#[must_use]
pub fn delete_contents(dir: &File) -> WalkReport {
    let mut report = WalkReport::default();
    let root = match dispose::reopen_for_walk(dir) {
        Ok(f) => f,
        Err(e) => {
            report.fail(&e);
            return report;
        }
    };
    let entries = match dispose::list_dir(&root) {
        Ok(v) => v,
        Err(e) => {
            report.fail(&e);
            return report;
        }
    };
    let mut stack = vec![Frame {
        dir: root,
        entries: entries.into_iter(),
        kept: false,
    }];

    while let Some(top) = stack.last_mut() {
        let Some(entry) = top.entries.next() else {
            // Folder exhausted: delete it, unless it is the root (the caller does that on the
            // revalidated handle) or something inside stayed.
            let Some(frame) = stack.pop() else {
                break;
            };
            let Some(parent) = stack.last_mut() else {
                break;
            };
            if frame.kept {
                parent.kept = true;
                continue;
            }
            match dispose::delete_on_handle(&frame.dir) {
                Ok(_) => report.deleted += 1,
                Err(e) => {
                    report.fail(&e);
                    parent.kept = true;
                }
            }
            continue;
        };
        if entry.is_dot() {
            continue;
        }
        if is_cloud_entry(entry.attributes, entry.reparse_tag) {
            report.kept_cloud += 1;
            top.kept = true;
            continue;
        }
        let child = match dispose::open_child(&top.dir, &entry.name, is_plain_dir(entry.attributes))
        {
            Ok(f) => f,
            Err(e) => {
                report.fail(&e);
                top.kept = true;
                continue;
            }
        };
        // The listing may be stale: what counts is what the handle says now.
        let (attributes, reparse_tag) = match file_info::attribute_tag(&child) {
            Ok(v) => v,
            Err(e) => {
                report.fail(&e);
                top.kept = true;
                continue;
            }
        };
        if is_cloud_entry(attributes, reparse_tag) {
            report.kept_cloud += 1;
            top.kept = true;
            continue;
        }
        if !is_plain_dir(attributes) {
            // File or link: removed as an entry, on its own handle.
            match dispose::delete_on_handle(&child) {
                Ok(_) => report.deleted += 1,
                Err(e) => {
                    report.fail(&e);
                    top.kept = true;
                }
            }
            continue;
        }
        let child = if is_plain_dir(entry.attributes) {
            child
        } else {
            // It became a folder after the listing: open it again with the listing right.
            match dispose::reopen_for_walk(&child) {
                Ok(f) => f,
                Err(e) => {
                    report.fail(&e);
                    top.kept = true;
                    continue;
                }
            }
        };
        match dispose::list_dir(&child) {
            Ok(v) => stack.push(Frame {
                dir: child,
                entries: v.into_iter(),
                kept: false,
            }),
            Err(e) => {
                report.fail(&e);
                top.kept = true;
            }
        }
    }
    report
}
