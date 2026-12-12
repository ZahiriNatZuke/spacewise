//! Running the rules with `requires_admin` (REQ-093).
//!
//! The order carries a rule id and nothing else. The action comes from the compiled table
//! ([`spacewise_rules::elevated`]), the paths from the embedded seed, and the folders they are
//! relative to from places only an administrator can write ([`Folders`]).
//!
//! When the helper deletes by itself, each folder goes through the same gates as in the app: the
//! protected list (with the exact exception of that rule), the revalidation of REQ-031 and the
//! handle-based deletion that never follows a link. On top of that, no folder on the way from
//! the drive to the item may be a link: the helper has more rights than whoever could have put
//! one there.

use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use spacewise_cleaner::decide::{Decision, Refusal, SkipReason};
use spacewise_cleaner::delete::{DeleteOutcome, Target, delete_permanently};
use spacewise_cleaner::revalidate::{
    Context, Expected, OpenMode, SystemVolumes, VolumeProbe, identify, revalidate,
};
use spacewise_rules::detect::RealProbe;
use spacewise_rules::elevated::{self, ElevatedAction};
use spacewise_rules::ffi::system::{RegistrySyncRoots, SystemShortNames, SystemUpCase};
use spacewise_rules::load::load_embedded;
use spacewise_rules::matcher::{PatternMatcher, component_matches};
use spacewise_rules::model::Rule;
use spacewise_rules::normalize::{UpCase, normalize};
use spacewise_rules::protected::{MapEnv, ProtectedSet, SyncRootSource};
use spacewise_rules::resolve::{MarkerSettings, Resolver};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::progress::{NoProgress, SystemClock};
use spacewise_scanner::reparse::ATTR_REPARSE_POINT;
use spacewise_scanner::tree::{ROOT, Tree};
use spacewise_scanner::walk::{ScanConfig, scan};

use crate::ffi::process::random_u128;
use crate::ffi::system::{self, CleanupProfile, Folders, PrivateTemp};
use crate::protocol::{Outcome, RuleReport};

const ERROR_SHARING_VIOLATION: i32 = 32;

/// An official Windows tool. Its command line is compiled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// The `Delete-DeliveryOptimizationCache` cmdlet.
    DeliveryOptimization,
    /// `DISM /StartComponentCleanup`.
    ComponentCleanup,
    /// `powercfg /h off`.
    HibernateOff,
    /// The disk cleanup of Windows, only for its previous installations.
    PreviousWindows,
}

/// What changes the system outside the folders of the rules. Tests inject another.
pub trait Tools {
    /// Stops the Windows Update service; whether it was running.
    ///
    /// # Errors
    /// It cannot be stopped.
    fn stop_update_service(&self) -> io::Result<bool>;
    /// Starts it again.
    ///
    /// # Errors
    /// It cannot be started.
    fn start_update_service(&self) -> io::Result<()>;
    /// Runs a tool to its end; an error carries its exit code when it has one.
    ///
    /// # Errors
    /// It could not start, took too long or ended badly.
    fn run(&self, tool: Tool) -> io::Result<()>;
    /// Creates an empty file that only an administrator can delete.
    ///
    /// # Errors
    /// The Win32 error.
    fn create_guard(&self, path: &Path) -> io::Result<()>;
    /// Compacts a virtual disk.
    ///
    /// # Errors
    /// The Win32 error.
    fn compact(&self, disk: &Path) -> io::Result<()>;
    /// Free bytes of the system drive.
    ///
    /// # Errors
    /// The Win32 error.
    fn free_bytes(&self) -> io::Result<u64>;
}

/// The computer the rules run on.
pub struct Machine<'a> {
    pub env: &'a MapEnv,
    pub sync: &'a dyn SyncRootSource,
    pub volumes: &'a dyn VolumeProbe,
    pub tools: &'a dyn Tools,
}

/// Runs a rule on this computer.
#[must_use]
pub fn run_on_system(rule_id: &str) -> RuleReport {
    let folders = match Folders::read() {
        Ok(f) => f,
        Err(e) => return RuleReport::failure(&e),
    };
    let machine = Machine {
        env: &environment(&folders),
        sync: &RegistrySyncRoots,
        volumes: &SystemVolumes,
        tools: &SystemTools { folders: &folders },
    };
    run(rule_id, &machine)
}

