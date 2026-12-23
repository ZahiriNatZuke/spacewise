//! The only way to run a stored plan (REQ-026, REQ-027, REQ-029, REQ-034, REQ-078, T17).
//!
//! [`Cleaner::confirm`] takes a plan id and the ids of the chosen candidates (and, for
//! REQ-050, which of them go to permanent delete): never a path, a pattern or a command.
//! Everything else comes from the stored plan and from the embedded seed. Order inside
//! `confirm`: the request is checked against the plan, then the cleanup mutex is taken without
//! waiting (`Busy` touches nothing), and only then does anything run, item by item, each one
//! revalidated by T14/T15 right before it acts.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use spacewise_rules::protected::ProcessEnv;
use spacewise_rules::recent::KeepRecent;

use crate::command::{CommandError, RunExpectation, RunOutcome, Runner};
use crate::decide::{self, Order, Requested};
use crate::delete::{CleanOutcome, clean_item};
use crate::dry_run::{CleanReport, ItemReport, ItemResult};
use crate::kept_inside::{KeptInside, kept_from_tool};
use crate::live::{LiveSink, LiveUpdate};
use crate::lock::{CleanupGuard, CleanupLock, LockError, TryAcquire};
use crate::oplog::{OpAction, OpLog, OpRecord};
use crate::plan::{PlanId, PlanStore, PlannedAction, PlannedCommand, PlannedItem};
use crate::recycle::Recycler;
use crate::recycle_bin::{BinInfo, BinRoot, RecycleBin};
use crate::revalidate::{Context, Expected};
use crate::walk_delete;

/// Cancellation: the rest does not start, and a tool that is running is ended (0.4.1). A file
/// item in progress finishes.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl PartialEq for CancelToken {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CancelToken {}

impl CancelToken {
    /// A token that is not cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the run to stop after the current item.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// The flag itself, for a launch that polls it while the child runs.
    #[must_use]
    pub fn flag(&self) -> &AtomicBool {
        &self.0
    }
}

/// Hears what the tool of an item prints while it runs (0.4.2).
pub type ItemLive<'a> = dyn Fn(&PlannedItem, &LiveUpdate<'_>) + 'a;

/// An item is about to start: what an observer of [`Cleaner::confirm_observed`] receives.
#[derive(Debug, Clone, Copy)]
pub struct ItemStart<'a> {
    /// Chosen items already finished.
    pub done: usize,
    /// Chosen items of the run.
    pub total: usize,
    /// The one that starts now.
    pub item: &'a PlannedItem,
    /// The one that just finished, with its result and what the drive won (0.4.1): the screen
    /// lists it while the rest runs.
    pub previous: Option<&'a ItemReport>,
}

/// The drive that holds a path, read right before or right after an item (0.4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveReading {
    /// Free bytes of the drive.
    pub free: u64,
    /// Bytes in its Recycle Bin; `None` when it has none or it cannot be read.
    pub bin: Option<u64>,
}

/// What the drive that holds a path says now; `None` when it cannot be read.
pub type FreeMeter<'a> = dyn Fn(&str) -> Option<DriveReading> + 'a;

/// Bytes of the scan of the entries an item sent, from its id and their paths; `None` when the
/// scan is gone.
pub type SentSizer<'a> = dyn Fn(u32, &[PathBuf]) -> Option<u64> + 'a;

