//! Interface language shared by the app and the CLI (decision of 2026-12-02): the app stores it
//! in `settings.json` as `language` and the CLI reads the same file for the text of its toasts.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Largest settings file the CLI reads for the language (same limit as the app, REQ-062).
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;

/// A language the app is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "en")]
    En,
}

impl Language {
    /// Spanish for any `es*` locale, English for everything else.
    #[must_use]
    pub fn from_locale_name(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        if lower == "es" || lower.starts_with("es-") || lower.starts_with("es_") {
            Self::Es
        } else {
            Self::En
        }
    }

    /// The language of the system for this user.
    #[must_use]
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            crate::ffi::locale::user_locale_name()
                .map_or(Self::Es, |name| Self::from_locale_name(&name))
        }
        #[cfg(not(windows))]
        {
            Self::Es
        }
    }

    /// The language saved in a settings file: `None` when the file is missing, too large, not
    /// JSON or has no valid `language` (an old file written before the field existed).
    #[must_use]
    pub fn read_from_settings(path: &Path) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        let mut bytes = Vec::new();
        file.take(MAX_SETTINGS_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_SETTINGS_BYTES {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        serde_json::from_value(value.get("language")?.clone()).ok()
    }

    /// The saved language, or the system one when the file has none.
    #[must_use]
    pub fn from_settings_or_system(path: &Path) -> Self {
        Self::read_from_settings(path).unwrap_or_else(Self::system)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_names_map_to_a_language() {
        assert_eq!(Language::from_locale_name("es-UY"), Language::Es);
        assert_eq!(Language::from_locale_name("es"), Language::Es);
        assert_eq!(Language::from_locale_name("ES-cu"), Language::Es);
        assert_eq!(Language::from_locale_name("en-US"), Language::En);
        assert_eq!(Language::from_locale_name("pt-BR"), Language::En);
        assert_eq!(Language::from_locale_name("est-EE"), Language::En);
    }

    #[test]
    fn the_language_is_read_from_the_settings_file() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.json");
        assert_eq!(Language::read_from_settings(&path), None);
        std::fs::write(&path, br#"{"version":3,"language":"en"}"#).expect("write");
        assert_eq!(Language::read_from_settings(&path), Some(Language::En));
        std::fs::write(&path, br#"{"version":2,"markers":{}}"#).expect("write");
        assert_eq!(Language::read_from_settings(&path), None);
        std::fs::write(&path, br#"{"language":"fr"}"#).expect("write");
        assert_eq!(Language::read_from_settings(&path), None);
        std::fs::write(&path, b"not json").expect("write");
        assert_eq!(Language::read_from_settings(&path), None);
    }
}
