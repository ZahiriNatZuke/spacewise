//! "Can another account change this file or folder?" (REQ-059, REQ-070 and the elevated helper).
//!
//! Whatever runs unattended or with administrator rights must sit where only the user, SYSTEM and
//! Administrators can write: otherwise another account of the PC could swap the program and have
//! it run in the user's name, or elevated after the user accepts the UAC prompt. A folder the user
//! can write counts as closed: whoever already runs as the user gains nothing by swapping it.
//! A volume without permissions (FAT32, exFAT) shows as open to everyone.

use std::path::Path;

/// SIDs that may own or write the object besides the user: SYSTEM and Administrators, in SDDL
/// alias and in numeric form.
const TRUSTED: [&str; 4] = ["SY", "S-1-5-18", "BA", "S-1-5-32-544"];
/// SID of `NT SERVICE\TrustedInstaller`, which owns and writes system folders.
const TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";
/// CREATOR OWNER: a placeholder for whoever creates a child, not an account.
const CREATOR_OWNER: &str = "S-1-3-0";

fn is_trusted(sid: &str, user: &str) -> bool {
    sid.eq_ignore_ascii_case(user) || TRUSTED.iter().any(|t| sid.eq_ignore_ascii_case(t))
}

/// Owner and writers of an object are all the user, SYSTEM or Administrators (`TrustedInstaller`
/// and CREATOR OWNER also count as writers).
#[must_use]
pub fn exposure_is_closed(owner: &str, writers: &[String], user: &str) -> bool {
    is_trusted(owner, user)
        && writers.iter().all(|sid| {
            is_trusted(sid, user)
                || sid.eq_ignore_ascii_case(TRUSTED_INSTALLER)
                || sid == CREATOR_OWNER
        })
}

/// Whether only the user, SYSTEM and Administrators own `path` and can write to it. `false` also
/// when the permissions cannot be read: never safe by default.
#[cfg(windows)]
#[must_use]
pub fn closed_to_others(path: &Path) -> bool {
    let Ok(user) = crate::ffi::mutex::current_user_sid() else {
        return false;
    };
    crate::ffi::acl::exposure(path)
        .is_ok_and(|found| exposure_is_closed(&found.owner, &found.writers, &user))
}

/// Windows-only: nothing is closed elsewhere.
#[cfg(not(windows))]
#[must_use]
pub fn closed_to_others(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "S-1-5-21-1-2-3-1001";
    const OTHER: &str = "S-1-5-21-1-2-3-1002";

    fn sids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_user_system_and_administrators_keep_it_closed() {
        assert!(exposure_is_closed(
            ME,
            &sids(&[ME, "S-1-5-18", "S-1-5-32-544"]),
            ME
        ));
        assert!(exposure_is_closed(
            "S-1-5-32-544",
            &sids(&[TRUSTED_INSTALLER, CREATOR_OWNER]),
            ME
        ));
        assert!(exposure_is_closed(ME, &[], ME));
    }

    #[test]
    fn any_other_writer_or_owner_opens_it() {
        // Authenticated Users, Users, Everyone (also what a volume without ACL shows) and another account.
        for writer in ["S-1-5-11", "S-1-5-32-545", "S-1-1-0", OTHER] {
            assert!(
                !exposure_is_closed(ME, &sids(&[ME, writer]), ME),
                "{writer}"
            );
        }
        assert!(!exposure_is_closed(OTHER, &sids(&[ME]), ME));
    }

    #[cfg(windows)]
    #[test]
    fn a_path_that_cannot_be_read_is_not_closed() {
        assert!(!closed_to_others(Path::new(r"Z:\spacewise\does\not\exist")));
    }
}
