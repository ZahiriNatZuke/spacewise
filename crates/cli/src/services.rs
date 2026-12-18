//! What a cleaning run needs, in one place: the injected data root, mutex, operations log,
//! executor, rules environment and notifier. Production builds it in [`with_system`]; the tests
//! build it on a `TempDir` with doubles.

use std::path::PathBuf;
use std::sync::OnceLock;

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

use spacewise_cleaner::language::Language;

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
    /// Language of the toast text: the one saved in the app's settings (same data folder).
    pub language: Language,
}

/// Whether this CLI runs from the registered installation (REQ-079), decided once. Everything
/// that depends on it (the DLL search, `cli-running`, the refusal of `tasks`) reads this one
/// answer. It fails to the safe side: anything that is not an exact match is portable.
pub fn is_installed() -> bool {
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    *INSTALLED.get_or_init(|| {
        std::env::current_exe().is_ok_and(|exe| spacewise_cleaner::data_dir::is_installed(&exe))
    })
}

/// This executable sits on a fixed drive (not USB, not a card, not a share), read now: a portable
/// copy runs scheduled tasks only from there (REQ-100).
#[must_use]
pub fn on_fixed_drive() -> bool {
    use spacewise_cleaner::revalidate::{SystemVolumes, VolumeProbe};
    use spacewise_scanner::volumes::VolumeClass;
    std::env::current_exe().is_ok_and(|exe| {
        let text = exe.to_string_lossy();
        let text = text.trim_start_matches(r"\\?\");
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
                SystemVolumes.class(letter.to_ascii_uppercase()) == Some(VolumeClass::Fixed)
            }
            _ => false,
        }
    })
}

/// The data folder of the running user, decided once with the same function as the app:
/// `%LOCALAPPDATA%\Spacewise` or, with a `portable` file next to the .exe, `data\` there.
///
/// # Errors
/// `LOCALAPPDATA` is not set, or the portable `data\` cannot be trusted (`DataDirUnavailable`;
/// there is no fallback to `%LOCALAPPDATA%`).
pub fn system_data_env() -> Result<CleanEnv, String> {
    static DATA: OnceLock<Result<CleanEnv, String>> = OnceLock::new();
    DATA.get_or_init(resolve_data_env).clone()
}

fn resolve_data_env() -> Result<CleanEnv, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "LOCALAPPDATA is not set".to_owned())?;
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this executable: {e}"))?;
    let exe_dir = exe
        .parent()
        .ok_or_else(|| "the executable has no folder".to_owned())?;
    let resolved =
        spacewise_cleaner::data_dir::resolve(exe_dir, &local).map_err(|e| e.to_string())?;
    Ok(CleanEnv::new(resolved.root))
}

/// Builds the production services and runs `f` with them.
///
/// # Errors
/// A piece could not be set up (data folder, mutex, Recycle Bin thread).
pub fn with_system<R>(f: impl FnOnce(&Services<'_>) -> R) -> Result<R, String> {
    let data = system_data_env()?;
    let lock = CleanupLock::for_current_user().map_err(|e| e.to_string())?;
    let log = OpLog::new(data.operations_dir());
    let settings_file = data.data_root().join("settings.json");
    let rules = RuleEnv::system(&settings_file)?;
    // REQ-097: excluded paths are kept by the revalidation and the folder walks too.
    let protected = crate::plan::system_protected_set().with_exclusions(rules.exclusions.clone());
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
        // Windows ends the task at 2 h (`EXECUTION_TIME_LIMIT`): a tool must end before, so the
        // result is still written.
        RunConfig {
            max_time: std::time::Duration::from_secs(90 * 60),
            ..RunConfig::default()
        },
    );
    let executor = SystemExecutor {
        ctx: &ctx,
        recycler: &recycler,
        runner: Some(&runner),
    };
    let notifier = ToastNotifier;
    let language = Language::from_settings_or_system(&settings_file);
    Ok(f(&Services {
        data: &data,
        lock: &lock,
        log: &log,
        executor: &executor,
        runner: Some(&runner),
        rules: &rules,
        notifier: &notifier,
        language,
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
