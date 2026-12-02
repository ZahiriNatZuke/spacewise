//! "Can the current user write here?" with `GetFileSecurityW` + `AccessCheck` on an impersonation
//! copy of the process token (REQ-074, REQ-077, T40). Inherited ACEs are part of the DACL that
//! `GetFileSecurityW` returns, so inheritance is covered.

#![cfg(windows)]

use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AccessCheck, AclSizeInformation,
    DACL_SECURITY_INFORMATION, DuplicateToken, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION, GetAce,
    GetAclInformation, GetFileSecurityW, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    OWNER_SECURITY_INFORMATION, PRIVILEGE_SET, PSECURITY_DESCRIPTOR, PSID, SecurityImpersonation,
    TOKEN_DUPLICATE, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PCWSTR;

use super::mutex::sid_to_string;

const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const FILE_WRITE_DATA: u32 = 0x0002; // FILE_ADD_FILE on a directory
const FILE_APPEND_DATA: u32 = 0x0004; // FILE_ADD_SUBDIRECTORY on a directory
const FILE_DELETE_CHILD: u32 = 0x0040;
const DELETE: u32 = 0x0001_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;

/// Rights that let the user change what lives in a folder (or its permissions).
pub const WRITE_RIGHTS: u32 =
    FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER;

/// Owner, group and DACL of `path` as a self-relative security descriptor (u64 storage keeps it
/// aligned).
fn read_descriptor(path: &Path) -> io::Result<Vec<u64>> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let info =
        (OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION).0;
    let mut needed = 0u32;
    // SAFETY: sizing call with no buffer; `wide` is NUL-terminated and alive.
    let _ = unsafe { GetFileSecurityW(PCWSTR(wide.as_ptr()), info, None, 0, &mut needed) };
    if needed == 0 || needed > 1 << 20 {
        return Err(io::Error::last_os_error());
    }
    let mut sd = vec![0u64; (needed as usize).div_ceil(8)];
    let sd_ptr = PSECURITY_DESCRIPTOR(sd.as_mut_ptr().cast::<c_void>());
    // SAFETY: `sd` has at least `needed` bytes; `wide` is alive.
    unsafe {
        GetFileSecurityW(
            PCWSTR(wide.as_ptr()),
            info,
            Some(sd_ptr),
            needed,
            &mut needed,
        )
    }
    .ok()
    .map_err(io::Error::other)?;
    Ok(sd)
}

/// Access mask the current user's token is granted on `path`.
///
/// # Errors
/// Any API failure (the caller treats it as "cannot tell").
pub fn granted_access(path: &Path) -> io::Result<u32> {
    let mut sd = read_descriptor(path)?;
    let sd_ptr = PSECURITY_DESCRIPTOR(sd.as_mut_ptr().cast::<c_void>());

    let mut primary = HANDLE::default();
    // SAFETY: pseudo-handle of the current process; `primary` is a valid out pointer.
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY | TOKEN_DUPLICATE,
            &mut primary,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: `primary` was just opened and is owned from here on.
    let primary = unsafe { OwnedHandle::from_raw_handle(primary.0) };
    let mut imp = HANDLE::default();
    // SAFETY: `primary` is a live token opened with TOKEN_DUPLICATE.
    unsafe {
        DuplicateToken(
            HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&primary)),
            SecurityImpersonation,
            &mut imp,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: `imp` was just created and is owned from here on.
    let imp = unsafe { OwnedHandle::from_raw_handle(imp.0) };

    let mapping = GENERIC_MAPPING {
        GenericRead: FILE_GENERIC_READ.0,
        GenericWrite: FILE_GENERIC_WRITE.0,
        GenericExecute: FILE_GENERIC_EXECUTE.0,
        GenericAll: FILE_ALL_ACCESS.0,
    };
    let mut privs = [0u64; 8];
    let mut privs_len = u32::try_from(size_of_val(&privs)).unwrap_or(0);
    let mut granted = 0u32;
    let mut ok = windows::core::BOOL(0);
    // SAFETY: all pointers are valid for the call; `sd` and `imp` outlive it.
    unsafe {
        AccessCheck(
            sd_ptr,
            HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&imp)),
            MAXIMUM_ALLOWED,
            &mapping,
            Some(privs.as_mut_ptr().cast::<PRIVILEGE_SET>()),
            &mut privs_len,
            &mut granted,
            &mut ok,
        )
    }
    .map_err(io::Error::other)?;
    drop(sd);
    Ok(if ok.as_bool() { granted } else { 0 })
}

/// Who owns a folder or file and which SIDs it lets write (see [`exposure`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exposure {
    /// Owner, as a SID string.
    pub owner: String,
    /// SIDs, as strings, that an allow ACE of the DACL gives any of [`WRITE_RIGHTS`] (or a
    /// generic write/all right) on the object itself, in order of appearance. A missing DACL
    /// (everyone has full access) shows as `S-1-1-0`. Inherit-only ACEs do not count: they apply
    /// to children, not to the object.
    pub writers: Vec<String>,
}

const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 9;
const INHERIT_ONLY_ACE: u8 = 0x08;
const GENERIC_WRITE_MASK: u32 = 0x4000_0000;
const GENERIC_ALL_MASK: u32 = 0x1000_0000;

