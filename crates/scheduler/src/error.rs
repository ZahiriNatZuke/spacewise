//! Error type of the scheduler crate.

/// Errors from building, validating, registering or reading scheduled tasks.
#[derive(Debug, thiserror::Error)]
pub enum SchedulerError {
    /// A value failed validation before it reached the Task Scheduler.
    #[error("invalid {what}: {reason}")]
    Invalid {
        /// Which value was rejected.
        what: &'static str,
        /// Why it was rejected.
        reason: String,
    },
    /// A task definition read back from the Task Scheduler could not be understood.
    #[error("unreadable task definition: {0}")]
    Unreadable(String),
    /// A COM call to the Task Scheduler failed.
    #[error("task scheduler call `{op}` failed (HRESULT 0x{code:08X}): {message}")]
    Com {
        /// Name of the failing COM operation.
        op: &'static str,
        /// The HRESULT.
        code: u32,
        /// System message for the HRESULT.
        message: String,
    },
    /// The user's Spacewise folder already exists and its owner is neither the user, SYSTEM nor
    /// Administrators: someone else may have planted it, so it is not used (T23 B3).
    #[error(
        "the Task Scheduler folder `\\{folder}` is owned by {owner}, not by the current user, SYSTEM or Administrators; it is not used"
    )]
    UntrustedFolder {
        /// Folder path without the leading backslash.
        folder: String,
        /// Owner SID (or SDDL alias) found.
        owner: String,
    },
    /// The SID of the current user could not be read.
    #[error("cannot read the current user's SID: {0}")]
    UserSid(String),
    /// The Task Scheduler is only available on Windows.
    #[error("the task scheduler is only available on Windows")]
    Unsupported,
}

impl SchedulerError {
    pub(crate) fn invalid(what: &'static str, reason: impl Into<String>) -> Self {
        Self::Invalid {
            what,
            reason: reason.into(),
        }
    }
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, SchedulerError>;
