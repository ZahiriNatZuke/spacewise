//! Rule model and seed validation (T11, REQ-019, REQ-062).
//!
//! This module is compiled twice from one source: as part of the crate and, through
//! `#[path]`, inside `build.rs`, so the build-time and the start-up validation can never
//! diverge. It must therefore depend only on `serde` and `serde_json`, and report errors as
//! plain strings.

use serde::{Deserialize, Serialize};

/// Maximum size of the seed file, in bytes (REQ-062).
pub const MAX_SEED_BYTES: usize = 1024 * 1024;
/// Maximum number of rules in the seed (REQ-062).
pub const MAX_RULES: usize = 500;
/// Maximum length of a rule id.
pub const MAX_ID_LEN: usize = 64;
/// Maximum length of a localized name.
pub const MAX_NAME_LEN: usize = 160;
/// Maximum length of the "what is lost" text (`loss_es` / `loss_en`).
pub const MAX_LOSS_LEN: usize = 240;
/// Maximum length of the short description (`desc_es` / `desc_en`).
pub const MAX_DESC_LEN: usize = 120;
/// Maximum length of `settings_uri`.
pub const MAX_SETTINGS_URI_LEN: usize = 64;
/// Only scheme a rule may open in the Windows Settings app.
pub const SETTINGS_URI_PREFIX: &str = "ms-settings:";
/// Maximum length of the category label.
pub const MAX_CATEGORY_LEN: usize = 64;
/// Maximum length of the notes text.
pub const MAX_NOTES_LEN: usize = 2000;
/// Maximum length of the informative `command` text.
pub const MAX_COMMAND_LEN: usize = 256;
/// Maximum length of the manual steps (`steps_es` / `steps_en`).
pub const MAX_STEPS_LEN: usize = 400;
/// Maximum number of path patterns per rule.
pub const MAX_PATH_PATTERNS: usize = 16;
/// Maximum length of one path pattern.
pub const MAX_PATTERN_LEN: usize = 260;
/// Maximum number of arguments in `argv`.
pub const MAX_ARGV_ITEMS: usize = 16;
/// Maximum length of one `argv` item.
pub const MAX_ARGV_ITEM_LEN: usize = 128;

/// Maximum value of `keep_newer_than_hours` (one year).
pub const MAX_KEEP_HOURS: u32 = 8760;

/// Risk level of a rule (`seguro` / `revisar` / `peligroso` in the seed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Risk {
    #[serde(rename = "seguro")]
    Safe,
    #[serde(rename = "revisar")]
    Review,
    #[serde(rename = "peligroso")]
    Dangerous,
}

/// How a rule frees space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    /// Run an allow-listed tool with a fixed `argv`, or only show a guide.
    Command,
    /// Delete the matched folders.
    Delete,
    /// Send the matched folders to the Recycle Bin.
    Recycle,
}

/// Canonical allow-list of external tools a rule may run. There is no `ng`: the Angular
/// cache is deleted as a folder. T16 consumes this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolId {
    #[serde(rename = "uv")]
    Uv,
    #[serde(rename = "npm")]
    Npm,
    #[serde(rename = "pnpm")]
    Pnpm,
    #[serde(rename = "yarn")]
    Yarn,
    #[serde(rename = "pip")]
    Pip,
    #[serde(rename = "dotnet")]
    Dotnet,
    #[serde(rename = "cargo-cache")]
    CargoCache,
}