/// What does the work on one item. Production: [`SystemExecutor`]; tests use doubles.
pub trait Executor {
    /// Cleans a file or folder item (T14 revalidation, T15 action).
    fn clean_file(&self, item: &PlannedItem, order: &Order<'_>) -> CleanOutcome;

    /// Bytes on disk a file item would take if it ran now, for a dry-run. `None`: what the
    /// preview showed still holds.
    fn simulated_bytes(&self, _item: &PlannedItem) -> Option<u64> {
        None
    }

    /// What the folders that the tool of a command item empties hold now and it must not delete. Asked right
    /// before the launch, with the cleanup mutex held (REQ-001 of the 0.8.1 review).
    fn kept_inside(&self, _item: &PlannedItem, _cancel: &CancelToken) -> Option<KeptInside> {
        None
    }

    /// Runs the command of a plan item (T16/T40), comparing the hash to the stored one.
    ///
    /// # Errors
    /// The command was not launched or failed to run.
    fn run_command(
        &self,
        command: &PlannedCommand,
        expect: &RunExpectation<'_>,
    ) -> Result<RunOutcome, CommandError>;
}

/// The real executor: revalidates each file item, sends it to the Recycle Bin or deletes it on
/// the revalidated handle, and runs commands through the verified [`Runner`].
pub struct SystemExecutor<'a> {
    /// Protected list, normalization and volume classes (production: `ProtectedSet::build_system()`,
    /// `SystemUpCase`, `SystemShortNames`, `SystemVolumes`).
    pub ctx: &'a Context<'a>,
    /// The Recycle Bin thread.
    pub recycler: &'a Recycler,
    /// The command runner; without one every command item is not launched.
    pub runner: Option<&'a Runner<'a>>,
}

impl Executor for SystemExecutor<'_> {
    fn clean_file(&self, item: &PlannedItem, order: &Order<'_>) -> CleanOutcome {
        let Some(identity) = item.identity else {
            return CleanOutcome::Skipped(crate::decide::SkipReason::IdentityChanged);
        };
        let expected = Expected {
            path: &item.path,
            rule_root: &item.rule_root,
            identity,
            is_link: item.is_link,
        };
        clean_item(self.ctx, &expected, order, self.recycler)
    }

    fn simulated_bytes(&self, item: &PlannedItem) -> Option<u64> {
        // Only what a rule keeps by age changes on its own between the preview and now.
        let keep = KeepRecent::of(decide::embedded_rule(&item.rule_id)?, SystemTime::now())?;
        walk_delete::simulated_bytes(self.ctx, Path::new(&item.path), Some(keep)).ok()
    }

    fn kept_inside(&self, item: &PlannedItem, cancel: &CancelToken) -> Option<KeptInside> {
        // The environment the tool runs with is taken from this one.
        kept_from_tool(
            self.ctx.protected,
            self.ctx.protected.exclusions(),
            (self.ctx.upcase, self.ctx.short),
            &ProcessEnv,
            (&item.rule_id, Path::new(&item.path)),
            &|| cancel.is_cancelled(),
        )
    }

    fn run_command(
        &self,
        command: &PlannedCommand,
        expect: &RunExpectation<'_>,
    ) -> Result<RunOutcome, CommandError> {
        match self.runner {
            Some(runner) => runner.run_expecting(&command.program, &command.argv, expect),
            None => Err(CommandError::Rejected(command.program.clone())),
        }
    }
}

/// The order that arrives from the UI. It has no field that holds a path, a pattern, a flag of
/// a rule or a command.
#[derive(Debug, Clone, Copy)]
pub struct ConfirmRequest<'a> {
    /// Id of the stored plan.
    pub plan_id: &'a str,
    /// Chosen candidates.
    pub candidate_ids: &'a [u32],
    /// Chosen candidates that go to permanent delete (REQ-050); a subset of `candidate_ids`.
    pub permanent_ids: &'a [u32],
    /// The backend set this after the native second confirmation of REQ-050 (T20).
    pub permanent_confirmed: bool,
    /// Report what would happen, change nothing and launch nothing (REQ-027).
    pub dry_run: bool,
    /// Unattended run: no permanent delete and no manual approval of a tool (REQ-067, REQ-076).
    pub unattended: bool,
}

/// Why the request is refused before anything runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectedRequest {
    /// No stored plan has that id (or it was already confirmed).
    UnknownPlan,
    /// A candidate id is not in the stored plan.
    UnknownCandidate(u32),
    /// A permanent id is not among the chosen candidates.
    PermanentNotSelected(u32),
    /// The seed does not offer permanent delete for that candidate (REQ-050).
    PermanentNotOffered(u32),
    /// An unattended run never deletes for good.
    PermanentInUnattended,
    /// No candidate was chosen.
    EmptySelection,
}

