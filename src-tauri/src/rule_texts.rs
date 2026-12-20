//! Names and losses of the rules in the languages beyond Spanish and English, for the native
//! dialogs. The files `docs/rules/rule-texts.<lang>.json` have the shape
//! `{"<rule id>": {"name": "...", "loss": "...", "desc": "...", "steps": "..."}}`; a rule or a
//! language missing from them gives `None` and the dialog shows the English text.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;
use spacewise_cleaner::language::Language;

#[derive(Deserialize)]
struct RuleText {
    name: String,
    loss: String,
}

type Catalog = HashMap<String, RuleText>;

fn parse(source: &str) -> Catalog {
    serde_json::from_str(source).unwrap_or_default()
}

fn catalog(language: Language) -> Option<&'static Catalog> {
    static PT: OnceLock<Catalog> = OnceLock::new();
    static FR: OnceLock<Catalog> = OnceLock::new();
    static IT: OnceLock<Catalog> = OnceLock::new();
    match language {
        Language::Pt => {
            Some(PT.get_or_init(|| parse(include_str!("../../docs/rules/rule-texts.pt.json"))))
        }
        Language::Fr => {
            Some(FR.get_or_init(|| parse(include_str!("../../docs/rules/rule-texts.fr.json"))))
        }
        Language::It => {
            Some(IT.get_or_init(|| parse(include_str!("../../docs/rules/rule-texts.it.json"))))
        }
        // Spanish and English come with the rule itself.
        Language::Es | Language::En => None,
    }
}

/// The name of the rule `id` in `language`, when that language has one.
pub fn name(language: Language, id: &str) -> Option<String> {
    let text = catalog(language)?.get(id)?;
    (!text.name.trim().is_empty()).then(|| text.name.clone())
}

/// What is lost when the rule `id` runs, in `language`, when that language has it.
pub fn loss(language: Language, id: &str) -> Option<String> {
    let text = catalog(language)?.get(id)?;
    (!text.loss.trim().is_empty()).then(|| text.loss.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_languages_cover_every_rule_of_the_seed() {
        let seed: serde_json::Value =
            serde_json::from_str(include_str!("../../docs/rules/disk-rules-seed.json"))
                .expect("the seed parses");
        let rules = seed.as_array().expect("the seed is a list");
        for language in [Language::Pt, Language::Fr, Language::It] {
            for rule in rules {
                let id = rule["id"].as_str().expect("id");
                assert!(name(language, id).is_some(), "{} {id}", language.code());
                assert!(loss(language, id).is_some(), "{} {id}", language.code());
            }
        }
        // The window before an administrator cleanup shows the loss: a rule that acts never reads
        // like one that only informs.
        let informs = |field: &str| {
            let rule = rules.iter().find(|r| r["id"] == "pagefile");
            rule.and_then(|r| r[field].as_str())
                .expect("text")
                .to_owned()
        };
        for rule in rules {
            let id = rule["id"].as_str().expect("id");
            if spacewise_rules::elevated::action(id).is_none() {
                continue;
            }
            assert_ne!(rule["loss_es"], informs("loss_es").as_str(), "{id}");
            assert_ne!(rule["loss_en"], informs("loss_en").as_str(), "{id}");
            for language in [Language::Pt, Language::Fr, Language::It] {
                assert_ne!(loss(language, id), loss(language, "pagefile"), "{id}");
            }
        }
        assert!(name(Language::Es, "uv-cache").is_none());
        assert!(name(Language::Fr, "no-such-rule").is_none());
    }
}
