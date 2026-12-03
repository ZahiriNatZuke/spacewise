//! Win32 pieces of the data folder decision (REQ-079, T42): the protected DACL of `data\`, the
//! volume check, the final path of a folder and the read-only lookup of `InstallLocation`.

#![cfg(windows)]

use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetSecurityInfo,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, GETFINALPATHNAMEBYHANDLE_FLAGS,
    GetFileInformationByHandle, GetFinalPathNameByHandleW, GetVolumeInformationW,
    GetVolumePathNameW, VOLUME_NAME_DOS,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::PCWSTR;

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_PERSISTENT_ACLS: u32 = 0x0000_0008;
/// `READ_CONTROL | WRITE_DAC`: enough to read and replace the DACL through the handle.
const READ_CONTROL_WRITE_DAC: u32 = 0x0002_0000 | 0x0004_0000;

/// Key of the NSIS uninstaller of the per-user installation (read only here).
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Spacewise";

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn wide_str(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Opens a directory without following a final reparse point.
fn open_dir_no_follow(path: &Path, access: u32) -> io::Result<File> {
    std::fs::OpenOptions::new()
        .access_mode(access)
        .share_mode(7)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)
}

/// Gives `dir` a protected DACL (nothing inherited): full control for `user_sid` and SYSTEM only,
/// inherited by what is created inside. The directory is opened without following a reparse
/// point and checked on that same handle, so a junction swapped in meanwhile is refused.
///
/// # Errors
/// The folder is a reparse point or not a directory, or an API fails.
pub fn protect_dir(dir: &Path, user_sid: &str) -> io::Result<()> {
    let handle_file = open_dir_no_follow(dir, READ_CONTROL_WRITE_DAC)?;
    let handle = HANDLE(handle_file.as_raw_handle());
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is open for the call and `info` is a valid, writable structure.
    unsafe { GetFileInformationByHandle(handle, &mut info) }.map_err(io::Error::other)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("is a reparse point"));
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(io::Error::other("is not a directory"));
    }
    let sddl = protected_sddl(user_sid);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is NUL-terminated and alive; `sd` receives a LocalAlloc'd block freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .map_err(io::Error::other)?;
    let result = apply_dacl(handle, sd);
    // SAFETY: allocated by the conversion with LocalAlloc; freed exactly once.
    let _ = unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    result
}

/// SDDL of the protected DACL of `data\`: full control for the user and SYSTEM only. The owner
/// is the user explicitly: with an elevated token the default owner would be Administrators.
fn protected_sddl(user_sid: &str) -> Vec<u16> {
    wide_str(&format!(
        "O:{user_sid}D:P(A;OICI;FA;;;{user_sid})(A;OICI;FA;;;SY)"
    ))
}

/// Creates `dir` (one level, it must not exist) already carrying the protected DACL of
/// [`protect_dir`], so there is no moment in which it exists with an inherited, open DACL.
///
/// # Errors
/// The folder exists, its parent is missing, or an API fails.
pub fn create_protected_dir(dir: &Path, user_sid: &str) -> io::Result<()> {
    let sddl = protected_sddl(user_sid);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is NUL-terminated and alive; `sd` receives a LocalAlloc'd block freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .map_err(io::Error::other)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
        lpSecurityDescriptor: sd.0,
        bInheritHandle: windows::core::BOOL(0),
    };
    let path = wide(dir);
    // SAFETY: `path` is NUL-terminated; `attributes` points to the live descriptor `sd`.
    let created = unsafe { CreateDirectoryW(PCWSTR(path.as_ptr()), Some(&raw const attributes)) };
    // SAFETY: allocated by the conversion with LocalAlloc; freed exactly once.
    let _ = unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    created.map_err(io::Error::other)
}

fn apply_dacl(handle: HANDLE, sd: PSECURITY_DESCRIPTOR) -> io::Result<()> {
    let mut present = windows::core::BOOL(0);
    let mut defaulted = windows::core::BOOL(0);
    let mut acl: *mut ACL = std::ptr::null_mut();
    // SAFETY: `sd` is a valid descriptor; the out pointers are valid.
    unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut acl, &mut defaulted) }
        .map_err(io::Error::other)?;
    if !present.as_bool() || acl.is_null() {
        return Err(io::Error::other("the descriptor has no DACL"));
    }
    // SAFETY: `handle` is open with WRITE_DAC; `acl` points into `sd`, alive during the call.
    let code = unsafe {
        SetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(acl.cast_const()),
            None,
        )
    };
    if code.0 == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(
            i32::try_from(code.0).unwrap_or(i32::MAX),
        ))
    }
}

