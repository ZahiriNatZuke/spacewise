//! Drive enumeration (REQ-001): fixed and removable lettered drives, C: first,
//! each with its class, capacity and free space.

use crate::ffi::r#enum as sys;

pub const DRIVE_REMOVABLE: u32 = 2;
pub const DRIVE_FIXED: u32 = 3;
pub const DRIVE_REMOTE: u32 = 4;
pub const DRIVE_CDROM: u32 = 5;
pub const DRIVE_RAMDISK: u32 = 6;

/// `STORAGE_BUS_TYPE` values we care about.
pub const BUS_USB: u32 = 7;
pub const BUS_NVME: u32 = 17;

/// Class a drive travels with up to the UI: cleaning rules never act on
/// `Removable` drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeClass {
    Fixed,
    Removable,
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
    if class == VolumeClass::Removable {
        return VolumeMedia::Removable;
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
/// Returns `None` for drives that must not be listed (network, CD, RAM, ...).
pub fn classify(drive_type: u32, bus_type: Option<u32>) -> Option<VolumeClass> {
    match drive_type {
        DRIVE_REMOVABLE => Some(VolumeClass::Removable),
        DRIVE_FIXED if bus_type == Some(BUS_USB) => Some(VolumeClass::Removable),
        DRIVE_FIXED => Some(VolumeClass::Fixed),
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

/// Lists the mounted fixed and removable drives. Read-only, no elevation.
/// Drives whose capacity cannot be read (empty readers) are skipped.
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
        let media = media_of(class, bus, sys::incurs_seek_penalty(letter));
        out.push(Volume {
            letter,
            root,
            class,
            total_bytes,
            free_bytes,
            label,
            filesystem,
            media,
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
        for t in [DRIVE_REMOTE, DRIVE_CDROM, DRIVE_RAMDISK, 0, 1] {
            assert_eq!(classify(t, Some(BUS_NVME)), None);
        }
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