/// The variables the seed and the protected list use, from trustworthy folders.
#[must_use]
pub fn environment(f: &Folders) -> MapEnv {
    let local = format!(r"{}\AppData\Local", f.profile);
    let roaming = format!(r"{}\AppData\Roaming", f.profile);
    MapEnv::new(&[
        ("SystemRoot", &f.windows),
        ("SystemDrive", drive(&f.windows)),
        ("ProgramData", &f.program_data),
        ("ProgramFiles", &f.program_files),
        ("ProgramW6432", &f.program_files),
        ("ProgramFiles(x86)", &f.program_files_x86),
        ("USERPROFILE", &f.profile),
        ("LOCALAPPDATA", &local),
        ("APPDATA", &roaming),
    ])
}

/// `C:` of `C:\Windows`.
fn drive(path: &str) -> &str {
    path.get(..2).unwrap_or(path)
}

/// Runs a rule.
#[must_use]
pub fn run(rule_id: &str, machine: &Machine<'_>) -> RuleReport {
    let Some(action) = elevated::action(rule_id) else {
        return RuleReport::new(Outcome::Failed);
    };
    let Ok(rules) = load_embedded() else {
        return RuleReport::new(Outcome::Failed);
    };
    let Some(rule) = rules.active().find(|r| r.id == rule_id && r.requires_admin) else {
        return RuleReport::new(Outcome::Failed);
    };
    match action {
        ElevatedAction::DeleteContents => delete(rule, machine),
        ElevatedAction::UpdateCache => {
            with_update_service_stopped(machine, || delete(rule, machine))
        }
        ElevatedAction::CompactVirtualDisks => compact(rule, machine),
        ElevatedAction::DeliveryOptimization => official(machine, Tool::DeliveryOptimization),
        ElevatedAction::ComponentCleanup => official(machine, Tool::ComponentCleanup),
        ElevatedAction::HibernateOff => {
            if targets(rule, machine, true).is_empty() {
                return RuleReport::new(Outcome::Nothing);
            }
            official(machine, Tool::HibernateOff)
        }
        ElevatedAction::PreviousWindows => {
            if targets(rule, machine, true).is_empty() {
                return RuleReport::new(Outcome::Nothing);
            }
            let mut report = official(machine, Tool::PreviousWindows);
            // The disk cleanup says it went well even when something stays.
            if report.outcome == Outcome::Done && !targets(rule, machine, true).is_empty() {
                report.outcome = Outcome::Partial;
            }
            report
        }
    }
}

/// Runs an official tool; what it frees is seen in the free space of the drive.
fn official(machine: &Machine<'_>, tool: Tool) -> RuleReport {
    let before = machine.tools.free_bytes().ok();
    if let Err(e) = machine.tools.run(tool) {
        return RuleReport::failure(&e);
    }
    let after = machine.tools.free_bytes().ok();
    RuleReport {
        freed_bytes: after
            .zip(before)
            .map_or(0, |(after, before)| after.saturating_sub(before)),
        ..RuleReport::new(Outcome::Done)
    }
}

/// Runs `f` with the Windows Update service stopped. It starts again whatever happens in `f`,
/// but only if it was running.
fn with_update_service_stopped(
    machine: &Machine<'_>,
    f: impl FnOnce() -> RuleReport,
) -> RuleReport {
    struct Restart<'a>(&'a dyn Tools);
    impl Drop for Restart<'_> {
        fn drop(&mut self) {
            // Windows starts this service on demand, so a failure here is not lost.
            let _ = self.0.start_update_service();
        }
    }
    // Armed before stopping: a stop that times out may still take effect later.
    let restart = Restart(machine.tools);
    match machine.tools.stop_update_service() {
        Ok(was_running) => {
            let report = f();
            if !was_running {
                std::mem::forget(restart);
            }
            report
        }
        Err(e) => RuleReport::failure(&e),
    }
}

