//! Path normalization shared by the protected list and the final-path check (REQ-031).
//!
//! Same shape as the output of `GetFinalPathNameByHandleW` after cleanup: no `\\?\` prefix,
//! 8.3 short names expanded, upper-cased with the volume's table, no trailing dots or spaces,
//! and any alternate data stream (`:stream`) rejected.
//!
//! The pure logic lives here; the pieces that need the OS (the volume `$UpCase` table through
//! `CompareStringOrdinal(..., TRUE)` and short-name expansion) are behind traits so the
//! Windows-backed implementations in `ffi` plug in without changing the algorithm.

use std::fmt;

/// Why a path could not be normalized. Callers must treat every error as "protected / reject".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NormalizeError {
    Empty,
    /// Alternate data stream or a stray `:` after the drive letter.
    AlternateStream,
    /// Not an absolute drive-letter or UNC path.
    NotAbsolute,
    /// Contains a character that is never valid in a Windows path.
    InvalidChar,
}

impl fmt::Display for NormalizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Empty => "empty path",
            Self::AlternateStream => "alternate data stream in path",
            Self::NotAbsolute => "path is not absolute",
            Self::InvalidChar => "invalid character in path",
        };
        f.write_str(text)
    }
}

impl std::error::Error for NormalizeError {}

/// Case folding with the volume's table (`$UpCase`).
pub trait UpCase {
    fn upper(&self, component: &str) -> String;
}

/// Fallback folding with Unicode simple uppercase. Production uses the volume table.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnicodeUpCase;

impl UpCase for UnicodeUpCase {
    fn upper(&self, component: &str) -> String {
        component
            .chars()
            .map(|c| {
                let mut up = c.to_uppercase();
                match (up.next(), up.next()) {
                    (Some(u), None) => u,
                    _ => c,
                }
            })
            .collect()
    }
}

/// Expands one 8.3 short component to its long name, given the already-expanded parent.
pub trait ShortNames {
    fn expand(&self, parent: &str, component: &str) -> Option<String>;
}

/// No file system access: short names stay as they are.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoShortNames;

impl ShortNames for NoShortNames {
    fn expand(&self, _parent: &str, _component: &str) -> Option<String> {
        None
    }
}

/// A normalized, absolute path in the canonical comparison form (`C:\WINDOWS\SYSTEM32`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NormalizedPath(String);

impl NormalizedPath {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn is_unc(&self) -> bool {
        self.0.starts_with("\\\\")
    }

    fn parts(&self) -> impl Iterator<Item = &str> {
        self.0.split('\\').filter(|c| !c.is_empty())
    }

    /// Number of components below the root (`C:` is 0, `C:\A\B` is 2; for UNC the root is
    /// `\\server\share`).
    #[must_use]
    pub fn depth(&self) -> usize {
        let root_parts = if self.is_unc() { 2 } else { 1 };
        self.parts().count().saturating_sub(root_parts)
    }

    /// True when `self` equals `other` or lies below it, compared per component.
    #[must_use]
    pub fn starts_with(&self, other: &Self) -> bool {
        if self.is_unc() != other.is_unc() {
            return false;
        }
        let mut mine = self.parts();
        other.parts().all(|t| mine.next() == Some(t))
    }
}

