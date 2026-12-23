//! Project manifest required by project rules (REQ-025).
//!
//! A folder such as `node_modules` is only proposed when the project that generates it is
//! really there: `package.json` next to `node_modules`, `angular.json` next to `.angular`.
//! A project rule whose matched folder is not in the table fails closed (no candidate).

use spacewise_scanner::tree::{NodeFlags, NodeId, Tree};

use crate::normalize::UpCase;

/// The rule of the unfinished Steam downloads.
pub const STEAM_DOWNLOADING: &str = "steam-downloading";

/// Name of the manifest that says the game of `steamapps\downloading\<folder>` is in the
/// library; `None` when the folder is not named after an app id.
#[must_use]
pub fn steam_manifest(folder: &str) -> Option<String> {
    let is_app_id = !folder.is_empty() && folder.bytes().all(|b| b.is_ascii_digit());
    is_app_id.then(|| format!("appmanifest_{folder}.acf"))
}

/// Is `node` a `steamapps\downloading\<appid>` whose game is not in the library? Without a whole
/// listing of `steamapps` nobody can tell, so it is not.
#[must_use]
pub fn is_steam_leftover(tree: &Tree, node: NodeId, upcase: &dyn UpCase) -> bool {
    let Some(manifest) = steam_manifest(&tree.name_lossy(node)) else {
        return false;
    };
    let Some(library) = tree
        .parent(node)
        .and_then(|downloading| tree.parent(downloading))
    else {
        return false;
    };
    let flags = tree.flags(library);
    let listed = ![
        NodeFlags::UNREADABLE,
        NodeFlags::NOT_ENTERED,
        NodeFlags::TRUNCATED,
    ]
    .into_iter()
    .any(|mark| flags.contains(mark));
    let manifest = upcase.upper(&manifest);
    tree.is_dir(node)
        && listed
        && !tree
            .children(library)
            .any(|child| upcase.upper(&tree.name_lossy(child)) == manifest)
}

/// What a matched folder needs to be a generated folder of a real project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requirement {
    /// How many levels above the matched folder the project folder is.
    pub up: usize,
    /// Name the folder between the match and the project must have (`.angular` for
    /// `.angular\cache`), compared case-insensitively.
    pub intermediate: Option<&'static str>,
    /// The project folder must hold a file with one of these names.
    pub any_of: &'static [&'static str],
}

/// What the table says about a rule and a matched folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectCheck {
    /// Not a project rule: nothing to check.
    NotProjectRule,
    /// A project rule: the manifest is required.
    Required(Requirement),
    /// A project rule with a folder the table does not know: not proposed.
    Unknown,
}

const PACKAGE_JSON: &[&str] = &["package.json"];

/// Looks up the requirement for `rule_id` and the matched folder name.
#[must_use]
pub fn check_for(rule_id: &str, matched_name: &str, upcase: &dyn UpCase) -> ProjectCheck {
    let name = upcase.upper(matched_name);
    let direct = |any_of: &'static [&'static str]| {
        ProjectCheck::Required(Requirement {
            up: 1,
            intermediate: None,
            any_of,
        })
    };
    match (rule_id, name.as_str()) {
        ("node-modules-projects", "NODE_MODULES" | "DIST" | ".NEXT") => direct(PACKAGE_JSON),
        ("node-modules-projects", ".VENV") => direct(&[
            "pyproject.toml",
            "requirements.txt",
            "Pipfile",
            "setup.py",
            "setup.cfg",
        ]),
        ("node-modules-projects", "TARGET") => direct(&["Cargo.toml", "pom.xml"]),
        ("angular-cache", "CACHE") => ProjectCheck::Required(Requirement {
            up: 2,
            intermediate: Some(".angular"),
            any_of: &["angular.json"],
        }),
        ("node-modules-projects" | "angular-cache", _) => ProjectCheck::Unknown,
        _ => ProjectCheck::NotProjectRule,
    }
}

/// Is the requirement met around `node`? The scanned tree is the source of truth.
#[must_use]
pub fn is_satisfied(
    tree: &Tree,
    node: NodeId,
    requirement: &Requirement,
    upcase: &dyn UpCase,
) -> bool {
    let mut current = node;
    for level in 0..requirement.up {
        let Some(parent) = tree.parent(current) else {
            return false;
        };
        if let Some(expected) = requirement.intermediate
            && level + 1 < requirement.up
            && upcase.upper(&tree.name_lossy(parent)) != upcase.upper(expected)
        {
            return false;
        }
        current = parent;
    }
    tree.children(current).any(|child| {
        !tree.is_dir(child) && {
            let name = upcase.upper(&tree.name_lossy(child));
            requirement
                .any_of
                .iter()
                .any(|wanted| upcase.upper(wanted) == name)
        }
    })
}
