//! The crash report and its closed contract (`services/reports/contract.json`, REQ-012).
//!
//! The same rules run when a report is made, when a stored one is read back and in the tests that
//! read the shared contract file: a report that does not pass is never written or sent.

use serde::{Deserialize, Serialize};

/// Largest body the service accepts.
pub const MAX_BODY_BYTES: usize = 2048;
/// Text that stands for a message that was not allowed through.
pub const OMITTED: &str = "message omitted";
/// Longest message.
const MAX_MESSAGE: usize = 300;
/// Longest place.
const MAX_PLACE: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Install {
    Installed,
    Portable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arch {
    #[serde(rename = "x86_64")]
    X86_64,
    #[serde(rename = "aarch64")]
    Aarch64,
    #[serde(rename = "x86")]
    X86,
}

impl Arch {
    /// The architecture this build was made for.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_arch = "aarch64") {
            Self::Aarch64
        } else if cfg!(target_arch = "x86") {
            Self::X86
        } else {
            Self::X86_64
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Es,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Panic,
    Startup,
    Ui,
}

/// What the interface may report: a closed list, never the text of the error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiKind {
    Render,
    Error,
    Rejection,
}

impl UiKind {
    #[must_use]
    pub const fn place(self) -> &'static str {
        match self {
            Self::Render => "ui:render",
            Self::Error => "ui:error",
            Self::Rejection => "ui:rejection",
        }
    }
}

/// One report, field by field the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub schema: u32,
    pub id: String,
    pub version: String,
    pub install: Install,
    pub windows: u32,
    pub arch: Arch,
    pub lang: Lang,
    pub kind: Kind,
    pub place: String,
    pub message: String,
}