/// One rule of the seed. Unknown fields (for example `cwd_levels_up`) are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub name_es: String,
    pub name_en: String,
    /// Short sentence, in Spanish, about what the user loses by cleaning this up.
    pub loss_es: String,
    /// Same sentence in English.
    pub loss_en: String,
    /// One short sentence about what the rule is, in Spanish (second line of its row).
    #[serde(default)]
    pub desc_es: Option<String>,
    /// Same sentence in English.
    #[serde(default)]
    pub desc_en: Option<String>,
    pub category: String,
    pub path_patterns: Vec<String>,
    pub risk: Risk,
    pub method: Method,
    /// Command line the person can paste in PowerShell as it is (guide and preview); never
    /// prose, menus or placeholders, which go in `steps_es`. It is never executed nor parsed by
    /// the app: what runs is `program` + `argv`.
    #[serde(default)]
    pub command: Option<String>,
    /// What the person does by hand, in Spanish: shown as plain text, never offered to copy.
    #[serde(default)]
    pub steps_es: Option<String>,
    /// Same steps in English.
    #[serde(default)]
    pub steps_en: Option<String>,
    /// Allow-listed tool to run (only with `method = command`, never with `guide_only`).
    #[serde(default)]
    pub program: Option<ToolId>,
    /// Fixed arguments for `program`.
    #[serde(default)]
    pub argv: Option<Vec<String>>,
    /// Other folders that `program` empties besides `path_patterns`: `%VAR%\folder`, without
    /// wildcards nor markers. They add nothing to the size; what must stay in them holds the tool
    /// back just the same.
    #[serde(default)]
    pub also_cleans: Vec<String>,
    /// The rule only shows a guide; the app never runs anything for it.
    #[serde(default)]
    pub guide_only: bool,
    pub requires_admin: bool,
    pub regenerates: bool,
    #[serde(default)]
    pub notes: Option<String>,
    /// Windows Settings page that opens from the "Open Settings" button of an informative
    /// rule. Closed list: `ms-settings:` followed only by `[a-z0-9-]` (checked on load).
    #[serde(default)]
    pub settings_uri: Option<String>,
    /// The entries of the folder that are newer than this many hours stay (`recent.rs`).
    /// Only for rules that delete files, over folders without wildcards.
    #[serde(default)]
    pub keep_newer_than_hours: Option<u32>,
}

/// True for `ms-settings:` followed by 1 or more of `a-z`, `0-9` or `-`, and nothing else.
pub fn is_valid_settings_uri(uri: &str) -> bool {
    uri.len() <= MAX_SETTINGS_URI_LEN
        && uri.strip_prefix(SETTINGS_URI_PREFIX).is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// A rule that failed validation, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// Rule id, or `<index N>` when it has none.
    pub id: String,
    pub reason: String,
}

fn check_len(field: &str, value: &str, max: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("`{field}` is empty"));
    }
    if value.chars().count() > max {
        return Err(format!("`{field}` is longer than {max} characters"));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("`{field}` has control characters"));
    }
    Ok(())
}

/// True for `%VAR%\folder\...`: one variable at the start and plain names after it.
fn is_fixed_folder(template: &str) -> bool {
    let Some((name, rest)) = template.strip_prefix('%').and_then(|t| t.split_once("%\\")) else {
        return false;
    };
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.contains(['*', '?', '%', '{', '/', ':'])
    };
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && rest.split('\\').all(plain)
}

/// Checks one already-parsed rule against the schema limits and the command contract.
pub fn validate_rule(rule: &Rule) -> Result<(), String> {
    let id_ok = !rule.id.is_empty()
        && rule.id.len() <= MAX_ID_LEN
        && rule
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !id_ok {
        return Err(format!(
            "`id` must be 1-{MAX_ID_LEN} characters of a-z, 0-9 and `-`"
        ));
    }
    check_len("name_es", &rule.name_es, MAX_NAME_LEN)?;
    check_len("name_en", &rule.name_en, MAX_NAME_LEN)?;
    check_len("loss_es", &rule.loss_es, MAX_LOSS_LEN)?;
    check_len("loss_en", &rule.loss_en, MAX_LOSS_LEN)?;
    for (field, value) in [("desc_es", &rule.desc_es), ("desc_en", &rule.desc_en)] {
        if let Some(value) = value {
            check_len(field, value, MAX_DESC_LEN)?;
        }
    }
    check_len("category", &rule.category, MAX_CATEGORY_LEN)?;
    if rule.path_patterns.is_empty() || rule.path_patterns.len() > MAX_PATH_PATTERNS {
        return Err(format!(
            "`path_patterns` must have 1-{MAX_PATH_PATTERNS} items"
        ));
    }
    for pattern in &rule.path_patterns {
        check_len("path_patterns item", pattern, MAX_PATTERN_LEN)?;
    }
    if !rule.also_cleans.is_empty() {
        if rule.program.is_none() || rule.also_cleans.len() > MAX_PATH_PATTERNS {
            return Err(format!(
                "`also_cleans` needs `program` and at most {MAX_PATH_PATTERNS} items"
            ));
        }
        for folder in &rule.also_cleans {
            check_len("also_cleans item", folder, MAX_PATTERN_LEN)?;
            if !is_fixed_folder(folder) {
                return Err(
                    "`also_cleans` items must be `%VAR%\\folder`, without wildcards".to_owned(),
                );
            }
        }
    }
    if let Some(command) = &rule.command {
        check_len("command", command, MAX_COMMAND_LEN)?;
    }
    match (&rule.steps_es, &rule.steps_en) {
        (Some(es), Some(en)) => {
            check_len("steps_es", es, MAX_STEPS_LEN)?;
            check_len("steps_en", en, MAX_STEPS_LEN)?;
        }
        (None, None) => {}
        _ => return Err("`steps_es` and `steps_en` go together".to_owned()),
    }
    if let Some(notes) = &rule.notes
        && notes.chars().count() > MAX_NOTES_LEN
    {
        return Err(format!("`notes` is longer than {MAX_NOTES_LEN} characters"));
    }
    if let Some(uri) = &rule.settings_uri
        && !is_valid_settings_uri(uri)
    {
        return Err(format!(
            "`settings_uri` must be `{SETTINGS_URI_PREFIX}` followed by a-z, 0-9 and `-` only"
        ));
    }
    if let Some(hours) = rule.keep_newer_than_hours {
        if hours == 0 || hours > MAX_KEEP_HOURS {
            return Err(format!(
                "`keep_newer_than_hours` must be 1-{MAX_KEEP_HOURS}"
            ));
        }
        if rule.method == Method::Command || rule.path_patterns.iter().any(|p| p.contains('*')) {
            return Err(
                "`keep_newer_than_hours` needs a file method and patterns without `*`".to_owned(),
            );
        }
    }
    validate_method(rule)
}

