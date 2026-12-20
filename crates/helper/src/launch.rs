//! Starting the helper and the checks of both ends (REQ-092).
//!
//! - The pipe has a random name, refuses remote clients, accepts a single instance and its ACL
//!   only lets the SID of the user in.
//! - The app checks that the client of the pipe is the process it has just started.
//! - The helper checks that the server of the pipe is the process that says to be its parent and
//!   that it runs the app that sits in its own folder.
//!
//! When the UAC prompt is answered with the password of *another* account, the helper runs as
//! that account and the ACL keeps it out: the action fails and nothing is done.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use spacewise_cleaner::ffi::mutex::current_user_sid;

use crate::client::{HelperError, SILENCE, Session};
use crate::ffi::pipe::{self, Pipe};
use crate::ffi::process::{self, Process};
use crate::protocol::Scope;

/// File name of the helper, next to the app.
pub const HELPER_EXE: &str = "spacewise-helper.exe";
/// File names of the app the helper answers to. The development build has its own.
const APP_EXE: &[&str] = if cfg!(debug_assertions) {
    &["Spacewise.exe", "spacewise-app.exe"]
} else {
    &["Spacewise.exe"]
};
/// Prefix of the pipe names.
pub const PIPE_PREFIX: &str = r"\\.\pipe\spacewise-";
/// From accepting the UAC prompt to the connection.
const CONNECT: Duration = Duration::from_secs(30);

/// Path of the helper of this installation, if it is there.
#[must_use]
pub fn installed_helper() -> Option<PathBuf> {
    let helper = std::env::current_exe().ok()?.parent()?.join(HELPER_EXE);
    helper.is_file().then_some(helper)
}

/// Whether the helper of this installation can be started with administrator rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperState {
    /// It is there, and only the user, SYSTEM and Administrators can change it.
    Ready(PathBuf),
    /// There is no helper next to the app.
    Missing,
    /// Another account of the PC can write the helper or its folder (or the volume has no
    /// permissions at all): it is never started elevated from there, because whoever swapped it
    /// would get administrator rights when the user accepts the UAC prompt.
    OpenFolder,
}

/// [`HelperState`] of a helper path, with `closed` answering "only the user, SYSTEM and
/// Administrators can write this?" for the folder and for the file.
#[must_use]
pub fn judge_helper(helper: Option<PathBuf>, closed: &dyn Fn(&Path) -> bool) -> HelperState {
    let Some(helper) = helper else {
        return HelperState::Missing;
    };
    let folder_closed = helper.parent().is_some_and(closed);
    if folder_closed && closed(&helper) {
        HelperState::Ready(helper)
    } else {
        HelperState::OpenFolder
    }
}

/// [`HelperState`] of this installation. The development build is not judged: it runs from the
/// build folder of a repository.
#[must_use]
pub fn helper_state() -> HelperState {
    if cfg!(debug_assertions) {
        return installed_helper().map_or(HelperState::Missing, HelperState::Ready);
    }
    judge_helper(
        installed_helper(),
        &spacewise_cleaner::closed_folder::closed_to_others,
    )
}

/// Opens `path` for reading and lets others only read it: while the handle lives, the file cannot
/// be written, deleted or renamed, and neither can the folders above it.
///
/// # Errors
/// The file cannot be opened that way (someone holds it open for writing, or it is gone).
fn hold(path: &std::path::Path) -> io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

/// A pipe for one launch, only for the current user.
///
/// # Errors
/// The SID, the random name or the pipe itself.
pub fn create_pipe() -> io::Result<(String, Pipe)> {
    let name = format!("{PIPE_PREFIX}{:032x}", process::random_u128()?);
    let pipe = pipe::create(&name, &current_user_sid()?)?;
    Ok((name, pipe))
}

/// Starts the helper with a UAC prompt over the active window of this process, and connects. It
/// will only answer to the orders of `scope`.
///
/// # Errors
/// [`HelperError::Declined`] when the user says no; otherwise what failed.
pub fn start(scope: &Scope) -> Result<Session, HelperError> {
    const ERROR_CANCELLED: i32 = 1223;
    let helper = match helper_state() {
        HelperState::Ready(helper) => helper,
        HelperState::Missing => return Err(io::Error::from(io::ErrorKind::NotFound).into()),
        HelperState::OpenFolder => {
            return Err(HelperError::Untrusted(
                "the helper sits where other accounts can write",
            ));
        }
    };
    // Between judging the helper and the UAC prompt nobody may swap it: the file stays open
    // without sharing writes or deletes (which also keeps its folders from being renamed), and
    // it is judged again once it is held.
    let _held = hold(&helper)?;
    if helper_state() != HelperState::Ready(helper.clone()) {
        return Err(HelperError::Untrusted(
            "the helper changed while it was being checked",
        ));
    }
    let (name, pipe) = create_pipe()?;
    let scope = scope.to_string();
    if Scope::parse(&scope).is_none() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    // No value has spaces or quotes.
    let arguments = format!(
        "--pipe {name} --parent {} --scope {scope}",
        std::process::id()
    );
    let process = process::run_elevated(&helper, &arguments).map_err(|e| {
        if e.raw_os_error() == Some(ERROR_CANCELLED) {
            HelperError::Declined
        } else {
            HelperError::Io(e)
        }
    })?;
    pipe.accept(CONNECT, &|| process.is_running())?;
    if pipe.client_pid()? != process.pid() {
        return Err(HelperError::Untrusted("another process took the pipe"));
    }
    Session::greet(pipe, Some(process), SILENCE)
}

