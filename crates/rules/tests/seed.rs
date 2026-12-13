//! T11: seed loading and validation (REQ-019, REQ-035, REQ-038, REQ-062).
//!
//! `build.rs` runs the very same `model::parse_seed` the loader uses, so the broken-seed
//! cases below are also what makes the build fail with the rule id.

// Integration-test helpers live outside `#[test]` functions, where `allow-expect-in-tests` does not reach.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use spacewise_rules::load::{EMBEDDED_SEED, RuleEntry, RuleSet, load_embedded, load_seed_str};
use spacewise_rules::model::{MAX_RULES, MAX_SEED_BYTES, Method, Risk, ToolId, parse_seed};

fn embedded() -> RuleSet {
    load_embedded().expect("embedded seed must load")
}

/// A minimal valid delete rule, as JSON text.
fn delete_rule(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp","path_patterns":["%TEMP%"],
        "risk":"seguro","method":"delete","requires_admin":false,"regenerates":true}}"#
    )
}

fn seed_with(rules: &[String]) -> String {
    format!("[{}]", rules.join(","))
}

fn only_reason(set: &RuleSet) -> (&str, &str) {
    let mut it = set.disabled();
    let first = it.next().expect("one disabled rule");
    assert!(it.next().is_none(), "exactly one disabled rule");
    first
}

#[test]
fn real_seed_has_47_valid_rules_with_expected_command_split() {
    let set = embedded();
    assert_eq!(set.disabled().count(), 0);
    let rules: Vec<_> = set.active().collect();
    assert_eq!(rules.len(), 47);
    assert_eq!(rules.iter().filter(|r| r.program.is_some()).count(), 7);
    assert_eq!(rules.iter().filter(|r| r.argv.is_some()).count(), 7);
    assert_eq!(rules.iter().filter(|r| r.guide_only).count(), 14);
    let executable = rules
        .iter()
        .filter(|r| r.method == Method::Command && !r.guide_only)
        .count();
    assert_eq!(executable, 7);
    assert!(
        rules
            .iter()
            .all(|r| r.program.is_some() || r.method != Method::Command || r.guide_only)
    );
}

#[test]
fn real_seed_bilingual_names_and_risk_mapping() {
    let set = embedded();
    for rule in set.active() {
        assert!(
            !rule.name_es.is_empty() && !rule.name_en.is_empty(),
            "{}",
            rule.id
        );
    }
    let by_id = |id: &str| set.active().find(|r| r.id == id).expect(id).clone();
    assert_eq!(by_id("uv-cache").risk, Risk::Safe);
    assert_eq!(by_id("pnpm-store-prune").risk, Risk::Review);
    assert_eq!(by_id("winsxs").risk, Risk::Dangerous);
    assert_eq!(by_id("uv-cache").program, Some(ToolId::Uv));
    assert_eq!(by_id("cargo-registry").program, Some(ToolId::CargoCache));
}

/// 0.3.1: rebuilding a project takes time, so its folders are for the user to review: never
/// preselected, never deleted for good, with what is lost said.
#[test]
fn project_folders_are_for_review() {
    let set = embedded();
    let rule = set
        .active()
        .find(|r| r.id == "node-modules-projects")
        .unwrap();
    assert_eq!(rule.risk, Risk::Review);
    assert!(rule.loss_es.contains("reinstales"), "{}", rule.loss_es);
    assert!(rule.loss_en.contains("reinstall"), "{}", rule.loss_en);
}

#[test]
fn winsxs_and_registry_rules_are_informational_only() {
    let set = embedded();
    let winsxs = set.active().find(|r| r.id == "winsxs").expect("winsxs");
    assert!(winsxs.guide_only);
    assert!(winsxs.program.is_none() && winsxs.argv.is_none());
    for rule in set.active() {
        let touches_registry = rule.id.contains("registry") && rule.id != "cargo-registry"
            || rule.path_patterns.iter().any(|p| {
                let up = p.to_ascii_uppercase();
                up.starts_with("HKEY") || up.starts_with("HKLM") || up.starts_with("HKCU")
            });
        if touches_registry {
            assert!(
                rule.guide_only,
                "registry rule {} must be informational",
                rule.id
            );
        }
        if rule
            .path_patterns
            .iter()
            .any(|p| p.to_ascii_lowercase().contains("winsxs"))
        {
            assert!(rule.guide_only, "{} touches WinSxS", rule.id);
        }
    }
}