/// Why a report does not pass the contract.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("informe inválido: {0}")]
pub struct ReportError(pub &'static str);

fn is_crate_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_project_place(place: &str) -> bool {
    if place.len() > MAX_PLACE || place.contains("..") {
        return false;
    }
    let Some((file, line)) = place.rsplit_once(':') else {
        return false;
    };
    (file.starts_with("crates/") || file.starts_with("src-tauri/"))
        && file.ends_with(".rs")
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'))
        && !line.is_empty()
        && line.len() <= 9
        && line.bytes().all(|b| b.is_ascii_digit())
}

/// A message the contract allows: printable ASCII, no backslash, no `://`, no `@`, no drive.
#[must_use]
pub fn message_is_allowed(message: &str) -> bool {
    if message == OMITTED {
        return true;
    }
    let bytes = message.as_bytes();
    if bytes.is_empty()
        || bytes.len() > MAX_MESSAGE
        || !bytes.iter().all(|b| (0x20..=0x7e).contains(b))
        || bytes.iter().any(|b| matches!(b, b'\\' | b'@'))
        || message.contains("://")
    {
        return false;
    }
    !bytes
        .windows(3)
        .any(|w| w[0].is_ascii_alphabetic() && w[1] == b':' && w[2] == b'/')
}

fn version_is_valid(version: &str) -> bool {
    let (core, suffix) = match version.split_once('-') {
        Some((core, suffix)) => (core, Some(suffix)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    let numbers = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()));
    numbers
        && suffix.is_none_or(|s| {
            (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        })
}

impl Report {
    /// Checks every rule of the contract.
    ///
    /// # Errors
    /// The first field that does not pass.
    pub fn validate(&self) -> Result<(), ReportError> {
        if self.schema != 1 {
            return Err(ReportError("schema"));
        }
        if self.id.len() != 32
            || !self
                .id
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(ReportError("id"));
        }
        if !version_is_valid(&self.version) {
            return Err(ReportError("version"));
        }
        if !(10_000..=99_999).contains(&self.windows) {
            return Err(ReportError("windows"));
        }
        let ui_place = matches!(
            self.place.as_str(),
            "ui:render" | "ui:error" | "ui:rejection"
        );
        let place_ok = if self.kind == Kind::Ui {
            ui_place
        } else {
            !ui_place
                && (self.place == "unknown"
                    || self.place.strip_prefix("dep:").is_some_and(is_crate_name)
                    || is_project_place(&self.place))
        };
        if !place_ok {
            return Err(ReportError("place"));
        }
        if !message_is_allowed(&self.message) {
            return Err(ReportError("message"));
        }
        Ok(())
    }

    /// Reads and validates a report from JSON text.
    ///
    /// # Errors
    /// The text is not a report of the contract.
    pub fn parse(text: &str) -> Result<Self, ReportError> {
        if text.len() > MAX_BODY_BYTES {
            return Err(ReportError("size"));
        }
        let report: Self = serde_json::from_str(text).map_err(|_| ReportError("shape"))?;
        report.validate()?;
        Ok(report)
    }

    /// The exact text that is shown and sent, with indentation.
    ///
    /// # Errors
    /// The report does not pass the contract or is too big.
    pub fn payload(&self) -> Result<String, ReportError> {
        self.validate()?;
        let text = serde_json::to_string_pretty(self).map_err(|_| ReportError("shape"))?;
        if text.len() > MAX_BODY_BYTES {
            return Err(ReportError("size"));
        }
        Ok(text)
    }
}

/// A panic message that may go out: a fixed text of the program, or one of the known templates of
/// Rust with numbers. Any other formatted text could carry a name, a path or a value.
#[must_use]
pub fn classify_message(fixed: Option<&'static str>, formatted: Option<&str>) -> String {
    if let Some(text) = fixed {
        return if message_is_allowed(text) {
            text.to_owned()
        } else {
            OMITTED.to_owned()
        };
    }
    match formatted {
        Some(text) if is_known_template(text) && message_is_allowed(text) => text.to_owned(),
        _ => OMITTED.to_owned(),
    }
}

/// `true` when `text` is `parts[0] N parts[1] N ...` with decimal numbers in the gaps.
fn matches_numbers(text: &str, parts: &[&str]) -> bool {
    let Some(mut rest) = text.strip_prefix(parts[0]) else {
        return false;
    };
    for part in &parts[1..] {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || digits > 20 {
            return false;
        }
        match rest[digits..].strip_prefix(part) {
            Some(next) => rest = next,
            None => return false,
        }
    }
    rest.is_empty()
}

fn is_known_template(text: &str) -> bool {
    const NUMERIC: &[&[&str]] = &[
        &["index out of bounds: the len is ", " but the index is ", ""],
        &["range end index ", " out of range for slice of length ", ""],
        &[
            "range start index ",
            " out of range for slice of length ",
            "",
        ],
        &["slice index starts at ", " but ends at ", ""],
        &["removal index (is ", ") should be < len (is ", ")"],
        &["insertion index (is ", ") should be <= len (is ", ")"],
        &["swap_remove index (is ", ") should be < len (is ", ")"],
        &["assertion failed: mid <= self.len()"],
    ];
    const FIXED: &[&str] = &[
        "called `Option::unwrap()` on a `None` value",
        "already borrowed: BorrowMutError",
        "already mutably borrowed: BorrowError",
        "attempt to divide by zero",
        "attempt to calculate the remainder with a divisor of zero",
        "attempt to add with overflow",
        "attempt to subtract with overflow",
        "attempt to multiply with overflow",
        "attempt to negate with overflow",
        "attempt to shift left with overflow",
        "attempt to shift right with overflow",
        "explicit panic",
    ];
    FIXED.contains(&text)
        || NUMERIC
            .iter()
            .any(|parts| parts.len() > 1 && matches_numbers(text, parts))
}

/// The place of a panic: relative to the project, or `dep:<crate>`; never a path of the machine
/// that built it. `file` is what `Location::file()` gives.
#[must_use]
pub fn place_of(file: &str, line: u32) -> String {
    let path = file.replace('\\', "/");
    // A dependency from the registry or git checkouts: `.../registry/src/<index>/<crate>-<ver>/...`.
    for marker in ["/registry/src/", "/git/checkouts/"] {
        if let Some(at) = path.find(marker) {
            let mut parts = path[at + marker.len()..].split('/');
            let _index = parts.next();
            if let Some(folder) = parts.next() {
                return dependency_name(folder)
                    .map_or_else(|| "unknown".to_owned(), |n| format!("dep:{n}"));
            }
            return "unknown".to_owned();
        }
    }
    // Inside the project: from the first `crates/` or `src-tauri/` segment of a path that is
    // already relative to it.
    let relative = path.strip_prefix("./").unwrap_or(&path);
    let candidate = format!("{relative}:{line}");
    if (relative.starts_with("crates/") || relative.starts_with("src-tauri/"))
        && is_project_place(&candidate)
    {
        return candidate;
    }
    "unknown".to_owned()
}

/// `serde_json-1.0.140` -> `serde_json`.
fn dependency_name(folder: &str) -> Option<String> {
    let mut end = folder.len();
    for (at, _) in folder.match_indices('-') {
        if folder[at + 1..].starts_with(|c: char| c.is_ascii_digit()) {
            end = at;
            break;
        }
    }
    let name = &folder[..end];
    is_crate_name(name).then(|| name.to_owned())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    const CONTRACT: &str = include_str!("../../../services/reports/contract.json");

    // The valid reports of the shared contract are built and the invalid ones are rejected.
    #[test]
    fn the_shared_contract_is_honoured() {
        let contract: serde_json::Value = serde_json::from_str(CONTRACT).expect("contract");
        let valid = contract["valid"].as_array().expect("valid");
        assert!(!valid.is_empty());
        for case in valid {
            let text = serde_json::to_string(&case["report"]).unwrap();
            Report::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", case["name"]));
        }
        let invalid = contract["invalid"].as_array().expect("invalid");
        assert!(invalid.len() > 20);
        for case in invalid {
            let text = serde_json::to_string(&case["report"]).unwrap();
            assert!(Report::parse(&text).is_err(), "{}", case["name"]);
        }
    }

    #[test]
    fn a_report_fits_the_body_limit_at_its_longest() {
        let report = Report {
            schema: 1,
            id: "0".repeat(32),
            version: "99.99.99-aaaaaaaaaaaaaaaaaaaa".to_owned(),
            install: Install::Portable,
            windows: 99_999,
            arch: Arch::Aarch64,
            lang: Lang::En,
            kind: Kind::Panic,
            place: format!("crates/{}.rs:1", "a".repeat(140)),
            message: "m".repeat(300),
        };
        assert!(report.payload().expect("payload").len() <= MAX_BODY_BYTES);
    }

    #[test]
    fn only_fixed_text_or_known_templates_are_messages() {
        assert_eq!(classify_message(Some("fixed text"), None), "fixed text");
        // A fixed text that looks like a path is not let through.
        assert_eq!(classify_message(Some(r"boom C:\secret"), None), OMITTED);
        assert_eq!(
            classify_message(
                None,
                Some("index out of bounds: the len is 3 but the index is 7")
            ),
            "index out of bounds: the len is 3 but the index is 7"
        );
        assert_eq!(
            classify_message(None, Some("attempt to add with overflow")),
            "attempt to add with overflow"
        );
        for bad in [
            "index out of bounds: the len is x but the index is 7",
            "index out of bounds: the len is 3 but the index is 7 in Cuentas Maria",
            "cannot open Maria's file",
            "called `Result::unwrap()` on an `Err` value: Os { code: 5 }",
            "",
        ] {
            assert_eq!(classify_message(None, Some(bad)), OMITTED, "{bad}");
        }
        assert_eq!(classify_message(None, None), OMITTED);
    }

    #[test]
    fn the_place_is_relative_or_a_dependency_never_a_path_of_the_machine() {
        assert_eq!(
            place_of("src-tauri/src/ipc/scan.rs", 120),
            "src-tauri/src/ipc/scan.rs:120"
        );
        assert_eq!(
            place_of(r"crates\scanner\src\persist.rs", 7),
            "crates/scanner/src/persist.rs:7"
        );
        assert_eq!(
            place_of(
                r"C:\Users\user\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\serde_json-1.0.140\src\de.rs",
                9
            ),
            "dep:serde_json"
        );
        assert_eq!(
            place_of(r"C:\Users\user\work\spacewise\src-tauri\src\main.rs", 3),
            "unknown"
        );
        assert_eq!(
            place_of("/rustc/abc123/library/core/src/option.rs", 3),
            "unknown"
        );
        assert_eq!(place_of(r"\\server\share\x.rs", 3), "unknown");
        assert_eq!(place_of(r"\\?\C:\x\crates\a.rs", 3), "unknown");
        assert_eq!(place_of("src/lib.rs", 3), "unknown");
    }
}