/// Command line of the helper: exactly `--pipe <name> --parent <pid> --scope <scope>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperArgs {
    pub pipe: String,
    pub parent: u32,
    pub scope: Scope,
}

/// Parses the command line (without the program name). `None` for anything else.
#[must_use]
pub fn parse_args(args: &[String]) -> Option<HelperArgs> {
    let [a, pipe, b, parent, c, scope] = args else {
        return None;
    };
    if a != "--pipe" || b != "--parent" || c != "--scope" {
        return None;
    }
    let random = pipe.strip_prefix(PIPE_PREFIX)?;
    if random.len() != 32 || !random.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(HelperArgs {
        pipe: pipe.clone(),
        parent: parent.parse().ok()?,
        scope: Scope::parse(scope)?,
    })
}

/// The helper's end: connects to the pipe and checks who is on the other side.
///
/// # Errors
/// The pipe cannot be opened, or its server is not the app of this folder.
pub fn connect(args: &HelperArgs) -> io::Result<Pipe> {
    let own = std::env::current_exe()?;
    let dir = own.parent().ok_or(io::ErrorKind::NotFound)?;
    connect_to(args, &|image| is_app_of(dir, image))
}

/// [`connect`] with the check of the image of the server supplied by the caller.
///
/// # Errors
/// As [`connect`].
pub fn connect_to(args: &HelperArgs, trusted: &dyn Fn(&Path) -> bool) -> io::Result<Pipe> {
    let denied = |what: &str| io::Error::new(io::ErrorKind::PermissionDenied, what.to_owned());
    // The handle keeps the pid from being reused between the checks.
    let parent = Process::open(args.parent)?;
    let pipe = pipe::open(&args.pipe)?;
    if pipe.server_pid()? != parent.pid() || !parent.is_running() {
        return Err(denied("the pipe belongs to another process"));
    }
    if !trusted(&parent.image()?) {
        return Err(denied("the other end is not Spacewise"));
    }
    Ok(pipe)
}

/// `image` is the app in `dir`. Windows paths: the case does not count.
#[must_use]
pub fn is_app_of(dir: &Path, image: &Path) -> bool {
    let same = |a: &Path, b: &Path| {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    };
    APP_EXE.iter().any(|name| same(&dir.join(name), image))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper() -> PathBuf {
        PathBuf::from(r"P\spacewise-helper.exe")
    }

    #[test]
    fn a_held_helper_cannot_be_swapped_nor_its_folder_renamed() {
        let root = tempfile::tempdir().expect("temp dir");
        let folder = root.path().join("app");
        std::fs::create_dir(&folder).expect("folder");
        let exe = folder.join("spacewise-helper.exe");
        std::fs::write(&exe, b"helper").expect("helper");

        let held = hold(&exe).expect("hold");
        assert!(std::fs::write(&exe, b"other").is_err());
        assert!(std::fs::remove_file(&exe).is_err());
        assert!(std::fs::rename(&exe, folder.join("moved.exe")).is_err());
        assert!(std::fs::rename(&folder, root.path().join("moved")).is_err());
        // Reading it, which is what starting it needs, still works.
        assert_eq!(std::fs::read(&exe).expect("read"), b"helper");

        drop(held);
        std::fs::rename(&folder, root.path().join("moved")).expect("free again");
    }

    #[test]
    fn a_held_program_can_still_be_started() {
        let system = std::env::var_os("SystemRoot").expect("SystemRoot");
        let source = PathBuf::from(system).join("System32").join("whoami.exe");
        let root = tempfile::tempdir().expect("temp dir");
        let exe = root.path().join("held.exe");
        std::fs::copy(&source, &exe).expect("copy");

        let _held = hold(&exe).expect("hold");
        let status = std::process::Command::new(&exe)
            .stdout(std::process::Stdio::null())
            .status()
            .expect("start the held program");
        assert!(status.success());
    }

    #[test]
    fn a_helper_is_ready_only_when_its_folder_and_itself_are_closed() {
        assert_eq!(
            judge_helper(Some(helper()), &|_| true),
            HelperState::Ready(helper())
        );
        // The folder is open to other accounts (or the volume has no permissions).
        assert_eq!(
            judge_helper(Some(helper()), &|path| path != Path::new("P")),
            HelperState::OpenFolder
        );
        // The folder is closed but the file itself was given wider permissions.
        assert_eq!(
            judge_helper(Some(helper()), &|path| path == Path::new("P")),
            HelperState::OpenFolder
        );
        // Permissions that cannot be read answer `false`: never ready.
        assert_eq!(
            judge_helper(Some(helper()), &|_| false),
            HelperState::OpenFolder
        );
    }

    #[test]
    fn no_helper_is_missing_whatever_the_folder() {
        assert_eq!(judge_helper(None, &|_| true), HelperState::Missing);
        assert_eq!(judge_helper(None, &|_| false), HelperState::Missing);
    }
}