fn validate_method(rule: &Rule) -> Result<(), String> {
    if rule.method != Method::Command {
        if rule.program.is_some() || rule.argv.is_some() || rule.guide_only {
            return Err(
                "`program`, `argv` and `guide_only` are only valid with method `command`"
                    .to_owned(),
            );
        }
        return Ok(());
    }
    let has_exec = rule.program.is_some() || rule.argv.is_some();
    match (rule.guide_only, has_exec) {
        (true, true) => Err("`guide_only` cannot be combined with `program`/`argv`".to_owned()),
        (true, false) => {
            if rule.command.is_none() && rule.steps_es.is_none() && rule.settings_uri.is_none() {
                Err("a `guide_only` rule needs `command`, `steps_es` or `settings_uri`".to_owned())
            } else {
                Ok(())
            }
        }
        (false, false) => {
            Err("method `command` needs `program` + `argv`, or `guide_only: true`".to_owned())
        }
        (false, true) => {
            let (Some(_), Some(argv)) = (rule.program, rule.argv.as_ref()) else {
                return Err("method `command` needs both `program` and `argv`".to_owned());
            };
            if argv.is_empty() || argv.len() > MAX_ARGV_ITEMS {
                return Err(format!("`argv` must have 1-{MAX_ARGV_ITEMS} items"));
            }
            for item in argv {
                check_len("argv item", item, MAX_ARGV_ITEM_LEN)?;
            }
            Ok(())
        }
    }
}

/// Parses and validates a whole seed. A seed that is too large, not a JSON array or with
/// more than [`MAX_RULES`] rules is rejected as a whole (`Err`); otherwise each rule gets its
/// own result, in file order, so one broken rule does not hide the rest.
pub fn parse_seed(text: &str) -> Result<Vec<Result<Rule, Rejected>>, String> {
    if text.len() > MAX_SEED_BYTES {
        return Err(format!(
            "seed is {} bytes, the limit is {MAX_SEED_BYTES}",
            text.len()
        ));
    }
    let values: Vec<serde_json::Value> = serde_json::from_str(text)
        .map_err(|e| format!("seed is not a JSON array of rules: {e}"))?;
    if values.len() > MAX_RULES {
        return Err(format!(
            "seed has {} rules, the limit is {MAX_RULES}",
            values.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        let id = value
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map_or_else(|| format!("<index {index}>"), str::to_owned);
        let result = serde_json::from_value::<Rule>(value)
            .map_err(|e| e.to_string())
            .and_then(|rule| validate_rule(&rule).map(|()| rule))
            .and_then(|rule| {
                if seen.insert(rule.id.clone()) {
                    Ok(rule)
                } else {
                    Err("duplicate `id`".to_owned())
                }
            });
        out.push(result.map_err(|reason| Rejected { id, reason }));
    }
    Ok(out)
}
