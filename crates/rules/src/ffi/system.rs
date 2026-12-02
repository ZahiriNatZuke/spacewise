//! Windows-backed implementations of the folding, 8.3 and sync-root traits.
//!
//! Everything here is read-only: no file is created or changed and the registry is only read.

use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, LPARAM};
use windows::Win32::Globalization::{LCMAP_UPPERCASE, LCMapStringEx, LOCALE_NAME_INVARIANT};
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumKeyExW, RegEnumValueW,
    RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::normalize::{ShortNames, UnicodeUpCase, UpCase};
use crate::protected::SyncRootSource;

const SYNC_ROOT_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";
/// Long paths are possible with the `\\?\` form; this bounds every buffer we allocate.
const MAX_CHARS: usize = 32_768;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Case folding with the operating system's invariant uppercase table, the same table
/// `CompareStringOrdinal(..., TRUE)` uses. Falls back to Unicode folding if the call fails.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemUpCase;

impl UpCase for SystemUpCase {
    fn upper(&self, component: &str) -> String {
        let src: Vec<u16> = component.encode_utf16().collect();
        if src.is_empty() {
            return String::new();
        }
        let mut dst = vec![0u16; src.len()];
        // SAFETY: `src` is a valid UTF-16 slice and `dst` has room for the same number of
        // units (simple uppercase mapping never changes the length). The locale name is the
        // static invariant name; version and reserved pointers are optional and unused.
        let written = unsafe {
            LCMapStringEx(
                LOCALE_NAME_INVARIANT,
                LCMAP_UPPERCASE,
                &src,
                Some(&mut dst),
                None,
                None,
                LPARAM(0),
            )
        };
        match usize::try_from(written) {
            Ok(n) if n == src.len() => {
                String::from_utf16(&dst).unwrap_or_else(|_| UnicodeUpCase.upper(component))
            }
            _ => UnicodeUpCase.upper(component),
        }
    }
}

/// 8.3 expansion with `GetLongPathNameW` on `parent\component`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemShortNames;

impl ShortNames for SystemShortNames {
    fn expand(&self, parent: &str, component: &str) -> Option<String> {
        let joined = if parent.ends_with('\\') {
            format!("{parent}{component}")
        } else {
            format!("{parent}\\{component}")
        };
        // The extended-length form avoids MAX_PATH limits. UNC paths use `\\?\UNC\`.
        let full = if let Some(unc) = joined.strip_prefix(r"\\") {
            format!(r"\\?\UNC\{unc}")
        } else {
            format!(r"\\?\{joined}")
        };
        let input = wide(&full);
        let mut buf = vec![0u16; 1024];
        loop {
            // SAFETY: `input` is NUL-terminated and outlives the call; `buf` is a valid
            // writable slice whose length the API receives through the slice.
            let n = unsafe { GetLongPathNameW(PCWSTR(input.as_ptr()), Some(&mut buf)) } as usize;
            if n == 0 {
                return None;
            }
            if n > buf.len() {
                if n > MAX_CHARS {
                    return None;
                }
                buf.resize(n, 0);
                continue;
            }
            let long = String::from_utf16(&buf[..n]).ok()?;
            let last = long.rsplit('\\').next()?;
            return (!last.is_empty()).then(|| last.to_owned());
        }
    }
}

/// Sync roots registered under `HKLM\...\SyncRootManager\*\UserSyncRoots` (read-only).
#[derive(Debug, Clone, Copy, Default)]
pub struct RegistrySyncRoots;

struct Key(HKEY);

impl Key {
    fn open(parent: HKEY, path: &str) -> Option<Self> {
        let p = wide(path);
        let mut h = HKEY::default();
        // SAFETY: `p` is NUL-terminated; `h` is a valid out pointer; access is KEY_READ only.
        let rc = unsafe { RegOpenKeyExW(parent, PCWSTR(p.as_ptr()), None, KEY_READ, &mut h) };
        (rc == ERROR_SUCCESS).then_some(Self(h))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `RegOpenKeyExW` and is closed exactly once here.
        // The result is ignored: nothing useful can be done on a failed close.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn enum_subkeys(key: &Key) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0u32;
    // A hard cap keeps a corrupt hive from looping forever.
    while index < 4096 {
        let mut name = vec![0u16; 512];
        let mut len = 512u32;
        // SAFETY: `name` has `len` writable units; the other out pointers are optional.
        let rc = unsafe {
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
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        if rc == ERROR_SUCCESS
            && let Some(slice) = name.get(..len as usize)
            && let Ok(s) = String::from_utf16(slice)
        {
            out.push(s);
        }
        index += 1;
    }
    out
}

fn enum_string_values(key: &Key) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0u32;
    while index < 4096 {
        let mut name = vec![0u16; 512];
        let mut name_len = 512u32;
        let mut data = vec![0u8; 4096];
        let mut data_len = 4096u32;
        let mut kind = 0u32;
        // SAFETY: `name` and `data` are writable for the lengths passed; the type out pointer
        // is valid; reserved is `None`.
        let rc = unsafe {
            RegEnumValueW(
                key.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        // A value larger than the buffer (ERROR_MORE_DATA) is skipped: not a plausible path.
        if rc == ERROR_SUCCESS
            && kind == REG_SZ.0
            && let Some(bytes) = data.get(..data_len as usize)
        {
            let (pairs, _) = bytes.as_chunks::<2>();
            let units: Vec<u16> = pairs
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .take_while(|&u| u != 0)
                .collect();
            if let Ok(s) = String::from_utf16(&units)
                && !s.is_empty()
            {
                out.push(s);
            }
        }
        index += 1;
    }
    out
}

impl SyncRootSource for RegistrySyncRoots {
    fn sync_roots(&self) -> Vec<String> {
        let Some(root) = Key::open(HKEY_LOCAL_MACHINE, SYNC_ROOT_KEY) else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        for provider in enum_subkeys(&root) {
            let Some(user_roots) = Key::open(root.0, &format!("{provider}\\UserSyncRoots")) else {
                continue;
            };
            paths.extend(enum_string_values(&user_roots));
        }
        paths.sort();
        paths.dedup();
        paths
    }
}

/// Provider ids (the part before the first `!`) of the registered sync roots, with no paths.
#[must_use]
pub fn sync_root_providers() -> Vec<String> {
    let Some(root) = Key::open(HKEY_LOCAL_MACHINE, SYNC_ROOT_KEY) else {
        return Vec::new();
    };
    let mut v: Vec<String> = enum_subkeys(&root)
        .into_iter()
        .map(|s| s.split('!').next().unwrap_or("").to_owned())
        .collect();
    v.sort();
    v.dedup();
    v
}
