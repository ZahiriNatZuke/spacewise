//! Volume-level reads of the MFT scan and the USN rescan (REQ-094): `FSCTL_ENUM_USN_DATA`,
//! `FSCTL_QUERY_USN_JOURNAL`, `FSCTL_READ_USN_JOURNAL` and opening a folder by its file id.
//! Declared by hand like the rest of this crate. Read-only: nothing here writes to the volume.

use std::ffi::c_void;
use std::io;

use super::dir::DirHandle;

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const INVALID_HANDLE: isize = -1;

const FSCTL_ENUM_USN_DATA: u32 = 0x0009_00B3;
const FSCTL_READ_USN_JOURNAL: u32 = 0x0009_00BB;
const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00F4;
const ERROR_HANDLE_EOF: i32 = 38;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        disposition: u32,
        flags: u32,
        template: isize,
    ) -> isize;
    fn DeviceIoControl(
        device: isize,
        code: u32,
        input: *const c_void,
        input_len: u32,
        output: *mut c_void,
        output_len: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(h: isize) -> i32;
}

/// `USN_JOURNAL_DATA_V0`, the fields the rescan needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalInfo {
    /// Changes when the journal is deleted and created again.
    pub journal_id: u64,
    /// Oldest record still kept.
    pub first_usn: i64,
    /// Position after the newest record.
    pub next_usn: i64,
}

/// An open handle on a volume, or on its root folder.
#[derive(Debug)]
pub struct VolumeHandle(isize);

// SAFETY: a kernel handle is valid from any thread, and every call below is synchronous and
// takes its own buffers.
unsafe impl Send for VolumeHandle {}
// SAFETY: as above; no call changes state kept in the value.
unsafe impl Sync for VolumeHandle {}

fn open(name: &str, access: u32, flags: u32) -> io::Result<VolumeHandle> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; the other pointers are null.
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            access,
            FILE_SHARE_ALL,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            0,
        )
    };
    if h == INVALID_HANDLE {
        Err(io::Error::last_os_error())
    } else {
        Ok(VolumeHandle(h))
    }
}

impl VolumeHandle {
    /// Opens `\\.\X:` for reading. Needs administrator rights.
    ///
    /// # Errors
    /// The letter is not A-Z, or the Win32 error.
    pub fn open_volume(letter: char) -> io::Result<Self> {
        open(&format!(r"\\.\{}:", checked(letter)?), GENERIC_READ, 0)
    }

    /// Opens the root folder of the drive: enough to query the journal and
    /// to open other folders by id. Needs no admin.
    ///
    /// # Errors
    /// The letter is not A-Z, or the Win32 error.
    pub fn open_root(letter: char) -> io::Result<Self> {
        open(
            &format!(r"\\?\{}:\", checked(letter)?),
            0,
            FILE_FLAG_BACKUP_SEMANTICS,
        )
    }

    /// Opens the folder with file id `id` for listing only, never following a reparse point.
    ///
    /// # Errors
    /// The Win32 error code.
    pub fn open_dir_by_id(&self, id: u64) -> Result<DirHandle, u32> {
        super::dir::open_dir_by_id(self.0, id)
    }

    /// Ids of the folders that hold a name of the file or folder `id` (one per hardlink).
    ///
    /// # Errors
    /// The Win32 error code (for example the file no longer exists).
    pub fn parents_of(&self, id: u64) -> Result<Vec<u64>, u32> {
        super::dir::parents_of_id(self.0, id)
    }

    /// `output` is filled with what the control code returns; the result is the byte count.
    fn control(&self, code: u32, input: &[u64], output: &mut [u64]) -> io::Result<usize> {
        let mut returned = 0u32;
        let in_len = u32::try_from(std::mem::size_of_val(input)).unwrap_or(0);
        let out_len = u32::try_from(std::mem::size_of_val(output)).unwrap_or(0);
        // SAFETY: the handle is open; both buffers are live, 8-byte aligned and at least as long
        // as the lengths passed; `returned` is a live local; the handle is synchronous, so a
        // null OVERLAPPED is valid.
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                code,
                input.as_ptr().cast(),
                in_len,
                output.as_mut_ptr().cast(),
                out_len,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok((returned as usize).min(std::mem::size_of_val(output)))
        }
    }

    /// State of the USN journal.
    ///
    /// # Errors
    /// The volume has no journal, or it cannot be queried.
    pub fn query_journal(&self) -> io::Result<JournalInfo> {
        let mut out = [0u64; 10];
        let n = self.control(FSCTL_QUERY_USN_JOURNAL, &[], &mut out)?;
        if n < 24 {
            return Err(io::Error::other("short journal data"));
        }
        Ok(JournalInfo {
            journal_id: out[0],
            first_usn: out[1].cast_signed(),
            next_usn: out[2].cast_signed(),
        })
    }

    /// One call of `FSCTL_ENUM_USN_DATA` from the file reference `start`. Returns the bytes
    /// written (the next start, then the records), or `None` at the end of the MFT.
    ///
    /// # Errors
    /// The Win32 error.
    pub fn enum_usn(&self, start: u64, out: &mut [u64]) -> io::Result<Option<usize>> {
        // MFT_ENUM_DATA_V0: start reference, lowest and highest USN. It returns V2 records.
        let input = [start, 0, i64::MAX.cast_unsigned()];
        match self.control(FSCTL_ENUM_USN_DATA, &input, out) {
            Ok(n) => Ok(Some(n)),
            Err(e) if e.raw_os_error() == Some(ERROR_HANDLE_EOF) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// One call of `FSCTL_READ_USN_JOURNAL` from `start`, without waiting for new records.
    /// Returns the bytes written: the next USN, then the records.
    ///
    /// # Errors
    /// The Win32 error (for example the journal changed or the records are gone).
    pub fn read_journal(&self, id: u64, start: i64, out: &mut [u64]) -> io::Result<usize> {
        // READ_USN_JOURNAL_DATA_V0: start, reason mask (low half) and return-only-on-close (high
        // half), timeout, bytes to wait for, journal id.
        let input = [start.cast_unsigned(), u64::from(u32::MAX), 0, 0, id];
        self.control(FSCTL_READ_USN_JOURNAL, &input, out)
    }
}

impl Drop for VolumeHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed exactly once, here.
        unsafe { CloseHandle(self.0) };
    }
}

fn checked(letter: char) -> io::Result<char> {
    if letter.is_ascii_alphabetic() {
        Ok(letter.to_ascii_uppercase())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a drive letter",
        ))
    }
}
