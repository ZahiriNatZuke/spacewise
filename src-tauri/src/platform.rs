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
    /// Mounted fixed, removable and network drives, `C:` first.
    fn volumes(&self) -> Vec<Volume>;
    /// Scan limits for a drive (strategy by disk type).
    fn scan_config(&self, letter: char) -> ScanConfig;
    /// Context to validate the settings markers.
    fn validation_context(&self) -> ValidationContext;
    /// Environment of the rules. Built inside the scan thread, so it needs no `Send`.
    fn rule_env(&self) -> RuleEnv;
    /// Serial of a mounted volume, as a scan of its root records it (names its saved scan,
    /// REQ-082); `None` when it cannot be read.
    fn volume_serial(&self, volume: &Volume) -> Option<u64> {
        volumes::volume_serial(std::path::Path::new(&volume.root))
    }

    /// Free bytes of a drive now, to measure what a cleanup won; `None` when it cannot be read.
    fn free_bytes(&self, letter: char) -> Option<u64> {
        volumes::free_bytes(letter)
    }

    /// Whether the root of a scan that has just been read is gone (the drive was pulled out, the
    /// share dropped): what was read is then not the drive. A double never says so by itself.
    fn root_is_gone(&self, _root: &std::path::Path) -> bool {
        false
    }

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
    fn root_is_gone(&self, root: &std::path::Path) -> bool {
        std::fs::metadata(root)
            .is_err_and(|error| spacewise_scanner::disk_fault::root_is_gone(&error))
    }

    fn volumes(&self) -> Vec<Volume> {
        let mut list = volumes::enumerate();
        // A removable NTFS drive with an active Recycle Bin can be cleaned after a confirmation
        // that names it (REQ-098); the check is read again before each cleanup.
        #[cfg(windows)]
        for v in &mut list {
            if v.class.is_removable() {
                let bin = spacewise_cleaner::ffi::recycle_probe::recycle_bin_active(v.letter);
                v.class = volumes::refine_removable(v.class, &v.filesystem, bin);
            }
        }
        list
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
