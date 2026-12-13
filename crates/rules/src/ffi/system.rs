//! Windows-backed implementations of the folding, 8.3 and sync-root traits.
//!
//! Everything here is read-only: no file is created or changed and the registry is only read.

use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, LPARAM, WIN32_ERROR,
};
use windows::Win32::Globalization::{LCMAP_UPPERCASE, LCMapStringEx, LOCALE_NAME_INVARIANT};
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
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
        // The invariant uppercase of ASCII is `a`-`z` to `A`-`Z` and nothing else: no call to the
        // system (and no two buffers) for the names that are almost all of a volume.
        if component.is_ascii() {
            return component.to_ascii_uppercase();
        }
        system_upper(component)
    }
}

/// [`SystemUpCase`] through `LCMapStringEx`, for any text.
fn system_upper(component: &str) -> String {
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
        Self::open_rc(parent, path).ok()
    }

    /// As `open`, with the registry code when it fails.
    fn open_rc(parent: HKEY, path: &str) -> Result<Self, WIN32_ERROR> {
        let p = wide(path);
        let mut h = HKEY::default();
        // SAFETY: `p` is NUL-terminated; `h` is a valid out pointer; access is KEY_READ only.
        let rc = unsafe { RegOpenKeyExW(parent, PCWSTR(p.as_ptr()), None, KEY_READ, &mut h) };
        if rc == ERROR_SUCCESS {
            Ok(Self(h))
        } else {
            Err(rc)
        }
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

/// Provider id without the account part (`OneDrive!S-1-5-...!Personal` becomes `OneDrive`): the
/// warnings reach a log file and must not carry the user's SID or account name (H12).
fn provider_label(provider: &str) -> &str {
    provider.split('!').next().unwrap_or("")
}

/// Upper bound of one registry value, in bytes. A path is at most `MAX_CHARS` UTF-16 units.
const MAX_VALUE_BYTES: usize = MAX_CHARS * 2;

/// Expands `%VAR%` references with `ExpandEnvironmentStringsW`.
fn expand_env(s: &str) -> Option<String> {
    let src = wide(s);
    let mut buf = vec![0u16; 1024];
    loop {
        // SAFETY: `src` is NUL-terminated and outlives the call; `buf` is a valid writable
        // slice whose length the API receives through the slice.
        let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(src.as_ptr()), Some(&mut buf)) } as usize;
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
        // `n` counts the terminating NUL.
        return String::from_utf16(buf.get(..n - 1)?).ok();
    }
}

/// Turns a registry value into a sync root path. `Ok(None)` is an empty value (nothing to
/// protect); `Err` is a value that cannot be read, which the caller reports. `REG_SZ` is taken
/// as is and `REG_EXPAND_SZ` goes through `expand`.
fn decode_root_value(
    kind: u32,
    bytes: &[u8],
    expand: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<String>, &'static str> {
    if kind != REG_SZ.0 && kind != REG_EXPAND_SZ.0 {
        return Err("value is not a string");
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|&u| u != 0)
        .collect();
    let s = String::from_utf16(&units).map_err(|_| "value is not valid UTF-16")?;
    if s.is_empty() {
        return Ok(None);
    }
    if kind == REG_EXPAND_SZ.0 {
        return expand(&s)
            .map(Some)
            .ok_or("environment variables in the value cannot be expanded");
    }
    Ok(Some(s))
}

fn enum_string_values(key: &Key, provider: &str, warnings: &mut Vec<String>) -> Vec<String> {
    let provider = provider_label(provider);
    let mut out = Vec::new();
    let mut index = 0u32;
    while index < 4096 {
        // 16 383 is the longest value name the registry allows.
        let mut name = vec![0u16; 16_384];
        let mut data = vec![0u8; 4096];
        let (rc, kind, data_len) = loop {
            let mut name_len = name.len() as u32;
            let mut data_len = data.len() as u32;
            let mut kind = 0u32;
            // SAFETY: `name` and `data` are writable for the lengths passed; the type out
            // pointer is valid; reserved is `None`.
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
            // A bigger value is read again with a buffer of the size the registry reported.
            if rc == ERROR_MORE_DATA && (data_len as usize) > data.len() {
                if data_len as usize > MAX_VALUE_BYTES {
                    break (rc, kind, data_len);
                }
                data.resize(data_len as usize, 0);
                continue;
            }
            break (rc, kind, data_len);
        };
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        if rc == ERROR_SUCCESS {
            let bytes = data.get(..data_len as usize).unwrap_or_default();
            match decode_root_value(kind, bytes, &expand_env) {
                Ok(Some(s)) => out.push(s),
                Ok(None) => {}
                Err(why) => warnings.push(format!(
                    "sync root provider `{provider}`: value {index} skipped, {why}"
                )),
            }
        } else {
            warnings.push(format!(
                "sync root provider `{provider}`: value {index} cannot be read (code {})",
                rc.0
            ));
        }
        index += 1;
    }
    out
}

