//! Folders the current user can write (REQ-074, REQ-077, F5-18): a tool whose final folder (or,
//! for `python.exe`/`dotnet.exe`, whose `Lib`/`DLLs`/`sdk`) admits writes by the current user stays in
//! «versión desconocida»: code loaded from there is never verified.

use std::io;
use std::path::Path;

/// Answers "can the current user write into this folder?" (a double in tests).
pub trait WriteCheck {
    /// `Ok(true)` if the current user can add, delete or re-permission entries of `dir`.
    ///
    /// # Errors
    /// The permissions cannot be read.
    fn user_can_write(&self, dir: &Path) -> io::Result<bool>;
}

/// The real check: `AccessCheck` with the user's token over the folder's DACL (inherited ACEs
/// included, and the owner's implicit `WRITE_DAC`).
#[derive(Debug, Default, Clone, Copy)]
pub struct AclCheck;

impl WriteCheck for AclCheck {
    #[cfg(windows)]
    fn user_can_write(&self, dir: &Path) -> io::Result<bool> {
        let granted = crate::ffi::acl::granted_access(dir)?;
        Ok(granted & crate::ffi::acl::WRITE_RIGHTS != 0)
    }

    #[cfg(not(windows))]
    fn user_can_write(&self, _dir: &Path) -> io::Result<bool> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "Windows-only"))
    }
}