/// Why `confirm` did not run.
#[derive(Debug)]
pub enum ConfirmError {
    /// Refused: the order does not match the stored plan. Nothing was touched or logged.
    Rejected(RejectedRequest),
    /// Another cleanup holds the mutex (REQ-078). Nothing was touched or logged and the plan
    /// stays stored.
    Busy,
    /// The mutex could not be used.
    Lock(LockError),
}

/// Why the Recycle Bin was not emptied.
#[derive(Debug)]
pub enum EmptyBinError {
    /// The separate confirmation (REQ-029) was not given.
    NotConfirmed,
    /// Another cleanup holds the mutex.
    Busy,
    /// The letter is no longer the drive the user was asked about. Nothing was deleted.
    DriveChanged,
    /// The bin holds more than the user was shown, or it can no longer be read. Nothing was
    /// deleted.
    Grew,
    /// The mutex could not be used.
    Lock(LockError),
    /// The shell failed; `HRESULT`.
    Failed(i32),
}

/// What emptying the bin freed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptiedBin {
    /// Bytes that left the bin.
    pub bytes: u64,
    /// Items that left the bin.
    pub items: u64,
}

/// The engine: plans, mutex, log and executor.
pub struct Cleaner<'a> {
    /// Stored plans. Shared when the caller builds the engine with [`Cleaner::with_plans`].
    pub plans: Arc<PlanStore>,
    lock: &'a CleanupLock,
    log: &'a OpLog,
    executor: &'a dyn Executor,
}

impl<'a> Cleaner<'a> {
    /// An engine over the given mutex, log and executor.
    #[must_use]
    pub fn new(lock: &'a CleanupLock, log: &'a OpLog, executor: &'a dyn Executor) -> Self {
        Self::with_plans(lock, log, executor, Arc::new(PlanStore::new()))
    }

    /// An engine over a plan store that outlives it (the app builds an engine per command and
    /// keeps the plans between commands).
    #[must_use]
    pub fn with_plans(
        lock: &'a CleanupLock,
        log: &'a OpLog,
        executor: &'a dyn Executor,
        plans: Arc<PlanStore>,
    ) -> Self {
        Self {
            plans,
            lock,
            log,
            executor,
        }
    }

    fn validate(
        plan: &crate::plan::CleanupPlan,
        request: &ConfirmRequest<'_>,
    ) -> Result<(BTreeSet<u32>, BTreeSet<u32>), RejectedRequest> {
        let chosen: BTreeSet<u32> = request.candidate_ids.iter().copied().collect();
        if chosen.is_empty() {
            return Err(RejectedRequest::EmptySelection);
        }
        for id in &chosen {
            if plan.items.get(*id as usize).is_none() {
                return Err(RejectedRequest::UnknownCandidate(*id));
            }
        }
        let permanent: BTreeSet<u32> = request.permanent_ids.iter().copied().collect();
        for id in &permanent {
            if !chosen.contains(id) {
                return Err(RejectedRequest::PermanentNotSelected(*id));
            }
            if !plan
                .items
                .get(*id as usize)
                .is_some_and(|i| i.permanent_allowed)
            {
                return Err(RejectedRequest::PermanentNotOffered(*id));
            }
        }
        if request.unattended && !permanent.is_empty() {
            return Err(RejectedRequest::PermanentInUnattended);
        }
        Ok((chosen, permanent))
    }

    /// Runs (or, with `dry_run`, only reports) the chosen candidates of a stored plan.
    ///
    /// # Errors
    /// [`ConfirmError::Rejected`] when the order does not match the plan, [`ConfirmError::Busy`]
    /// when another cleanup is running, [`ConfirmError::Lock`] when the mutex fails.
    pub fn confirm(
        &self,
        request: &ConfirmRequest<'_>,
        cancel: &CancelToken,
    ) -> Result<CleanReport, ConfirmError> {
        self.confirm_observed(request, cancel, None, None, None, None)
    }

