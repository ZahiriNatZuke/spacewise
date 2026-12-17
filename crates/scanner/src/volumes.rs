//! Drive enumeration (REQ-001, REQ-098, REQ-099): fixed, removable and mapped network
//! lettered drives, C: first, each with its class, capacity and free space.

use crate::ffi::r#enum as sys;

pub const DRIVE_REMOVABLE: u32 = 2;
pub const DRIVE_FIXED: u32 = 3;
pub const DRIVE_REMOTE: u32 = 4;
pub const DRIVE_CDROM: u32 = 5;
pub const DRIVE_RAMDISK: u32 = 6;

/// `STORAGE_BUS_TYPE` values we care about.
pub const BUS_USB: u32 = 7;
pub const BUS_NVME: u32 = 17;

/// Class a drive travels with up to the UI and down to the cleaner.
///
/// Cleaning rules act on `Fixed` drives. On a `RemovableWithBin` drive only the
/// `seguro`/`revisar` file rules without admin act, after an extra native confirmation
/// that names the drive (REQ-098). `Removable` and `Network` drives are never cleaned
/// (REQ-022, REQ-099).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeClass {
    Fixed,
    /// Removable or USB drive whose cleanup stays informative: not NTFS, no active
    /// Recycle Bin, or not checked (the unattended CLI never checks).
    Removable,
    /// Removable or USB NTFS drive with an active Recycle Bin (REQ-098).
    RemovableWithBin,
    /// Mapped network drive: scanned by a directory walk, never cleaned (REQ-099).
    Network,
}

impl VolumeClass {
    /// Removable or USB, with or without a Recycle Bin.
    #[must_use]
    pub const fn is_removable(self) -> bool {
        matches!(self, Self::Removable | Self::RemovableWithBin)
    }

    /// The class an unattended run uses: a removable drive is never cleaned without the
    /// native confirmation that names it (REQ-098), so it goes back to `Removable`.
    #[must_use]
    pub const fn unattended(self) -> Self {
        match self {
            Self::RemovableWithBin => Self::Removable,
            other => other,
        }
    }
}

/// A virtual drive of a cloud client that is listed but never scanned (REQ-087).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudDrive {
    /// The virtual drive of Google Drive for desktop (stream mode).
    GoogleDrive,
}

/// Label Google Drive for desktop gives its virtual drive.
pub const GOOGLE_DRIVE_LABEL: &str = "Google Drive";

/// Recognises the virtual drive of a cloud client from its label and file system: Google
/// Drive for desktop mounts a non-NTFS volume labelled «Google Drive» (REQ-087). An NTFS
/// volume with that label is an ordinary disk the user named that way.
#[must_use]
pub fn cloud_drive_of(label: &str, filesystem: &str) -> Option<CloudDrive> {
    (label.trim().eq_ignore_ascii_case(GOOGLE_DRIVE_LABEL)
        && !filesystem.eq_ignore_ascii_case("NTFS"))
    .then_some(CloudDrive::GoogleDrive)
}

/// Refines the class of a removable drive (REQ-098): NTFS with an active Recycle Bin becomes
/// `RemovableWithBin`; anything else keeps its class.
#[must_use]
pub fn refine_removable(class: VolumeClass, filesystem: &str, recycle_bin: bool) -> VolumeClass {
    match class {
        VolumeClass::Removable | VolumeClass::RemovableWithBin
            if filesystem.eq_ignore_ascii_case("NTFS") && recycle_bin =>
        {
            VolumeClass::RemovableWithBin
        }
        VolumeClass::RemovableWithBin => VolumeClass::Removable,
        other => other,
    }
}

/// Whether a scan of the drive may start: NTFS on fixed drives (FAT32, exFAT and the rest stay
/// unscannable there), any file system on a removable or USB drive and on a network drive
/// (REQ-098, REQ-099), never a cloud virtual drive (REQ-087). An unreadable file system is let
/// through: the scan itself reports what it cannot do.
///
/// Scanning only reads. A removable drive that is not NTFS with an active Recycle Bin keeps the
/// class `Removable`, whose candidates are all informative: being scannable cleans nothing.
#[must_use]
pub fn scannable(class: VolumeClass, filesystem: &str, cloud: Option<CloudDrive>) -> bool {
    if cloud.is_some() {
        return false;
    }
    class == VolumeClass::Network || class.is_removable() || has_mft(filesystem)
}

/// The file system has an MFT the elevated helper can read: NTFS only. An empty name (it could
/// not be read) is let through; the helper falls back to the normal scan when it cannot read it.
#[must_use]
pub fn has_mft(filesystem: &str) -> bool {
    filesystem.is_empty() || filesystem.eq_ignore_ascii_case("NTFS")
}

/// Kind of storage behind a drive, for display only (nothing acts on it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VolumeMedia {
    /// NVMe solid-state drive.
    Nvme,
    /// Other solid-state drive (no seek penalty).
    Ssd,
    /// Spinning disk (seek penalty).
    Hdd,
    /// USB stick or card.
    Removable,
    /// Mapped network share.
    Network,
    /// The device could not be queried.
    #[default]
    Unknown,
}

