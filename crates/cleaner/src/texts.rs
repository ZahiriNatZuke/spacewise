//! The texts the Rust side shows to a person (native dialogs, toasts of scheduled tasks, reasons of
//! the tool verifier, start-up errors), in the five languages of the app.
//!
//! Each language is one flat JSON file (`texts/<code>.json`) of dotted keys such as
//! `dialog.permanent.content`, whose values carry `{name}` placeholders. A key missing in a
//! language falls back to English, and one missing in English gives the key itself: a text can be
//! wrong but the lookup never panics. A plural is two keys, `<key>.one` and `<key>.other`.
//! A value put in a placeholder is inserted once and never scanned again, because paths and
//! reasons come from outside.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::language::Language;

const SOURCES: [(Language, &str); 5] = [
    (Language::Es, include_str!("texts/es.json")),
    (Language::En, include_str!("texts/en.json")),
    (Language::Pt, include_str!("texts/pt.json")),
    (Language::Fr, include_str!("texts/fr.json")),
    (Language::It, include_str!("texts/it.json")),
];

type Catalog = HashMap<String, String>;

fn parse(source: &str) -> Catalog {
    serde_json::from_str(source).unwrap_or_default()
}

fn catalogs() -> &'static [(Language, Catalog)] {
    static CATALOGS: OnceLock<Vec<(Language, Catalog)>> = OnceLock::new();
    CATALOGS.get_or_init(|| SOURCES.iter().map(|(l, s)| (*l, parse(s))).collect())
}

fn catalog(language: Language) -> Option<&'static Catalog> {
    catalogs()
        .iter()
        .find(|(l, _)| *l == language)
        .map(|(_, c)| c)
}

/// The template of `key` in `language`, else in English, else the key itself.
fn template(language: Language, key: &str) -> &str {
    pick(catalog(language), catalog(Language::En), key)
}

/// `key` in `own`, else in `english`, else the key itself.
fn pick<'a>(own: Option<&'a Catalog>, english: Option<&'a Catalog>, key: &'a str) -> &'a str {
    own.and_then(|c| c.get(key))
        .or_else(|| english.and_then(|c| c.get(key)))
        .map_or(key, String::as_str)
}

/// Fills the `{name}` placeholders of `template` in one pass: a value is never scanned for more
/// placeholders. A placeholder with no value stays as it is.
#[must_use]
pub fn fill(template: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match params.iter().find(|(n, _)| *n == name) {
                    Some((_, value)) => out.push_str(value),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of `key` in `language` with its placeholders filled.
#[must_use]
pub fn text(language: Language, key: &str, params: &[(&str, &str)]) -> String {
    fill(template(language, key), params)
}

/// Whether `n` takes the singular form (`.one`). Portuguese and French count 0 as singular.
#[must_use]
pub fn is_singular(language: Language, n: u64) -> bool {
    match language {
        Language::Es | Language::En | Language::It => n == 1,
        Language::Pt | Language::Fr => n <= 1,
    }
}

/// The plural text of `key`: `<key>.one` or `<key>.other`, with `{count}` set to `n`.
#[must_use]
pub fn plural(language: Language, key: &str, n: u64, params: &[(&str, &str)]) -> String {
    let form = if is_singular(language, n) {
        "one"
    } else {
        "other"
    };
    let count = n.to_string();
    let mut all: Vec<(&str, &str)> = params.to_vec();
    all.push(("count", &count));
    text(language, &format!("{key}.{form}"), &all)
}

/// A size in binary units with one decimal: `340 MB`, `1,5 GB`; a comma in every language but
/// English, which uses a point.
#[must_use]
pub fn format_size(language: Language, bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    #[allow(clippy::cast_precision_loss)]
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let number = format!("{value:.1}");
    let number = match language {
        Language::En => number,
        Language::Es | Language::Pt | Language::Fr | Language::It => number.replace('.', ","),
    };
    format!("{number} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(value: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = value;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            let close = after.find('}').expect("an unclosed placeholder");
            out.insert(after[..close].to_owned());
            rest = &after[close + 1..];
        }
        out
    }

    #[test]
    fn the_five_files_have_the_same_keys_and_placeholders() {
        let english: Catalog = serde_json::from_str(SOURCES[1].1).expect("en.json parses");
        assert!(english.len() > 100);
        for (language, source) in SOURCES {
            let other: Catalog = serde_json::from_str(source).expect("a text file parses");
            let keys: BTreeSet<_> = other.keys().collect();
            let want: BTreeSet<_> = english.keys().collect();
            assert_eq!(keys, want, "{}: keys differ from en", language.code());
            for (key, value) in &other {
                assert_eq!(
                    placeholders(value),
                    placeholders(&english[key]),
                    "{}: placeholders of {key}",
                    language.code()
                );
                assert!(
                    !value.trim().is_empty(),
                    "{}: {key} is empty",
                    language.code()
                );
            }
        }
    }

    #[test]
    fn every_plural_has_both_forms() {
        let english: Catalog = serde_json::from_str(SOURCES[1].1).expect("en.json parses");
        for key in english.keys() {
            if let Some(base) = key.strip_suffix(".one") {
                assert!(english.contains_key(&format!("{base}.other")), "{base}");
            }
            if let Some(base) = key.strip_suffix(".other") {
                assert!(english.contains_key(&format!("{base}.one")), "{base}");
            }
        }
    }

    #[test]
    fn a_missing_key_falls_back_to_english_and_never_panics() {
        assert_eq!(text(Language::Fr, "no.such.key", &[]), "no.such.key");
        assert_eq!(text(Language::Es, "dialog.cancel", &[]), "Cancelar");
        assert_eq!(text(Language::En, "dialog.cancel", &[]), "Cancel");
        let own = Catalog::from([("a".to_owned(), "mine".to_owned())]);
        let english = Catalog::from([
            ("a".to_owned(), "english a".to_owned()),
            ("b".to_owned(), "english b".to_owned()),
        ]);
        assert_eq!(pick(Some(&own), Some(&english), "a"), "mine");
        assert_eq!(pick(Some(&own), Some(&english), "b"), "english b");
        assert_eq!(pick(None, Some(&english), "b"), "english b");
        assert_eq!(pick(Some(&own), None, "c"), "c");
    }

    #[test]
    fn a_value_is_inserted_once_and_never_scanned() {
        let out = text(
            Language::En,
            "dialog.update.instruction",
            &[("version", "{count} {version}")],
        );
        assert_eq!(out, "Install Spacewise {count} {version}?");
        assert_eq!(fill("a {x} {y} {", &[("x", "{y}")]), "a {y} {y} {");
    }

    #[test]
    fn plurals_follow_the_rule_of_each_language() {
        assert_eq!(plural(Language::Es, "count.item", 1, &[]), "1 elemento");
        assert_eq!(plural(Language::Es, "count.item", 0, &[]), "0 elementos");
        assert_eq!(plural(Language::En, "count.item", 12, &[]), "12 items");
        assert!(is_singular(Language::Fr, 0) && is_singular(Language::Pt, 0));
        assert!(!is_singular(Language::It, 0) && !is_singular(Language::Fr, 2));
    }

    #[test]
    fn sizes_use_a_comma_except_in_english() {
        assert_eq!(format_size(Language::Es, 512), "512 B");
        assert_eq!(format_size(Language::Es, 1536 * 1024 * 1024), "1,5 GB");
        assert_eq!(format_size(Language::Fr, 1536 * 1024 * 1024), "1,5 GB");
        assert_eq!(format_size(Language::En, 1536 * 1024 * 1024), "1.5 GB");
    }
}
