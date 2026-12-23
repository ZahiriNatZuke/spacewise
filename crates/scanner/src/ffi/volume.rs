//! Volume-level reads of the MFT scan and the USN rescan (REQ-094): the clusters of the `$MFT`,
//! `FSCTL_GET_NTFS_VOLUME_DATA`, `FSCTL_GET_NTFS_FILE_RECORD`, `FSCTL_QUERY_USN_JOURNAL`,
//! `FSCTL_READ_USN_JOURNAL` and opening a folder by its file id. Declared by hand like the rest
//! of this crate. Read-only: nothing here writes to the volume.

use std::ffi::c_void;
use std::io;

use super::dir::{DirHandle, FileNow};

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// The `$MFT` takes gigabytes: reading it must not push everything else out of the file cache.
const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const ERROR_IO_PENDING: i32 = 997;
const INVALID_HANDLE: isize = -1;

const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;
const FSCTL_GET_NTFS_FILE_RECORD: u32 = 0x0009_0068;
const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;
const FSCTL_READ_USN_JOURNAL: u32 = 0x0009_00BB;
const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00F4;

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
    fn ReadFile(
        file: isize,
        buffer: *mut c_void,
        len: u32,
        read: *mut u32,
        overlapped: *mut Overlapped,
    ) -> i32;
    fn CreateEventW(security: *const c_void, manual: i32, initial: i32, name: *const u16) -> isize;
    fn GetOverlappedResult(
        file: isize,
        overlapped: *mut Overlapped,
        transferred: *mut u32,
        wait: i32,
    ) -> i32;
    fn CloseHandle(h: isize) -> i32;
}

#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    event: isize,
}

/// Shape of an NTFS volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NtfsData {
    pub cluster_bytes: u64,
    pub record_bytes: usize,
    /// Bytes of the `$MFT` that hold records.
    pub mft_bytes: u64,
}

const PAGE: usize = 4096;
/// Largest cluster NTFS can be formatted with (Windows 10, 1709 and later).
pub const MAX_CLUSTER_BYTES: usize = 2 << 20;

impl NtfsData {
    /// Sizes the MFT reading can handle.
    fn is_known(&self) -> bool {
        let fits = |v: u64, max: u64| v.is_power_of_two() && (512..=max).contains(&v);
        fits(self.cluster_bytes, MAX_CLUSTER_BYTES as u64)
            && fits(self.record_bytes as u64, PAGE as u64)
    }
}

#[derive(Clone, Copy)]
#[repr(C, align(4096))]
struct Page([u8; PAGE]);

/// Memory for [`RawVolume::read_at`], aligned as reads without the file cache need.
pub struct PageBuffer(Vec<Page>);

impl PageBuffer {
    /// At least `bytes` long.
    #[must_use]
    pub fn new(bytes: usize) -> Self {
        Self(vec![Page([0; PAGE]); bytes.div_ceil(PAGE)])
    }

    pub const fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: `Page` is a plain array of bytes without padding, and the length is the size of
        // the live allocation, borrowed exclusively for as long as the slice.
        unsafe { std::slice::from_raw_parts_mut(self.0.as_mut_ptr().cast(), self.0.len() * PAGE) }
    }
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

    /// Shape of the volume.
    ///
    /// # Errors
    /// The volume is not NTFS, or the Win32 error.
    pub fn ntfs_data(&self) -> io::Result<NtfsData> {
        // NTFS_VOLUME_DATA_BUFFER: five 8-byte fields, four 4-byte ones and the length of the MFT.
        let mut out = [0u64; 16];
        let n = self.control(FSCTL_GET_NTFS_VOLUME_DATA, &[], &mut out)?;
        let data = NtfsData {
            cluster_bytes: out[5] >> 32,
            record_bytes: (out[6] & 0xFFFF_FFFF) as usize,
            mft_bytes: out[7],
        };
        if n < 64 || !data.is_known() {
            return Err(io::Error::other("unknown NTFS volume"));
        }
        Ok(data)
    }

    /// The file record `number` as Windows has it now, changes not yet on disk included and
    /// fixups undone. `None` when it is free. `out` needs room for a record and 16 bytes more.
    ///
    /// # Errors
    /// The Win32 error.
    pub fn file_record<'a>(&self, number: u64, out: &'a mut [u64]) -> io::Result<Option<&'a [u8]>> {
        let n = self.control(FSCTL_GET_NTFS_FILE_RECORD, &[number], out)?;
        // It answers with the closest record in use at or before the one asked.
        if out.first().is_none_or(|r| r & 0xFFFF_FFFF_FFFF != number) {
            return Ok(None);
        }
        let bytes = super::dir::as_bytes(out);
        let len = bytes
            .get(8..12)
            .and_then(|b| b.try_into().ok())
            .map_or(0, u32::from_le_bytes) as usize;
        Ok(bytes.get(12..n.min(12 + len)))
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

    /// Sizes, reparse tag and names of the file or folder `id` as they are now.
    ///
    /// # Errors
    /// The Win32 error code (for example the user may not read its attributes).
    pub fn file_now(&self, id: u64) -> Result<FileNow, u32> {
        super::dir::file_by_id(self.0, id)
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

/// A volume open to read its clusters from several threads at once, through the volume itself or
/// through the disk it is on.
///
/// The first read of each volume handle makes Windows write to the disk all it has pending, which
/// can take far longer than the scan. So it is one handle, not one per thread, and the disk is
/// preferred: it answers with what is written, without waiting for the rest.
#[derive(Debug)]
pub struct RawVolume {
    handle: VolumeHandle,
    /// Bytes of the volume inside what is open.
    place: std::ops::Range<u64>,
}

/// What a thread needs to wait for its own reads of a [`RawVolume`].
#[derive(Debug)]
pub struct Waiter(isize);

impl Waiter {
    /// # Errors
    /// The Win32 error.
    pub fn new() -> io::Result<Self> {
        // SAFETY: an unnamed event with default security: both pointers may be null.
        let h = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if h == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(h))
        }
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed exactly once, here.
        unsafe { CloseHandle(self.0) };
    }
}