/// Kind of storage from the drive class, the bus type and the seek-penalty flag.
pub fn media_of(
    class: VolumeClass,
    bus_type: Option<u32>,
    seek_penalty: Option<bool>,
) -> VolumeMedia {
    if class.is_removable() {
        return VolumeMedia::Removable;
    }
    if class == VolumeClass::Network {
        return VolumeMedia::Network;
    }
    match (bus_type, seek_penalty) {
        (Some(BUS_NVME), _) => VolumeMedia::Nvme,
        (_, Some(false)) => VolumeMedia::Ssd,
        (_, Some(true)) => VolumeMedia::Hdd,
        _ => VolumeMedia::Unknown,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub letter: char,
    /// Root path such as `C:\`.
    pub root: String,
    pub class: VolumeClass,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// Volume label («Windows», «Datos»); empty when the volume has none.
    pub label: String,
    /// File system name (`NTFS`, `exFAT`...); empty when it cannot be read.
    pub filesystem: String,
    pub media: VolumeMedia,
    /// The drive is the virtual drive of a cloud client: listed, never scanned (REQ-087).
    pub cloud: Option<CloudDrive>,
}

/// Free bytes of the drive `letter` now; `None` when it cannot be read.
#[must_use]
pub fn free_bytes(letter: char) -> Option<u64> {
    sys::disk_space(&format!("{letter}:\\")).map(|(_, free)| free)
}

/// Serial of the volume that holds `root` (`FILE_ID_INFO.VolumeSerialNumber`): the value a scan
/// of that root records, which names its saved scan (REQ-082). `None` when the root cannot be
/// opened or the file system does not report it.
#[must_use]
pub fn volume_serial(root: &std::path::Path) -> Option<u64> {
    let path = crate::walk::to_extended(root);
    crate::ffi::dir::open_dir(&path).ok()?.volume_serial()
}

/// Classifies a drive from `GetDriveTypeW` and the bus type (when known).
/// Returns `None` for drives that must not be listed (CD, RAM, unknown...).
pub fn classify(drive_type: u32, bus_type: Option<u32>) -> Option<VolumeClass> {
    match drive_type {
        DRIVE_REMOVABLE => Some(VolumeClass::Removable),
        DRIVE_FIXED if bus_type == Some(BUS_USB) => Some(VolumeClass::Removable),
        DRIVE_FIXED => Some(VolumeClass::Fixed),
        DRIVE_REMOTE => Some(VolumeClass::Network),
        _ => None,
    }
}

/// Letters set in a `GetLogicalDrives` mask, in alphabetical order.
pub fn letters_from_mask(mask: u32) -> Vec<char> {
    ('A'..='Z')
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, c)| c)
        .collect()
}

/// Orders volumes with C first, the rest alphabetical.
pub fn sort_c_first(volumes: &mut [Volume]) {
    volumes.sort_by_key(|v| (v.letter != 'C', v.letter));
}