impl SyncRootSource for RegistrySyncRoots {
    fn sync_roots(&self) -> Vec<String> {
        self.read_sync_roots().0
    }

    fn read_sync_roots(&self) -> (Vec<String>, Vec<String>) {
        let mut warnings = Vec::new();
        let root = match Key::open_rc(HKEY_LOCAL_MACHINE, SYNC_ROOT_KEY) {
            Ok(root) => root,
            // No sync client registered: nothing to protect.
            Err(rc) if rc == ERROR_FILE_NOT_FOUND => return (Vec::new(), warnings),
            Err(rc) => {
                warnings.push(format!("SyncRootManager cannot be opened (code {})", rc.0));
                return (Vec::new(), warnings);
            }
        };
        let mut paths = Vec::new();
        for provider in enum_subkeys(&root) {
            match Key::open_rc(root.0, &format!("{provider}\\UserSyncRoots")) {
                Ok(user_roots) => {
                    paths.extend(enum_string_values(&user_roots, &provider, &mut warnings));
                }
                // A provider without per-user roots is normal.
                Err(rc) if rc == ERROR_FILE_NOT_FOUND => {}
                Err(rc) => warnings.push(format!(
                    "sync root provider `{}` cannot be read (code {})",
                    provider_label(&provider),
                    rc.0
                )),
            }
        }
        paths.sort();
        paths.dedup();
        (paths, warnings)
    }
}

/// `SteamPath` of `HKCU\Software\Valve\Steam` (read-only), with forward slashes turned into
/// backslashes. `None` when the key or the value does not exist or is not text.
#[must_use]
pub fn steam_registry_path() -> Option<String> {
    let key = Key::open(HKEY_CURRENT_USER, r"Software\Valve\Steam")?;
    let name = wide("SteamPath");
    let mut buf = vec![0u8; 2048];
    let mut len = u32::try_from(buf.len()).ok()?;
    let mut kind = REG_SZ;
    // SAFETY: `name` is NUL-terminated; `buf` and `len` describe the same writable buffer.
    let rc = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            Some(std::ptr::from_mut(&mut kind).cast()),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    if rc != ERROR_SUCCESS || kind != REG_SZ {
        return None;
    }
    let (pairs, _) = buf.get(..len as usize)?.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|u| *u != 0)
        .collect();
    let text = String::from_utf16(&units).ok()?;
    let text = text.trim().replace('/', "\\");
    (!text.is_empty()).then_some(text)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    fn fake_expand(s: &str) -> Option<String> {
        Some(s.replace("%FOO%", r"C:\Users\user"))
    }

    // The ASCII shortcut must agree with the system table on every ASCII character.
    #[test]
    fn the_ascii_shortcut_matches_the_system_table() {
        let all: String = (0u8..0x80).map(char::from).collect();
        assert_eq!(SystemUpCase.upper(&all), system_upper(&all));
        assert_eq!(SystemUpCase.upper("node_modules"), "NODE_MODULES");
        assert_eq!(SystemUpCase.upper("straße"), system_upper("straße"));
    }

    #[test]
    fn a_reg_sz_value_is_taken_as_is() {
        let got = decode_root_value(REG_SZ.0, &utf16(r"C:\Users\user\OneDrive"), &fake_expand);
        assert_eq!(got, Ok(Some(r"C:\Users\user\OneDrive".to_owned())));
    }

    #[test]
    fn a_reg_expand_sz_value_is_expanded() {
        let got = decode_root_value(REG_EXPAND_SZ.0, &utf16(r"%FOO%\Sync"), &fake_expand);
        assert_eq!(got, Ok(Some(r"C:\Users\user\Sync".to_owned())));
    }

    #[test]
    fn an_unexpandable_or_odd_value_is_an_error_not_a_silent_skip() {
        let never = |_: &str| None;
        assert!(decode_root_value(REG_EXPAND_SZ.0, &utf16("%X%"), &never).is_err());
        assert!(decode_root_value(4, &[1, 0, 0, 0], &fake_expand).is_err());
        // An unpaired surrogate is not UTF-16.
        assert!(decode_root_value(REG_SZ.0, &[0x00, 0xD8, 0, 0], &fake_expand).is_err());
        assert_eq!(decode_root_value(REG_SZ.0, &[0, 0], &fake_expand), Ok(None));
    }

    #[test]
    fn the_real_expander_resolves_a_system_variable() {
        let got = expand_env("%SystemRoot%\\x");
        assert!(got.is_some_and(|s| !s.contains('%') && s.ends_with("\\x")));
    }
}
