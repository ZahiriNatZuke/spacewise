//! Wiring of the cleaning engine (T17, T40) into the app (T20).
//!
//! The engine borrows its mutex, log and executor, so the app builds a [`Cleaner`] per command
//! over the parts a [`CleanupBackend`] hands out, sharing the stored plans through an `Arc`.
//! [`SystemBackend`] is the production wiring (real Recycle Bin, real signature checks, the
//! per-user mutex); the tests inject a double that touches nothing real.

use std::path::{Path, PathBuf};

use spacewise_cleaner::child_env::HostEnv;
use spacewise_cleaner::command::{
    CommandError, Preview, Resolver, RunConfig, Runner, ToolVerifier,
};
use spacewise_cleaner::delete::CleanOutcome;
use spacewise_cleaner::engine::{Executor, SystemExecutor};
use spacewise_cleaner::lock::CleanupLock;
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::recycle::Recycler;
use spacewise_cleaner::recycle_bin::{RecycleBin, SystemRecycleBin};
use spacewise_cleaner::revalidate::{
    ConfirmedRemovable, Context, RemovableGrant, SystemRemovable, SystemVolumes, VolumeProbe,
};
use spacewise_cleaner::verify::acl::AclCheck;
use spacewise_cleaner::verify::approvals::ApprovalStore;
use spacewise_cleaner::verify::known::KnownTools;
use spacewise_cleaner::verify::{Verifier, WinTrust};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::protected::ProtectedSet;

/// What the cleanup commands need from the machine.
pub trait CleanupBackend: Send + Sync {
    /// The per-user cleanup mutex (REQ-078).
    ///
    /// # Errors
    /// The mutex could not be opened.
    fn lock(&self) -> Result<&CleanupLock, String>;

    /// The operations log (REQ-034).
    fn oplog(&self) -> &OpLog;

    /// Manual approvals of tools in «versión desconocida» (REQ-076).
    fn approvals(&self) -> &ApprovalStore;

    /// The Recycle Bin (REQ-029).
    fn recycle_bin(&self) -> &dyn RecycleBin;

    /// What the preview shows for a command (REQ-024, REQ-076). Manual mode: the approvals are
    /// consulted.
    ///
    /// # Errors
    /// The program is not allowed or an argument is invalid.
    fn preview_command(&self, program: &str, argv: &[String]) -> Result<Preview, CommandError>;

    /// Runs `body` with the executor that really cleans.
    ///
    /// # Errors
    /// The executor could not be built (for instance the Recycle Bin thread did not start).
    fn with_executor(&self, body: &mut dyn FnMut(&dyn Executor)) -> Result<(), String>;

    /// Runs `body` with what sends single items to the Recycle Bin outside a plan (expert mode
    /// and duplicates, REQ-091, REQ-096): a revalidation context over `protected` and the
    /// Recycle Bin thread. The real machine in every backend: the order is refused before this
    /// when it is not allowed.
    ///
    /// # Errors
    /// The Recycle Bin thread did not start.
    fn with_manual(
        &self,
        protected: &ProtectedSet,
        body: &mut dyn FnMut(&Context<'_>, &Recycler),
    ) -> Result<(), String> {
        let ctx = Context {
            protected,
            upcase: &SystemUpCase,
            short: &SystemShortNames,
            volumes: &SystemVolumes,
        };
        let recycler = Recycler::start().map_err(|e| format!("papelera: {e}"))?;
        body(&ctx, &recycler);
        Ok(())
    }

    /// Like [`Self::with_executor`], with the one removable drive the user confirmed by name
    /// cleanable while it is still the drive of the preview (REQ-098). Doubles that do not model
    /// volumes keep their own executor.
    ///
    /// # Errors
    /// As [`Self::with_executor`].
    fn with_removable_executor(
        &self,
        _grant: RemovableGrant,
        body: &mut dyn FnMut(&dyn Executor),
    ) -> Result<(), String> {
        self.with_executor(body)
    }
}

/// The real machine.
pub struct SystemBackend {
    lock: Result<CleanupLock, String>,
    oplog: OpLog,
    approvals: ApprovalStore,
    bin: SystemRecycleBin,
    /// `settings.json`: the user's exclusions are read from it right before each cleanup.
    settings_file: PathBuf,
}

impl SystemBackend {
    /// Production wiring over the data folder (`%LOCALAPPDATA%\Spacewise`).
    #[must_use]
    pub fn new(data_root: &Path) -> Self {
        Self::with_lock(
            data_root,
            CleanupLock::for_current_user().map_err(|e| e.to_string()),
        )
    }

