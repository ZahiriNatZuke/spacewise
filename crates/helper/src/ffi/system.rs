//! What the rules need from Windows: trustworthy folders, the update service, the disk cleanup
//! settings and the compaction of virtual disks.

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SERVICE_ALREADY_RUNNING,
    ERROR_SERVICE_NOT_ACTIVE, HANDLE, WIN32_ERROR,
};
use windows::Win32::Security::TOKEN_QUERY;
use windows::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    GetDiskFreeSpaceExW,
};
use windows::Win32::Storage::Vhd::{
    COMPACT_VIRTUAL_DISK_FLAG_NONE, CompactVirtualDisk, OPEN_VIRTUAL_DISK_FLAG_NONE,
    OpenVirtualDisk, VIRTUAL_DISK_ACCESS_METAOPS, VIRTUAL_STORAGE_TYPE,
    VIRTUAL_STORAGE_TYPE_DEVICE_VHDX, VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_SAM_FLAGS, RegCloseKey,
    RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_START,
    SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, StartServiceW,
};
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
    GetUserProfileDirectoryW, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
};
use windows::core::{GUID, PCWSTR, PWSTR, w};

use super::process::random_u128;
use super::{Descriptor, wide, win32_error};

/// The folders of the machine and of the user, read from where only an administrator can write.
/// The environment of the process is not one of them: any process of the user can change
/// `HKCU\Environment`, and the helper would follow it with admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// `C:\Windows`.
    pub windows: String,
    /// `C:\Windows\System32`.
    pub system32: String,
    pub program_data: String,
    pub program_files: String,
    pub program_files_x86: String,
    /// Profile of the user, from the profile list of the machine.
    pub profile: String,
}

impl Folders {
    /// Reads them.
    ///
    /// # Errors
    /// One of them cannot be read.
    pub fn read() -> io::Result<Self> {
        let directory = |f: &dyn Fn(Option<&mut [u16]>) -> u32| {
            let mut buf = [0u16; 512];
            let n = f(Some(&mut buf)) as usize;
            match buf.get(..n) {
                Some(text) if n > 0 => Ok(String::from_utf16_lossy(text)),
                _ => Err(io::Error::last_os_error()),
            }
        };
        Ok(Self {
            // SAFETY: the buffer is live and its length travels with it.
            windows: directory(&|b| unsafe { GetSystemWindowsDirectoryW(b) })?,
            // SAFETY: as above.
            system32: directory(&|b| unsafe { GetSystemDirectoryW(b) })?,
            program_data: known_folder(&FOLDERID_ProgramData)?,
            program_files: known_folder(&FOLDERID_ProgramFiles)?,
            program_files_x86: known_folder(&FOLDERID_ProgramFilesX86)?,
            profile: profile()?,
        })
    }
}

fn known_folder(id: &GUID) -> io::Result<String> {
    // SAFETY: `id` is a live GUID; the returned string is freed below.
    let text = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }
        .map_err(|e| win32_error(&e))?;
    // SAFETY: a NUL-terminated string returned by the shell.
    let out = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: allocated by the shell with CoTaskMemAlloc and freed once.
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    out
}

fn profile() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle of this process and a live out pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| win32_error(&e))?;
    let mut buf = [0u16; 1024];
    let mut len = 1024u32;
    // SAFETY: the token is open for query and `buf` holds `len` units.
    let done = unsafe { GetUserProfileDirectoryW(token, Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    // SAFETY: opened above and closed once.
    let _ = unsafe { CloseHandle(token) };
    done.map_err(|e| win32_error(&e))?;
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(String::from_utf16_lossy(buf.get(..end).unwrap_or(&[])))
}

/// Free bytes of the drive that holds `path`, for the caller.
///
/// # Errors
/// The Win32 error.
pub fn free_bytes(path: &str) -> io::Result<u64> {
    let path = wide(path);
    let mut free = 0u64;
    // SAFETY: the path is NUL-terminated and `free` is a live out pointer.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None) }
        .map_err(|e| win32_error(&e))?;
    Ok(free)
}

struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: owned by this value and closed once.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

impl Service {
    fn open_update() -> io::Result<Self> {
        // SAFETY: no pointers but null ones: the local machine and its active database.
        let manager = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }
            .map(Self)
            .map_err(|e| win32_error(&e))?;
        let access = SERVICE_QUERY_STATUS | SERVICE_START | SERVICE_STOP;
        // SAFETY: the manager is open and the name is a static string.
        unsafe { OpenServiceW(manager.0, w!("wuauserv"), access) }
            .map(Self)
            .map_err(|e| win32_error(&e))
    }

    fn stopped(&self) -> io::Result<bool> {
        let mut status = SERVICE_STATUS::default();
        // SAFETY: the service is open for query and `status` is live.
        unsafe { QueryServiceStatus(self.0, &mut status) }.map_err(|e| win32_error(&e))?;
        Ok(status.dwCurrentState == SERVICE_STOPPED)
    }
}

