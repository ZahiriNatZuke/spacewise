//! Read-only registry helpers for the cloud and volume checks (REQ-087, REQ-098): string and
//! `DWORD` values, subkey names and the string values of a key. Nothing here writes.

#![cfg(windows)]

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR};

pub use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

/// Longest key or value name read (the registry limit is 16 383 characters).
const MAX_NAME: usize = 16_384;
/// Largest string value read.
const MAX_VALUE_BYTES: u32 = 64 * 1024;
/// Most subkeys or values listed from one key.
const MAX_ITEMS: u32 = 4096;

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn text_of(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    OsString::from_wide(buf.get(..end).unwrap_or_default())
        .to_string_lossy()
        .into_owned()
}

/// An open key, closed on drop.
struct Key(HKEY);

impl Key {
    fn open(root: HKEY, path: &str) -> Option<Self> {
        let path = wide(path);
        let mut key = HKEY::default();
        // SAFETY: `path` is NUL-terminated and alive; `key` is a valid out pointer.
        let status =
            unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by `RegOpenKeyExW` and is closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// String value (`REG_SZ` or `REG_EXPAND_SZ`, not expanded) of `root\path\name`.
#[must_use]
pub fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
    let subkey = wide(path);
    let value = wide(name);
    let flags =
        RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | windows::Win32::System::Registry::RRF_NOEXPAND;
    let mut bytes = 0u32;
    // SAFETY: both names are NUL-terminated and alive; the first call only asks for the size.
    let first = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            flags,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if first != ERROR_SUCCESS || bytes == 0 || bytes > MAX_VALUE_BYTES {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
    let mut size = u32::try_from(buf.len() * 2).ok()?;
    // SAFETY: `buf` is writable for `size` bytes, which is passed in `size`.
    let second = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            flags,
            None,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            Some(&mut size),
        )
    };
    (second == ERROR_SUCCESS).then(|| text_of(&buf))
}

/// `DWORD` value of `root\path\name`.
#[must_use]
pub fn dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let subkey = wide(path);
    let value = wide(name);
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: both names are NUL-terminated; `data` is a writable 4-byte buffer.
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast::<c_void>()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

/// Names of the subkeys of `root\path` (at most a few thousand).
#[must_use]
pub fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let Some(key) = Key::open(root, path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut name = vec![0u16; MAX_NAME];
    for index in 0..MAX_ITEMS {
        let mut len = u32::try_from(name.len()).unwrap_or(0);
        // SAFETY: `name` is writable for `len` characters; the optional outputs are omitted.
        let status = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        out.push(text_of(name.get(..len as usize).unwrap_or_default()));
    }
    out
}

/// `(name, text)` of the `REG_SZ` values of `root\path`.
#[must_use]
pub fn string_values(root: HKEY, path: &str) -> Vec<(String, String)> {
    let Some(key) = Key::open(root, path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut name = vec![0u16; MAX_NAME];
    let mut data = vec![0u16; (MAX_VALUE_BYTES as usize) / 2];
    for index in 0..MAX_ITEMS {
        let mut name_len = u32::try_from(name.len()).unwrap_or(0);
        let mut data_len = u32::try_from(data.len() * 2).unwrap_or(0);
        let mut kind = 0u32;
        // SAFETY: `name` is writable for `name_len` characters and `data` for `data_len` bytes.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr().cast::<u8>()),
                Some(&mut data_len),
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        if kind != REG_SZ.0 {
            continue;
        }
        let units = (data_len as usize / 2).min(data.len());
        out.push((
            text_of(name.get(..name_len as usize).unwrap_or_default()),
            text_of(data.get(..units).unwrap_or_default()),
        ));
    }
    out
}
