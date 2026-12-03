//! Local diagnostic log (REQ-060).
//!
//! `logs\spacewise.log` rotates by size (10 MB per file, 5 files: the current one and four
//! backups, `spacewise.1.log` the newest). Every line is sanitized before it is written: the
//! user name, the computer name and the domain are replaced, and anything that looks like a
//! token or a secret is redacted. The log never leaves the machine and has no telemetry.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Largest size of one log file (REQ-060).
pub const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
/// Files kept: the current one plus backups (REQ-060).
pub const MAX_LOG_FILES: usize = 5;
const LOG_NAME: &str = "spacewise";
/// A run of token characters this long is treated as a secret.
const LONG_TOKEN_CHARS: usize = 32;
const SECRET_KEYS: [&str; 8] = [
    "token",
    "secret",
    "password",
    "passwd",
    "authorization",
    "api_key",
    "apikey",
    "key",
];

/// Replaces machine identifiers and secrets in log text.
#[derive(Debug, Clone, Default)]
pub struct Sanitizer {
    /// Identifier (matched ASCII case-insensitively) and the label that replaces it.
    identifiers: Vec<(String, &'static str)>,
}

impl Sanitizer {
    #[must_use]
    pub fn new(identifiers: Vec<(String, &'static str)>) -> Self {
        let mut identifiers: Vec<_> = identifiers
            .into_iter()
            .filter(|(id, _)| id.trim().chars().count() >= 2)
            .collect();
        // Longest first, so an identifier that contains another one is replaced whole.
        identifiers.sort_by_key(|(id, _)| std::cmp::Reverse(id.trim().len()));
        Self { identifiers }
    }

    /// User name, computer name and domain of the running session.
    #[must_use]
    pub fn from_env() -> Self {
        let mut ids = Vec::new();
        for (var, label) in [
            ("USERNAME", "<usuario>"),
            ("COMPUTERNAME", "<equipo>"),
            ("USERDOMAIN", "<dominio>"),
        ] {
            if let Ok(value) = std::env::var(var) {
                ids.push((value.trim().to_owned(), label));
            }
        }
        Self::new(ids)
    }

    #[must_use]
    pub fn sanitize(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (id, label) in &self.identifiers {
            out = replace_ignore_ascii_case(&out, id.trim(), label);
        }
        redact_secrets(&out)
    }
}

fn replace_ignore_ascii_case(text: &str, needle: &str, label: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    // ASCII lowercasing keeps byte offsets identical, so indices into `lower` are valid in
    // `text`.
    let lower = text.to_ascii_lowercase();
    let needle_lower = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(pos) = lower[from..].find(&needle_lower) {
        let start = from + pos;
        let end = start + needle_lower.len();
        if text.is_char_boundary(start) && text.is_char_boundary(end) {
            out.push_str(&text[last..start]);
            out.push_str(label);
            last = end;
        }
        from = end;
    }
    out.push_str(&text[last..]);
    out
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '=' | '.')
}

fn redact_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous_word = String::new();
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end_matches(char::is_whitespace);
        let space = &piece[word.len()..];
        let lower = word.to_ascii_lowercase();
        let redacted = if matches!(previous_word.as_str(), "bearer" | "basic") && !word.is_empty() {
            Some("<redactado>".to_owned())
        } else if let Some(pos) = word.find(['=', ':']) {
            let key = lower[..pos].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            let rest = &word[pos + 1..];
            if SECRET_KEYS.contains(&key) && !rest.is_empty() {
                Some(format!("{}<redactado>", &word[..=pos]))
            } else {
                long_token(word)
            }
        } else {
            long_token(word)
        };
        out.push_str(redacted.as_deref().unwrap_or(word));
        out.push_str(space);
        previous_word = lower;
    }
    out
}

