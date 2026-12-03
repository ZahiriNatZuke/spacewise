//! Diagnostic log of the CLI: `<data folder>\logs\spacewise-cli.log`, rotated and sanitized with
//! the same code as the app (`spacewise-diaglog`). Warnings and diagnostics go here, never to
//! stdout (the user's output or JSON) nor to stderr (a scheduled run has no console).
//!
//! The file name differs from the app's `spacewise.log` so the two processes never rotate the
//! same file. The folder is created with plain `create_dir_all`, so it inherits the ACL of the
//! data folder (no explicit security descriptor, REQ-049).
use std::path::{Path, PathBuf};
use std::sync::Arc;

use spacewise_diaglog::{CLI_LOG_NAME, RotatingLog};

/// Folder of the logs inside the data folder (the same one the app uses).
#[must_use]
pub fn logs_dir(data_root: &Path) -> PathBuf {
    data_root.join("logs")
}

/// Installs the global `tracing` subscriber over the CLI log. `None` when the data folder or the
/// log cannot be used: the commands run the same and the diagnostics are dropped.
pub fn init() -> Option<Arc<RotatingLog>> {
    let data = crate::services::system_data_env().ok()?;
    spacewise_diaglog::init(&logs_dir(data.data_root()), CLI_LOG_NAME).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::log_protected_warnings;
    use spacewise_diaglog::{LogHandle, MAX_LOG_FILES, Sanitizer};
    use spacewise_rules::protected::{MapEnv, ProtectedSet, SyncRootSource};

    struct Unreadable;
    impl SyncRootSource for Unreadable {
        fn sync_roots(&self) -> Vec<String> {
            Vec::new()
        }
        fn read_sync_roots(&self) -> (Vec<String>, Vec<String>) {
            (
                Vec::new(),
                vec![
                    r"sync root provider `Contoso` at C:\Users\user\Contoso: value 0 cannot be read (code 5)"
                        .to_owned(),
                ],
            )
        }
    }

    #[test]
    fn logs_dir_is_under_the_data_folder() {
        assert_eq!(
            logs_dir(Path::new(r"C:\Users\user\AppData\Local\Spacewise")),
            Path::new(r"C:\Users\user\AppData\Local\Spacewise\logs")
        );
    }

    // Decision of 2026-12-02: an unreadable cloud root goes to the sanitized CLI log.
    #[test]
    fn protected_set_warnings_reach_the_sanitized_cli_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = logs_dir(tmp.path());
        let sanitizer = Sanitizer::new(vec![("Contoso".to_owned(), "<equipo>")]);
        let log = Arc::new(
            RotatingLog::open_named(&dir, CLI_LOG_NAME, 10_000, MAX_LOG_FILES, sanitizer).unwrap(),
        );
        let writer = Arc::clone(&log);
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || LogHandle::new(Arc::clone(&writer)))
            .with_ansi(false)
            .finish();
        let set = ProtectedSet::build_basic(&MapEnv::new(&[]), &Unreadable);
        tracing::subscriber::with_default(subscriber, || log_protected_warnings(&set));
        log.flush().unwrap();
        let text = std::fs::read_to_string(dir.join("spacewise-cli.log")).unwrap();
        assert!(text.contains("raíz de nube ilegible"), "{text}");
        assert!(
            text.contains("<equipo>") && !text.contains("Contoso"),
            "{text}"
        );
        assert!(!dir.join("spacewise.log").exists());
    }
}