#[test]
fn one_broken_rule_is_disabled_and_the_rest_stay_active() {
    let broken = r#"{"id":"broken","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp",
        "path_patterns":["x"],"risk":"seguro","method":"command",
        "requires_admin":false,"regenerates":true}"#
        .to_owned();
    let mut text = EMBEDDED_SEED.trim_end().trim_end_matches(']').to_owned();
    text.push(',');
    text.push_str(&broken);
    text.push(']');
    let set = load_seed_str(&text).expect("seed loads");
    assert_eq!(set.active().count(), 47);
    let (id, reason) = only_reason(&set);
    assert_eq!(id, "broken");
    assert!(reason.contains("program"), "{reason}");
}

#[test]
fn command_without_program_nor_guide_only_is_rejected_with_its_id() {
    let text = seed_with(&[
        r#"{"id":"cmd-bare","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
        "path_patterns":["x"],"risk":"seguro","method":"command","command":"foo",
        "requires_admin":false,"regenerates":true}"#
            .to_owned(),
    ]);
    let parsed = parse_seed(&text).expect("parses");
    let err = parsed[0].as_ref().expect_err("rejected");
    assert_eq!(err.id, "cmd-bare");
}

#[test]
fn cwd_levels_up_is_rejected() {
    let text = seed_with(&[
        r#"{"id":"with-cwd","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
        "path_patterns":["x"],"risk":"seguro","method":"command","program":"npm",
        "argv":["cache","clean"],"cwd_levels_up":2,"requires_admin":false,"regenerates":true}"#
            .to_owned(),
    ]);
    let set = load_seed_str(&text).expect("loads");
    let (id, reason) = only_reason(&set);
    assert_eq!(id, "with-cwd");
    assert!(reason.contains("cwd_levels_up"), "{reason}");
}

#[test]
fn program_ng_is_rejected() {
    let text = seed_with(&[
        r#"{"id":"uses-ng","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
        "path_patterns":["x"],"risk":"seguro","method":"command","program":"ng",
        "argv":["cache","clean"],"requires_admin":false,"regenerates":true}"#
            .to_owned(),
    ]);
    let set = load_seed_str(&text).expect("loads");
    let (id, reason) = only_reason(&set);
    assert_eq!(id, "uses-ng");
    assert!(reason.contains("ng"), "{reason}");
}

#[test]
fn program_with_guide_only_and_exec_on_delete_are_rejected() {
    let both = r#"{"id":"both","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c","path_patterns":["x"],
        "risk":"seguro","method":"command","program":"npm","argv":["cache"],"guide_only":true,
        "requires_admin":false,"regenerates":true}"#;
    let exec_on_delete = r#"{"id":"del-exec","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
        "path_patterns":["x"],"risk":"seguro","method":"delete","program":"npm","argv":["x"],
        "requires_admin":false,"regenerates":true}"#;
    let empty_argv = r#"{"id":"empty-argv","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
        "path_patterns":["x"],"risk":"seguro","method":"command","program":"npm","argv":[],
        "requires_admin":false,"regenerates":true}"#;
    let text = seed_with(&[
        both.to_owned(),
        exec_on_delete.to_owned(),
        empty_argv.to_owned(),
    ]);
    let set = load_seed_str(&text).expect("loads");
    let ids: Vec<_> = set.disabled().map(|(id, _)| id).collect();
    assert_eq!(ids, ["both", "del-exec", "empty-argv"]);
}

#[test]
fn oversized_seed_is_rejected_whole() {
    let big = format!("[{}]", " ".repeat(2 * 1024 * 1024));
    assert!(big.len() > MAX_SEED_BYTES);
    let err = load_seed_str(&big).expect_err("rejected");
    assert!(err.to_string().contains("limit"), "{err}");
}

