//! Scan strategy by disk type (REQ-006): rotating disks get a sequential or
//! few-thread walk, SSDs get per-directory parallelism.

use crate::ffi::r#enum as sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanStrategy {
    /// Few threads (seek-bound disk).
    Sequential,
    /// Parallel by directory (no seek penalty).
    Parallel,
}

/// Answers `IncursSeekPenalty` for a drive; injectable for tests.
pub trait SeekPenaltyProbe {
    fn incurs_seek_penalty(&self, letter: char) -> Option<bool>;
}

/// Real probe backed by `IOCTL_STORAGE_QUERY_PROPERTY`.
pub struct SystemProbe;

impl SeekPenaltyProbe for SystemProbe {
    fn incurs_seek_penalty(&self, letter: char) -> Option<bool> {
        sys::incurs_seek_penalty(letter)
    }
}

/// Seek penalty -> `Sequential`; no penalty -> `Parallel`. If the query fails
/// the safe choice is `Sequential` (parallelism degrades rotating disks).
pub fn select_strategy(probe: &dyn SeekPenaltyProbe, letter: char) -> ScanStrategy {
    match probe.incurs_seek_penalty(letter) {
        Some(false) => ScanStrategy::Parallel,
        Some(true) | None => ScanStrategy::Sequential,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Option<bool>);
    impl SeekPenaltyProbe for Fake {
        fn incurs_seek_penalty(&self, _: char) -> Option<bool> {
            self.0
        }
    }

    #[test]
    fn seek_penalty_selects_sequential() {
        assert_eq!(
            select_strategy(&Fake(Some(true)), 'D'),
            ScanStrategy::Sequential
        );
    }

    #[test]
    fn ssd_selects_parallel() {
        assert_eq!(
            select_strategy(&Fake(Some(false)), 'C'),
            ScanStrategy::Parallel
        );
    }

    #[test]
    fn failed_query_falls_back_to_sequential() {
        assert_eq!(select_strategy(&Fake(None), 'C'), ScanStrategy::Sequential);
    }
}
