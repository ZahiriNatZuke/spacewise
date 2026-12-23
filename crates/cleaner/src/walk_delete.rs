//! Own walk that empties a folder for the permanent delete (REQ-030, REQ-031, REQ-032,
//! REQ-050; T15).
//!
//! Every entry is opened relative to the handle of its parent with `FILE_OPEN_REPARSE_POINT`
//! ([`crate::ffi::dispose`]): a junction, symbolic link or mount point inside the folder is
//! removed as an entry and never entered, so the walk cannot leave the folder, not even if a
//! subfolder is swapped for a link while it runs. Cloud files are never opened for delete
//! (REQ-033): they stay, and so does every folder above them. Protected entries (`.git`,
//! `.env*`, `secrets`, profiles...) stay too (REQ-030): each entry is checked against the
//! protected list twice, by the path the listing gives before it is opened, and by the final
//! path of its own handle before anything is done with it.
//!
//! The folder itself is not deleted here: the caller deletes it on the handle the revalidation
//! checked (REQ-031), or keeps it when it is the root of its rule.

#![cfg(windows)]

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use spacewise_rules::recent::{Age, KeepRecent, SystemDates};
use spacewise_scanner::cloud::is_cloud_only;
use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT, is_cloud};

use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, SYNCHRONIZE,
};

use crate::ffi::dispose::{self, DirEntry};
use crate::ffi::{file_info, final_path};
use crate::revalidate::Context;

/// What the walk did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WalkReport {
    /// Entries deleted (files, links and emptied subfolders).
    pub deleted: u64,
    /// Cloud files left in place.
    pub kept_cloud: u64,
    /// Protected entries left in place, with everything inside them (REQ-030).
    pub kept_protected: u64,
    /// Entries of the folder left in place for being too recent, with everything inside them.
    pub kept_recent: u64,
    /// Entries that could not be opened, listed or deleted.
    pub failed: u64,
    /// Win32 error of the first failure.
    pub first_error: Option<i32>,
}

impl WalkReport {
    /// Nothing was left inside the folder.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.kept_cloud == 0
            && self.kept_protected == 0
            && self.kept_recent == 0
            && self.failed == 0
    }

    fn fail(&mut self, e: &io::Error) {
        self.failed += 1;
        if self.first_error.is_none() {
            self.first_error = Some(e.raw_os_error().unwrap_or(-1));
        }
    }
}

/// A cloud file or placeholder: never opened for delete.
pub(crate) const fn is_cloud_entry(attributes: u32, reparse_tag: u32) -> bool {
    is_cloud_only(attributes) || (attributes & ATTR_REPARSE_POINT != 0 && is_cloud(reparse_tag))
}

/// A real folder (not a link to one).
pub(crate) const fn is_plain_dir(attributes: u32) -> bool {
    attributes & ATTR_DIRECTORY != 0 && attributes & ATTR_REPARSE_POINT == 0
}

/// Path of an entry of the listing of the folder whose final path is `dir`.
pub(crate) fn entry_path(dir: &Path, entry: &DirEntry) -> PathBuf {
    dir.join(OsString::from_wide(&entry.name))
}

/// The rule keeps the entry at `path` for being recent. Asked right before acting on it.
pub(crate) fn is_recent(keep: Option<KeepRecent>, path: &Path) -> bool {
    keep.is_some_and(|keep| keep.age(&SystemDates, path, &|| false) == Age::Recent)
}

/// One folder of the scan of [`has_protected_or_cloud`]: its open handle and what is left to see.
struct ScanFrame {
    folder: File,
    /// Final path of `folder`, read from its handle.
    path: PathBuf,
    entries: std::vec::IntoIter<DirEntry>,
}