#[test]
fn more_than_500_rules_is_rejected_whole() {
    let rules: Vec<String> = (0..=MAX_RULES)
        .map(|i| delete_rule(&format!("r{i}")))
        .collect();
    let text = seed_with(&rules);
    assert!(text.len() < MAX_SEED_BYTES);
    assert!(load_seed_str(&text).is_err());
    let ok: Vec<String> = (0..MAX_RULES)
        .map(|i| delete_rule(&format!("r{i}")))
        .collect();
    assert_eq!(
        load_seed_str(&seed_with(&ok)).expect("ok").active().count(),
        MAX_RULES
    );
}

#[test]
fn field_length_limits_duplicates_and_non_array_are_handled() {
    let long_name = format!(
        r#"{{"id":"long","name_es":"{}","name_en":"n","loss_es":"l","loss_en":"l","category":"c","path_patterns":["x"],
        "risk":"seguro","method":"delete","requires_admin":false,"regenerates":true}}"#,
        "a".repeat(500)
    );
    let text = seed_with(&[
        long_name,
        delete_rule("dup"),
        delete_rule("dup"),
        "42".to_owned(),
    ]);
    let set = load_seed_str(&text).expect("loads");
    assert_eq!(set.active().count(), 1);
    let disabled: Vec<_> = set.disabled().collect();
    assert_eq!(disabled[0].0, "long");
    assert_eq!(disabled[1], ("dup", "duplicate `id`"));
    assert_eq!(disabled[2].0, "<index 3>");
    assert!(load_seed_str("{}").is_err());
    assert!(load_seed_str("not json").is_err());
    assert!(matches!(set.entries[2], RuleEntry::Disabled { .. }));
}

#[test]
fn every_seed_rule_has_loss_text_and_settings_uris_are_a_closed_list() {
    let set = embedded();
    for rule in set.active() {
        assert!(
            !rule.loss_es.trim().is_empty() && !rule.loss_en.trim().is_empty(),
            "{} has no loss text",
            rule.id
        );
        if let Some(uri) = &rule.settings_uri {
            assert!(
                spacewise_rules::model::is_valid_settings_uri(uri),
                "{}: {uri}",
                rule.id
            );
            assert!(rule.requires_admin || rule.risk == Risk::Dangerous);
        }
    }
    let with_uri: Vec<_> = set
        .active()
        .filter_map(|r| r.settings_uri.as_deref().map(|u| (r.id.as_str(), u)))
        .collect();
    let mut sorted = with_uri;
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        [
            ("package-cache", "ms-settings:appsfeatures"),
            ("windows-old", "ms-settings:storagesense")
        ]
    );
}

#[test]
fn settings_uri_outside_the_closed_list_disables_the_rule() {
    let bad = [
        "https://example.com",
        "ms-settings:",
        "ms-settings:Storage",
        "ms-settings:a b",
        "ms-settings:a?x=1",
        "ms-settings:a/b",
        "MS-SETTINGS:storagesense",
        "ms-settings:storagesense\n",
        "calc:",
        "",
    ];
    for uri in bad {
        let rule = format!(
            r#"{{"id":"r","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
            "path_patterns":["x"],"risk":"peligroso","method":"delete","requires_admin":true,
            "regenerates":false,"settings_uri":{}}}"#,
            serde_json::to_string(uri).expect("json")
        );
        let set = load_seed_str(&seed_with(&[rule])).expect("loads");
        let (id, reason) = only_reason(&set);
        assert_eq!(id, "r", "{uri:?}");
        assert!(reason.contains("settings_uri"), "{uri:?}: {reason}");
    }
    let good =
        r#"{"id":"ok","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"c",
        "path_patterns":["x"],"risk":"peligroso","method":"delete","requires_admin":true,
        "regenerates":false,"settings_uri":"ms-settings:storagesense"}"#
            .to_owned();
    let set = load_seed_str(&seed_with(&[good])).expect("loads");
    assert_eq!(set.active().count(), 1);
}

#[test]
fn rule_without_loss_text_is_disabled() {
    let rule = r#"{"id":"noloss","name_es":"n","name_en":"n","category":"c","path_patterns":["x"],
        "risk":"seguro","method":"delete","requires_admin":false,"regenerates":true}"#
        .to_owned();
    let set = load_seed_str(&seed_with(&[rule])).expect("loads");
    let (id, reason) = only_reason(&set);
    assert_eq!(id, "noloss");
    assert!(reason.contains("loss_es"), "{reason}");
}
