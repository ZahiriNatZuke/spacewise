//! Structured form of the verifier's reasons, so the screen composes the text in the user's
//! language instead of showing the English sentence of the log.
//!
//! The verdicts keep their neutral English `String` (log, history, native dialog); this module
//! turns it into `code` plus parameters. Each template here mirrors one `format!` of the
//! verifier; a reason that matches none comes out as `other` with its raw text.

use std::collections::BTreeMap;

/// One reason: a stable `code` and the values the sentence needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasonPart {
    pub code: &'static str,
    pub params: BTreeMap<&'static str, String>,
}

fn part(code: &'static str, params: &[(&'static str, &str)]) -> ReasonPart {
    ReasonPart {
        code,
        params: params.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
    }
}

fn one(seg: &str) -> Option<ReasonPart> {
    if seg == super::REASON_REVOCATION_UNCHECKED {
        return Some(part("revocation_unchecked", &[]));
    }
    if let Some(path) = seg.strip_prefix("folder writable by the current user: ") {
        return Some(part("folder_writable", &[("path", path)]));
    }
    if let Some(rest) = seg.strip_prefix("cannot read the permissions of ") {
        let (path, error) = rest.split_once(": ")?;
        return Some(part(
            "cannot_read_permissions",
            &[("path", path), ("error", error)],
        ));
    }
    if let Some(rest) = seg.strip_prefix("version ")
        && let Some((version, tail)) = rest.split_once(" of ")
        && let Some(tool) = tail.strip_suffix(" is not in the table")
    {
        return Some(part(
            "version_not_in_table",
            &[("version", version), ("tool", tool)],
        ));
    }
    if let Some(exe) = seg.strip_suffix(" is not signed") {
        return Some(part("not_signed", &[("exe", exe)]));
    }
    if let Some(exe) = seg.strip_suffix(": hash not available") {
        return Some(part("hash_unavailable", &[("exe", exe)]));
    }
    if let Some(exe) = seg.strip_suffix(" is a local build without a published hash") {
        return Some(part("local_build", &[("exe", exe)]));
    }
    if let Some(rest) =
        seg.strip_suffix("`, not an expected publisher, and its hash is not in the table")
        && let Some((exe, publisher)) = rest.split_once(" is signed by `")
    {
        return Some(part(
            "unexpected_publisher",
            &[("exe", exe), ("publisher", publisher)],
        ));
    }
    if let Some(rest) = seg.strip_suffix(')')
        && let Some((exe, sha)) = rest.split_once(": version not in the table (sha256 ")
    {
        return Some(part("hash_not_in_table", &[("exe", exe), ("sha256", sha)]));
    }
    None
}

/// Splits a joined verdict reason (`a; b`) into structured parts.
#[must_use]
pub fn parse_reason(reason: &str) -> Vec<ReasonPart> {
    let mut out: Vec<ReasonPart> = Vec::new();
    for seg in reason.split("; ") {
        match one(seg) {
            Some(p) => out.push(p),
            None => {
                // A path or message that itself contains `; ` belongs to the previous part.
                if let Some(last) = out.last_mut()
                    && last.code == "folder_writable"
                    && let Some(path) = last.params.get_mut("path")
                {
                    path.push_str("; ");
                    path.push_str(seg);
                } else {
                    out.push(part("other", &[("text", seg)]));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_folder_and_unknown_version_of_the_real_npm_case() {
        let parts = parse_reason(
            r"folder writable by the current user: C:\nvm4w\nodejs; version 11.16.0 of npm is not in the table",
        );
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].code, "folder_writable");
        assert_eq!(parts[0].params["path"], r"C:\nvm4w\nodejs");
        assert_eq!(parts[1].code, "version_not_in_table");
        assert_eq!(parts[1].params["version"], "11.16.0");
        assert_eq!(parts[1].params["tool"], "npm");
    }

    #[test]
    fn path_with_separator_stays_in_one_part() {
        let parts = parse_reason(r"folder writable by the current user: C:\a; b");
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].params["path"], r"C:\a; b");
    }

    #[test]
    fn signature_and_hash_reasons() {
        assert_eq!(parse_reason("node.exe is not signed")[0].code, "not_signed");
        assert_eq!(
            parse_reason("node.exe is signed by `X`, not an expected publisher, and its hash is not in the table")[0]
                .params["publisher"],
            "X"
        );
        assert_eq!(
            parse_reason("npm: version not in the table (sha256 ab12)")[0].params["sha256"],
            "ab12"
        );
        assert_eq!(
            parse_reason(super::super::REASON_REVOCATION_UNCHECKED)[0].code,
            "revocation_unchecked"
        );
    }

    #[test]
    fn unrecognised_text_is_kept_raw() {
        let parts = parse_reason("something new");
        assert_eq!(parts[0].code, "other");
        assert_eq!(parts[0].params["text"], "something new");
    }
}
