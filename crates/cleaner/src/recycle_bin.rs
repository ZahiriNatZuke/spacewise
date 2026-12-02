//! The Recycle Bin as its own operation (REQ-029, T17): totals and emptying, apart from any
//! cleanup. Tests use a double; the real bin is never emptied by a test.

use std::io;

/// What the bin holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinInfo {
    /// Bytes.
    pub bytes: u64,
    /// Items.
    pub items: u64,
}

/// The Recycle Bin of the user (all drives).
pub trait RecycleBin {
    /// Totals (`SHQueryRecycleBinW`).
    ///
    /// # Errors
    /// The shell failed.
    fn query(&self) -> io::Result<BinInfo>;

    /// Empties it (`SHEmptyRecycleBinW`, without the shell prompt: the app asks first).
    ///
    /// # Errors
    /// `HRESULT` of the failure.
    fn empty(&self) -> Result<(), i32>;
}

/// The real Recycle Bin.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRecycleBin;

#[cfg(windows)]
impl RecycleBin for SystemRecycleBin {
    fn query(&self) -> io::Result<BinInfo> {
        let (bytes, items) = crate::ffi::mutex::query_recycle_bin()?;
        Ok(BinInfo { bytes, items })
    }

    fn empty(&self) -> Result<(), i32> {
        crate::ffi::mutex::empty_recycle_bin()
    }
}

#[cfg(not(windows))]
impl RecycleBin for SystemRecycleBin {
    fn query(&self) -> io::Result<BinInfo> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    fn empty(&self) -> Result<(), i32> {
        Err(-1)
    }
}
