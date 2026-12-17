//! The Recycle Bin of one drive as its own operation (REQ-029, T17; REQ-012 of 0.4): its size and
//! emptying it, apart from any cleanup. Tests use a double; the real bin is never emptied by a
//! test.
//!
//! For the shell, an empty or null root means the bins of every drive. So nothing here takes a
//! path: a [`BinRoot`] only comes from a listed local volume, and its text is always `X:\`.

use std::io;

use spacewise_scanner::volumes::{Volume, VolumeClass};

/// What the bin holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinInfo {
    /// Bytes.
    pub bytes: u64,
    /// Items.
    pub items: u64,
}

/// The drive whose Recycle Bin is meant: its letter and the serial its volume had when the user
/// was asked, so that another disk that takes the letter is not emptied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinRoot {
    letter: char,
    serial: u64,
}

impl BinRoot {
    /// The bin of a listed volume; `None` for what has none of its own: network and cloud drives,
    /// and removable ones without an active bin.
    #[must_use]
    pub fn of(volume: &Volume, serial: u64) -> Option<Self> {
        let local = matches!(
            volume.class,
            VolumeClass::Fixed | VolumeClass::RemovableWithBin
        );
        (local && volume.cloud.is_none() && volume.letter.is_ascii_uppercase()).then_some(Self {
            letter: volume.letter,
            serial,
        })
    }

    /// Letter of the drive.
    #[must_use]
    pub const fn letter(&self) -> char {
        self.letter
    }

    /// Serial of the volume when the root was made.
    #[must_use]
    pub const fn serial(&self) -> u64 {
        self.serial
    }

    /// `X:\`, never empty.
    #[must_use]
    pub fn path(&self) -> String {
        format!("{}:\\", self.letter)
    }
}

/// The Recycle Bin of the user, drive by drive.
pub trait RecycleBin {
    /// Serial of the volume that has the letter now; `None` when there is none, or when the
    /// letter is not a volume of its own (`subst`).
    fn serial(&self, letter: char) -> Option<u64>;

    /// Size of the bin of that drive (`SHQueryRecycleBinW`). It shows nothing.
    ///
    /// # Errors
    /// The shell failed.
    fn query(&self, root: &BinRoot) -> io::Result<BinInfo>;

    /// Most the bin of that drive holds (`MaxCapacity` of its volume), in bytes. Past it Windows
    /// deletes for good, without asking, the oldest items of the bin, also ones just sent (0.4.1).
    /// `None` when it cannot be read.
    fn capacity(&self, _root: &BinRoot) -> Option<u64> {
        None
    }

    /// Empties the bin of that drive (`SHEmptyRecycleBinW`, without the shell prompt: the app
    /// asks first).
    ///
    /// # Errors
    /// `HRESULT` of the failure.
    fn empty(&self, root: &BinRoot) -> Result<(), i32>;
}

/// The real Recycle Bin.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRecycleBin;

#[cfg(windows)]
impl RecycleBin for SystemRecycleBin {
    fn serial(&self, letter: char) -> Option<u64> {
        if !letter.is_ascii_uppercase() || !crate::ffi::recycle_probe::is_volume(letter) {
            return None;
        }
        spacewise_scanner::volumes::volume_serial(std::path::Path::new(&format!("{letter}:\\")))
    }

    fn query(&self, root: &BinRoot) -> io::Result<BinInfo> {
        let (bytes, items) = crate::ffi::mutex::query_recycle_bin(root)?;
        Ok(BinInfo { bytes, items })
    }

    fn capacity(&self, root: &BinRoot) -> Option<u64> {
        crate::ffi::recycle_probe::recycle_bin_capacity(root.letter())
    }

    fn empty(&self, root: &BinRoot) -> Result<(), i32> {
        crate::ffi::mutex::empty_recycle_bin(root)
    }
}

#[cfg(not(windows))]
impl RecycleBin for SystemRecycleBin {
    fn serial(&self, _letter: char) -> Option<u64> {
        None
    }

    fn query(&self, _root: &BinRoot) -> io::Result<BinInfo> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    fn empty(&self, _root: &BinRoot) -> Result<(), i32> {
        Err(-1)
    }
}

#[cfg(test)]
mod tests {
    use spacewise_scanner::volumes::{CloudDrive, VolumeMedia};

    use super::*;

    fn volume(letter: char, class: VolumeClass) -> Volume {
        Volume {
            letter,
            root: String::new(),
            class,
            total_bytes: 1,
            free_bytes: 1,
            label: String::new(),
            filesystem: "NTFS".to_owned(),
            media: VolumeMedia::Unknown,
            cloud: None,
        }
    }

    #[test]
    fn a_root_only_comes_from_a_local_drive_and_is_never_empty() {
        // The text comes from the letter, never from the path of the volume.
        let fixed = BinRoot::of(&volume('D', VolumeClass::Fixed), 7);
        assert_eq!(
            fixed.map(|r| (r.path(), r.serial())),
            Some((r"D:\".into(), 7))
        );
        assert!(BinRoot::of(&volume('E', VolumeClass::RemovableWithBin), 7).is_some());
        for class in [VolumeClass::Removable, VolumeClass::Network] {
            assert_eq!(BinRoot::of(&volume('E', class), 7), None);
        }
        for letter in ['\0', ' ', 'd', '*', 'É'] {
            assert_eq!(BinRoot::of(&volume(letter, VolumeClass::Fixed), 7), None);
        }
        let mut cloud = volume('G', VolumeClass::Fixed);
        cloud.cloud = Some(CloudDrive::GoogleDrive);
        assert_eq!(BinRoot::of(&cloud, 7), None);
    }
}