/// Whether anything below the open folder `dir` (final path `dir_path`) is protected or a cloud
/// file. Folders are opened only to be listed (no `DELETE`) and links are never entered; files
/// are judged from the listing and never opened. Anything that cannot be listed counts as
/// tainted, the safe side: the caller then walks the folder entry by entry. The walk is depth
/// first and a subfolder is opened only when its turn comes, so at any moment the open handles
/// are the chain from the root down to the folder being read, never the pending siblings
/// (H11).
pub(crate) fn has_protected_or_cloud(ctx: &Context<'_>, dir: &File, dir_path: &Path) -> bool {
    let Ok(root) = dispose::reopen_for_walk(dir) else {
        return true;
    };
    let Ok(entries) = dispose::list_dir(&root) else {
        return true;
    };
    let mut stack = vec![ScanFrame {
        folder: root,
        path: dir_path.to_path_buf(),
        entries: entries.into_iter(),
    }];
    while let Some(top) = stack.last_mut() {
        let Some(entry) = top.entries.next() else {
            stack.pop();
            continue;
        };
        if entry.is_dot() {
            continue;
        }
        if is_cloud_entry(entry.attributes, entry.reparse_tag) {
            return true;
        }
        if ctx.protects(&entry_path(&top.path, &entry)) {
            return true;
        }
        if !is_plain_dir(entry.attributes) {
            continue;
        }
        let Ok(child) = dispose::open_child_for_listing(&top.folder, &entry.name) else {
            return true;
        };
        // What counts is what the handle says now, not the listing.
        match file_info::attribute_tag(&child) {
            Ok((attributes, tag)) if is_cloud_entry(attributes, tag) => return true,
            Ok((attributes, _)) if !is_plain_dir(attributes) => continue,
            Ok(_) => {}
            Err(_) => return true,
        }
        let path = match final_path::final_path(&child) {
            Ok(p) if !ctx.protects(&p) => p,
            _ => return true,
        };
        let Ok(listed) = dispose::list_dir(&child) else {
            return true;
        };
        stack.push(ScanFrame {
            folder: child,
            path,
            entries: listed.into_iter(),
        });
    }
    false
}

/// Bytes on disk that emptying the folder at `dir` would take now, for the simulation: protected
/// entries, cloud files and what `keep` keeps are left out. Folders are opened only to be listed
/// and links are never entered; what cannot be opened adds nothing.
///
/// # Errors
/// The folder cannot be opened or listed.
pub(crate) fn simulated_bytes(
    ctx: &Context<'_>,
    dir: &Path,
    keep: Option<KeepRecent>,
) -> io::Result<u64> {
    let root = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(dir)?;
    let mut bytes = 0u64;
    let mut stack = vec![ScanFrame {
        path: final_path::final_path(&root)?,
        entries: dispose::list_dir(&root)?.into_iter(),
        folder: root,
    }];
    loop {
        let first_level = stack.len() == 1;
        let Some(top) = stack.last_mut() else {
            return Ok(bytes);
        };
        let Some(entry) = top.entries.next() else {
            stack.pop();
            continue;
        };
        if entry.is_dot() || is_cloud_entry(entry.attributes, entry.reparse_tag) {
            continue;
        }
        let path = entry_path(&top.path, &entry);
        if ctx.protects(&path) || (first_level && is_recent(keep, &path)) {
            continue;
        }
        if !is_plain_dir(entry.attributes) {
            bytes = bytes.saturating_add(entry.allocation_size);
        } else if let Ok(folder) = dispose::open_child_for_listing(&top.folder, &entry.name)
            && let Ok(entries) = dispose::list_dir(&folder)
        {
            stack.push(ScanFrame {
                folder,
                path,
                entries: entries.into_iter(),
            });
        }
    }
}

struct Frame {
    dir: File,
    /// Final path of `dir`, read from its handle.
    path: PathBuf,
    entries: std::vec::IntoIter<DirEntry>,
    /// Something inside stays, so this folder stays too.
    kept: bool,
}

/// Deletes everything inside the open folder `dir` (any rights: it is opened again, as the
/// same object, with the rights to list and delete), except cloud files and protected entries
/// (`ctx`), which stay with every folder above them. Keeps going after a failure and reports
/// it.
#[must_use]
pub fn delete_contents(dir: &File, ctx: &Context<'_>) -> WalkReport {
    delete_contents_keeping(dir, ctx, None)
}

/// [`delete_contents`] that also leaves the entries right below `dir` that `keep` keeps, and any
/// file deeper down that turns out to be recent.
pub(crate) fn delete_contents_keeping(
    dir: &File,
    ctx: &Context<'_>,
    keep: Option<KeepRecent>,
) -> WalkReport {
    delete_contents_watched(dir, ctx, keep, &mut |_| {})
}

