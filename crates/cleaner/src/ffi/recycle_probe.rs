//! Whether a drive has an active Recycle Bin (REQ-098). Read-only.
//!
//! A drive counts only when all of these hold: Windows lists it as a fixed disk (USB hard drives
//! and SSDs are; USB sticks and cards are `DRIVE_REMOVABLE` and Windows keeps no Recycle Bin on
//! them), the shell answers `SHQueryRecycleBinW` for its root, the per-volume
//! `NukeOnDelete` switch is off and the `NoRecycleFiles` policy is not set. The recycle step
//! itself still refuses any item the shell would delete for good (`shell_recycle`).

#![cfg(windows)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeNameForVolumeMountPointW};
use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
use windows::core::PCWSTR;

use super::registry::{self, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const POLICY_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const BITBUCKET_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// `{GUID}` of the volume mounted at `X:\`.
fn volume_guid(letter: char) -> Option<String> {
    let root = wide(&format!("{letter}:\\"));
    let mut name = [0u16; 64];
    // SAFETY: `root` is NUL-terminated; `name` is a writable buffer of the documented size.
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut name) }.ok()?;
    let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    let text = String::from_utf16_lossy(name.get(..end)?);
    let start = text.find('{')?;
    let stop = text.find('}')?;
    text.get(start..=stop).map(str::to_owned)
}

/// The letter is a volume of its own, not another name for a folder (`subst`) or a share.
#[must_use]
pub fn is_volume(letter: char) -> bool {
    volume_guid(letter).is_some()
}

/// The drive `letter` has a Recycle Bin that takes deleted items now.
#[must_use]
pub fn recycle_bin_active(letter: char) -> bool {
    use spacewise_scanner::ffi::r#enum as sys;
    use spacewise_scanner::volumes::DRIVE_FIXED;
    let root_text = format!("{letter}:\\");
    if sys::drive_type(&root_text) != DRIVE_FIXED {
        return false;
    }
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if registry::dword(hive, POLICY_KEY, "NoRecycleFiles") == Some(1) {
            return false;
        }
    }
    let root = wide(&root_text);
    let mut info = SHQUERYRBINFO {
        cbSize: u32::try_from(std::mem::size_of::<SHQUERYRBINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `root` is NUL-terminated; `info` has its size set and is writable.
    if unsafe { SHQueryRecycleBinW(PCWSTR(root.as_ptr()), &mut info) }.is_err() {
        return false;
    }
    match volume_guid(letter) {
        Some(guid) => {
            registry::dword(
                HKEY_CURRENT_USER,
                &format!(r"{BITBUCKET_KEY}\{guid}"),
                "NukeOnDelete",
            ) != Some(1)
        }
        None => false,
    }
}

/// Most the Recycle Bin of `letter` holds, in bytes. The `RecycleBinSize` policy (a percentage of
/// the drive, machine first, then user) wins over `MaxCapacity` (megabytes) of its volume, as the
/// Recycle Bin properties set it. `None` when Windows keeps no value for it.
#[must_use]
pub fn recycle_bin_capacity(letter: char) -> Option<u64> {
    let policy = registry::dword(HKEY_LOCAL_MACHINE, POLICY_KEY, "RecycleBinSize")
        .or_else(|| registry::dword(HKEY_CURRENT_USER, POLICY_KEY, "RecycleBinSize"));
    if let Some(percent) = policy {
        let total = drive_total(letter)?;
        return Some(policy_capacity(total, percent));
    }
    let guid = volume_guid(letter)?;
    let megabytes = registry::dword(
        HKEY_CURRENT_USER,
        &format!(r"{BITBUCKET_KEY}\{guid}"),
        "MaxCapacity",
    )?;
    Some(u64::from(megabytes) * 1024 * 1024)
}

/// `percent` of a drive of `total` bytes; past 100 it is the whole drive.
fn policy_capacity(total: u64, percent: u32) -> u64 {
    total / 100 * u64::from(percent.min(100))
}

fn drive_total(letter: char) -> Option<u64> {
    let root = wide(&format!("{letter}:\\"));
    let mut total = 0u64;
    // SAFETY: `root` is NUL-terminated; the out pointer is valid for the call.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), None) }.ok()?;
    Some(total)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_policy_is_a_share_of_the_drive() {
        let gib = 1024 * 1024 * 1024;
        assert_eq!(super::policy_capacity(100 * gib, 10), 10 * gib);
        assert_eq!(super::policy_capacity(100 * gib, 250), 100 * gib);
        assert_eq!(super::policy_capacity(100 * gib, 0), 0);
    }
}