/// Whether the volume of `path` keeps ACLs on disk (`FILE_PERSISTENT_ACLS`); FAT32 and exFAT
/// do not, so a DACL there protects nothing.
///
/// # Errors
/// An API fails (the caller treats it as "no").
pub fn volume_has_persistent_acls(path: &Path) -> io::Result<bool> {
    let wide_path = wide(path);
    let mut root = vec![0u16; 1024];
    // SAFETY: `wide_path` is NUL-terminated; `root` is a writable buffer of its own length.
    unsafe { GetVolumePathNameW(PCWSTR(wide_path.as_ptr()), &mut root) }
        .map_err(io::Error::other)?;
    let mut flags = 0u32;
    // SAFETY: `root` is NUL-terminated by the previous call; `flags` is a valid out pointer.
    unsafe {
        GetVolumeInformationW(
            PCWSTR(root.as_ptr()),
            None,
            None,
            None,
            Some(&mut flags),
            None,
        )
    }
    .map_err(io::Error::other)?;
    Ok(flags & FILE_PERSISTENT_ACLS != 0)
}

/// Final (DOS, normalized) path of a folder, with every link on the way resolved and the
/// `\\?\` prefix removed so two spellings of the same folder compare equal.
///
/// # Errors
/// The folder cannot be opened or the API fails.
pub fn final_dir_path(dir: &Path) -> io::Result<PathBuf> {
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(7)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(dir)?;
    let handle = HANDLE(file.as_raw_handle());
    let mut buf = vec![0u16; 512];
    loop {
        // SAFETY: `handle` stays open for the call; `buf` is writable for its own length.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                handle,
                &mut buf,
                GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0),
            )
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            break;
        }
        if n > 32 * 1024 {
            return Err(io::Error::other("final path too long"));
        }
        buf.resize(n + 1, 0);
    }
    let text = OsString::from_wide(&buf).to_string_lossy().into_owned();
    let trimmed = text
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or(text);
    Ok(PathBuf::from(trimmed))
}

/// `InstallLocation` of `HKCU\...\Uninstall\<key>` as raw text (read only), or `None` when the
/// key or the value is missing, unreadable or not a string.
#[must_use]
pub fn read_install_location(key: &str) -> Option<String> {
    let subkey = wide_str(key);
    let value = wide_str("InstallLocation");
    let mut bytes = 0u32;
    // SAFETY: both names are NUL-terminated and alive; the first call only asks for the size.
    let first = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if first.0 != 0 || bytes == 0 || bytes > 64 * 1024 {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
    let mut size = u32::try_from(buf.len() * 2).ok()?;
    // SAFETY: `buf` is writable for `size` bytes, which is passed in `size`.
    let second = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            Some(&mut size),
        )
    };
    if second.0 != 0 {
        return None;
    }
    let units = (size as usize / 2).min(buf.len());
    let slice = buf.get(..units)?;
    let end = slice.iter().position(|c| *c == 0).unwrap_or(slice.len());
    Some(
        OsString::from_wide(slice.get(..end)?)
            .to_string_lossy()
            .into_owned(),
    )
}

/// Test helper: replaces the DACL of `path` (protected) with the one in `sddl`.
///
/// # Errors
/// Any API failure.
#[cfg(test)]
pub fn set_dacl_for_test(path: &Path, sddl: &str) -> io::Result<()> {
    use windows::Win32::Security::{PROTECTED_DACL_SECURITY_INFORMATION, SetFileSecurityW};

    let wide_path = wide(path);
    let wide_sddl = wide_str(sddl);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: NUL-terminated, alive strings; `sd` receives a LocalAlloc'd block freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(wide_sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: valid NUL-terminated path and descriptor.
    let applied = unsafe {
        SetFileSecurityW(
            PCWSTR(wide_path.as_ptr()),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            sd,
        )
    };
    // SAFETY: allocated by the conversion with LocalAlloc; freed once.
    let _ = unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    applied.ok().map_err(io::Error::other)
}
