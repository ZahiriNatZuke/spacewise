//! The user's UI language, for the default of the `language` setting.

#![cfg(windows)]

use windows::Win32::Globalization::GetUserDefaultLocaleName;

/// Locale name such as `es-UY` or `en-US` (`None` if the call fails).
#[must_use]
pub fn user_locale_name() -> Option<String> {
    let mut buffer = [0u16; 85];
    // SAFETY: `buffer` is valid for writes of its whole length, which the API receives as a slice.
    let len = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    let units = usize::try_from(len).ok()?.checked_sub(1)?;
    String::from_utf16(buffer.get(..units)?).ok()
}