    /// Same, with a mutex of its own name: tests never share the user's real one, which the
    /// installed app and every other test would hold too.
    #[cfg(test)]
    pub fn with_lock_name(data_root: &Path, name: &str) -> Self {
        Self::with_lock(
            data_root,
            CleanupLock::with_name(name).map_err(|e| e.to_string()),
        )
    }

    fn with_lock(data_root: &Path, lock: Result<CleanupLock, String>) -> Self {
        Self {
            lock,
            oplog: OpLog::new(data_root.join("operations")),
            approvals: ApprovalStore::at(data_root.join("approved-tools.txt")),
            bin: SystemRecycleBin,
            settings_file: data_root.join("settings.json"),
        }
    }
}

impl CleanupBackend for SystemBackend {
    fn lock(&self) -> Result<&CleanupLock, String> {
        self.lock.as_ref().map_err(Clone::clone)
    }

    fn oplog(&self) -> &OpLog {
        &self.oplog
    }

    fn approvals(&self) -> &ApprovalStore {
        &self.approvals
    }

    fn recycle_bin(&self) -> &dyn RecycleBin {
        &self.bin
    }

    fn preview_command(&self, program: &str, argv: &[String]) -> Result<Preview, CommandError> {
        let host = HostEnv::from_process();
        let verifier = Verifier::new(KnownTools::embedded(), &WinTrust, &AclCheck)
            .with_approvals(&self.approvals);
        let runner = Runner::new(
            &host,
            Resolver::from_host(&host),
            &verifier as &dyn ToolVerifier,
            RunConfig::default(),
        );
        runner.preview(program, argv)
    }

    fn with_executor(&self, body: &mut dyn FnMut(&dyn Executor)) -> Result<(), String> {
        self.run_executor(&SystemVolumes, body)
    }

    fn with_removable_executor(
        &self,
        grant: RemovableGrant,
        body: &mut dyn FnMut(&dyn Executor),
    ) -> Result<(), String> {
        let volumes = ConfirmedRemovable {
            inner: &SystemVolumes,
            probe: &SystemRemovable,
            grant,
        };
        self.run_executor(&volumes, body)
    }
}

impl SystemBackend {
    fn run_executor(
        &self,
        volumes: &dyn VolumeProbe,
        body: &mut dyn FnMut(&dyn Executor),
    ) -> Result<(), String> {
        // REQ-097: the user's exclusions are layered on the protected list, so the revalidation and
        // the folder walks keep excluded entries too. If they cannot be read, nothing is cleaned.
        let exclusions = spacewise_rules::exclusions::system_from_settings(&self.settings_file)
            .map_err(|e| format!("no se pudieron leer las exclusiones: {e}"))?;
        let protected = crate::logging::system_protected_set().with_exclusions(exclusions);
        let ctx = Context {
            protected: &protected,
            upcase: &SystemUpCase,
            short: &SystemShortNames,
            volumes,
        };
        let recycler = Recycler::start().map_err(|e| format!("papelera: {e}"))?;
        let host = HostEnv::from_process();
        let verifier = Verifier::new(KnownTools::embedded(), &WinTrust, &AclCheck)
            .with_approvals(&self.approvals);
        let runner = Runner::new(
            &host,
            Resolver::from_host(&host),
            &verifier as &dyn ToolVerifier,
            RunConfig::default(),
        );
        let executor = SystemExecutor {
            ctx: &ctx,
            recycler: &recycler,
            runner: Some(&runner),
        };
        body(&executor);
        Ok(())
    }
}

/// An executor that does nothing: emptying the Recycle Bin needs an engine for its mutex and
/// log but never cleans an item.
pub struct NoExecutor;

impl Executor for NoExecutor {
    fn clean_file(
        &self,
        _item: &spacewise_cleaner::plan::PlannedItem,
        _order: &spacewise_cleaner::decide::Order<'_>,
    ) -> CleanOutcome {
        CleanOutcome::Skipped(spacewise_cleaner::decide::SkipReason::Vanished)
    }

    fn run_command(
        &self,
        command: &spacewise_cleaner::plan::PlannedCommand,
        _expect: &spacewise_cleaner::command::RunExpectation,
    ) -> Result<spacewise_cleaner::command::RunOutcome, CommandError> {
        Err(CommandError::Rejected(command.program.clone()))
    }
}