/// The files and folders a rule designates now. Nothing in a path, from the drive down, may be
/// a link. With `show_only` the protected list does not filter: only for actions that delete
/// nothing by themselves.
fn targets(rule: &Rule, machine: &Machine<'_>, show_only: bool) -> Vec<PathBuf> {
    let protected = protected_set(rule, machine);
    let probe = RealProbe;
    let settings = MarkerSettings::new();
    let resolver = Resolver::with_normalizers(
        machine.env,
        &protected,
        &probe,
        &settings,
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
    );
    let mut out = Vec::new();
    for pattern in rule
        .path_patterns
        .iter()
        .flat_map(|p| resolver.expand_drives(p))
    {
        let matcher = if show_only {
            resolver.resolve_display_only(&pattern)
        } else {
            resolver.resolve(&pattern)
        };
        let Ok(matcher) = matcher else { continue };
        // What is in the folder of the user is cleaned by the app, without admin.
        if !show_only && resolver.in_profile(matcher.root().as_str()) {
            continue;
        }
        out.extend(expand(&matcher));
    }
    out.retain(|p| no_links(p));
    out
}

fn protected_set(rule: &Rule, machine: &Machine<'_>) -> ProtectedSet {
    ProtectedSet::build_for_elevated_rule(
        machine.env,
        machine.sync,
        Box::new(SystemUpCase),
        Box::new(SystemShortNames),
        &rule.id,
    )
}

/// The existing paths a pattern designates.
fn expand(matcher: &PatternMatcher) -> Vec<PathBuf> {
    let mut found = vec![PathBuf::from(matcher.root().as_str())];
    for component in matcher.rest() {
        found = found
            .iter()
            .filter(|dir| !is_link(dir))
            .filter_map(|dir| fs::read_dir(dir).ok())
            .flat_map(|entries| entries.filter_map(Result::ok))
            .filter(|e| {
                let name = e.file_name();
                component_matches(component, &SystemUpCase.upper(&name.to_string_lossy()))
            })
            .map(|e| e.path())
            .collect();
    }
    // Only «not found» means it is not there: the hibernation file, for one, cannot be read.
    found.retain(
        |p| !matches!(fs::symlink_metadata(p), Err(e) if e.kind() == io::ErrorKind::NotFound),
    );
    found
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).map_or(true, |m| m.file_attributes() & ATTR_REPARSE_POINT != 0)
}

/// Neither the path nor any folder above it is a link.
fn no_links(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .filter(|p| p.parent().is_some())
        .all(|p| !is_link(p))
        && fs::symlink_metadata(path)
            .map_or(true, |m| m.file_attributes() & ATTR_REPARSE_POINT == 0)
}

/// First part of the name of the guards.
const GUARD: &str = "spacewise-keep-";

/// Puts a guard in a folder that is going to be emptied: an empty file that only an
/// administrator can delete, and that stays. Some of these folders can be written by anybody
/// (`C:\Windows\Temp`), and an empty folder can be turned into a link by whoever can write in
/// it: what the system wrote there later would end up where they chose. `None` when there is
/// nothing to clean besides an older guard.
fn guard(folder: &Path, tools: &dyn Tools) -> io::Result<Option<PathBuf>> {
    let mut entries = fs::read_dir(folder)?;
    let only_guards = entries.all(|e| {
        e.is_ok_and(|e| {
            e.file_name().to_string_lossy().starts_with(GUARD)
                && e.metadata().is_ok_and(|m| m.is_file() && m.len() == 0)
        })
    });
    if only_guards {
        return Ok(None);
    }
    let path = folder.join(format!("{GUARD}{:032x}", random_u128()?));
    tools.create_guard(&path)?;
    Ok(Some(path))
}