    /// [`Cleaner::confirm`], telling `observer` each item before it starts. The observer only
    /// looks: it cannot change the order, and an item that does not start is not told.
    ///
    /// # Errors
    /// As [`Cleaner::confirm`].
    pub fn confirm_observed(
        &self,
        request: &ConfirmRequest<'_>,
        cancel: &CancelToken,
        observer: Option<&dyn Fn(&ItemStart<'_>)>,
        sizer: Option<&SentSizer<'_>>,
        meter: Option<&FreeMeter<'_>>,
        live: Option<&ItemLive<'_>>,
    ) -> Result<CleanReport, ConfirmError> {
        let id = PlanId::from_ui(request.plan_id);
        let plan = self
            .plans
            .get(&id)
            .ok_or(ConfirmError::Rejected(RejectedRequest::UnknownPlan))?;
        let (chosen, permanent) = Self::validate(&plan, request).map_err(ConfirmError::Rejected)?;

        let guard = match self.lock.try_acquire().map_err(ConfirmError::Lock)? {
            TryAcquire::Acquired(g) => g,
            TryAcquire::Busy => return Err(ConfirmError::Busy),
        };
        // A real run consumes the plan; a dry-run leaves it for the real one.
        let plan = if request.dry_run {
            plan
        } else {
            self.plans
                .take(&id)
                .ok_or(ConfirmError::Rejected(RejectedRequest::UnknownPlan))?
        };

        let mut report = CleanReport {
            plan_id: id,
            dry_run: request.dry_run,
            items: Vec::new(),
            cancelled: false,
            lock_was_abandoned: guard.was_abandoned(),
            log_errors: 0,
        };
        if guard.was_abandoned() {
            self.write(
                &guard,
                &OpRecord::note(
                    "mutex_abandoned",
                    Some("the previous cleanup died without releasing the mutex".to_owned()),
                ),
                &mut report.log_errors,
            );
        }

        for item in plan.items.iter().filter(|i| chosen.contains(&i.id)) {
            let wants_permanent = permanent.contains(&item.id);
            let action = if wants_permanent {
                PlannedAction::PermanentDelete
            } else {
                item.default_action()
            };
            if cancel.is_cancelled() {
                report.cancelled = true;
                report
                    .items
                    .push(ItemReport::new(item, action, ItemResult::NotStarted));
                continue;
            }
            if let Some(observer) = observer {
                observer(&ItemStart {
                    done: report.items.len(),
                    total: chosen.len(),
                    item,
                    previous: report.items.last(),
                });
            }
            let measure = || {
                meter
                    .filter(|_| !request.dry_run)
                    .and_then(|free| free(&item.path))
            };
            let before = measure();
            let result = if request.dry_run {
                ItemResult::DryRun
            } else {
                self.execute(item, wants_permanent, request, cancel, live)
            };
            let mut line = ItemReport::new(item, action, result);
            if request.dry_run
                && let Some(bytes) = self.executor.simulated_bytes(item)
            {
                line.size_on_disk = line.size_on_disk.min(bytes);
            }
            let after = measure();
            line.disk_freed = before
                .zip(after)
                .map(|(before, after)| after.free.saturating_sub(before.free));
            line.bin_grew = before
                .and_then(|r| r.bin)
                .zip(after.and_then(|r| r.bin))
                .map(|(before, after)| after.saturating_sub(before));
            // Before the log line: the log, the result and the history say the same figure.
            if let ItemResult::ContentsMovedToRecycleBin { sent_paths, .. } = &line.result {
                line.measured_bytes = sizer
                    .and_then(|size| size(item.id, sent_paths))
                    .map(|sent| sent.min(item.size_on_disk));
            }
            self.write(
                &guard,
                &line.to_record(request.dry_run),
                &mut report.log_errors,
            );
            report.items.push(line);
        }
        if report.cancelled {
            let not_started = report
                .items
                .iter()
                .filter(|i| i.result == ItemResult::NotStarted)
                .count();
            let mut note = OpRecord::note("cancelled", Some(format!("not_started={not_started}")));
            note.dry_run = request.dry_run;
            self.write(&guard, &note, &mut report.log_errors);
        }
        Ok(report)
    }

    fn execute(
        &self,
        item: &PlannedItem,
        wants_permanent: bool,
        request: &ConfirmRequest<'_>,
        cancel: &CancelToken,
        live: Option<&ItemLive<'_>>,
    ) -> ItemResult {
        if let Some(command) = &item.command {
            if let Some(kept) = self.executor.kept_inside(item, cancel) {
                return if cancel.is_cancelled() {
                    ItemResult::from_command(Err(CommandError::Cancelled))
                } else {
                    ItemResult::from_kept_inside(kept)
                };
            }
            let told = live.map(|live| move |update: &LiveUpdate<'_>| live(item, update));
            let expect = RunExpectation {
                sha256: command.sha256.clone(),
                allow_manual_approval: !request.unattended,
                cancel: Some(cancel.clone()),
                live: told.as_ref().map(|told| told as &LiveSink<'_>),
            };
            return ItemResult::from_command(self.executor.run_command(command, &expect));
        }
        let order = Order {
            rule_id: &item.rule_id,
            requested: if wants_permanent {
                Requested::PermanentDelete
            } else {
                Requested::Recycle
            },
            permanent_confirmed: wants_permanent && request.permanent_confirmed,
        };
        ItemResult::from_clean(self.executor.clean_file(item, &order))
    }

    fn write(&self, guard: &CleanupGuard<'_>, record: &OpRecord, errors: &mut u32) {
        if self.log.append(guard, record).is_err() {
            *errors += 1;
        }
    }

    /// Empties the Recycle Bin of one drive as its own step with its own confirmation (REQ-029).
    /// It takes the cleanup mutex like any cleanup and logs the operation with its drive. With
    /// the mutex held, the drive must still be the one of `root` and hold no more than
    /// `confirmed`, the figures the user was shown and accepted (`None`: it was not confirmed).
    /// If the letter passed to another disk or something else went to the bin since the user was
    /// asked, nothing is deleted.
    ///
    /// # Errors
    /// [`EmptyBinError`].
    pub fn empty_recycle_bin(
        &self,
        bin: &dyn RecycleBin,
        root: &BinRoot,
        confirmed: Option<BinInfo>,
    ) -> Result<EmptiedBin, EmptyBinError> {
        let Some(shown) = confirmed else {
            return Err(EmptyBinError::NotConfirmed);
        };
        let guard = match self.lock.try_acquire().map_err(EmptyBinError::Lock)? {
            TryAcquire::Acquired(g) => g,
            TryAcquire::Busy => return Err(EmptyBinError::Busy),
        };
        let same_drive = || bin.serial(root.letter()) == Some(root.serial());
        if !same_drive() {
            return Err(EmptyBinError::DriveChanged);
        }
        let before = match bin.query(root) {
            Ok(now) if now.items <= shown.items && now.bytes <= shown.bytes => now,
            _ => return Err(EmptyBinError::Grew),
        };
        // The shell answers with an error when there is nothing to empty.
        if before.items == 0 {
            return Ok(EmptiedBin { bytes: 0, items: 0 });
        }
        // Reading a big bin takes a while: the drive is checked again right before.
        if !same_drive() {
            return Err(EmptyBinError::DriveChanged);
        }
        let outcome = bin.empty(root);
        // What is still there (a file in use) was not deleted.
        let left = bin.query(root).ok();
        let gone =
            |of: fn(&BinInfo) -> u64| of(&before).saturating_sub(left.as_ref().map_or(0, of));
        let (bytes, items) = match (&outcome, left) {
            // It failed and what is left is not known: nothing can be said to be gone.
            (Err(_), None) => (0, 0),
            _ => (gone(|b| b.bytes), gone(|b| b.items)),
        };
        let mut record = OpRecord::note("emptied", Some(format!("items={items}")));
        record.action = OpAction::EmptyRecycleBin;
        record.path = root.path();
        record.size = bytes;
        if let Err(code) = outcome {
            record.result = "failed".to_owned();
            record.detail = Some(format!("items={items} hresult={code}"));
        }
        let mut ignored = 0;
        self.write(&guard, &record, &mut ignored);
        outcome
            .map(|()| EmptiedBin { bytes, items })
            .map_err(EmptyBinError::Failed)
    }
}