/// Owner and write grants of the DACL of `path`, for any SID (not only the current user), so a
/// caller can decide whether another account could change the object (REQ-059, REQ-070).
///
/// # Errors
/// Any API failure (the caller treats it as "cannot tell", never as safe).
pub fn exposure(path: &Path) -> io::Result<Exposure> {
    let mut sd = read_descriptor(path)?;
    let sd_ptr = PSECURITY_DESCRIPTOR(sd.as_mut_ptr().cast::<c_void>());

    let mut owner = PSID::default();
    let mut defaulted = windows::core::BOOL(0);
    // SAFETY: `sd_ptr` is a valid descriptor that outlives the call; the out pointers are valid.
    unsafe { GetSecurityDescriptorOwner(sd_ptr, &mut owner, &mut defaulted) }
        .map_err(io::Error::other)?;
    if owner.is_invalid() {
        return Err(io::Error::other("the descriptor has no owner"));
    }
    let owner_text = sid_to_string(owner)?;

    let mut present = windows::core::BOOL(0);
    let mut acl: *mut ACL = std::ptr::null_mut();
    // SAFETY: as above; `acl` points into `sd`, which stays alive until the end of this function.
    unsafe { GetSecurityDescriptorDacl(sd_ptr, &mut present, &mut acl, &mut defaulted) }
        .map_err(io::Error::other)?;
    let mut writers = Vec::new();
    if !present.as_bool() || acl.is_null() {
        writers.push("S-1-1-0".to_owned());
        return Ok(Exposure {
            owner: owner_text,
            writers,
        });
    }
    let mut size = ACL_SIZE_INFORMATION::default();
    // SAFETY: `acl` is a valid ACL; `size` is writable and its size is passed.
    unsafe {
        GetAclInformation(
            acl,
            (&raw mut size).cast::<c_void>(),
            u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).unwrap_or(0),
            AclSizeInformation,
        )
    }
    .map_err(io::Error::other)?;
    for index in 0..size.AceCount {
        let mut ace: *mut c_void = std::ptr::null_mut();
        // SAFETY: `index` < AceCount of a valid ACL; `ace` is a valid out pointer.
        unsafe { GetAce(acl, index, &mut ace) }.map_err(io::Error::other)?;
        if ace.is_null() {
            continue;
        }
        // SAFETY: `GetAce` returned a pointer to an ACE inside `sd`; every ACE starts with a
        // header, and allow ACEs (plain and callback) continue with the mask and the SID.
        let (kind, flags, mask, sid) = unsafe {
            let header = &*ace.cast::<ACE_HEADER>();
            let allowed = &*ace.cast::<ACCESS_ALLOWED_ACE>();
            (
                header.AceType,
                header.AceFlags,
                allowed.Mask,
                PSID((&raw const allowed.SidStart).cast_mut().cast::<c_void>()),
            )
        };
        let allows = kind == ACCESS_ALLOWED_ACE_TYPE || kind == ACCESS_ALLOWED_CALLBACK_ACE_TYPE;
        if !allows || flags & INHERIT_ONLY_ACE != 0 {
            continue;
        }
        if mask & (WRITE_RIGHTS | GENERIC_WRITE_MASK | GENERIC_ALL_MASK) != 0 {
            writers.push(sid_to_string(sid)?);
        }
    }
    drop(sd);
    Ok(Exposure {
        owner: owner_text,
        writers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::mutex::current_user_sid;
    use spacewise_testkit::sandbox::SandboxRoot;
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PROTECTED_DACL_SECURITY_INFORMATION, SetFileSecurityW};

    /// Replaces the DACL of `path` with the one in `sddl` (protected: nothing inherited).
    fn set_dacl(path: &Path, sddl: &str) {
        let wide_path: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let wide_sddl: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `wide_sddl` is NUL-terminated and alive; `sd` receives a LocalAlloc'd block.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide_sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .unwrap();
        // SAFETY: `wide_path` is NUL-terminated; `sd` is a valid descriptor.
        let applied = unsafe {
            SetFileSecurityW(
                PCWSTR(wide_path.as_ptr()),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                sd,
            )
        };
        // SAFETY: allocated by the conversion with LocalAlloc; freed once.
        let _ = unsafe {
            windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(sd.0)))
        };
        applied.ok().unwrap();
    }

    #[test]
    fn a_folder_open_to_authenticated_users_lists_them_as_writers() {
        let sandbox = SandboxRoot::new();
        let me = current_user_sid().unwrap();
        let dir = sandbox.guard(&sandbox.path().join("abierta"));
        std::fs::create_dir_all(&dir).unwrap();
        set_dacl(
            &dir,
            &format!("D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;AU)"),
        );
        let found = exposure(&dir).unwrap();
        assert!(found.writers.iter().any(|s| s == "S-1-5-11"), "{found:?}");
    }

    #[test]
    fn a_closed_folder_lists_only_the_trusted_writers_and_ignores_read_and_inherit_only() {
        let sandbox = SandboxRoot::new();
        let me = current_user_sid().unwrap();
        let dir = sandbox.guard(&sandbox.path().join("cerrada"));
        std::fs::create_dir_all(&dir).unwrap();
        // Users: read and execute; Everyone: write only for children (inherit-only).
        set_dacl(
            &dir,
            &format!(
                "D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)(A;OICIIO;0x1301bf;;;WD)"
            ),
        );
        let found = exposure(&dir).unwrap();
        assert!(
            found
                .writers
                .iter()
                .all(|s| [me.as_str(), "S-1-5-18", "S-1-5-32-544"].contains(&s.as_str())),
            "{found:?}"
        );
    }
}
