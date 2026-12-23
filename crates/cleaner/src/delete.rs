//! Permanent delete of one revalidated item, on the handle the revalidation checked (REQ-031,
//! REQ-050; T15).
//!
//! The input is a [`Target`]: the handle the revalidation left open (opened with
//! `FILE_FLAG_OPEN_REPARSE_POINT` and `DELETE`), plus what that handle says about itself. A
//! file or a link is deleted on that handle with `FileDispositionInfoEx` and POSIX semantics; a
//! folder is emptied with the own walk of [`crate::walk_delete`] and then deleted on that same
//! handle. Protected entries inside the folder stay (REQ-030), and the root of a rule
//! (`%TEMP%` for `user-temp`) is only emptied, never removed. Nothing here takes a path from outside, so a path swapped after the revalidation
//! cannot redirect the delete.
//!
//! [`delete_permanently`] acts only on [`Decision::PermanentDelete`]; any other decision is
//! [`DeleteOutcome::Rejected`] and the item is not touched (REQ-050).

#![cfg(windows)]

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use spacewise_rules::manifest;
use spacewise_rules::recent::KeepRecent;
use spacewise_scanner::cloud::is_cloud_only;
use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT, is_cloud};

use crate::decide::{self, Decision, Order, RejectReason, SkipReason};
use crate::ffi::{dispose, file_info, final_path};
use crate::recycle::{self, RecycleOutcome, Recycler};
use crate::revalidate::{self, Context, Expected, OpenMode, Revalidated};
use crate::walk_delete::{self, WalkReport};

/// An item ready to be cleaned: the handle the revalidation checked, with what it says about
/// itself read from that same handle.
#[derive(Debug)]
pub struct Target {
    file: File,
    final_path: PathBuf,
    attributes: u32,
    reparse_tag: u32,
}

impl Target {
    /// Takes the handle the revalidation left open. Attributes, reparse tag and final path are
    /// read from the handle itself, never from the plan.
    ///
    /// # Errors
    /// The handle cannot be queried.
    pub fn from_handle(file: File) -> io::Result<Self> {
        let (attributes, reparse_tag) = file_info::attribute_tag(&file)?;
        let final_path = final_path::final_path(&file)?;
        Ok(Self {
            file,
            final_path,
            attributes,
            reparse_tag,
        })
    }

    /// Takes the handle of an item that passed the revalidation (T14).
    ///
    /// # Errors
    /// The handle cannot be queried.
    pub fn from_revalidated(item: Revalidated) -> io::Result<Self> {
        Self::from_handle(item.into_file())
    }

    #[must_use]
    pub const fn file(&self) -> &File {
        &self.file
    }

    /// Final path of the handle when the target was built (`\\?\`-prefixed).
    #[must_use]
    pub fn final_path(&self) -> &Path {
        &self.final_path
    }

    /// A junction, symbolic link or other reparse point, removed as an entry (REQ-032).
    #[must_use]
    pub const fn is_link(&self) -> bool {
        self.attributes & ATTR_REPARSE_POINT != 0
    }

    /// A real folder (not a link to one).
    #[must_use]
    pub const fn is_dir(&self) -> bool {
        self.attributes & ATTR_DIRECTORY != 0 && !self.is_link()
    }

    /// A cloud file or placeholder (REQ-033): never deleted.
    #[must_use]
    pub const fn is_cloud(&self) -> bool {
        is_cloud_only(self.attributes) || (self.is_link() && is_cloud(self.reparse_tag))
    }

    pub(crate) fn into_file(self) -> File {
        self.file
    }
}

/// Result of a permanent delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    /// Gone for good; `entries` counts the item and everything that was inside it. For the
    /// root of a rule, only its contents went: the folder stays and is not counted.
    Deleted { entries: u64 },
    /// A folder of which some entries stay (in use, denied, cloud files, protected or
    /// recent entries);
    /// the folder stays.
    Partial(WalkReport),
    /// The item could not be deleted; Win32 error.
    Failed(i32),
    /// The item is a cloud file (REQ-033); not touched.
    Cloud,
    /// The decision is not [`Decision::PermanentDelete`]; not touched (REQ-050).
    Rejected,
}

impl DeleteOutcome {
    /// Something was deleted.
    #[must_use]
    pub const fn deleted_anything(&self) -> bool {
        match self {
            Self::Deleted { .. } => true,
            Self::Partial(report) => report.deleted > 0,
            Self::Failed(_) | Self::Cloud | Self::Rejected => false,
        }
    }
}

fn code(e: &io::Error) -> i32 {
    e.raw_os_error().unwrap_or(-1)
}

