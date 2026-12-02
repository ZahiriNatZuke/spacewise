//! Who may own and use the per-user folder `\Spacewise\<SID>\` (T23 B3). Pure text helpers, so
//! they are tested on every platform; the COM calls live in `ffi`.

use crate::error::{Result, SchedulerError};

/// Owners accepted for an existing user folder besides the user: SYSTEM and Administrators, as
/// SIDs and as SDDL aliases (an elevated process of the same user owns what it creates through
/// the Administrators group).
const TRUSTED_OWNERS: [&str; 4] = ["SY", "S-1-5-18", "BA", "S-1-5-32-544"];
const MAX_SID_LEN: usize = 184;

/// A SID in string form: `S-1-` followed by digits and dashes. It becomes a folder name and part
/// of an SDDL string, so nothing else is allowed.
///
/// # Errors
/// [`SchedulerError::UserSid`] when the text is not a SID.
pub fn validate_sid(sid: &str) -> Result<()> {
    let ok = sid.len() <= MAX_SID_LEN
        && sid.strip_prefix("S-1-").is_some_and(|rest| {
            !rest.is_empty()
                && rest.bytes().all(|b| b.is_ascii_digit() || b == b'-')
                && !rest.starts_with('-')
                && !rest.ends_with('-')
                && !rest.contains("--")
        });
    if ok {
        Ok(())
    } else {
        Err(SchedulerError::UserSid(format!("not a SID: {sid:?}")))
    }
}

/// SDDL of a new user folder: protected DACL (no inheritance from `\Spacewise\`), full control
/// for the user, SYSTEM and Administrators only, inherited by the tasks inside.
#[must_use]
pub fn user_folder_sddl(user_sid: &str) -> String {
    format!("D:P(A;OICI;FA;;;{user_sid})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")
}

/// Owner in an SDDL string (`O:<sid or alias>...`), if present.
#[must_use]
pub fn sddl_owner(sddl: &str) -> Option<&str> {
    let start = sddl.find("O:")? + 2;
    let rest = &sddl[start..];
    // The next component starts with `G:`, `D:` or `S:`; a SID never contains `:`.
    let end = rest
        .find(':')
        .map_or(rest.len(), |colon| colon.saturating_sub(1));
    let owner = rest[..end].trim();
    (!owner.is_empty()).then_some(owner)
}

/// Whether `owner` may own the user's folder: the user, SYSTEM or Administrators.
#[must_use]
pub fn owner_is_trusted(owner: &str, user_sid: &str) -> bool {
    owner.eq_ignore_ascii_case(user_sid)
        || TRUSTED_OWNERS
            .iter()
            .any(|trusted| owner.eq_ignore_ascii_case(trusted))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "S-1-5-21-1-2-3-1001";

    #[test]
    fn owner_is_read_from_sddl() {
        assert_eq!(
            sddl_owner("O:S-1-5-21-1-2-3-1001G:SYD:P(A;;FA;;;SY)"),
            Some(ME)
        );
        assert_eq!(sddl_owner("O:BAG:SY"), Some("BA"));
        assert_eq!(sddl_owner("O:SY"), Some("SY"));
        assert_eq!(sddl_owner("O:S-1-5-21-1-2-3-1001D:(A;;FA;;;SY)"), Some(ME));
        assert_eq!(sddl_owner("D:(A;;FA;;;SY)"), None);
        assert_eq!(sddl_owner(""), None);
    }

    #[test]
    fn only_the_user_system_and_administrators_are_trusted() {
        for owner in [
            ME,
            "s-1-5-21-1-2-3-1001",
            "SY",
            "S-1-5-18",
            "BA",
            "S-1-5-32-544",
        ] {
            assert!(owner_is_trusted(owner, ME), "{owner}");
        }
        for owner in ["S-1-5-21-1-2-3-1002", "WD", "S-1-1-0", "AU", "BU", ""] {
            assert!(!owner_is_trusted(owner, ME), "{owner}");
        }
    }

    #[test]
    fn sid_text_is_validated() {
        assert!(validate_sid(ME).is_ok());
        assert!(validate_sid("S-1-5-18").is_ok());
        for bad in [
            "",
            "S-1-",
            "S-1-5-21-1)(A;;FA;;;WD",
            "S-1-5\\x",
            "S-1-5--1",
            "X-1-5-18",
            "S-1-5-18-",
        ] {
            assert!(validate_sid(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_folder_sddl_is_protected_and_closed() {
        let sddl = user_folder_sddl(ME);
        assert!(sddl.starts_with("D:P"));
        assert_eq!(sddl.matches("(A;").count(), 3);
        assert!(sddl.contains(&format!(";;;{ME})")));
        assert!(!sddl.contains("WD") && !sddl.contains("AU") && !sddl.contains("BU"));
    }
}