/// Empties the folders of a rule, or deletes its files.
fn delete(rule: &Rule, machine: &Machine<'_>) -> RuleReport {
    let mut total = RuleReport::new(Outcome::Nothing);
    let mut protected = protected_set(rule, machine);
    let mut work = Vec::new();
    for path in targets(rule, machine, false) {
        let guard = if path.is_dir() {
            match guard(&path, machine.tools) {
                Ok(Some(guard)) => {
                    protected.protect(&guard.to_string_lossy());
                    Some(guard)
                }
                Ok(None) => continue,
                Err(e) => {
                    total.failed += 1;
                    total.code = total.code.or(e.raw_os_error());
                    continue;
                }
            }
        } else {
            None
        };
        work.push((path, guard));
    }
    let ctx = Context {
        protected: &protected,
        upcase: &SystemUpCase,
        short: &SystemShortNames,
        volumes: machine.volumes,
    };
    for (path, guard) in work {
        let before = measure(&path);
        let mut one = RuleReport::new(Outcome::Nothing);
        delete_one(&ctx, &path, &mut one);
        if let Some(guard) = guard {
            // The guard is ours: it is not something of the rule that stayed.
            one.kept = one.kept.saturating_sub(1);
            if one.deleted == 0 {
                let _ = fs::remove_file(guard);
            }
        }
        total.deleted += one.deleted;
        total.kept += one.kept;
        total.failed += one.failed;
        total.code = total.code.or(one.code);
        total.freed_bytes += before.saturating_sub(measure(&path));
    }
    total.outcome = match (total.deleted, total.kept + total.failed) {
        (0, 0) => Outcome::Nothing,
        (0, _) if total.code == Some(ERROR_SHARING_VIOLATION) => Outcome::InUse,
        (0, _) if total.failed > 0 => Outcome::Failed,
        (_, 0) => Outcome::Done,
        _ => Outcome::Partial,
    };
    total
}

fn delete_one(ctx: &Context<'_>, path: &Path, total: &mut RuleReport) {
    let fail = |total: &mut RuleReport, code: Option<i32>| {
        total.failed += 1;
        total.code = total.code.or(code);
    };
    let identity = match identify(path) {
        Ok(i) => i,
        Err(e) => return fail(total, e.raw_os_error()),
    };
    let text = path.to_string_lossy();
    let expected = Expected {
        path: &text,
        rule_root: &text,
        identity,
        is_link: false,
    };
    let item = match revalidate(ctx, &expected, OpenMode::ForDelete) {
        Ok(item) => item,
        Err(Refusal::Skip(SkipReason::Vanished)) => return,
        Err(Refusal::Skip(SkipReason::InUse)) => {
            return fail(total, Some(ERROR_SHARING_VIOLATION));
        }
        Err(Refusal::Skip(SkipReason::OpenFailed(code))) => return fail(total, Some(code)),
        Err(_) => return fail(total, None),
    };
    // The path the handle really has is the one asked for: no link got in meanwhile.
    if normalize(&text, ctx.upcase, ctx.short).as_ref() != Ok(item.normalized()) {
        return fail(total, None);
    }
    let target = match Target::from_revalidated(item) {
        Ok(t) => t,
        Err(e) => return fail(total, e.raw_os_error()),
    };
    match delete_permanently(ctx, Decision::PermanentDelete, target, true) {
        DeleteOutcome::Deleted { entries } => total.deleted += entries,
        DeleteOutcome::Partial(r) => {
            total.deleted += r.deleted;
            total.kept += r.kept_cloud + r.kept_protected;
            total.failed += r.failed;
            total.code = total.code.or(r.first_error);
        }
        DeleteOutcome::Failed(code) => fail(total, Some(code)),
        DeleteOutcome::Cloud | DeleteOutcome::Rejected => total.kept += 1,
    }
}

/// Bytes on disk of a file or a folder; 0 when it is not there.
fn measure(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let config = ScanConfig {
        threads: Some(2),
        resolve_reparse_targets: false,
        ..ScanConfig::default()
    };
    scan(
        path,
        &config,
        &CancelToken::new(),
        &NoProgress,
        &SystemClock::new(),
    )
    .map_or(0, |s| Tree::from_scan(s).on_disk(ROOT))
}

/// Compacts the virtual disks of a rule, each on its own: one in use does not stop the others.
fn compact(rule: &Rule, machine: &Machine<'_>) -> RuleReport {
    let mut total = RuleReport::new(Outcome::Nothing);
    let (mut done, mut busy) = (0u64, 0u64);
    for disk in targets(rule, machine, true) {
        let before = measure(&disk);
        match machine.tools.compact(&disk) {
            Ok(()) => {
                done += 1;
                total.freed_bytes += before.saturating_sub(measure(&disk));
            }
            Err(e) => {
                busy += u64::from(e.raw_os_error() == Some(ERROR_SHARING_VIOLATION));
                total.failed += 1;
                total.code = total.code.or(e.raw_os_error());
            }
        }
    }
    total.outcome = match (done, total.failed) {
        (0, 0) => Outcome::Nothing,
        (0, failed) if failed == busy => Outcome::InUse,
        (0, _) => Outcome::Failed,
        (_, 0) if total.freed_bytes == 0 => Outcome::Nothing,
        (_, 0) => Outcome::Done,
        _ => Outcome::Partial,
    };
    total
}

