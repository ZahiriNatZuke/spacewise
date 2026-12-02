//! Authenticode with `WinVerifyTrust` (REQ-073, T40).
//!
//! The file is checked through the handle the verifier already holds (opened without write or
//! delete sharing), with revocation over the whole chain from the local cache only
//! (`WTD_REVOKE_WHOLECHAIN` + `WTD_CACHE_ONLY_URL_RETRIEVAL`: no network). The leaf signer's
//! simple display name (the certificate CN, e.g. `OpenJS Foundation`) is read with
//! `WTHelperProvDataFromStateData` / `WTHelperGetProvSignerFromChain` / `CertGetNameStringW`.

#![cfg(windows)]

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::null_mut;

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_DISABLE_MD2_MD4, WTD_REVOCATION_CHECK_CHAIN,
    WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::core::PCWSTR;

/// Raw result of `WinVerifyTrust`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustReport {
    /// `HRESULT` returned (0 = trusted).
    pub hresult: i32,
    /// Simple display name (CN) of the leaf signer, when a signature was parsed.
    pub signer: Option<String>,
    /// Organization (O) of the leaf signer.
    pub organization: Option<String>,
}

/// Verifies the Authenticode signature of `file` (whose path is `path`).
#[must_use]
pub fn verify_file(path: &Path, file: &File) -> TrustReport {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: u32::try_from(size_of::<WINTRUST_FILE_INFO>()).unwrap_or(u32::MAX),
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        hFile: HANDLE(file.as_raw_handle()),
        pgKnownSubject: null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: u32::try_from(size_of::<WINTRUST_DATA>()).unwrap_or(u32::MAX),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN
            | WTD_CACHE_ONLY_URL_RETRIEVAL
            | WTD_DISABLE_MD2_MD4,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // INVALID_HANDLE_VALUE as the window: no interactive user, never any UI.
    let no_ui = HWND(-1isize as *mut c_void);
    // SAFETY: `data` and `info` are fully initialised and outlive the call; `wide` is a
    // NUL-terminated path kept alive in this frame; `file` keeps the handle open.
    let hresult = unsafe {
        WinVerifyTrust(
            no_ui,
            &mut action,
            std::ptr::from_mut(&mut data).cast::<c_void>(),
        )
    };
    let (signer, organization) =
        if data.hWVTStateData.is_invalid() || data.hWVTStateData.0.is_null() {
            (None, None)
        } else {
            // SAFETY: the state data comes from the successful VERIFY action above and is closed
            // only below; every pointer returned by the helpers is checked for null before use.
            unsafe { leaf_signer(data.hWVTStateData) }
        };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: closes the state opened by the VERIFY call with the same structures.
    let _ = unsafe {
        WinVerifyTrust(
            no_ui,
            &mut action,
            std::ptr::from_mut(&mut data).cast::<c_void>(),
        )
    };
    drop(wide);
    TrustReport {
        hresult,
        signer,
        organization,
    }
}

/// # Safety
/// `state` must be a live `hWVTStateData` returned by `WinVerifyTrust`.
unsafe fn leaf_signer(state: HANDLE) -> (Option<String>, Option<String>) {
    // SAFETY: guaranteed by the caller.
    let prov = unsafe { WTHelperProvDataFromStateData(state) };
    if prov.is_null() {
        return (None, None);
    }
    // SAFETY: `prov` is non-null provider data owned by the open state.
    let sgnr = unsafe { WTHelperGetProvSignerFromChain(prov, 0, false, 0) };
    if sgnr.is_null() {
        return (None, None);
    }
    // SAFETY: `sgnr` is non-null and points into the provider data.
    let (count, chain) = unsafe { ((*sgnr).csCertChain, (*sgnr).pasCertChain) };
    if count == 0 || chain.is_null() {
        return (None, None);
    }
    // SAFETY: the chain has at least one element; element 0 is the leaf (signer) certificate.
    let cert = unsafe { (*chain).pCert };
    if cert.is_null() {
        return (None, None);
    }
    // SAFETY: `cert` is a valid certificate context owned by the open state.
    unsafe {
        (
            cert_name(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, None),
            cert_name(
                cert,
                CERT_NAME_ATTR_TYPE,
                Some(OID_ORGANIZATION.as_ptr().cast::<c_void>()),
            ),
        )
    }
}

/// `CERT_NAME_ATTR_TYPE`.
const CERT_NAME_ATTR_TYPE: u32 = 3;
/// `szOID_ORGANIZATION_NAME` (O), NUL-terminated ANSI.
const OID_ORGANIZATION: &[u8] = b"2.5.4.10\x00";

/// # Safety
/// `cert` must be a valid certificate context; `para` must match `kind`.
unsafe fn cert_name(
    cert: *const windows::Win32::Security::Cryptography::CERT_CONTEXT,
    kind: u32,
    para: Option<*const c_void>,
) -> Option<String> {
    // SAFETY: guaranteed by the caller; the first call only asks for the length.
    let len = unsafe { CertGetNameStringW(cert, kind, 0, para, None) };
    if len <= 1 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    // SAFETY: `buf` has the length returned by the sizing call.
    let got = unsafe { CertGetNameStringW(cert, kind, 0, para, Some(&mut buf)) };
    let got = (got as usize).min(buf.len());
    // Drop the terminating NUL.
    let text = String::from_utf16_lossy(&buf[..got.saturating_sub(1)]);
    (!text.is_empty()).then_some(text)
}
