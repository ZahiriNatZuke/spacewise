//! Scheduled tasks of the portable build (REQ-100): they point at the portable
//! `spacewise-cli.exe`, and only when it sits on a fixed drive. A USB drive or card can be
//! unplugged or replaced under the same letter, so a task never points there.

use std::path::Path;

use crate::definition::validate_cli_path;
use crate::error::{Result, SchedulerError};

/// Checks a portable CLI path: the rules of [`validate_cli_path`] plus a fixed drive.
/// `drive_is_fixed` answers for an uppercase drive letter, read now.
///
/// # Errors
/// [`SchedulerError::Invalid`] when the path is not valid or not on a fixed
/// drive.
pub fn validate_portable_cli_path(
    path: &Path,
    drive_is_fixed: &dyn Fn(char) -> bool,
) -> Result<()> {
    validate_cli_path(path)?;
    let letter = path
        .to_str()
        .and_then(|t| t.chars().next())
        .map(|c| c.to_ascii_uppercase())
        .ok_or_else(|| SchedulerError::invalid("cli path", "no drive letter"))?;
    if !drive_is_fixed(letter) {
        return Err(SchedulerError::invalid(
            "cli path",
            "the portable CLI is not on a fixed drive",
        ));
    }
    Ok(())
}

/// Whether a task's CLI is still where the task points: the file exists. A portable folder that
/// was moved leaves its tasks pointing at a CLI that is gone; Windows then fails to start them,
/// so they do nothing, and the app warns when it opens (REQ-100).
#[must_use]
pub fn cli_is_missing(command: &Path, exists: &dyn Fn(&Path) -> bool) -> bool {
    !exists(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_c_and_d(letter: char) -> bool {
        matches!(letter, 'C' | 'D')
    }

    /// REQ-100: a portable CLI on a removable drive is refused; on a fixed drive it is accepted.
    #[test]
    fn req100_portable_cli_only_on_a_fixed_drive() {
        assert!(
            validate_portable_cli_path(
                Path::new(r"D:\Tools\Spacewise\spacewise-cli.exe"),
                &fixed_c_and_d
            )
            .is_ok()
        );
        assert!(
            validate_portable_cli_path(
                Path::new(r"d:\Tools\Spacewise\spacewise-cli.exe"),
                &fixed_c_and_d
            )
            .is_ok()
        );
        let usb = validate_portable_cli_path(
            Path::new(r"E:\Spacewise\spacewise-cli.exe"),
            &fixed_c_and_d,
        );
        assert!(usb.is_err());
        assert!(usb.unwrap_err().to_string().contains("fixed drive"));
        // The ordinary path rules still apply.
        assert!(
            validate_portable_cli_path(Path::new(r"D:\Tools\other.exe"), &fixed_c_and_d).is_err()
        );
        assert!(
            validate_portable_cli_path(Path::new(r"\\server\s\spacewise-cli.exe"), &fixed_c_and_d)
                .is_err()
        );
    }

    #[test]
    fn a_moved_cli_is_missing() {
        let here = Path::new(r"D:\Tools\Spacewise\spacewise-cli.exe");
        let exists = |p: &Path| p == here;
        assert!(!cli_is_missing(here, &exists));
        assert!(cli_is_missing(
            Path::new(r"E:\Old\spacewise-cli.exe"),
            &exists
        ));
    }
}
