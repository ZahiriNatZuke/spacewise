//! Cloud storage of the PC (REQ-087, REQ-088) behind one trait, so the commands run in the tests
//! over an injected double and never touch the real sync roots.

use spacewise_cleaner::dehydrate::{Candidate, PlaceholderFs, SystemPlaceholderFs};
use spacewise_cleaner::syncroots::{self, DriveFsCache};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::syncroots::{SyncRoot, Usage};

/// What the cloud commands read from the machine.
pub trait CloudSource: Send + Sync {
    /// Registered sync roots of the current user, confirmed by the Cloud Files API.
    fn sync_roots(&self) -> Vec<SyncRoot>;
    /// What `root` holds on the disk and in the cloud; `None` when it cannot be walked.
    fn measure(&self, root: &SyncRoot, cancel: &CancelToken) -> Option<Usage>;
    /// The content cache of Google Drive for desktop, when it is installed.
    fn drivefs(&self, cancel: &CancelToken) -> Option<DriveFsCache>;
    /// Files of `root` that can be freed up (REQ-088).
    ///
    /// # Errors
    /// The root cannot be walked.
    fn candidates(&self, root: &SyncRoot, cancel: &CancelToken) -> Result<Vec<Candidate>, String>;
    /// The file system the free-up runs on.
    fn placeholders(&self) -> Box<dyn PlaceholderFs + Send>;
}

/// The real machine.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCloud;

impl CloudSource for SystemCloud {
    fn sync_roots(&self) -> Vec<SyncRoot> {
        syncroots::enumerate()
    }

    fn measure(&self, root: &SyncRoot, cancel: &CancelToken) -> Option<Usage> {
        syncroots::measure(root, cancel)
    }

    fn drivefs(&self, cancel: &CancelToken) -> Option<DriveFsCache> {
        syncroots::drivefs_cache(cancel)
    }

    fn candidates(&self, root: &SyncRoot, cancel: &CancelToken) -> Result<Vec<Candidate>, String> {
        let scan =
            syncroots::walk(std::path::Path::new(&root.path), cancel).map_err(|e| e.to_string())?;
        Ok(spacewise_cleaner::dehydrate::candidates_from_scan(
            &scan,
            spacewise_cleaner::ffi::cfapi::placeholder_state,
        ))
    }

    fn placeholders(&self) -> Box<dyn PlaceholderFs + Send> {
        Box::new(SystemPlaceholderFs::new())
    }
}
