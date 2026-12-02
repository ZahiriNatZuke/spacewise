//! T40: the `npm` of the official Node zip must verify (no false "untrusted", REQ-074).
//!
//! The test needs an extracted official Node zip (`node-vX.Y.Z-win-x64`), so it only runs when
//! `SPACEWISE_NODE_ZIP_DIR` points to that folder (the `node-zip-npm` CI job downloads it,
//! checks its SHA-256 against `SHASUMS256.txt` and extracts it). Without the variable it skips
//! with a message. Files are only read, never launched.
//!
//! - Always: the verdict must not be `Untrusted` (a changed or extra file in the real package).
//! - `SPACEWISE_NODE_ZIP_REQUIRE_VERIFIED=1` (set by the CI job): the verdict must be `Verified`,
//!   so the bundled npm version must be in the embedded table.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;

use spacewise_cleaner::verify::Verdict;
use spacewise_cleaner::verify::known::KnownTools;
use spacewise_cleaner::verify::package::{PackageOrigin, verify_js_package};

const DIR_VAR: &str = "SPACEWISE_NODE_ZIP_DIR";
const REQUIRE_VAR: &str = "SPACEWISE_NODE_ZIP_REQUIRE_VERIFIED";

#[test]
fn npm_of_the_official_node_zip_is_not_untrusted() {
    let Some(dir) = std::env::var_os(DIR_VAR).map(PathBuf::from) else {
        eprintln!("SKIP: {DIR_VAR} is not set (extracted official Node zip folder).");
        return;
    };
    assert!(
        dir.join("node.exe").is_file(),
        "{DIR_VAR}={} has no node.exe",
        dir.display()
    );
    let root = dir.join("node_modules").join("npm");
    let r = verify_js_package(&root, "npm", PackageOrigin::Npm, KnownTools::embedded());
    let version = r.version.clone().unwrap_or_default();
    eprintln!("npm {version}: {:?}", r.verdict);
    match &r.verdict {
        Verdict::Untrusted(why) => panic!("official npm {version} flagged untrusted: {why}"),
        Verdict::Unknown(why) => assert!(
            std::env::var_os(REQUIRE_VAR).is_none(),
            "npm {version} is not in the table (update crates/cleaner/data/known-tools.json): {why}"
        ),
        Verdict::Verified => {}
    }
}
