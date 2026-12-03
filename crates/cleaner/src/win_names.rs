//! Names that Windows changes before they reach the file system.
//!
//! Without the `\?\` prefix Win32 strips trailing dots and spaces from every component and
//! treats DOS device names (`CON`, `NUL`, `COM1`, ...) as devices. A path that is checked by
//! handle as `x.` can then act on `x`, a different item that nobody checked. Callers that hand a
//! path to an API that normalizes it (the shell, `CreateProcessW`) must refuse such paths.

use std::path::Path;

const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

/// `true` when `name` is a DOS device name, with or without an extension, in any case.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    if RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        return true;
    }
    let lower = stem.to_ascii_lowercase();
    ["com", "lpt"].iter().any(|p| {
        lower
            .strip_prefix(p)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
    })
}

/// `true` when some component of `path` ends in `.` or a space, or is a reserved DOS name.
/// The prefixes `\?\` and `\?\UNC\`, the drive (`C:`) and the `.` and `..` components are not
/// names and do not count.
#[must_use]
pub fn is_altered_by_windows(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let rest = text
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| text.strip_prefix(r"\\?\"))
        .unwrap_or(&text);
    rest.split(['\\', '/'])
        .filter(|c| !c.is_empty() && *c != "." && *c != "..")
        .filter(|c| !(c.len() == 2 && c.ends_with(':')))
        .any(|c| c.ends_with('.') || c.ends_with(' ') || is_reserved(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn altered(p: &str) -> bool {
        is_altered_by_windows(Path::new(p))
    }

    #[test]
    fn trailing_dot_or_space_is_altered() {
        assert!(altered(r"\\?\C:\a\x."));
        assert!(altered(r"C:\a\x \b"));
        assert!(altered(r"C:\a.\b"));
    }

    #[test]
    fn reserved_names_are_altered_with_or_without_extension() {
        for n in [
            "CON",
            "con.txt",
            "COM1",
            "LPT9.log",
            "nul",
            "Aux.tar.gz",
            "prn",
        ] {
            assert!(altered(&format!(r"C:\a\{n}")), "{n}");
        }
    }

    #[test]
    fn ordinary_names_are_not_altered() {
        for p in [
            r"C:\a\CONSOLE",
            r"C:\a\x.y",
            r"\\?\C:\a\v22\node.exe",
            r"C:\a\COM0",
            r"C:\a\COM10",
            r"C:\a\..\b\.\c",
            r"\\?\UNC\server\share\f",
            r"C:\",
        ] {
            assert!(!altered(p), "{p}");
        }
    }
}
