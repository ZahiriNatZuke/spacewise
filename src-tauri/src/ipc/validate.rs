//! Argument validation at the IPC border (REQ-057): maximum lengths, list sizes, numeric ranges
//! and enum values are checked in Rust before anything is used.

use super::error::{IpcError, IpcResult};

/// Most entries accepted in the settings marker map.
pub const MAX_MARKER_ENTRIES: usize = 16;
/// Longest accepted marker name.
pub const MAX_MARKER_NAME_CHARS: usize = 32;
/// Longest accepted marker value (matches the settings module).
pub const MAX_MARKER_VALUE_CHARS: usize = 1024;
/// Page size limits of `get_recommendations`.
pub const MAX_PAGE_LIMIT: u32 = 500;
/// Largest `offset` of a page.
pub const MAX_PAGE_OFFSET: u32 = 1_000_000;
/// Expansion depth the explorer accepts (REQ-013 needs at least 3 levels).
pub const MIN_DEPTH: u32 = 3;
pub const MAX_DEPTH: u32 = 8;

/// Most candidates one preview may hold (REQ-057).
pub const MAX_PREVIEW_IDS: usize = 500;
/// Longest accepted id of a stored plan (the engine's ids are 32 hexadecimal characters).
pub const MAX_PLAN_ID_CHARS: usize = 64;
/// Page size limits of `get_oplog`.
pub const MAX_OPLOG_LIMIT: u32 = 500;

/// A list of ids: at most `max` entries (REQ-057), checked before anything is copied.
pub fn id_list<'a>(name: &str, ids: &'a [u32], max: usize) -> IpcResult<&'a [u32]> {
    if ids.len() > max {
        return Err(IpcError::invalid(format!(
            "«{name}» supera los {max} elementos"
        )));
    }
    Ok(ids)
}

/// Size for a dialog, in binary units with Spanish decimals.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
}

/// A text argument: not longer than `max` characters and without control characters.
pub fn text<'a>(name: &str, value: &'a str, max: usize) -> IpcResult<&'a str> {
    // Count with a bound so a 1 MB string is rejected after `max + 1` characters.
    if value.chars().take(max + 1).count() > max {
        return Err(IpcError::invalid(format!(
            "«{name}» supera los {max} caracteres"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(IpcError::invalid(format!(
            "«{name}» tiene caracteres de control"
        )));
    }
    Ok(value)
}

/// A drive letter: one ASCII letter, returned in upper case.
pub fn drive_letter(value: &str) -> IpcResult<char> {
    let value = text("unidad", value, 3)?;
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Ok(c.to_ascii_uppercase()),
        _ => Err(IpcError::invalid("«unidad» debe ser una sola letra (A-Z)")),
    }
}

/// An integer in `min..=max`.
pub fn in_range(name: &str, value: u32, min: u32, max: u32) -> IpcResult<u32> {
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(IpcError::invalid(format!(
            "«{name}» debe estar entre {min} y {max}"
        )))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn drive_letters() {
        assert_eq!(drive_letter("c"), Ok('C'));
        assert_eq!(drive_letter("D"), Ok('D'));
        for bad in ["", "CC", "1", "C:", "C:\\", "é", "..", "\u{202e}", "\0"] {
            assert!(drive_letter(bad).is_err(), "{bad:?}");
        }
        assert!(drive_letter(&"C".repeat(1_000_000)).is_err());
    }

    #[test]
    fn text_limits() {
        const TEXT_LIMIT: usize = 256;
        assert!(text("x", &"a".repeat(TEXT_LIMIT), TEXT_LIMIT).is_ok());
        assert!(text("x", &"a".repeat(TEXT_LIMIT + 1), TEXT_LIMIT).is_err());
        assert!(text("x", "a\nb", TEXT_LIMIT).is_err());
    }

    #[test]
    fn ranges() {
        assert!(in_range("n", 3, 3, 8).is_ok());
        assert!(in_range("n", 2, 3, 8).is_err());
        assert!(in_range("n", 9, 3, 8).is_err());
    }
}
