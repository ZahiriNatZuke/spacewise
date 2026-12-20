//! Disk faults that deserve their own words: a full disk and a drive that is no longer there
//! (a USB stick pulled out, a network share that dropped, a disk that failed). Everything else is
//! "Windows returned an error". Pure: it only looks at the code of the error.

use std::io;

/// Why a read or a write failed, when it is one of the faults a person can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskFault {
    /// No space left where the write went (`ERROR_DISK_FULL`, `ERROR_HANDLE_DISK_FULL`).
    Full,
    /// The drive stopped answering or is gone: `ERROR_NOT_READY` (21), `ERROR_INVALID_DRIVE`
    /// (15), `ERROR_DEV_NOT_EXIST` (55), `ERROR_DEVICE_NOT_CONNECTED` (1167),
    /// `ERROR_NO_SUCH_DEVICE` (433) and `ERROR_BAD_NETPATH`/`ERROR_NETNAME_DELETED` (53, 64).
    DriveGone,
}

impl DiskFault {
    /// The word the interface and the log use for it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "disk_full",
            Self::DriveGone => "drive_gone",
        }
    }
}

/// The fault of a Windows error code, if it is one of them.
#[must_use]
pub fn classify_code(code: i32) -> Option<DiskFault> {
    match code {
        112 | 39 => Some(DiskFault::Full),
        21 | 15 | 55 | 1167 | 433 | 53 | 64 => Some(DiskFault::DriveGone),
        _ => None,
    }
}

/// The fault of an I/O error, if it is one of them.
#[must_use]
pub fn classify(error: &io::Error) -> Option<DiskFault> {
    if let Some(fault) = error.raw_os_error().and_then(classify_code) {
        return Some(fault);
    }
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Some(DiskFault::Full),
        _ => None,
    }
}

/// Whether the root of a scan is gone, from the error of looking at it again after the scan: one
/// of the drive faults, or the root itself no longer found (2, 3).
#[must_use]
pub fn root_is_gone(error: &io::Error) -> bool {
    classify(error) == Some(DiskFault::DriveGone)
        || matches!(error.raw_os_error(), Some(2 | 3))
        || error.kind() == io::ErrorKind::NotFound
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_told_by_its_codes_and_kinds() {
        for code in [112, 39] {
            assert_eq!(
                classify(&io::Error::from_raw_os_error(code)),
                Some(DiskFault::Full),
                "{code}"
            );
        }
        assert_eq!(
            classify(&io::Error::from(io::ErrorKind::StorageFull)),
            Some(DiskFault::Full)
        );
        assert_eq!(DiskFault::Full.as_str(), "disk_full");
    }

    #[test]
    fn a_drive_that_is_gone_is_told_by_its_codes() {
        for code in [21, 15, 55, 1167, 433, 53, 64] {
            let error = io::Error::from_raw_os_error(code);
            assert_eq!(classify(&error), Some(DiskFault::DriveGone), "{code}");
            assert!(root_is_gone(&error), "{code}");
        }
        assert_eq!(DiskFault::DriveGone.as_str(), "drive_gone");
    }

    #[test]
    fn any_other_error_is_not_a_disk_fault() {
        // Access denied, in use, not found, a bad name.
        for code in [5, 32, 33, 2, 3, 123] {
            assert_eq!(
                classify(&io::Error::from_raw_os_error(code)),
                None,
                "{code}"
            );
        }
        assert_eq!(classify(&io::Error::other("anything")), None);
        // A root that is no longer found is gone; access denied to it is not.
        assert!(root_is_gone(&io::Error::from_raw_os_error(3)));
        assert!(!root_is_gone(&io::Error::from_raw_os_error(5)));
    }
}