/// Redacts a word whose letters, digits and symbols make up a long opaque run.
fn long_token(word: &str) -> Option<String> {
    let core = word.trim_matches(|c: char| !is_token_char(c));
    (core.chars().count() >= LONG_TOKEN_CHARS && core.chars().all(is_token_char))
        .then(|| word.replace(core, "<redactado>"))
}

struct State {
    dir: PathBuf,
    max_bytes: u64,
    max_files: usize,
    file: Option<File>,
    size: u64,
    sanitizer: Sanitizer,
    /// After [`RotatingLog::close`] nothing is written and the file is never reopened.
    closed: bool,
}

/// A size-rotated log file (`<dir>\spacewise.log`, backups `spacewise.1.log` ...).
pub struct RotatingLog {
    state: Mutex<State>,
}

impl RotatingLog {
    /// Opens (creating the folder if needed) the current log file for appending.
    ///
    /// # Errors
    /// The folder or file cannot be created or opened.
    pub fn open(
        dir: &Path,
        max_bytes: u64,
        max_files: usize,
        sanitizer: Sanitizer,
    ) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut state = State {
            dir: dir.to_owned(),
            max_bytes: max_bytes.max(1),
            max_files: max_files.max(1),
            file: None,
            size: 0,
            sanitizer,
            closed: false,
        };
        state.open_current()?;
        Ok(Self {
            state: Mutex::new(state),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sanitizes and appends `bytes`, rotating first when the file would pass the limit.
    ///
    /// # Errors
    /// The write or the rotation failed.
    pub fn write_bytes(&self, bytes: &[u8]) -> io::Result<()> {
        let text = self
            .lock()
            .sanitizer
            .sanitize(&String::from_utf8_lossy(bytes));
        let mut state = self.lock();
        if state.closed {
            return Ok(());
        }
        let len = text.len() as u64;
        if state.size > 0 && state.size + len > state.max_bytes {
            state.rotate()?;
        }
        if state.file.is_none() {
            state.open_current()?;
        }
        if let Some(file) = state.file.as_mut() {
            file.write_all(text.as_bytes())?;
        }
        state.size += len;
        Ok(())
    }

    /// Flushes and closes the file for good: later writes are dropped. "Borrar datos locales"
    /// calls it first so the open log does not block the delete.
    pub fn close(&self) {
        let mut state = self.lock();
        if let Some(file) = state.file.as_mut() {
            let _ = file.flush();
        }
        state.file = None;
        state.closed = true;
    }

    /// Flushes the current file.
    ///
    /// # Errors
    /// The flush failed.
    pub fn flush(&self) -> io::Result<()> {
        match self.lock().file.as_mut() {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

impl State {
    fn path(&self, index: usize) -> PathBuf {
        if index == 0 {
            self.dir.join(format!("{LOG_NAME}.log"))
        } else {
            self.dir.join(format!("{LOG_NAME}.{index}.log"))
        }
    }

    fn open_current(&mut self) -> io::Result<()> {
        let path = self.path(0);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.file = None;
        let last = self.max_files - 1;
        if last == 0 {
            fs::remove_file(self.path(0))?;
        } else {
            let _ = fs::remove_file(self.path(last));
            for index in (0..last).rev() {
                let from = self.path(index);
                if from.exists() {
                    fs::rename(&from, self.path(index + 1))?;
                }
            }
        }
        self.open_current()
    }
}

/// Handle given to `tracing` for each event.
struct LogHandle(Arc<RotatingLog>);

impl Write for LogHandle {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write_bytes(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Why the logger could not start.
#[derive(Debug, thiserror::Error)]
pub enum LoggingError {
    #[error("no se pudo abrir el log: {0}")]
    Open(#[from] io::Error),
    #[error("ya hay un logger instalado")]
    AlreadySet,
}

/// Starts the global `tracing` subscriber writing to the rotated, sanitized log in `dir`.
///
/// Returns the log so the caller can close it before deleting the data folder.
///
/// # Errors
/// The log file cannot be opened or a subscriber is already installed.
pub fn init(dir: &Path) -> Result<Arc<RotatingLog>, LoggingError> {
    let log = Arc::new(RotatingLog::open(
        dir,
        MAX_LOG_BYTES,
        MAX_LOG_FILES,
        Sanitizer::from_env(),
    )?);
    let writer_log = Arc::clone(&log);
    tracing_subscriber::fmt()
        .with_writer(move || LogHandle(Arc::clone(&writer_log)))
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init()
        .map_err(|_| LoggingError::AlreadySet)?;
    Ok(log)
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

    fn sanitizer() -> Sanitizer {
        Sanitizer::new(vec![
            ("Usuario".to_owned(), "<usuario>"),
            ("PC-DE-USUARIO".to_owned(), "<equipo>"),
        ])
    }

    // REQ-060: no machine identifiers in the log.
    #[test]
    fn replaces_user_and_computer_names_ignoring_case() {
        let s = sanitizer().sanitize("C:\\Users\\usuario\\AppData en PC-de-Usuario");
        assert_eq!(s, "C:\\Users\\<usuario>\\AppData en <equipo>");
    }

    // REQ-060: no tokens in the log.
    #[test]
    fn redacts_tokens_and_secret_values() {
        let s = sanitizer();
        let long = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
        assert_eq!(
            s.sanitize(&format!("fallo {long} fin")),
            "fallo <redactado> fin"
        );
        assert_eq!(
            s.sanitize("Authorization: Bearer abc123"),
            "Authorization: Bearer <redactado>"
        );
        assert_eq!(s.sanitize("password=hunter2 ok"), "password=<redactado> ok");
        assert_eq!(s.sanitize("scan listo en 12 ms"), "scan listo en 12 ms");
    }

    #[test]
    fn short_identifiers_are_ignored() {
        let s = Sanitizer::new(vec![("a".to_owned(), "<x>")]);
        assert_eq!(s.sanitize("a b a"), "a b a");
    }

    // REQ-060: rotation by size, keeping the configured number of files.
    #[test]
    fn rotates_by_size_and_keeps_at_most_five_files() {
        let tmp = tempfile::tempdir().unwrap();
        let log = RotatingLog::open(tmp.path(), 100, MAX_LOG_FILES, Sanitizer::default()).unwrap();
        for i in 0..40 {
            log.write_bytes(format!("linea {i:02} {}\n", "x".repeat(30)).as_bytes())
                .unwrap();
        }
        log.flush().unwrap();
        let mut names: Vec<String> = fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "spacewise.1.log",
                "spacewise.2.log",
                "spacewise.3.log",
                "spacewise.4.log",
                "spacewise.log"
            ]
        );
        for name in &names {
            let size = fs::metadata(tmp.path().join(name)).unwrap().len();
            assert!(size <= 100, "{name} pesa {size}");
        }
        let newest = fs::read_to_string(tmp.path().join("spacewise.log")).unwrap();
        assert!(newest.contains("linea 39"));
    }

    #[test]
    fn reopening_appends_to_the_existing_file() {
        let tmp = tempfile::tempdir().unwrap();
        for text in ["uno\n", "dos\n"] {
            let log =
                RotatingLog::open(tmp.path(), 1000, MAX_LOG_FILES, Sanitizer::default()).unwrap();
            log.write_bytes(text.as_bytes()).unwrap();
        }
        let all = fs::read_to_string(tmp.path().join("spacewise.log")).unwrap();
        assert_eq!(all, "uno\ndos\n");
    }

    #[test]
    fn written_lines_are_sanitized_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let log = RotatingLog::open(tmp.path(), 1000, MAX_LOG_FILES, sanitizer()).unwrap();
        log.write_bytes(b"hola Usuario\n").unwrap();
        let all = fs::read_to_string(tmp.path().join("spacewise.log")).unwrap();
        assert_eq!(all, "hola <usuario>\n");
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
            .with_writer(move || LogHandle(Arc::clone(&writer_log)))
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
