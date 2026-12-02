//! One cleanup at a time per user (REQ-078, T17).
//!
//! The app and `spacewise-cli` take the same named mutex `Local\Spacewise-<SID>-cleanup` before
//! they read or write `history.json`, the operations log or its rotated files, and release it
//! when they finish. [`CleanupLock::try_acquire`] never waits. A mutex left by a dead process
//! is taken and reported through [`CleanupGuard::was_abandoned`], so the caller logs it.

use std::fmt;
use std::io;

#[cfg(windows)]
use crate::ffi::mutex::{self, Held, Taken};

/// Name of the cleanup mutex for the user with SID `sid`.
#[must_use]
pub fn mutex_name(sid: &str) -> String {
    format!(r"Local\Spacewise-{sid}-cleanup")
}

/// Why the lock could not be set up or taken.
#[derive(Debug)]
pub enum LockError {
    /// Win32 failure.
    Os(io::Error),
    /// The object already existed and is owned by another account (H5): not trusted.
    ForeignOwner(io::Error),
    /// Only Windows has the mutex.
    Unsupported,
}

impl fmt::Display for LockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Os(e) => write!(f, "cleanup lock: {e}"),
            Self::ForeignOwner(e) => write!(f, "cleanup lock refused: {e}"),
            Self::Unsupported => f.write_str("cleanup lock: unsupported platform"),
        }
    }
}

impl std::error::Error for LockError {}

/// The named mutex of a user.
#[derive(Debug)]
pub struct CleanupLock {
    #[cfg(windows)]
    mutex: mutex::Mutex,
}

/// Proof that this thread holds the cleanup mutex. Released on drop. Not `Send`.
#[derive(Debug)]
pub struct CleanupGuard<'a> {
    #[cfg(windows)]
    _held: Held,
    abandoned: bool,
    _lock: std::marker::PhantomData<&'a CleanupLock>,
}

impl CleanupGuard<'_> {
    /// The previous owner died without releasing the mutex (REQ-078): the caller registers it.
    #[must_use]
    pub const fn was_abandoned(&self) -> bool {
        self.abandoned
    }
}

/// Result of [`CleanupLock::try_acquire`].
#[derive(Debug)]
pub enum TryAcquire<'a> {
    /// Taken.
    Acquired(CleanupGuard<'a>),
    /// Another cleanup is running.
    Busy,
}

#[cfg(windows)]
impl CleanupLock {
    /// The mutex of the current user (`Local\Spacewise-<SID>-cleanup`).
    ///
    /// # Errors
    /// The SID or the mutex could not be obtained.
    pub fn for_current_user() -> Result<Self, LockError> {
        let sid = mutex::current_user_sid().map_err(LockError::Os)?;
        Self::with_name(&mutex_name(&sid))
    }

    /// A mutex with an explicit name (tests use a random suffix).
    ///
    /// # Errors
    /// The mutex could not be created.
    pub fn with_name(name: &str) -> Result<Self, LockError> {
        Ok(Self {
            mutex: mutex::Mutex::open(name).map_err(|e| {
                if mutex::is_foreign_owner(&e) {
                    LockError::ForeignOwner(e)
                } else {
                    LockError::Os(e)
                }
            })?,
        })
    }

    /// Tries to take it without waiting.
    ///
    /// # Errors
    /// The wait failed.
    pub fn try_acquire(&self) -> Result<TryAcquire<'_>, LockError> {
        let (taken, held) = self.mutex.try_take().map_err(LockError::Os)?;
        match (taken, held) {
            (Taken::Busy, _) | (_, None) => Ok(TryAcquire::Busy),
            (taken, Some(held)) => Ok(TryAcquire::Acquired(CleanupGuard {
                _held: held,
                abandoned: taken == Taken::Abandoned,
                _lock: std::marker::PhantomData,
            })),
        }
    }
}

#[cfg(not(windows))]
impl CleanupLock {
    /// Only Windows has the mutex.
    ///
    /// # Errors
    /// Always [`LockError::Unsupported`].
    pub fn for_current_user() -> Result<Self, LockError> {
        Err(LockError::Unsupported)
    }

    /// Only Windows has the mutex.
    ///
    /// # Errors
    /// Always [`LockError::Unsupported`].
    pub fn with_name(_name: &str) -> Result<Self, LockError> {
        Err(LockError::Unsupported)
    }

    /// Only Windows has the mutex.
    ///
    /// # Errors
    /// Always [`LockError::Unsupported`].
    pub fn try_acquire(&self) -> Result<TryAcquire<'_>, LockError> {
        Err(LockError::Unsupported)
    }
}