/// Lists the mounted fixed, removable and mapped network drives. Read-only, no elevation.
/// Drives whose capacity cannot be read (empty readers, disconnected shares) are skipped.
/// Removable drives come back as `Removable`: [`refine_removable`] needs the Recycle Bin
/// check, which lives with the cleaner.
pub fn enumerate() -> Vec<Volume> {
    let mut out = Vec::new();
    for letter in letters_from_mask(sys::logical_drives_mask()) {
        let root = format!("{letter}:\\");
        let dtype = sys::drive_type(&root);
        let bus = if dtype == DRIVE_FIXED {
            sys::bus_type(letter)
        } else {
            None
        };
        let Some(class) = classify(dtype, bus) else {
            continue;
        };
        let Some((total_bytes, free_bytes)) = sys::disk_space(&root) else {
            continue;
        };
        let (label, filesystem) = sys::volume_information(&root).unwrap_or_default();
        let media = if class == VolumeClass::Network {
            VolumeMedia::Network
        } else {
            media_of(class, bus, sys::incurs_seek_penalty(letter))
        };
        let cloud = cloud_drive_of(&label, &filesystem);
        out.push(Volume {
            letter,
            root,
            class,
            total_bytes,
            free_bytes,
            label,
            filesystem,
            media,
            cloud,
        });
    }
    sort_c_first(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(letter: char) -> Volume {
        Volume {
            letter,
            root: format!("{letter}:\\"),
            class: VolumeClass::Fixed,
            total_bytes: 1,
            free_bytes: 1,
            label: String::new(),
            filesystem: String::new(),
            media: VolumeMedia::Unknown,
            cloud: None,
        }
    }

    #[test]
    fn media_from_bus_and_seek_penalty() {
        let fixed = VolumeClass::Fixed;
        assert_eq!(
            media_of(fixed, Some(BUS_NVME), Some(false)),
            VolumeMedia::Nvme
        );
        assert_eq!(media_of(fixed, Some(BUS_NVME), None), VolumeMedia::Nvme);
        assert_eq!(media_of(fixed, Some(11), Some(false)), VolumeMedia::Ssd);
        assert_eq!(media_of(fixed, None, Some(true)), VolumeMedia::Hdd);
        assert_eq!(media_of(fixed, None, None), VolumeMedia::Unknown);
        assert_eq!(
            media_of(VolumeClass::Removable, Some(BUS_NVME), Some(false)),
            VolumeMedia::Removable
        );
    }

    #[test]
    fn classification_with_simulated_type_and_bus() {
        assert_eq!(
            classify(DRIVE_FIXED, Some(BUS_NVME)),
            Some(VolumeClass::Fixed)
        );
        assert_eq!(classify(DRIVE_FIXED, None), Some(VolumeClass::Fixed));
        assert_eq!(
            classify(DRIVE_FIXED, Some(BUS_USB)),
            Some(VolumeClass::Removable)
        );
        assert_eq!(
            classify(DRIVE_REMOVABLE, None),
            Some(VolumeClass::Removable)
        );
        assert_eq!(classify(DRIVE_REMOTE, None), Some(VolumeClass::Network));
        for t in [DRIVE_CDROM, DRIVE_RAMDISK, 0, 1] {
            assert_eq!(classify(t, Some(BUS_NVME)), None);
        }
    }

    /// REQ-098 / REQ-099: the volume classifier. A removable NTFS drive with an active
    /// Recycle Bin becomes actionable; without the bin, or on FAT32/exFAT, it stays
    /// informative; a network drive never changes class; unattended runs drop the upgrade.
    #[test]
    fn removable_and_network_refinement() {
        use VolumeClass::*;
        assert_eq!(refine_removable(Removable, "NTFS", true), RemovableWithBin);
        assert_eq!(refine_removable(Removable, "ntfs", true), RemovableWithBin);
        assert_eq!(refine_removable(Removable, "NTFS", false), Removable);
        assert_eq!(refine_removable(Removable, "exFAT", true), Removable);
        assert_eq!(refine_removable(Removable, "FAT32", true), Removable);
        assert_eq!(refine_removable(RemovableWithBin, "NTFS", false), Removable);
        assert_eq!(refine_removable(Fixed, "NTFS", true), Fixed);
        assert_eq!(refine_removable(Network, "NTFS", true), Network);
        assert_eq!(RemovableWithBin.unattended(), Removable);
        assert_eq!(Fixed.unattended(), Fixed);
        assert_eq!(Network.unattended(), Network);
        assert!(RemovableWithBin.is_removable() && Removable.is_removable());
        assert!(!Fixed.is_removable() && !Network.is_removable());
        assert_eq!(media_of(Network, None, None), VolumeMedia::Network);
    }

    /// REQ-087, REQ-098, REQ-099: what may be scanned.
    #[test]
    fn scannable_volumes() {
        use VolumeClass::*;
        assert!(scannable(Fixed, "NTFS", None));
        assert!(scannable(RemovableWithBin, "NTFS", None));
        assert!(scannable(Fixed, "", None));
        // A USB stick or an external disk is analysed whatever its format (it is only read).
        assert!(scannable(Removable, "exFAT", None));
        assert!(scannable(Removable, "FAT32", None));
        assert!(scannable(Removable, "NTFS", None));
        // A fixed drive keeps the NTFS rule, and a cloud drive is never scanned, removable or not.
        assert!(!scannable(Fixed, "FAT32", None));
        assert!(!scannable(Fixed, "exFAT", None));
        assert!(!scannable(
            Removable,
            "FAT32",
            Some(CloudDrive::GoogleDrive)
        ));
        assert!(scannable(Network, "NTFS", None));
        assert!(scannable(Network, "SMB", None));
        assert!(!scannable(Fixed, "FAT32", Some(CloudDrive::GoogleDrive)));
    }

    #[test]
    fn only_ntfs_has_an_mft() {
        assert!(has_mft("NTFS") && has_mft("ntfs") && has_mft(""));
        assert!(!has_mft("FAT32") && !has_mft("exFAT") && !has_mft("ReFS"));
    }

    #[test]
    fn google_drive_virtual_drive_is_recognised() {
        assert_eq!(
            cloud_drive_of("Google Drive", "FAT32"),
            Some(CloudDrive::GoogleDrive)
        );
        assert_eq!(
            cloud_drive_of(" google drive ", ""),
            Some(CloudDrive::GoogleDrive)
        );
        assert_eq!(cloud_drive_of("Google Drive", "NTFS"), None);
        assert_eq!(cloud_drive_of("Datos", "FAT32"), None);
    }

    #[test]
    fn mask_to_letters() {
        assert_eq!(letters_from_mask(0b101), vec!['A', 'C']);
        assert!(letters_from_mask(0).is_empty());
    }

    #[test]
    fn c_goes_first() {
        let mut v = vec![vol('D'), vol('C'), vol('A'), vol('Z')];
        sort_c_first(&mut v);
        let order: Vec<char> = v.iter().map(|x| x.letter).collect();
        assert_eq!(order, vec!['C', 'A', 'D', 'Z']);
    }
}