fn is(e: &windows::core::Error, code: WIN32_ERROR) -> bool {
    (e.code().0 & 0xFFFF).cast_unsigned() == code.0
}

/// Stops the Windows Update service. Returns whether it was running.
///
/// # Errors
/// The Win32 error, or it did not stop in time.
pub fn stop_update_service() -> io::Result<bool> {
    const LIMIT: Duration = Duration::from_secs(60);
    let service = Service::open_update()?;
    if service.stopped()? {
        return Ok(false);
    }
    let mut status = SERVICE_STATUS::default();
    // SAFETY: the service is open with the stop right and `status` is live.
    match unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) } {
        Ok(()) => {}
        Err(e) if is(&e, ERROR_SERVICE_NOT_ACTIVE) => return Ok(false),
        Err(e) => return Err(win32_error(&e)),
    }
    let begun = Instant::now();
    while !service.stopped()? {
        if begun.elapsed() > LIMIT {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(true)
}

/// Starts the Windows Update service.
///
/// # Errors
/// The Win32 error.
pub fn start_update_service() -> io::Result<()> {
    let service = Service::open_update()?;
    // SAFETY: the service is open with the start right; no arguments.
    match unsafe { StartServiceW(service.0, None) } {
        Err(e) if !is(&e, ERROR_SERVICE_ALREADY_RUNNING) => Err(win32_error(&e)),
        _ => Ok(()),
    }
}

/// Owner and only access: the administrators and the system.
const ADMINS_ONLY: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

/// Creates an empty file that only an administrator can delete or change. Needs elevation.
///
/// # Errors
/// The Win32 error; it fails when the name is taken.
pub fn create_admin_file(path: &Path) -> io::Result<()> {
    let descriptor = Descriptor::parse(ADMINS_ONLY)?;
    let attributes = descriptor.attributes();
    let path = wide(&path.to_string_lossy());
    // SAFETY: the path is NUL-terminated; `attributes` and its descriptor live past the call.
    let file = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_READ,
            Some(&attributes),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|e| win32_error(&e))?;
    // SAFETY: opened above and closed once.
    let _ = unsafe { CloseHandle(file) };
    Ok(())
}

/// A folder for the temporary files of the tools, which run what they extract there: only an
/// administrator can get in, from the moment it exists. Deleted on drop.
#[derive(Debug)]
pub struct PrivateTemp(PathBuf);

impl PrivateTemp {
    /// Creates it inside the temporary folder of Windows. Needs elevation.
    ///
    /// # Errors
    /// The Win32 error.
    pub fn create(folders: &Folders) -> io::Result<Self> {
        let name = format!("spacewise-{:032x}", random_u128()?);
        let path = Path::new(&folders.windows).join("Temp").join(name);
        let descriptor = Descriptor::parse(ADMINS_ONLY)?;
        let attributes = descriptor.attributes();
        let text = wide(&path.to_string_lossy());
        // SAFETY: the path is NUL-terminated; `attributes` and its descriptor live past the call.
        unsafe { CreateDirectoryW(PCWSTR(text.as_ptr()), Some(&attributes)) }
            .map_err(|e| win32_error(&e))?;
        Ok(Self(path))
    }