/// The tools of this Windows.
struct SystemTools<'a> {
    folders: &'a Folders,
}

impl Tools for SystemTools<'_> {
    fn stop_update_service(&self) -> io::Result<bool> {
        system::stop_update_service()
    }

    fn start_update_service(&self) -> io::Result<()> {
        system::start_update_service()
    }

    fn run(&self, tool: Tool) -> io::Result<()> {
        const MINUTE: Duration = Duration::from_secs(60);
        let (exe, args, limit) = command_of(tool);
        let exe = system::in_system32(self.folders, exe);
        let cleanup = if tool == Tool::PreviousWindows {
            Some(CleanupProfile::previous_windows()?)
        } else {
            None
        };
        let args: Vec<String> = match &cleanup {
            Some(c) => vec![format!("/sagerun:{}", c.number)],
            None => args.iter().map(|a| (*a).to_owned()).collect(),
        };
        launch(self.folders, &exe, &args, limit * MINUTE)
    }

    fn create_guard(&self, path: &Path) -> io::Result<()> {
        system::create_admin_file(path)
    }

    fn compact(&self, disk: &Path) -> io::Result<()> {
        system::compact_virtual_disk(disk)
    }

    fn free_bytes(&self) -> io::Result<u64> {
        system::free_bytes(&format!(r"{}\", drive(&self.folders.windows)))
    }
}

/// PowerShell looks for modules in the documents of the user first: the script leaves only the
/// folder of Windows and names the module with its whole path.
const DELIVERY_OPTIMIZATION: &str = "$ErrorActionPreference='Stop'; \
    $env:PSModulePath=$PSHOME+'\\Modules'; \
    Import-Module ($PSHOME+'\\Modules\\DeliveryOptimization\\DeliveryOptimization.psd1'); \
    Delete-DeliveryOptimizationCache -Force";

/// Program in System32, arguments and minutes allowed.
#[must_use]
pub fn command_of(tool: Tool) -> (&'static str, &'static [&'static str], u32) {
    match tool {
        Tool::DeliveryOptimization => (
            r"WindowsPowerShell\v1.0\powershell.exe",
            &[
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                DELIVERY_OPTIMIZATION,
            ],
            15,
        ),
        Tool::ComponentCleanup => (
            "dism.exe",
            &[
                "/Online",
                "/Cleanup-Image",
                "/StartComponentCleanup",
                "/NoRestart",
                "/Quiet",
            ],
            180,
        ),
        Tool::HibernateOff => ("powercfg.exe", &["/h", "off"], 2),
        Tool::PreviousWindows => ("cleanmgr.exe", &[], 120),
    }
}

/// Runs a program of Windows with an environment built here: nothing of the one inherited from
/// the user gets through.
fn launch(folders: &Folders, exe: &Path, args: &[String], limit: Duration) -> io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const ERROR_SUCCESS_REBOOT_REQUIRED: i32 = 3010;
    // Not `C:\Windows\Temp`: DISM extracts programs to its temporary folder and runs them.
    let private = PrivateTemp::create(folders)?;
    let temp = private.path().to_string_lossy();
    let mut child = Command::new(exe)
        .args(args)
        .env_clear()
        .envs([
            ("SystemRoot", folders.windows.as_str()),
            ("windir", folders.windows.as_str()),
            ("SystemDrive", drive(&folders.windows)),
            ("ProgramData", folders.program_data.as_str()),
            ("ProgramFiles", folders.program_files.as_str()),
            ("PATH", folders.system32.as_str()),
            ("TEMP", temp.as_ref()),
            ("TMP", temp.as_ref()),
        ])
        .current_dir(&folders.system32)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let begun = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return match status.code() {
                Some(0 | ERROR_SUCCESS_REBOOT_REQUIRED) => Ok(()),
                Some(code) => Err(io::Error::from_raw_os_error(code)),
                None => Err(io::Error::other("no exit code")),
            };
        }
        if begun.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