/// [`delete_contents_keeping`] that tells `checked` each entry right below `dir` once it was found
/// old, before anything in it is touched. Tests use it to change the folder in between.
fn delete_contents_watched(
    dir: &File,
    ctx: &Context<'_>,
    keep: Option<KeepRecent>,
    checked: &mut dyn FnMut(&Path),
) -> WalkReport {
    let mut report = WalkReport::default();
    let root = match dispose::reopen_for_walk(dir) {
        Ok(f) => f,
        Err(e) => {
            report.fail(&e);
            return report;
        }
    };
    let root_path = match final_path::final_path(&root) {
        Ok(p) => p,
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
        path: root_path,
        entries: entries.into_iter(),
        kept: false,
    }];

    loop {
        let first_level = stack.len() == 1;
        let Some(top) = stack.last_mut() else {
            break;
        };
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
        // REQ-030: a protected entry is not even opened.
        if ctx.protects(&entry_path(&top.path, &entry)) {
            report.kept_protected += 1;
            top.kept = true;
            continue;
        }
        if first_level && is_recent(keep, &entry_path(&top.path, &entry)) {
            report.kept_recent += 1;
            top.kept = true;
            continue;
        }
        if first_level {
            checked(&entry_path(&top.path, &entry));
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
        // REQ-030, REQ-031: the final path of the handle, checked again before acting on it.
        let child_path = match final_path::final_path(&child) {
            Ok(p) => p,
            Err(e) => {
                report.fail(&e);
                top.kept = true;
                continue;
            }
        };
        if ctx.protects(&child_path) {
            report.kept_protected += 1;
            top.kept = true;
            continue;
        }
        // It may be newer than what was looked at, at any depth. An inner folder is not asked:
        // emptying it changes its own date.
        if (first_level || !is_plain_dir(attributes))
            && keep.is_some_and(|keep| keep.keeps_open(&child))
        {
            report.kept_recent += 1;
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
                path: child_path,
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

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::fs::{self, FileTimes};
    use std::os::windows::fs::FileTimesExt;
    use std::time::{Duration, SystemTime};

    use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
    use spacewise_rules::load::load_embedded;
    use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
    use spacewise_testkit::sandbox::SandboxRoot;

    use super::*;
    use crate::revalidate::SystemVolumes;

    fn make_old(path: &Path) {
        let then = SystemTime::now() - Duration::from_secs(48 * 3600);
        OpenOptions::new()
            .access_mode(0x100) // FILE_WRITE_ATTRIBUTES
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(path)
            .unwrap()
            .set_times(FileTimes::new().set_created(then).set_modified(then))
            .unwrap();
    }

    /// REQ-003: what a program creates inside an old folder after the folder was looked at stays,
    /// at any depth, with the folders above it.
    #[test]
    fn a_file_created_after_the_check_stays() {
        let sandbox = SandboxRoot::new();
        let temp = sandbox.guard(&sandbox.path().join("temp"));
        let deep = temp.join(r"app\a\b");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("old.tmp"), b"old").unwrap();
        for path in [
            &deep.join("old.tmp"),
            &deep,
            &temp.join(r"app\a"),
            &temp.join("app"),
        ] {
            make_old(path);
        }
        let protected = ProtectedSet::build(
            &MapEnv::new(&[("SystemRoot", r"C:\Windows")]),
            &FixedSyncRoots::default(),
            Box::new(SystemUpCase),
            Box::new(SystemShortNames),
        );
        let ctx = Context {
            protected: &protected,
            upcase: &SystemUpCase,
            short: &SystemShortNames,
            volumes: &SystemVolumes,
        };
        let rules = load_embedded().unwrap();
        let rule = rules.active().find(|r| r.id == "user-temp").unwrap();
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(&temp)
            .unwrap();
        let mut told = 0;
        let report = delete_contents_watched(
            &dir,
            &ctx,
            KeepRecent::of(rule, SystemTime::now()),
            &mut |_| {
                told += 1;
                fs::write(deep.join("new.tmp"), b"new").unwrap();
            },
        );
        assert_eq!(told, 1);
        assert_eq!(fs::read(deep.join("new.tmp")).unwrap(), b"new");
        assert!(!deep.join("old.tmp").exists());
        assert_eq!((report.kept_recent, report.failed), (1, 0), "{report:?}");
    }
}
