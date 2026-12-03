//! Local diagnostic log of the app (REQ-060). The sanitizer and the size rotation live in
//! `spacewise-diaglog`, shared with the CLI; this module only picks the app's file name.
use std::path::Path;
use std::sync::Arc;

#[cfg(test)]
pub use spacewise_diaglog::Sanitizer;
pub use spacewise_diaglog::{LoggingError, RotatingLog};

/// Starts the global `tracing` subscriber writing to `logs\spacewise.log` in `dir`.
///
/// # Errors
/// The log file cannot be opened or a subscriber is already installed.
pub fn init(dir: &Path) -> Result<Arc<RotatingLog>, LoggingError> {
    spacewise_diaglog::init(dir, spacewise_diaglog::APP_LOG_NAME)
}

/// Writes the warnings of a [`ProtectedSet`] (sync roots that could not be read) to the
/// diagnostic log. Nothing is shown in the UI (decision of 2026-12-02).
pub fn log_protected_warnings(set: &spacewise_rules::protected::ProtectedSet) {
    for warning in set.warnings() {
        tracing::warn!(%warning, "raíz de nube ilegible: la lista de protegidas puede estar incompleta");
    }
}

/// The production [`ProtectedSet`] with its warnings already in the log.
#[cfg(windows)]
#[must_use]
pub fn system_protected_set() -> spacewise_rules::protected::ProtectedSet {
    let set = spacewise_rules::protected::ProtectedSet::build_system();
    log_protected_warnings(&set);
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacewise_diaglog::{LogHandle, MAX_LOG_FILES};
    use std::fs;

    fn sanitizer() -> Sanitizer {
        Sanitizer::new(vec![("Usuario".to_owned(), "<usuario>")])
    }

    // Decision of 2026-12-02: an unreadable cloud root goes to the log, sanitized, not to the UI.
    #[test]
    fn protected_set_warnings_reach_the_sanitized_log() {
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
                        "sync root provider `Usuario`: value 0 cannot be read (code 5)".to_owned(),
                    ],
                )
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let log =
            Arc::new(RotatingLog::open(tmp.path(), 10_000, MAX_LOG_FILES, sanitizer()).unwrap());
        let writer_log = Arc::clone(&log);
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || LogHandle::new(Arc::clone(&writer_log)))
            .with_ansi(false)
            .finish();
        let set = ProtectedSet::build_basic(&MapEnv::new(&[]), &Unreadable);
        tracing::subscriber::with_default(subscriber, || log_protected_warnings(&set));
        log.flush().unwrap();
        let text = fs::read_to_string(tmp.path().join("spacewise.log")).unwrap();
        assert!(text.contains("raíz de nube ilegible"), "{text}");
        assert!(text.contains("code 5"), "{text}");
        assert!(
            text.contains("<usuario>") && !text.contains("Usuario"),
            "{text}"
        );
    }
}