    /// Its path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateTemp {
    fn drop(&mut self) {
        // What a tool left in use goes with the next cleanup of the temporary files.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Opens every folder above `path` so that none can be renamed, deleted or turned into a link
/// while the handles live.
///
/// # Errors
/// One of them cannot be opened or is a link.
pub fn hold_folders(path: &Path) -> io::Result<Vec<File>> {
    const FILE_LIST_DIRECTORY: u32 = 1;
    const SHARE_READ_WRITE: u32 = 1 | 2;
    path.ancestors()
        .skip(1)
        .filter(|p| p.parent().is_some())
        .map(|folder| {
            let handle = OpenOptions::new()
                .access_mode(FILE_LIST_DIRECTORY)
                .share_mode(SHARE_READ_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(folder)?;
            refuse_link(&handle.metadata()?)?;
            Ok(handle)
        })
        .collect()
}

fn refuse_link(metadata: &Metadata) -> io::Result<()> {
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

/// Compacts a virtual disk that nobody uses. Never deletes anything inside it. The disk is in a
/// folder of the user, who could swap it for a link to another one: the folders are held, and
/// the file is looked at again once it is open and before it is changed.
///
/// # Errors
/// The Win32 error; `ERROR_SHARING_VIOLATION` when it is in use.
pub fn compact_virtual_disk(path: &Path) -> io::Result<()> {
    let _held = hold_folders(path)?;
    let file = path;
    refuse_link(&file.symlink_metadata()?)?;
    let kind = VIRTUAL_STORAGE_TYPE {
        DeviceId: VIRTUAL_STORAGE_TYPE_DEVICE_VHDX,
        VendorId: VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT,
    };
    let path = wide(&path.to_string_lossy());
    let mut handle = HANDLE::default();
    // SAFETY: the path is NUL-terminated; `kind` and `handle` are live; no parameters means the
    // defaults of version 1.
    let opened = unsafe {
        OpenVirtualDisk(
            &kind,
            PCWSTR(path.as_ptr()),
            VIRTUAL_DISK_ACCESS_METAOPS,
            OPEN_VIRTUAL_DISK_FLAG_NONE,
            None,
            &mut handle,
        )
    };
    check(opened)?;
    let done = file
        .symlink_metadata()
        .and_then(|m| refuse_link(&m))
        .and_then(|()| {
            // SAFETY: the disk is open with METAOPS; without OVERLAPPED the call is synchronous.
            check(unsafe { CompactVirtualDisk(handle, COMPACT_VIRTUAL_DISK_FLAG_NONE, None, None) })
        });
    // SAFETY: opened above and closed once.
    let _ = unsafe { CloseHandle(handle) };
    done
}

fn check(e: WIN32_ERROR) -> io::Result<()> {
    if e.is_ok() {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(e.0.cast_signed()))
    }
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: owned by this value and closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn open_key(parent: HKEY, path: &str, access: REG_SAM_FLAGS) -> io::Result<Key> {
    let path = wide(path);
    let mut key = HKEY::default();
    // SAFETY: the path is NUL-terminated and `key` is a live out pointer.
    check(unsafe { RegOpenKeyExW(parent, PCWSTR(path.as_ptr()), None, access, &mut key) })?;
    Ok(Key(key))
}

/// A numbered setting of the Windows disk cleanup that selects only the previous installation
/// of Windows. It is removed on drop.
#[derive(Debug)]
pub struct CleanupProfile {
    pub number: u32,
}

const VOLUME_CACHES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches";
const PREVIOUS: &str = "Previous Installations";

impl CleanupProfile {
    /// Picks a number that no cleaner of the machine uses and turns on only the previous
    /// installations for it.
    ///
    /// # Errors
    /// The registry cannot be read or written, or this Windows has no such cleaner.
    pub fn previous_windows() -> io::Result<Self> {
        let root = open_key(HKEY_LOCAL_MACHINE, VOLUME_CACHES, KEY_READ)?;
        let mut cleaners = Vec::new();
        for i in 0..1024 {
            let mut buf = [0u16; 256];
            let mut len = 256u32;
            // SAFETY: the key is open; `buf` holds `len` units; the rest is not asked for.
            let e = unsafe {
                RegEnumKeyExW(
                    root.0,
                    i,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if e == ERROR_NO_MORE_ITEMS {
                break;
            }
            check(e)?;
            let name = String::from_utf16_lossy(buf.get(..len as usize).unwrap_or(&[]));
            cleaners.push(open_key(root.0, &name, KEY_READ)?);
        }
        let number = (7300u32..7400)
            .find(|n| {
                let value = wide(&Self::value(*n));
                cleaners.iter().all(|k| {
                    // SAFETY: the key is open and the name NUL-terminated; only existence is
                    // asked for.
                    let e = unsafe {
                        RegQueryValueExW(k.0, PCWSTR(value.as_ptr()), None, None, None, None)
                    };
                    e == ERROR_FILE_NOT_FOUND
                })
            })
            .ok_or_else(|| io::Error::other("no free number"))?;
        let key = open_key(root.0, PREVIOUS, KEY_SET_VALUE)?;
        let value = wide(&Self::value(number));
        let on = 2u32.to_le_bytes();
        // SAFETY: the key is open to set values; name and data are live.
        check(unsafe {
            RegSetValueExW(key.0, PCWSTR(value.as_ptr()), None, REG_DWORD, Some(&on))
        })?;
        Ok(Self { number })
    }

    fn value(number: u32) -> String {
        format!("StateFlags{number:04}")
    }
}

impl Drop for CleanupProfile {
    fn drop(&mut self) {
        let path = format!(r"{VOLUME_CACHES}\{PREVIOUS}");
        if let Ok(key) = open_key(HKEY_LOCAL_MACHINE, &path, KEY_SET_VALUE) {
            let value = wide(&Self::value(self.number));
            // SAFETY: the key is open to set values and the name is NUL-terminated.
            let _ = unsafe { RegDeleteValueW(key.0, PCWSTR(value.as_ptr())) };
        }
    }
}

/// `name` inside System32.
#[must_use]
pub fn in_system32(folders: &Folders, name: &str) -> PathBuf {
    Path::new(&folders.system32).join(name)
}