/// Deletes `target` for good when `decision` is [`Decision::PermanentDelete`]; otherwise
/// returns [`DeleteOutcome::Rejected`] without touching it. Never falls back to the Recycle
/// Bin, and the Recycle Bin path never falls back to this.
///
/// A folder is emptied entry by entry: cloud files and every entry `ctx` protects stay
/// (REQ-030, REQ-033). With `contents_only` (the folder is the root of its rule) the folder
/// itself is kept even when it ends up empty.
#[must_use]
pub fn delete_permanently(
    ctx: &Context<'_>,
    decision: Decision,
    target: Target,
    contents_only: bool,
) -> DeleteOutcome {
    delete_keeping(ctx, decision, target, contents_only, None)
}

/// [`delete_permanently`] that also leaves the entries right below the folder that `keep` keeps.
fn delete_keeping(
    ctx: &Context<'_>,
    decision: Decision,
    target: Target,
    contents_only: bool,
    keep: Option<KeepRecent>,
) -> DeleteOutcome {
    if decision != Decision::PermanentDelete {
        return DeleteOutcome::Rejected;
    }
    if target.is_cloud() {
        return DeleteOutcome::Cloud;
    }
    if !target.is_dir() {
        return match dispose::delete_on_handle(target.file()) {
            Ok(_) => DeleteOutcome::Deleted { entries: 1 },
            Err(e) => DeleteOutcome::Failed(code(&e)),
        };
    }
    let report = walk_delete::delete_contents_keeping(target.file(), ctx, keep);
    if !report.is_complete() {
        return DeleteOutcome::Partial(report);
    }
    if contents_only {
        return DeleteOutcome::Deleted {
            entries: report.deleted,
        };
    }
    let file = target.into_file();
    match dispose::delete_on_handle(&file) {
        Ok(_) => DeleteOutcome::Deleted {
            entries: report.deleted + 1,
        },
        Err(e) => DeleteOutcome::Partial(WalkReport {
            failed: report.failed + 1,
            first_error: Some(code(&e)),
            ..report
        }),
    }
}

/// Result of cleaning one item of a confirmed plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanOutcome {
    /// The decision was [`Decision::Recycle`].
    Recycled(RecycleOutcome),
    /// The decision was [`Decision::PermanentDelete`].
    Deleted(DeleteOutcome),
    /// The item changed since the preview; not touched.
    Skipped(SkipReason),
    /// The order is not allowed; not touched.
    Rejected(RejectReason),
    /// The revalidated handle could not be queried; not touched. Win32 error.
    HandleUnreadable(i32),
}

/// Why the unfinished Steam download at `path` is no longer without a game, if so: its manifest
/// is there now, it cannot be read, or the folder is not a download.
fn steam_download_in_use(path: &Path) -> Option<SkipReason> {
    let changed = Some(SkipReason::ContentChanged);
    let Some(name) = path
        .file_name()
        .and_then(|n| manifest::steam_manifest(&n.to_string_lossy()))
    else {
        return changed;
    };
    let Some(library) = path.parent().and_then(Path::parent) else {
        return changed;
    };
    match library.join(name).symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => Some(SkipReason::OpenFailed(code(&e))),
        Ok(_) => changed,
    }
}

/// Cleans one item: revalidates and decides right before acting ([`revalidate::prepare`], with
/// `DELETE` access), then acts only on [`Decision::Recycle`] or [`Decision::PermanentDelete`],
/// on the handle that was checked (REQ-028, REQ-031, REQ-050).
#[must_use]
pub fn clean_item(
    ctx: &Context<'_>,
    expected: &Expected<'_>,
    order: &Order<'_>,
    recycler: &Recycler,
) -> CleanOutcome {
    let prepared = revalidate::prepare(ctx, expected, order, OpenMode::ForDelete);
    let decision = prepared.decision;
    match decision {
        Decision::Skip(reason) => return CleanOutcome::Skipped(reason),
        Decision::Rejected(reason) => return CleanOutcome::Rejected(reason),
        Decision::Recycle | Decision::PermanentDelete => {}
    }
    let Some(item) = prepared.item else {
        return CleanOutcome::HandleUnreadable(-1);
    };
    let target = match Target::from_revalidated(item) {
        Ok(t) => t,
        Err(e) => return CleanOutcome::HandleUnreadable(code(&e)),
    };
    if order.rule_id == manifest::STEAM_DOWNLOADING
        && let Some(reason) = steam_download_in_use(target.final_path())
    {
        return CleanOutcome::Skipped(reason);
    }
    let keep = decide::embedded_rule(order.rule_id)
        .and_then(|rule| KeepRecent::of(rule, SystemTime::now()));
    // REQ-030: the root of a rule is never removed, only emptied.
    let contents_only = target.is_dir() && ctx.is_rule_root(expected);
    if decision == Decision::PermanentDelete {
        CleanOutcome::Deleted(delete_keeping(ctx, decision, target, contents_only, keep))
    } else {
        CleanOutcome::Recycled(recycle::recycle_item_keeping(
            ctx,
            recycler,
            decision,
            target,
            contents_only,
            keep,
        ))
    }
}
