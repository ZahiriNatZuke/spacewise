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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub letter: char,
    /// Root path such as `C:\`.
    pub root: String,
    pub class: VolumeClass,
    pub total_bytes: u64,
    pub free_bytes: u64,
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
        out.push(Volume {
            letter,
            root,
            class,
            total_bytes,
            free_bytes,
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
        }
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
