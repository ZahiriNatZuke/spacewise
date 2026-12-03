//! Win32 calls used to enumerate drives. Declared by hand (as in `testkit`)
//! so the crate needs no extra dependency. Read-only: nothing here writes.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

const GENERIC_NONE: u32 = 0;
const FILE_SHARE_READ_WRITE: u32 = 0x1 | 0x2;
const OPEN_EXISTING: u32 = 3;
const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const STORAGE_DEVICE_PROPERTY: u32 = 0;
const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: u32 = 7;
const PROPERTY_STANDARD_QUERY: u32 = 0;
const INVALID_HANDLE: isize = -1;

#[repr(C)]
struct StoragePropertyQuery {
    property_id: u32,
    query_type: u32,
    additional: [u8; 1],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        dir: *const u16,
        available: *mut u64,
        total: *mut u64,
        total_free: *mut u64,
    ) -> i32;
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
        h: isize,
        code: u32,
        in_buf: *const c_void,
        in_len: u32,
        out_buf: *mut c_void,
        out_len: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(h: isize) -> i32;
    fn GetVolumeInformationW(
        root: *const u16,
        label: *mut u16,
        label_len: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        fs_name: *mut u16,
        fs_name_len: u32,
    ) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(Some(0))
        .collect()
}

/// Bitmask of the logical drives (bit 0 = A:).
pub fn logical_drives_mask() -> u32 {
    // SAFETY: no arguments, no pointers; the call only reads system state.
    unsafe { GetLogicalDrives() }
}

/// `GetDriveTypeW` for a root such as `C:\`.
pub fn drive_type(root: &str) -> u32 {
    let w = wide(root);
    // SAFETY: `w` is a NUL-terminated UTF-16 buffer alive for the whole call.
    unsafe { GetDriveTypeW(w.as_ptr()) }
}

/// `(total_bytes, free_bytes)` for a root, or `None` if the call fails
/// (for example an empty card reader).
pub fn disk_space(root: &str) -> Option<(u64, u64)> {
    let w = wide(root);
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `w` is NUL-terminated and the three out pointers refer to live
    // local `u64` values for the duration of the call.
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then_some((total, free))
}

/// Opens `\\.\X:` without access rights (enough for property queries, no
/// elevation needed), runs `f`, and always closes the handle.
fn with_volume<T>(letter: char, f: impl FnOnce(isize) -> Option<T>) -> Option<T> {
    let path = wide(&format!("\\\\.\\{letter}:"));
    // SAFETY: `path` is NUL-terminated; null security attributes and a zero
    // template handle are valid for CreateFileW.
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_NONE,
            FILE_SHARE_READ_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            0,
        )
    };
    if h == INVALID_HANDLE || h == 0 {
        return None;
    }
    let result = f(h);
    // SAFETY: `h` is a valid handle obtained above and closed exactly once.
    unsafe { CloseHandle(h) };
    result
}

fn query_property(h: isize, property_id: u32, out: &mut [u8]) -> bool {
    let query = StoragePropertyQuery {
        property_id,
        query_type: PROPERTY_STANDARD_QUERY,
        additional: [0],
    };
    let mut returned = 0u32;
    // SAFETY: the input points at a live `StoragePropertyQuery` of the length
    // passed; the output is a live writable slice of the length passed;
    // `returned` is a live local; overlapped is null (synchronous call).
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            std::ptr::from_ref(&query).cast(),
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            out.as_mut_ptr().cast(),
            out.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    ok != 0
}

/// Raw `STORAGE_BUS_TYPE` of the device behind `letter`, if it can be queried.
pub fn bus_type(letter: char) -> Option<u32> {
    with_volume(letter, |h| {
        // STORAGE_DEVICE_DESCRIPTOR: BusType is the u32 at byte offset 28.
        let mut buf = [0u8; 1024];
        if !query_property(h, STORAGE_DEVICE_PROPERTY, &mut buf) {
            return None;
        }
        let bytes: [u8; 4] = buf.get(28..32)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    })
}

/// `IncursSeekPenalty` of the device behind `letter`, if it can be queried.
pub fn incurs_seek_penalty(letter: char) -> Option<bool> {
    with_volume(letter, |h| {
        // DEVICE_SEEK_PENALTY_DESCRIPTOR: Version, Size, then a BOOLEAN at 8.
        let mut buf = [0u8; 16];
        if !query_property(h, STORAGE_DEVICE_SEEK_PENALTY_PROPERTY, &mut buf) {
            return None;
        }
        buf.get(8).map(|b| *b != 0)
    })
}

/// Length (in `u16` units) of a NUL-terminated UTF-16 buffer, or the whole buffer without a NUL.
fn utf16_len(buf: &[u16]) -> usize {
    buf.iter().position(|&u| u == 0).unwrap_or(buf.len())
}

/// `(label, file_system)` of the volume at `root` (`C:\`), or `None` if the call fails (empty
/// card reader, unformatted drive). The label is empty when the volume has none.
pub fn volume_information(root: &str) -> Option<(String, String)> {
    let w = wide(root);
    let mut label = [0u16; 261];
    let mut fs = [0u16; 261];
    // SAFETY: `w` is NUL-terminated; `label` and `fs` are live writable buffers whose lengths
    // are passed (261 units, the documented MAX_PATH + 1 maximum); the three optional out
    // pointers are null, which the API allows.
    let ok = unsafe {
        GetVolumeInformationW(
            w.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs.as_mut_ptr(),
            fs.len() as u32,
        )
    };
    (ok != 0).then(|| {
        (
            String::from_utf16_lossy(&label[..utf16_len(&label)]),
            String::from_utf16_lossy(&fs[..utf16_len(&fs)]),
        )
    })
}
