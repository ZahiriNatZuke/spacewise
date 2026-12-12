//! T13: actionability, preselection and permanent-delete eligibility on the real embedded
//! seed (REQ-022, REQ-023, REQ-050).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeSet;

use spacewise_rules::load::load_embedded;
use spacewise_rules::model::{Method, Risk, Rule};
use spacewise_rules::policy::{
    Actionability, InformativeReason, classify, is_preselected, permanent_delete_allowed,
    permanent_delete_eligible,
};
use spacewise_scanner::volumes::VolumeClass;

fn rules() -> Vec<Rule> {
    let set = load_embedded().expect("embedded seed");
    assert_eq!(set.disabled().count(), 0, "every seed rule must be valid");
    set.active().cloned().collect()
}

fn ids<'a>(rules: impl Iterator<Item = &'a Rule>) -> BTreeSet<String> {
    rules.map(|r| r.id.clone()).collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn rule(id: &str) -> Rule {
    rules().into_iter().find(|r| r.id == id).unwrap()
}

#[test]
fn req022_seed_has_30_actionable_25_executable_5_guide_13_elevated_4_informative() {
    let all = rules();
    assert_eq!(all.len(), 47);
    let class = |r: &Rule| classify(r, VolumeClass::Fixed);
    let executable: Vec<&Rule> = all
        .iter()
        .filter(|r| class(r) == Actionability::Executable)
        .collect();
    let guide: Vec<&Rule> = all
        .iter()
        .filter(|r| class(r) == Actionability::Guide)
        .collect();
    let informative = all
        .iter()
        .filter(|r| matches!(class(r), Actionability::Informative(_)))
        .count();

    assert_eq!(executable.len(), 25);
    assert_eq!(
        ids(executable
            .iter()
            .copied()
            .filter(|r| r.method == Method::Command)),
        set(&[
            "uv-cache",
            "npm-cache",
            "pnpm-store-prune",
            "yarn-cache",
            "pip-cache",
            "nuget-cache",
            "cargo-registry",
        ])
    );
    assert_eq!(
        executable
            .iter()
            .filter(|r| matches!(r.method, Method::Delete | Method::Recycle))
            .count(),
        18
    );
    assert_eq!(
        ids(guide.iter().copied()),
        set(&[
            "playwright-browsers",
            "huggingface-cache",
            "jetbrains-toolbox",
            "jetbrains-caches",
            "recycle-bin",
        ])
    );
    assert_eq!(executable.len() + guide.len(), 30);
    // With admin, only through the helper (REQ-093).
    let elevated = all
        .iter()
        .filter(|r| class(r) == Actionability::Elevated)
        .count();
    assert_eq!(elevated, 13);
    assert_eq!(informative, 4);
}

#[test]
fn req093_admin_rules_run_through_the_helper_or_stay_informative() {
    for r in rules().iter().filter(|r| r.requires_admin) {
        let expected = match r.id.as_str() {
            // Dangerous, with no official tool that cleans them.
            "prefetch" | "package-cache" | "pagefile" => {
                Actionability::Informative(InformativeReason::RequiresAdmin)
            }
            _ => Actionability::Elevated,
        };
        assert_eq!(classify(r, VolumeClass::Fixed), expected, "{}", r.id);
        assert!(!is_preselected(r, VolumeClass::Fixed), "{}", r.id);
    }
}

#[test]
fn req022_dangerous_rules_are_informative_with_their_reason() {
    assert_eq!(
        classify(&rule("windows-temp"), VolumeClass::Fixed),
        Actionability::Elevated
    );
    assert_eq!(
        classify(&rule("messaging-media"), VolumeClass::Fixed),
        Actionability::Informative(InformativeReason::Dangerous)
    );
}

#[test]
fn req022_on_a_removable_volume_every_rule_is_informative() {
    for r in rules() {
        assert_eq!(
            classify(&r, VolumeClass::Removable),
            Actionability::Informative(InformativeReason::RemovableVolume),
            "{}",
            r.id
        );
        assert!(!is_preselected(&r, VolumeClass::Removable), "{}", r.id);
        assert!(
            !permanent_delete_eligible(&r, VolumeClass::Removable),
            "{}",
            r.id
        );
        assert!(
            !permanent_delete_allowed(&r.id, VolumeClass::Removable),
            "{}",
            r.id
        );
    }
}

/// REQ-098: on a removable NTFS drive with an active Recycle Bin the file rules act like on a
/// fixed drive (admin and `peligroso` stay informative), tool rules stay informative, nothing
/// starts selected and permanent delete is never offered.
#[test]
fn req098_removable_with_bin_acts_only_with_file_rules() {
    let mut executable = 0;
    for r in rules() {
        let on_fixed = classify(&r, VolumeClass::Fixed);
        let on_usb = classify(&r, VolumeClass::RemovableWithBin);
        if r.method == spacewise_rules::model::Method::Command {
            assert_eq!(
                on_usb,
                Actionability::Informative(InformativeReason::RemovableVolume),
                "{}",
                r.id
            );
        } else if on_fixed == Actionability::Elevated {
            // The helper only works on the system's own folders (REQ-093).
            assert_eq!(
                on_usb,
                Actionability::Informative(InformativeReason::RequiresAdmin),
                "{}",
                r.id
            );
        } else {
            assert_eq!(on_usb, on_fixed, "{}", r.id);
            if on_usb == Actionability::Executable {
                executable += 1;
            }
        }
        assert!(
            !is_preselected(&r, VolumeClass::RemovableWithBin),
            "{}",
            r.id
        );
        assert!(
            !permanent_delete_eligible(&r, VolumeClass::RemovableWithBin),
            "{}",
            r.id
        );
        assert!(
            !permanent_delete_allowed(&r.id, VolumeClass::RemovableWithBin),
            "{}",
            r.id
        );
    }
    assert!(executable > 0);
    assert_eq!(
        classify(&rule("windows-temp"), VolumeClass::RemovableWithBin),
        Actionability::Informative(InformativeReason::RequiresAdmin)
    );
}

/// REQ-099: on a network drive every rule is informative, with that reason.
#[test]
fn req099_on_a_network_volume_every_rule_is_informative() {
    for r in rules() {
        assert_eq!(
            classify(&r, VolumeClass::Network),
            Actionability::Informative(InformativeReason::NetworkVolume),
            "{}",
            r.id
        );
        assert!(!is_preselected(&r, VolumeClass::Network), "{}", r.id);
        assert!(
            !permanent_delete_allowed(&r.id, VolumeClass::Network),
            "{}",
            r.id
        );
    }
}

#[test]
fn req023_only_safe_executable_candidates_start_selected() {
    let all = rules();
    let selected: Vec<&Rule> = all
        .iter()
        .filter(|r| is_preselected(r, VolumeClass::Fixed))
        .collect();
    assert!(!selected.is_empty());
    for r in &selected {
        assert_eq!(r.risk, Risk::Safe, "{}", r.id);
        assert_eq!(classify(r, VolumeClass::Fixed), Actionability::Executable);
    }
    // No `revisar` rule, guide rule or informative rule starts selected.
    for id in [
        "pnpm-store-prune",
        "llm-models-gguf",
        "playwright-browsers",
        "windows-temp",
    ] {
        assert!(!is_preselected(&rule(id), VolumeClass::Fixed), "{id}");
    }
    assert!(is_preselected(
        &rule("d3d-shader-cache"),
        VolumeClass::Fixed
    ));
    assert!(is_preselected(&rule("npm-cache"), VolumeClass::Fixed));
}

#[test]
fn req050_exactly_14_rules_allow_permanent_delete() {
    let expected = set(&[
        "angular-cache",
        "d3d-shader-cache",
        "nvidia-dxcache",
        "wsl-crashes",
        "user-temp",
        "crashdumps",
        "thumbcache",
        "chrome-cache",
        "edge-cache",
        "vscode-cache",
        "chat-app-caches",
        "spotify-cache",
        "steam-shadercache",
        "node-modules-projects",
    ]);
    let all = rules();
    let by_rule = ids(all
        .iter()
        .filter(|r| permanent_delete_eligible(r, VolumeClass::Fixed)));
    let by_id = ids(all
        .iter()
        .filter(|r| permanent_delete_allowed(&r.id, VolumeClass::Fixed)));
    assert_eq!(by_rule.len(), 14);
    assert_eq!(by_rule, expected);
    assert_eq!(by_id, expected, "the id lookup agrees with the rule data");
}

#[test]
fn req050_command_rules_never_allow_it() {
    let all = rules();
    for r in all.iter().filter(|r| r.method == Method::Command) {
        assert!(
            !permanent_delete_eligible(r, VolumeClass::Fixed),
            "{}",
            r.id
        );
        assert!(
            !permanent_delete_allowed(&r.id, VolumeClass::Fixed),
            "{}",
            r.id
        );
    }
    // The 5 executable `command` rules that are `seguro` and regenerate.
    let five = ids(all.iter().filter(|r| {
        r.method == Method::Command
            && r.risk == Risk::Safe
            && r.regenerates
            && classify(r, VolumeClass::Fixed) == Actionability::Executable
    }));
    assert_eq!(
        five,
        set(&[
            "uv-cache",
            "npm-cache",
            "yarn-cache",
            "pip-cache",
            "nuget-cache"
        ])
    );
    // Of the 26 `seguro` + `regenerates` rules: 14 allow it, 5 are executable `command`,
    // and the other 7 are guide `command` or need admin.
    let safe_regen: Vec<&Rule> = all
        .iter()
        .filter(|r| r.risk == Risk::Safe && r.regenerates)
        .collect();
    assert_eq!(safe_regen.len(), 26);
    let rest = ids(safe_regen
        .iter()
        .copied()
        .filter(|r| !permanent_delete_eligible(r, VolumeClass::Fixed) && !five.contains(&r.id)));
    assert_eq!(rest.len(), 7);
    for r in all.iter().filter(|r| rest.contains(&r.id)) {
        assert!(
            (r.method == Method::Command && r.guide_only) || r.requires_admin,
            "{}",
            r.id
        );
    }
}

#[test]
fn req050_changing_any_condition_removes_eligibility() {
    let base = rule("chrome-cache");
    assert!(permanent_delete_eligible(&base, VolumeClass::Fixed));
    let mut r = base.clone();
    r.risk = Risk::Review;
    assert!(!permanent_delete_eligible(&r, VolumeClass::Fixed));
    let mut r = base.clone();
    r.regenerates = false;
    assert!(!permanent_delete_eligible(&r, VolumeClass::Fixed));
    let mut r = base.clone();
    r.requires_admin = true;
    assert!(!permanent_delete_eligible(&r, VolumeClass::Fixed));
    let mut r = base;
    r.method = Method::Command;
    assert!(!permanent_delete_eligible(&r, VolumeClass::Fixed));
    // The recycle method still qualifies; an unknown id never does.
    let mut recycle = rule("d3d-shader-cache");
    recycle.method = Method::Recycle;
    assert!(permanent_delete_eligible(&recycle, VolumeClass::Fixed));
    assert!(!permanent_delete_allowed(
        "not-in-the-seed",
        VolumeClass::Fixed
    ));
}
