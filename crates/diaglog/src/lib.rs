//! Local diagnostic log (REQ-060).
//!
//! Shared by the app (`logs\spacewise.log`) and the CLI (`logs\spacewise-cli.log`: its own file
//! name, so two processes never rotate the same file). A log rotates by size (10 MB per file,
//! 5 files: the current one and four backups, `<name>.1.log` the newest). Every line is sanitized before it is written: the
//! user name, the computer name and the domain are replaced, and anything that looks like a
//! token or a secret is redacted. The log never leaves the machine and has no telemetry.
#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Largest size of one log file (REQ-060).
pub const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
/// Files kept: the current one plus backups (REQ-060).
pub const MAX_LOG_FILES: usize = 5;
/// File stem of the app log.
pub const APP_LOG_NAME: &str = "spacewise";
/// File stem of the CLI log.
pub const CLI_LOG_NAME: &str = "spacewise-cli";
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
    name: String,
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
        Self::open_named(dir, APP_LOG_NAME, max_bytes, max_files, sanitizer)
    }

    /// Like [`RotatingLog::open`] with the file stem `name` (`<name>.log`, `<name>.1.log` ...).
    ///
    /// # Errors
    /// The folder or file cannot be created or opened.
    pub fn open_named(
        dir: &Path,
        name: &str,
        max_bytes: u64,
        max_files: usize,
        sanitizer: Sanitizer,
    ) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut state = State {
            dir: dir.to_owned(),
            name: name.to_owned(),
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
            self.dir.join(format!("{}.log", self.name))
        } else {
            self.dir.join(format!("{}.{index}.log", self.name))
        }
    }

    fn open_current(&mut self) -> io::Result<()> {
        let path = self.path(0);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    /// Rotates if the current file can be moved; if not, goes on appending to it, and the next
    /// line tries again.
    fn rotate(&mut self) -> io::Result<()> {
        self.file = None;
        // A failure leaves every file where it was, or with a free place among the backups.
        let _ = self.shift();
        self.open_current()
    }

    /// The current file is moved aside first: no backup is touched while it cannot be moved.
    fn shift(&self) -> io::Result<()> {
        let current = self.path(0);
        let last = self.max_files - 1;
        if last == 0 {
            return fs::remove_file(current);
        }
        let aside = self.dir.join(format!("{}.rotating.log", self.name));
        fs::rename(&current, &aside)?;
        let moved = self
            .make_room(last)
            .and_then(|()| fs::rename(&aside, self.path(1)));
        if moved.is_err() {
            fs::rename(&aside, &current)?;
        }
        moved
    }

    /// Frees the place of the first backup. Only the backups below the first free place move, and
    /// the oldest is removed only when there is none, so a retry never loses one more.
    fn make_room(&self, last: usize) -> io::Result<()> {
        let free = match (1..=last).find(|&i| !self.path(i).exists()) {
            Some(free) => free,
            None => {
                fs::remove_file(self.path(last))?;
                last
            }
        };
        for index in (1..free).rev() {
            fs::rename(self.path(index), self.path(index + 1))?;
        }
        Ok(())
    }
}

/// Handle given to `tracing` for each event.
pub struct LogHandle(Arc<RotatingLog>);

impl LogHandle {
    /// A writer over `log`.
    #[must_use]
    pub fn new(log: Arc<RotatingLog>) -> Self {
        Self(log)
    }
}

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

/// Starts the global `tracing` subscriber writing to the rotated, sanitized log `name` in `dir`.
///
/// Returns the log so the caller can close it before deleting the data folder.
///
/// # Errors
/// The log file cannot be opened or a subscriber is already installed.
pub fn init(dir: &Path, name: &str) -> Result<Arc<RotatingLog>, LoggingError> {
    let log = Arc::new(RotatingLog::open_named(
        dir,
        name,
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

    // REQ-016: a log that cannot be renamed keeps its backups and goes on being written.
    #[test]
    fn a_failed_rotation_keeps_the_backups_and_goes_on_writing() {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_READ_AND_WRITE: u32 = 1 | 2;

        let tmp = tempfile::tempdir().unwrap();
        let backup = |i| tmp.path().join(format!("spacewise.{i}.log"));
        for i in 1..MAX_LOG_FILES {
            fs::write(backup(i), format!("backup {i}\n")).unwrap();
        }
        let current = tmp.path().join("spacewise.log");
        let log = RotatingLog::open(tmp.path(), 10, MAX_LOG_FILES, Sanitizer::default()).unwrap();
        log.write_bytes(b"first line\n").unwrap();
        // Another program holds the file without letting it be renamed.
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_AND_WRITE)
            .open(&current)
            .unwrap();

        for i in 0..6 {
            log.write_bytes(format!("held {i}\n").as_bytes()).unwrap();
        }

        for i in 1..MAX_LOG_FILES {
            assert_eq!(
                fs::read_to_string(backup(i)).unwrap(),
                format!("backup {i}\n")
            );
        }
        let text = fs::read_to_string(&current).unwrap();
        assert!(
            text.starts_with("first line\n") && text.ends_with("held 5\n"),
            "{text}"
        );

        // Once released, the next line rotates as usual.
        drop(holder);
        log.write_bytes(b"after\n").unwrap();
        assert_eq!(fs::read_to_string(&current).unwrap(), "after\n");
        assert_eq!(fs::read_to_string(backup(1)).unwrap(), text);
        assert_eq!(fs::read_to_string(backup(2)).unwrap(), "backup 1\n");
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
}
