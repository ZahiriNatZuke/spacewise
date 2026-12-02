//! What a cleaning run needs, in one place: the injected data root, mutex, operations log,
//! executor, rules environment and notifier. Production builds it in [`with_system`]; the tests
//! build it on a `TempDir` with doubles.

use std::path::PathBuf;

use spacewise_cleaner::child_env::HostEnv;
use spacewise_cleaner::command::{RunConfig, Runner};
use spacewise_cleaner::engine::{Executor, SystemExecutor};
use spacewise_cleaner::env::CleanEnv;
use spacewise_cleaner::lock::CleanupLock;
use spacewise_cleaner::oplog::OpLog;
use spacewise_cleaner::recycle::Recycler;
use spacewise_cleaner::revalidate::{Context, SystemVolumes};
use spacewise_cleaner::verify::acl::AclCheck;
use spacewise_cleaner::verify::known::KnownTools;
use spacewise_cleaner::verify::{Verifier, WinTrust};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::protected::ProtectedSet;

use crate::notify::{Notifier, ToastNotifier};
use crate::plan::RuleEnv;

/// Everything `clean` and a scheduled run use.
pub struct Services<'a> {
    /// Data root (`%LOCALAPPDATA%\Spacewise`).
    pub data: &'a CleanEnv,
    /// Cleanup mutex (REQ-078).
    pub lock: &'a CleanupLock,
    /// Operations log (REQ-034).
    pub log: &'a OpLog,
    /// Does the work on each item.
    pub executor: &'a dyn Executor,
    /// Command runner, for planning and previews.
    pub runner: Option<&'a Runner<'a>>,
    /// Environment of the rules.
    pub rules: &'a RuleEnv,
    /// Shows the summary of a scheduled run.
    pub notifier: &'a dyn Notifier,
}

/// `%LOCALAPPDATA%\Spacewise` of the running user.
///
/// # Errors
/// `LOCALAPPDATA` is not set.
pub fn system_data_env() -> Result<CleanEnv, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "LOCALAPPDATA is not set".to_owned())?;
    Ok(CleanEnv::in_local_app_data(&local))
}

/// Builds the production services and runs `f` with them.
///
/// # Errors
/// A piece could not be set up (data folder, mutex, Recycle Bin thread).
pub fn with_system<R>(f: impl FnOnce(&Services<'_>) -> R) -> Result<R, String> {
    let data = system_data_env()?;
    let lock = CleanupLock::for_current_user().map_err(|e| e.to_string())?;
    let log = OpLog::new(data.operations_dir());
    let protected = ProtectedSet::build_system();
    let ctx = Context {
        protected: &protected,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: &SystemVolumes,
    };
    let recycler =
        Recycler::start().map_err(|e| format!("cannot start the Recycle Bin worker: {e}"))?;
    let host = HostEnv::from_process();
    // No `with_approvals`: an unattended run never accepts a manual approval (REQ-076).
    let verifier = Verifier::new(KnownTools::embedded(), &WinTrust, &AclCheck);
    let runner = Runner::new(
        &host,
        spacewise_cleaner::command::Resolver::from_host(&host),
        &verifier,
        RunConfig::default(),
    );
    let executor = SystemExecutor {
        ctx: &ctx,
        recycler: &recycler,
        runner: Some(&runner),
    };
    let rules = RuleEnv::system();
    let notifier = ToastNotifier;
    Ok(f(&Services {
        data: &data,
        lock: &lock,
        log: &log,
        executor: &executor,
        runner: Some(&runner),
        rules: &rules,
        notifier: &notifier,
    }))
}

/// Builds the production command runner and runs `f` with it (for `plan`, which needs no mutex,
/// log or Recycle Bin worker).
pub fn with_runner<R>(f: impl FnOnce(&Runner<'_>) -> R) -> R {
    let host = HostEnv::from_process();
    let verifier = Verifier::new(KnownTools::embedded(), &WinTrust, &AclCheck);
    let runner = Runner::new(
        &host,
        spacewise_cleaner::command::Resolver::from_host(&host),
        &verifier,
        RunConfig::default(),
    );
    f(&runner)
}
