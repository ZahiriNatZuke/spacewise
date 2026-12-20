//! The elevated helper as the app sees it (REQ-092). The protocol, the pipe and the launch live in
//! the `spacewise-helper` crate; here is only the seam that lets the tests replace it.

use spacewise_helper::client::{HelperError, Session};
use spacewise_helper::launch;
use spacewise_helper::protocol::{RuleReport, Scope};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::mft::DirListing;
use spacewise_scanner::usn::{Changes, JournalCursor};

/// Whether administrator actions can be offered (the answer of `elevation_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ElevationStatus {
    /// The helper is there and can be started.
    Ready,
    /// There is no helper next to the app.
    Missing,
    /// Other accounts can write the folder of the app (or its volume has no permissions): the
    /// helper is never started with administrator rights from there.
    OpenFolder,
}

/// How to get a helper.
pub trait Elevation: Send + Sync {
    /// The helper is installed next to the app and can be started.
    fn available(&self) -> bool;

    /// Why it can or cannot be started. A double only has to say `available`.
    fn status(&self) -> ElevationStatus {
        if self.available() {
            ElevationStatus::Ready
        } else {
            ElevationStatus::Missing
        }
    }

    /// Starts it, only for the orders of `scope`: Windows shows the UAC prompt. Blocks until the
    /// user answers.
    ///
    /// # Errors
    /// [`HelperError::Declined`] when the user says no.
    fn open(&self, scope: &Scope) -> Result<Box<dyn ElevatedSession>, HelperError>;
}

/// A running helper. It leaves when this is dropped.
pub trait ElevatedSession: Send {
    /// Runs the compiled action of a rule.
    ///
    /// # Errors
    /// [`HelperError`].
    fn run_rule(&mut self, rule_id: &str) -> Result<RuleReport, HelperError>;

    /// Lists every folder of a volume, parents first.
    ///
    /// # Errors
    /// [`HelperError`].
    fn scan_mft(
        &mut self,
        volume: char,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<(), HelperError>;

    /// Lists the folders of a volume that changed since `from`.
    ///
    /// # Errors
    /// [`HelperError`].
    fn read_usn(
        &mut self,
        volume: char,
        from: JournalCursor,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<Changes, HelperError>;
}

impl ElevatedSession for Session {
    fn run_rule(&mut self, rule_id: &str) -> Result<RuleReport, HelperError> {
        Self::run_rule(self, rule_id)
    }

    fn scan_mft(
        &mut self,
        volume: char,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<(), HelperError> {
        Self::scan_mft(self, volume, cancel, each)
    }

    fn read_usn(
        &mut self,
        volume: char,
        from: JournalCursor,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<Changes, HelperError> {
        Self::read_usn(self, volume, from, cancel, each)
    }
}

/// `spacewise-helper.exe` next to the app.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemElevation;

impl Elevation for SystemElevation {
    fn available(&self) -> bool {
        self.status() == ElevationStatus::Ready
    }

    fn status(&self) -> ElevationStatus {
        match launch::helper_state() {
            launch::HelperState::Ready(_) => ElevationStatus::Ready,
            launch::HelperState::Missing => ElevationStatus::Missing,
            launch::HelperState::OpenFolder => ElevationStatus::OpenFolder,
        }
    }

    fn open(&self, scope: &Scope) -> Result<Box<dyn ElevatedSession>, HelperError> {
        Ok(Box::new(launch::start(scope)?))
    }
}