impl fmt::Display for NormalizedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Normalizes `input`. Fails closed: any doubt is an error.
pub fn normalize(
    input: &str,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
) -> Result<NormalizedPath, NormalizeError> {
    if input.trim().is_empty() {
        return Err(NormalizeError::Empty);
    }
    let mut s = input.replace('/', "\\");

    // Strip the extended-length / NT prefixes.
    let unc = if let Some(rest) =
        strip_prefix_ci(&s, r"\\?\UNC\").or_else(|| strip_prefix_ci(&s, r"\\.\UNC\"))
    {
        s = rest.to_owned();
        true
    } else {
        if let Some(rest) = s
            .strip_prefix(r"\\?\")
            .or_else(|| s.strip_prefix(r"\??\"))
            .or_else(|| s.strip_prefix(r"\\.\"))
        {
            s = rest.to_owned();
            false
        } else {
            s.starts_with("\\\\")
        }
    };

    if s.chars()
        .any(|c| matches!(c, '\0' | '<' | '>' | '"' | '|' | '?' | '*') || c.is_control())
    {
        return Err(NormalizeError::InvalidChar);
    }

    let (root, rest): (String, String) = if unc {
        let body = s.trim_start_matches('\\');
        let mut parts = body.splitn(3, '\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        if server.is_empty() || share.is_empty() {
            return Err(NormalizeError::NotAbsolute);
        }
        check_no_colon(server)?;
        check_no_colon(share)?;
        (
            format!("\\\\{}\\{}", upcase.upper(server), upcase.upper(share)),
            parts.next().unwrap_or("").to_owned(),
        )
    } else {
        let bytes = s.as_bytes();
        if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
            return Err(if s.contains(':') {
                NormalizeError::AlternateStream
            } else {
                NormalizeError::NotAbsolute
            });
        }
        let drive = (bytes[0] as char).to_ascii_uppercase();
        let rest = &s[2..];
        if !rest.is_empty() && !rest.starts_with('\\') {
            return Err(NormalizeError::NotAbsolute);
        }
        (format!("{drive}:"), rest.to_owned())
    };

    let mut stack: Vec<String> = Vec::new();
    for raw in rest.split('\\') {
        if raw.is_empty() || raw == "." {
            continue;
        }
        check_no_colon(raw)?;
        if raw == ".." {
            stack.pop();
            continue;
        }
        let trimmed = raw.trim_end_matches(['.', ' ']);
        if trimmed.is_empty() {
            continue;
        }
        // The expanded parent is only needed for a possible short name: building it for every
        // component made each path cost quadratic in its depth.
        let comp = if trimmed.contains('~')
            && let Some(long) = short.expand(&rebuild(&root, &stack), trimmed)
        {
            long
        } else {
            trimmed.to_owned()
        };
        stack.push(upcase.upper(&comp));
    }
    Ok(NormalizedPath(rebuild(&root, &stack)))
}

/// Normalized form of the entry `name` inside the already normalized folder `parent`: the same
/// as normalizing the joined path, without redoing the components of `parent`. `None` when the
/// name needs the whole algorithm (separators, `.` or `..`, a `:`, a character that is never
/// valid, or nothing left once trailing dots and spaces go): the caller then normalizes the full
/// path, which may fail closed.
#[must_use]
pub fn normalize_child(
    parent: &NormalizedPath,
    name: &str,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
) -> Option<NormalizedPath> {
    if name.chars().any(|c| {
        matches!(
            c,
            '\\' | '/' | ':' | '\0' | '<' | '>' | '"' | '|' | '?' | '*'
        ) || c.is_control()
    }) {
        return None;
    }
    let trimmed = name.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || name == "." || name == ".." {
        return None;
    }
    let long = if trimmed.contains('~') {
        short.expand(parent.as_str(), trimmed)
    } else {
        None
    };
    let comp = upcase.upper(long.as_deref().unwrap_or(trimmed));
    let mut out = String::with_capacity(parent.0.len() + 1 + comp.len());
    out.push_str(&parent.0);
    out.push('\\');
    out.push_str(&comp);
    Some(NormalizedPath(out))
}

/// Normalizes with the Unicode fallback folding and no short-name expansion.
pub fn normalize_basic(input: &str) -> Result<NormalizedPath, NormalizeError> {
    normalize(input, &UnicodeUpCase, &NoShortNames)
}

fn rebuild(root: &str, stack: &[String]) -> String {
    let mut out = root.to_owned();
    for c in stack {
        out.push('\\');
        out.push_str(c);
    }
    out
}

fn check_no_colon(component: &str) -> Result<(), NormalizeError> {
    if component.contains(':') {
        Err(NormalizeError::AlternateStream)
    } else {
        Ok(())
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl ShortNames for Fake {
        fn expand(&self, parent: &str, c: &str) -> Option<String> {
            match (parent, c) {
                ("C:", "PROGRA~1") => Some("Program Files".into()),
                ("C:\\PROGRAM FILES", "COMMON~1") => Some("Common Files".into()),
                _ => None,
            }
        }
    }

    fn n(s: &str) -> Result<String, NormalizeError> {
        normalize(s, &UnicodeUpCase, &Fake).map(|p| p.to_string())
    }

    #[test]
    fn strips_prefix_and_uppercases() {
        assert_eq!(
            n(r"\\?\c:\windows\System32").unwrap(),
            r"C:\WINDOWS\SYSTEM32"
        );
        assert_eq!(n(r"c:/windows//system32/").unwrap(), r"C:\WINDOWS\SYSTEM32");
    }

    #[test]
    fn expands_short_names() {
        assert_eq!(
            n(r"C:\PROGRA~1\COMMON~1\x").unwrap(),
            r"C:\PROGRAM FILES\COMMON FILES\X"
        );
    }

    // The incremental form must give exactly what normalizing the joined path gives, or hand the
    // name back to the full algorithm.
    #[test]
    fn a_child_normalizes_like_the_joined_path() {
        let parent = normalize(r"C:\PROGRA~1", &UnicodeUpCase, &Fake).unwrap();
        for name in [
            "Common Files",
            "COMMON~1",
            "dir. .",
            "ñandú",
            "a b",
            ".git",
            "x~y",
        ] {
            let child = normalize_child(&parent, name, &UnicodeUpCase, &Fake).unwrap();
            let joined = normalize(&format!(r"C:\PROGRA~1\{name}"), &UnicodeUpCase, &Fake);
            assert_eq!(Ok(child), joined, "{name}");
        }
        let root = normalize(r"C:\", &UnicodeUpCase, &Fake).unwrap();
        assert_eq!(
            normalize_child(&root, "PROGRA~1", &UnicodeUpCase, &Fake).map(|p| p.to_string()),
            Some(r"C:\PROGRAM FILES".to_owned())
        );
        for name in ["", ".", "..", "...", "a:b", "a\\b", "a/b", "a?", "a\u{1}"] {
            assert_eq!(
                normalize_child(&parent, name, &UnicodeUpCase, &Fake),
                None,
                "{name:?}"
            );
        }
    }

    #[test]
    fn trims_trailing_dots_and_spaces() {
        assert_eq!(n(r"C:\Windows. \a. .").unwrap(), r"C:\WINDOWS\A");
        assert_eq!(n(r"C:\Windows\..\Users").unwrap(), r"C:\USERS");
    }

    #[test]
    fn rejects_streams_and_relative() {
        assert_eq!(
            n(r"C:\Windows:stream"),
            Err(NormalizeError::AlternateStream)
        );
        assert_eq!(
            n(r"C:\Windows\a.txt:$DATA"),
            Err(NormalizeError::AlternateStream)
        );
        assert_eq!(n(r"Windows\x"), Err(NormalizeError::NotAbsolute));
        assert_eq!(n(r"C:Windows"), Err(NormalizeError::NotAbsolute));
        assert_eq!(n(""), Err(NormalizeError::Empty));
        assert_eq!(n("C:\\a\\b*"), Err(NormalizeError::InvalidChar));
    }

    #[test]
    fn unc_forms() {
        assert_eq!(n(r"\\?\UNC\srv\share\Dir").unwrap(), r"\\SRV\SHARE\DIR");
        assert_eq!(n(r"\\srv\share").unwrap(), r"\\SRV\SHARE");
        assert_eq!(n(r"\\srv"), Err(NormalizeError::NotAbsolute));
    }

    #[test]
    fn starts_with_is_per_component() {
        let a = normalize_basic(r"C:\Windows\System32").unwrap();
        let b = normalize_basic(r"C:\Windows").unwrap();
        let c = normalize_basic(r"C:\Win").unwrap();
        assert!(a.starts_with(&b));
        assert!(b.starts_with(&b));
        assert!(!b.starts_with(&a));
        assert!(!b.starts_with(&c));
        assert_eq!(a.depth(), 2);
    }
}