impl RawVolume {
    /// Opens `\\.\X:` for reading. Needs administrator rights.
    ///
    /// # Errors
    /// The letter is not A-Z, or the Win32 error.
    pub fn open(letter: char) -> io::Result<Self> {
        let flags = FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED;
        open(&format!(r"\\.\{}:", checked(letter)?), GENERIC_READ, flags).map(|handle| Self {
            handle,
            place: 0..u64::MAX,
        })
    }

    /// Opens, for reading, the disk `volume` is on. `None` when the volume is not a single piece
    /// of one disk. What it reads is encrypted if the volume is.
    ///
    /// # Errors
    /// The Win32 error.
    pub fn open_disk(volume: &VolumeHandle) -> io::Result<Option<Self>> {
        // VOLUME_DISK_EXTENTS: how many, and for each the disk, its first byte and its length.
        let mut out = [0u64; 4];
        let n = volume.control(IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], &mut out)?;
        let [count, disk, start, len] = out;
        let (1, 32.., Some(end)) = (count & 0xFFFF_FFFF, n, start.checked_add(len)) else {
            return Ok(None);
        };
        let disk = disk & 0xFFFF_FFFF;
        let flags = FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED;
        let handle = open(&format!(r"\\.\PhysicalDrive{disk}"), GENERIC_READ, flags)?;
        Ok(Some(Self {
            handle,
            place: start..end,
        }))
    }

    /// Fills `out` from byte `at` of the volume. `at`, the length and the address of `out` have
    /// to be multiples of the sector size.
    ///
    /// # Errors
    /// The Win32 error, or fewer bytes than asked.
    pub fn read_at(&self, waiter: &mut Waiter, at: u64, out: &mut [u8]) -> io::Result<()> {
        let len = u32::try_from(out.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "read too long"))?;
        // Never outside the volume, whatever a damaged record says.
        let at = self
            .place
            .start
            .checked_add(at)
            .filter(|at| {
                at.checked_add(len.into())
                    .is_some_and(|end| end <= self.place.end)
            })
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "out of the volume"))?;
        let mut read = 0u32;
        let mut place = Overlapped {
            internal: 0,
            internal_high: 0,
            offset: (at & 0xFFFF_FFFF) as u32,
            offset_high: (at >> 32) as u32,
            event: waiter.0,
        };
        // SAFETY: the handle is open and was opened for overlapped reads; `out` is `len` bytes
        // long. `out` and `place` stay live and untouched until the read ends: either it failed
        // to start, or `GetOverlappedResult` below waits for it. The event is only used by this
        // read, because `waiter` is borrowed exclusively.
        let ok = unsafe {
            ReadFile(
                self.handle.0,
                out.as_mut_ptr().cast(),
                len,
                std::ptr::null_mut(),
                &raw mut place,
            )
        };
        if ok == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_IO_PENDING) {
                return Err(error);
            }
        }
        // SAFETY: `place` is the one of the read just started on this handle; with `wait` the
        // call returns when the read is over, so nothing writes to `out` or `place` afterwards.
        let ok = unsafe { GetOverlappedResult(self.handle.0, &raw mut place, &mut read, 1) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if read != len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "short volume read",
            ));
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::NtfsData;

    // REQ-017: Windows formats NTFS with clusters of up to 2 MiB.
    #[test]
    fn clusters_of_up_to_2_mib_are_known() {
        let known = |cluster_bytes| {
            NtfsData {
                cluster_bytes,
                record_bytes: 1024,
                mft_bytes: 0,
            }
            .is_known()
        };
        assert!([512, 4096, 1 << 20, 2 << 20].into_iter().all(known));
        assert!(![256, 3 << 20, 4 << 20].into_iter().any(known));
    }
}
