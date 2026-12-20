//! Interface language shared by the app and the CLI (decision of 2026-12-02): the app stores it
//! in `settings.json` as `language` and the CLI reads the same file for the text of its toasts.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Largest settings file the CLI reads for the language (same limit as the app, REQ-062).
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;

/// Name of the file, next to `settings.json`, that holds a language version 0.6 does not know.
pub const SIBLING_FILE_NAME: &str = "language.json";

/// Largest sibling file that is read: it holds one short object.
const MAX_SIBLING_BYTES: u64 = 256;

/// A language the app is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "pt")]
    Pt,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "it")]
    It,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SiblingFile {
    language: Language,
}

impl Language {
    /// Every language of the app, in the order of the picker.
    pub const ALL: [Self; 5] = [Self::Es, Self::En, Self::Pt, Self::Fr, Self::It];

    /// The code of the language: `es`, `en`, `pt`, `fr` or `it`.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
            Self::Pt => "pt",
            Self::Fr => "fr",
            Self::It => "it",
        }
    }

    /// The language that has this code, if any.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// The language of a locale name such as `es-UY` or `pt_BR`; English for any other.
    #[must_use]
    pub fn from_locale_name(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        let primary = lower.split(['-', '_']).next().unwrap_or("");
        Self::from_code(primary).unwrap_or(Self::En)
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

    /// What `settings.json` holds for this language, so that version 0.6 can still read the file
    /// (it knows only `es` and `en`): the languages added later are saved as `en` there, and the
    /// real one goes to [`SIBLING_FILE_NAME`].
    #[must_use]
    pub fn on_disk(self) -> Self {
        match self {
            Self::Es => Self::Es,
            Self::En | Self::Pt | Self::Fr | Self::It => Self::En,
        }
    }

    /// The path of the sibling file of a settings file.
    #[must_use]
    pub fn sibling_path(settings_path: &Path) -> PathBuf {
        settings_path.with_file_name(SIBLING_FILE_NAME)
    }

    /// The real language, given what `settings.json` says: when it says English, a valid sibling
    /// file with `pt`, `fr` or `it` wins; anything else in the sibling is ignored.
    #[must_use]
    pub fn resolve(settings_path: &Path, in_settings: Self) -> Self {
        if in_settings != Self::En {
            return in_settings;
        }
        match read_sibling(&Self::sibling_path(settings_path)) {
            Some(real @ (Self::Pt | Self::Fr | Self::It)) => real,
            _ => in_settings,
        }
    }

    /// Keeps the sibling file in step with the language just saved: written for `pt`, `fr` and
    /// `it`, removed for `es` and `en`.
    ///
    /// # Errors
    /// The file could not be written or removed.
    pub fn save_sibling(settings_path: &Path, language: Self) -> std::io::Result<()> {
        let path = Self::sibling_path(settings_path);
        match language {
            Self::Es | Self::En => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Self::Pt | Self::Fr | Self::It => {
                let bytes = serde_json::to_vec(&SiblingFile { language })
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                let tmp = path.with_extension("json.tmp");
                let written = std::fs::File::create(&tmp).and_then(|mut file| {
                    file.write_all(&bytes)?;
                    file.sync_all()
                });
                if let Err(e) = written {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
                std::fs::rename(&tmp, &path).inspect_err(|_| {
                    let _ = std::fs::remove_file(&tmp);
                })
            }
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
        let in_settings = serde_json::from_value(value.get("language")?.clone()).ok()?;
        Some(Self::resolve(path, in_settings))
    }

    /// The saved language, or the system one when the file has none.
    #[must_use]
    pub fn from_settings_or_system(path: &Path) -> Self {
        Self::read_from_settings(path).unwrap_or_else(Self::system)
    }
}

/// The language in a sibling file, `None` when it is missing, too big or not valid.
fn read_sibling(path: &Path) -> Option<Language> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_SIBLING_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_SIBLING_BYTES {
        return None;
    }
    serde_json::from_slice::<SiblingFile>(&bytes)
        .ok()
        .map(|f| f.language)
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
        assert_eq!(Language::from_locale_name("pt-BR"), Language::Pt);
        assert_eq!(Language::from_locale_name("pt_PT"), Language::Pt);
        assert_eq!(Language::from_locale_name("fr-CA"), Language::Fr);
        assert_eq!(Language::from_locale_name("IT"), Language::It);
        assert_eq!(Language::from_locale_name("de-DE"), Language::En);
        assert_eq!(Language::from_locale_name("est-EE"), Language::En);
        assert_eq!(Language::from_locale_name("fra-FR"), Language::En);
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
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
        assert_eq!(Language::read_from_settings(&path), Some(Language::Fr));
        std::fs::write(&path, br#"{"language":"xx"}"#).expect("write");
        assert_eq!(Language::read_from_settings(&path), None);
        std::fs::write(&path, b"not json").expect("write");
        assert_eq!(Language::read_from_settings(&path), None);
    }

    #[test]
    fn a_new_language_lives_in_the_sibling_file_and_settings_keep_english() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("settings.json");
        let sibling = Language::sibling_path(&path);
        std::fs::write(&path, br#"{"version":7,"language":"en"}"#).expect("write");
        Language::save_sibling(&path, Language::Pt).expect("save");
        assert_eq!(Language::read_from_settings(&path), Some(Language::Pt));
        // A sibling is ignored when settings say Spanish, or when it holds something else.
        std::fs::write(&path, br#"{"language":"es"}"#).expect("write");
        assert_eq!(Language::read_from_settings(&path), Some(Language::Es));
        std::fs::write(&path, br#"{"language":"en"}"#).expect("write");
        for bad in [
            &br#"{"language":"es"}"#[..],
            br#"{"language":"xx"}"#,
            br#"{"language":"fr","x":1}"#,
            b"nope",
            &[b' '; 400],
        ] {
            std::fs::write(&sibling, bad).expect("write");
            assert_eq!(Language::read_from_settings(&path), Some(Language::En));
        }
        Language::save_sibling(&path, Language::It).expect("save");
        assert_eq!(Language::read_from_settings(&path), Some(Language::It));
        Language::save_sibling(&path, Language::Es).expect("save");
        assert!(!sibling.exists());
        Language::save_sibling(&path, Language::En).expect("a missing sibling is fine");
        assert_eq!(Language::Fr.on_disk(), Language::En);
        assert_eq!(Language::Es.on_disk(), Language::Es);
    }
}
