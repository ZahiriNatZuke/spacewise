//! Everything the commands read from the machine, behind one trait so the tests run on a
//! temporary tree with an injected environment and never touch the real drives or profile.

use spacewise_rules::detect::{Probe, RealProbe};
use spacewise_rules::estimate::{LinkSource, SystemLinks};
use spacewise_rules::ffi::system::{SystemShortNames, SystemUpCase};
use spacewise_rules::normalize::{ShortNames, UpCase};
use spacewise_rules::protected::{EnvSource, ProcessEnv, ProtectedSet};
use spacewise_scanner::strategy::{SystemProbe, select_strategy};
use spacewise_scanner::tree::Tree;
use spacewise_scanner::usn::{self, JournalCursor};
use spacewise_scanner::volumes::{self, Volume};
use spacewise_scanner::walk::ScanConfig;

use crate::settings::ValidationContext;

/// What the rules need to turn a scanned tree into candidates.
pub struct RuleEnv {
    pub env: Box<dyn EnvSource>,
    pub protected: ProtectedSet,
    pub probe: Box<dyn Probe>,
    pub upcase: fn() -> Box<dyn UpCase + Send + Sync>,
    pub short_names: fn() -> Box<dyn ShortNames + Send + Sync>,
    pub links: Box<dyn LinkSource>,
}

/// A saved scan a rescan can start from (REQ-094).
pub struct SavedBase {
    pub tree: Tree,
    /// Position of the journal the tree is up to date to.
    pub journal: JournalCursor,
}

/// The machine the app runs on.
pub trait Platform: Send + Sync {
    /// Mounted fixed and removable drives, `C:` first.
    fn volumes(&self) -> Vec<Volume>;
    /// Scan limits for a drive (strategy by disk type).
    fn scan_config(&self, letter: char) -> ScanConfig;
    /// Context to validate the settings markers.
    fn validation_context(&self) -> ValidationContext;
    /// Environment of the rules. Built inside the scan thread, so it needs no `Send`.
    fn rule_env(&self) -> RuleEnv;

    /// Current position of the USN journal of a drive; `None` when it has none. The scan asks
    /// before it starts, so what changes meanwhile is seen by the next rescan.
    fn journal(&self, _letter: char) -> Option<JournalCursor> {
        None
    }

    /// The saved scan of the volume with this serial, when there is one with a journal position.
    /// The elevated scan then reads only what changed. This is where the `.sws` files plug in:
    /// the tree and `usn_journal_id` + `last_usn` of the header are all it needs.
    fn saved_base(&self, _letter: char, _volume_serial: u64) -> Option<SavedBase> {
        None
    }
}

/// The real machine.
pub struct SystemPlatform;

impl Platform for SystemPlatform {
    fn volumes(&self) -> Vec<Volume> {
        volumes::enumerate()
    }

    fn scan_config(&self, letter: char) -> ScanConfig {
        ScanConfig {
            strategy: select_strategy(&SystemProbe, letter),
            ..ScanConfig::default()
        }
    }

    fn validation_context(&self) -> ValidationContext {
        ValidationContext::system()
    }

    fn journal(&self, letter: char) -> Option<JournalCursor> {
        usn::cursor(letter)
    }

    fn rule_env(&self) -> RuleEnv {
        RuleEnv {
            env: Box::new(ProcessEnv),
            protected: crate::logging::system_protected_set(),
            probe: Box::new(RealProbe),
            upcase: || Box::new(SystemUpCase),
            short_names: || Box::new(SystemShortNames),
            links: Box::new(SystemLinks),
        }
    }
}
