//! Simulated environment: injectable variables and profile root; never the real `%USERPROFILE%`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

/// A fake user environment rooted in a `TempDir`.
#[derive(Debug)]
pub struct TestEnv {
    dir: TempDir,
    vars: BTreeMap<String, String>,
}

impl TestEnv {
    /// Creates the fake profile with `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `TMP`.
    ///
    /// # Panics
    /// Panics if the temp directory cannot be created.
    #[must_use]
    pub fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("spacewise-env-")
            .tempdir()
            .unwrap_or_else(|e| panic!("env: cannot create TempDir: {e}"));
        let profile = dir.path().join("User");
        let mut vars = BTreeMap::new();
        for (key, rel) in [
            ("USERPROFILE", ""),
            ("APPDATA", "AppData/Roaming"),
            ("LOCALAPPDATA", "AppData/Local"),
            ("TEMP", "AppData/Local/Temp"),
            ("TMP", "AppData/Local/Temp"),
        ] {
            let p = if rel.is_empty() {
                profile.clone()
            } else {
                profile.join(rel)
            };
            std::fs::create_dir_all(&p)
                .unwrap_or_else(|e| panic!("env: cannot create {}: {e}", p.display()));
            vars.insert(key.to_owned(), p.to_string_lossy().into_owned());
        }
        Self { dir, vars }
    }

    /// Root of the simulated machine (parent of the fake profile).
    #[must_use]
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// The fake `%USERPROFILE%`.
    #[must_use]
    pub fn profile(&self) -> PathBuf {
        self.dir.path().join("User")
    }

    /// Injects or overrides a variable.
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        self.vars.insert(name.to_owned(), value.into());
    }

    /// Reads a variable from the simulated environment only (never from the process).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    /// All variables, for injecting into a child process or an engine configuration.
    #[must_use]
    pub fn vars(&self) -> &BTreeMap<String, String> {
        &self.vars
    }
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn profile_is_not_the_real_one_and_exists() {
        let e = TestEnv::new();
        assert!(e.profile().is_dir());
        if let Some(real) = std::env::var_os("USERPROFILE") {
            assert_ne!(PathBuf::from(real), e.profile());
        }
        assert_eq!(e.get("USERPROFILE").unwrap(), e.profile().to_string_lossy());
        assert!(Path::new(e.get("LOCALAPPDATA").unwrap()).starts_with(e.root()));
    }

    #[test]
    fn variables_are_injectable_and_isolated_from_the_process() {
        let mut e = TestEnv::new();
        assert_eq!(e.get("SPACEWISE_ONLY_IN_TEST"), None);
        e.set("SPACEWISE_ONLY_IN_TEST", "1");
        assert_eq!(e.get("SPACEWISE_ONLY_IN_TEST"), Some("1"));
        assert!(std::env::var_os("SPACEWISE_ONLY_IN_TEST").is_none());
        assert!(e.vars().contains_key("TEMP"));
    }
}
