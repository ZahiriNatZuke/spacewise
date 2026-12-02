//! Sandbox guard: every destructive operation of the engine goes through a [`SandboxRoot`],
//! which **panics** when the final (resolved) path is not under the `TempDir`.

use std::path::{Component, Path, PathBuf};

use tempfile::TempDir;

/// Owns a `TempDir` and validates that paths stay inside it, resolving junctions and symlinks.
#[derive(Debug)]
pub struct SandboxRoot {
    dir: TempDir,
    canonical: PathBuf,
}

impl SandboxRoot {
    /// Creates a fresh sandbox in the system temp directory.
    ///
    /// # Panics
    /// Panics if the temp directory cannot be created or resolved (tests cannot continue safely).
    #[must_use]
    pub fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("spacewise-sandbox-")
            .tempdir()
            .unwrap_or_else(|e| panic!("sandbox: cannot create TempDir: {e}"));
        let canonical = strip_verbatim(
            &dir.path()
                .canonicalize()
                .unwrap_or_else(|e| panic!("sandbox: cannot resolve TempDir: {e}")),
        );
        Self { dir, canonical }
    }

    /// The unresolved path of the `TempDir`.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// The resolved root every checked path must live under.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.canonical
    }

    /// Whether `path` resolves under the root (does not panic).
    #[must_use]
    pub fn contains(&self, path: &Path) -> bool {
        resolve(path).is_some_and(|p| starts_with_ci(&p, &self.canonical))
    }

    /// Returns the resolved path, or panics if it escapes the root.
    ///
    /// Resolves the longest existing ancestor (following junctions and symlinks) and re-appends
    /// the not-yet-existing tail, so it also validates paths about to be created.
    ///
    /// # Panics
    /// Panics when the resolved path is not under the sandbox root.
    #[must_use]
    pub fn guard(&self, path: &Path) -> PathBuf {
        match resolve(path) {
            Some(p) if starts_with_ci(&p, &self.canonical) => p,
            Some(p) => panic!(
                "sandbox violation: {} resolves to {}, outside {}",
                path.display(),
                p.display(),
                self.canonical.display()
            ),
            None => panic!("sandbox violation: cannot resolve {}", path.display()),
        }
    }

    /// Guarded recursive removal (the shape of a destructive engine operation).
    ///
    /// # Panics
    /// Panics when the path escapes the sandbox, before deleting anything.
    ///
    /// # Errors
    /// Returns the I/O error of the removal itself.
    pub fn remove_dir_all(&self, path: &Path) -> std::io::Result<()> {
        let resolved = self.guard(path);
        std::fs::remove_dir_all(resolved)
    }

    /// Guarded file removal.
    ///
    /// # Panics
    /// Panics when the path escapes the sandbox, before deleting anything.
    ///
    /// # Errors
    /// Returns the I/O error of the removal itself.
    pub fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        let resolved = self.guard(path);
        std::fs::remove_file(resolved)
    }
}

impl Default for SandboxRoot {
    fn default() -> Self {
        Self::new()
    }
}

fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

/// Resolves `path` lexically normalised against the longest existing ancestor.
fn resolve(path: &Path) -> Option<PathBuf> {
    let mut normalised = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                normalised.pop();
            }
            Component::CurDir => {}
            other => normalised.push(other.as_os_str()),
        }
    }
    let mut existing = normalised;
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut out = strip_verbatim(&real);
            for part in tail.iter().rev() {
                out.push(part);
            }
            return Some(out);
        }
        let name = existing.file_name()?.to_os_string();
        tail.push(name);
        if !existing.pop() {
            return None;
        }
    }
}

fn starts_with_ci(path: &Path, root: &Path) -> bool {
    let p: Vec<String> = path.components().map(lower).collect();
    let r: Vec<String> = root.components().map(lower).collect();
    p.len() >= r.len() && p[..r.len()] == r[..]
}

fn lower(c: Component<'_>) -> String {
    c.as_os_str().to_string_lossy().to_lowercase()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::tree::SyntheticTree;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn path_inside_root_is_accepted() {
        let s = SandboxRoot::new();
        let f = s.path().join("sub").join("new.txt");
        let g = s.guard(&f);
        assert!(g.starts_with(s.root()));
    }

    #[test]
    fn path_outside_root_panics() {
        let s = SandboxRoot::new();
        let other = SyntheticTree::new().unwrap();
        let outside = other.file("victim.txt", b"keep").unwrap();
        let r = catch_unwind(AssertUnwindSafe(|| {
            let _ = s.remove_file(&outside);
        }));
        assert!(
            r.is_err(),
            "guard must panic for a path outside the TempDir"
        );
        assert!(outside.exists(), "nothing may be deleted before the panic");
    }

    #[test]
    fn dotdot_escape_panics() {
        let s = SandboxRoot::new();
        let escape = s.path().join("..").join("..");
        assert!(catch_unwind(AssertUnwindSafe(|| s.guard(&escape))).is_err());
    }

    #[test]
    fn junction_leaving_the_root_panics_and_spares_the_target() {
        let s = SandboxRoot::new();
        let other = SyntheticTree::new().unwrap();
        let victim = other.file("victim/keep.txt", b"keep").unwrap();
        let victim_dir = victim.parent().unwrap().to_path_buf();
        // Build the junction inside the sandbox, pointing outside it.
        let inside = SyntheticTree::new().unwrap();
        let link = inside.junction("escape", &victim_dir).unwrap();
        let moved = s.path().join("escape");
        std::fs::rename(&link, &moved).unwrap_or_else(|_| {
            // Rename across volumes may fail: recreate the junction directly in the sandbox.
            let _ = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&moved)
                .arg(&victim_dir)
                .output();
        });
        assert!(moved.exists());
        assert!(!s.contains(&moved.join("keep.txt")));
        let r = catch_unwind(AssertUnwindSafe(|| s.remove_dir_all(&moved)));
        assert!(
            r.is_err(),
            "guard must panic for a junction that leaves the TempDir"
        );
        assert!(
            victim.exists(),
            "the target outside the sandbox must survive"
        );
        let _ = std::fs::remove_dir(&moved);
    }
}
