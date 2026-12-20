//! Writing, listing and sending the reports.
//!
//! [`Recorder`] is what a panic or a failed start uses: it only writes one file. It takes no lock
//! of the app, makes no connection and never reads the settings (it reads two atomics that the
//! app keeps in step). [`Reports`] is the rest: the permission, the pending list and the sending.

use std::any::Any;
use std::collections::BTreeSet;
use std::fs;
use std::panic;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use serde::Serialize;
use spacewise_cleaner::language::Language;

use super::model::{
    Arch, Install, Kind, Lang, OMITTED, Report, UiKind, classify_message, place_of,
};
use crate::settings::{self, CrashReports};
use crate::state::AppState;

/// Most reports kept at a time.
pub const MAX_REPORTS: usize = 5;
/// Longest a request may take.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// What the service is told about who sends: nothing more than the name of the program.
pub const USER_AGENT: &str = "spacewise";
/// Compiled address of the reports service; without it there are no reports at all.
pub const COMPILED_URL: Option<&str> = option_env!("SPACEWISE_REPORTS_URL");
/// Path the service listens on.
const ENDPOINT_PATH: &str = "/v1/reports";

const PENDING: &str = "json";
const RETRY: &str = "retry";

/// The address reports go to, from the compiled value: `https` only, no credentials, no query.
#[must_use]
pub fn endpoint_from(base: Option<&str>) -> Option<String> {
    let url = tauri::Url::parse(base?.trim()).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let text = url.as_str().trim_end_matches('/');
    Some(if text.ends_with(ENDPOINT_PATH) {
        text.to_owned()
    } else {
        format!("{text}{ENDPOINT_PATH}")
    })
}

fn code_of(permission: CrashReports) -> u8 {
    match permission {
        CrashReports::Ask => 0,
        CrashReports::Always => 1,
        CrashReports::Never => 2,
    }
}

fn permission_of(code: u8) -> CrashReports {
    match code {
        1 => CrashReports::Always,
        2 => CrashReports::Never,
        _ => CrashReports::Ask,
    }
}

/// The language of a report: the server accepts only `es` and `en` (code 0 and 1), so the
/// languages added later are sent as English.
fn lang_of(language: Language) -> u8 {
    match language {
        Language::Es => 0,
        Language::En | Language::Pt | Language::Fr | Language::It => 1,
    }
}

fn hex_id() -> Option<String> {
    let mut bytes = [0u8; 16];
    crate::ffi::random_bytes(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Writes reports. Cheap to share; its fields are read without any lock.
pub struct Recorder {
    dir: PathBuf,
    install: Install,
    windows: u32,
    endpoint: Option<String>,
    lang: AtomicU8,
    permission: AtomicU8,
    /// A report was written and nobody has been told yet. The panic hook only sets this mark: the
    /// watcher does the telling, out of the thread that failed.
    fresh: AtomicBool,
}

impl Recorder {
    #[must_use]
    pub fn new(
        dir: PathBuf,
        install: Install,
        windows: u32,
        endpoint: Option<String>,
        language: Language,
        permission: CrashReports,
    ) -> Self {
        Self {
            dir,
            install,
            windows,
            endpoint,
            lang: AtomicU8::new(lang_of(language)),
            permission: AtomicU8::new(code_of(permission)),
            fresh: AtomicBool::new(false),
        }
    }

    /// There is somewhere to send reports to.
    #[must_use]
    pub const fn available(&self) -> bool {
        self.endpoint.is_some()
    }

    pub fn set_language(&self, language: Language) {
        self.lang.store(lang_of(language), Ordering::Relaxed);
    }

    pub fn set_permission(&self, permission: CrashReports) {
        self.permission
            .store(code_of(permission), Ordering::Relaxed);
    }

    fn permission(&self) -> CrashReports {
        permission_of(self.permission.load(Ordering::Relaxed))
    }

    fn files(&self, extension: &str) -> Vec<(String, PathBuf)> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let stem = path.file_stem()?.to_str()?.to_owned();
                (path.extension()?.to_str()? == extension && is_id(&stem)).then_some((stem, path))
            })
            .collect();
        out.sort();
        out
    }

    /// Writes one report and returns its id; `None` when nothing is stored (no service, the
    /// person said never, the limit is reached or the folder cannot be written).
    pub fn record(&self, kind: Kind, place: &str, message: String) -> Option<String> {
        if self.endpoint.is_none() || self.permission() == CrashReports::Never {
            return None;
        }
        if self.files(PENDING).len() + self.files(RETRY).len() >= MAX_REPORTS {
            return None;
        }
        let id = hex_id()?;
        let report = Report {
            schema: 1,
            id: id.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            install: self.install,
            windows: self.windows,
            arch: Arch::current(),
            lang: if self.lang.load(Ordering::Relaxed) == 1 {
                Lang::En
            } else {
                Lang::Es
            },
            kind,
            place: place.to_owned(),
            message,
        };
        let payload = report.payload().ok()?;
        fs::create_dir_all(&self.dir).ok()?;
        fs::write(self.dir.join(format!("{id}.{PENDING}")), payload).ok()?;
        self.fresh.store(true, Ordering::SeqCst);
        Some(id)
    }

    /// A panic: the payload and where it came from, as the hook gets them.
    pub fn record_panic(
        &self,
        payload: &(dyn Any + Send),
        location: Option<(&str, u32)>,
    ) -> Option<String> {
        let fixed = payload.downcast_ref::<&'static str>().copied();
        let formatted = payload.downcast_ref::<String>().map(String::as_str);
        let place = location.map_or_else(|| "unknown".to_owned(), |(f, l)| place_of(f, l));
        self.record(Kind::Panic, &place, classify_message(fixed, formatted))
    }

    /// A failed start with a fixed text of the program.
    pub fn record_startup(&self, file: &str, line: u32, message: &'static str) -> Option<String> {
        self.record(
            Kind::Startup,
            &place_of(file, line),
            classify_message(Some(message), None),
        )
    }

    /// The interface fell: only the kind of the list.
    pub fn record_ui(&self, kind: UiKind) -> Option<String> {
        self.record(Kind::Ui, kind.place(), OMITTED.to_owned())
    }
}

static RECORDER: OnceLock<Arc<Recorder>> = OnceLock::new();

/// Makes `recorder` the one the panic hook and `fail_to_start` use.
pub fn install_panic_hook(recorder: &Arc<Recorder>) {
    if RECORDER.set(Arc::clone(recorder)).is_err() {
        return;
    }
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if let Some(recorder) = RECORDER.get() {
            recorder.record_panic(
                info.payload(),
                info.location().map(|l| (l.file(), l.line())),
            );
        }
        previous(info);
    }));
}

/// The recorder of the process, once the app has one.
#[must_use]
pub fn global() -> Option<&'static Arc<Recorder>> {
    RECORDER.get()
}

/// What a request came back with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Status(u16),
    NoNetwork,
}

/// Sends a body to the service. The real one is HTTPS; tests count the calls.
pub trait Transport: Send + Sync {
    fn post(&self, url: &str, body: &str) -> Sent;
}

/// HTTPS without redirects, cookies or proxies of the page, with a time limit.
pub struct HttpsTransport;

impl Transport for HttpsTransport {
    fn post(&self, url: &str, body: &str) -> Sent {
        let client = match reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(REQUEST_TIMEOUT)
            .user_agent(USER_AGENT)
            .build()
        {
            Ok(client) => client,
            Err(_) => return Sent::NoNetwork,
        };
        let request = client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body.to_owned());
        tauri::async_runtime::block_on(async {
            match request.send().await {
                Ok(response) => Sent::Status(response.status().as_u16()),
                Err(_) => Sent::NoNetwork,
            }
        })
    }
}

/// One report as the interface shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CrashReportDto {
    pub id: String,
    pub kind: Kind,
    /// The exact JSON that would be sent.
    pub payload: String,
}

/// Reports and permission as the interface sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CrashReportsDto {
    pub available: bool,
    pub permission: CrashReports,
    /// `false`: the choice could not be written and holds for this session only.
    pub saved: bool,
    pub reports: Vec<CrashReportDto>,
}

/// What the person answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Once,
    Always,
    Never,
}

/// What to do with a file after an answer of the service.
fn keeps_for_retry(sent: Sent) -> bool {
    match sent {
        Sent::NoNetwork => true,
        Sent::Status(status) => status == 429 || status >= 500,
    }
}

/// What a run has to send.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Reports with a retry already used up once: tried a last time.
    pub retries: Vec<String>,
    pub pending: Vec<String>,
    /// The person said «once» for `pending`.
    pub once: bool,
}

impl Plan {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.retries.is_empty() && self.pending.is_empty()
    }
}

/// Permission, pending list and sending.
pub struct Reports {
    pub recorder: Arc<Recorder>,
    transport: Arc<dyn Transport>,
    /// Bumped when the local data is deleted: a send that started before never touches files.
    generation: AtomicU64,
    /// Serialises the file changes (not the request).
    files: Mutex<()>,
    sending: Mutex<BTreeSet<String>>,
    /// The last choice could not be written: it holds for this session only.
    unsaved: AtomicBool,
    /// Reports sent on their own in this session, so a fault that repeats cannot send without end.
    sent_alone: AtomicUsize,
}

impl Reports {
    #[must_use]
    pub fn new(recorder: Arc<Recorder>, transport: Arc<dyn Transport>) -> Self {
        Self {
            recorder,
            transport,
            generation: AtomicU64::new(0),
            files: Mutex::new(()),
            sending: Mutex::new(BTreeSet::new()),
            unsaved: AtomicBool::new(false),
            sent_alone: AtomicUsize::new(0),
        }
    }

    fn lock_files(&self) -> MutexGuard<'_, ()> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_sending(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.sending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The permission now: the settings in memory, which are also the session's choice when the
    /// file cannot be written.
    fn permission(state: &AppState) -> CrashReports {
        state.lock_settings().settings.crash_reports
    }

    /// Keeps the two atomics of the recorder in step with the settings.
    pub fn sync(&self, state: &AppState) {
        let held = state.lock_settings();
        self.recorder.set_permission(held.settings.crash_reports);
        self.recorder.set_language(held.settings.language);
    }

    /// The pending reports (not the ones being sent).
    #[must_use]
    pub fn dto(&self, state: &AppState) -> CrashReportsDto {
        let available = self.recorder.available();
        let mut reports = Vec::new();
        if available {
            let sending = self.lock_sending().clone();
            for (id, path) in self.recorder.files(PENDING) {
                if sending.contains(&id) {
                    continue;
                }
                let Some(text) = fs::read_to_string(&path).ok() else {
                    continue;
                };
                match Report::parse(&text) {
                    Ok(report) => reports.push(CrashReportDto {
                        id,
                        kind: report.kind,
                        payload: text,
                    }),
                    Err(_) => {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
        CrashReportsDto {
            available,
            permission: Self::permission(state),
            saved: !self.unsaved.load(Ordering::SeqCst),
            reports,
        }
    }

    /// Changes the permission: in memory always, in the file only when it may be rewritten.
    /// `never` deletes what is pending; `ask` turns what was waiting for its retry into pending, so
    /// nothing leaves without being shown.
    pub fn set_permission(&self, state: &AppState, permission: CrashReports) {
        {
            let mut held = state.lock_settings();
            held.settings.crash_reports = permission;
            let saved = !held.read_only && held.rejected.is_none() && {
                let ctx = state.platform.validation_context();
                settings::save(
                    &state.data_dir.settings_file(),
                    &held.settings,
                    &ctx,
                    held.read_only,
                )
                .inspect_err(|error| {
                    tracing::warn!(%error, "el permiso de informes vale solo esta sesión");
                })
                .is_ok()
            };
            self.unsaved.store(!saved, Ordering::SeqCst);
        }
        self.recorder.set_permission(permission);
        match permission {
            CrashReports::Never => self.delete_all(),
            CrashReports::Ask => {
                let _guard = self.lock_files();
                for (id, path) in self.recorder.files(RETRY) {
                    let _ = fs::rename(path, self.recorder.dir.join(format!("{id}.{PENDING}")));
                }
            }
            CrashReports::Always => {}
        }
    }

    /// The settings file was written with the permission in memory.
    pub fn permission_was_saved(&self) {
        self.unsaved.store(false, Ordering::SeqCst);
    }

    fn delete_all(&self) {
        let _guard = self.lock_files();
        for extension in [PENDING, RETRY] {
            for (_, path) in self.recorder.files(extension) {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// «Borrar datos locales»: the folder went with the data; a send in flight never writes.
    pub fn data_deleted(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let _guard = self.lock_files();
        self.lock_sending().clear();
        self.unsaved.store(false, Ordering::SeqCst);
        let _ = fs::remove_dir_all(&self.recorder.dir);
    }

    /// The answer of the notice. `once` sends what was shown (and its single retry); `always`
    /// and `never` also change the permission. Returns what has to be sent, already marked as
    /// being sent; the caller runs it off the main thread with [`Reports::run`].
    pub fn answer(&self, state: &AppState, answer: Answer, ids: &[String]) -> Plan {
        let ids: Vec<String> = ids
            .iter()
            .filter(|id| is_id(id))
            .take(MAX_REPORTS)
            .cloned()
            .collect();
        let plan = match answer {
            Answer::Never => {
                self.set_permission(state, CrashReports::Never);
                Plan::default()
            }
            Answer::Always => {
                self.set_permission(state, CrashReports::Always);
                Plan {
                    pending: self.pending_ids(),
                    once: false,
                    retries: Vec::new(),
                }
            }
            Answer::Once => Plan {
                pending: ids,
                once: true,
                retries: Vec::new(),
            },
        };
        self.mark_sending(&plan);
        plan
    }

    fn mark_sending(&self, plan: &Plan) {
        let mut sending = self.lock_sending();
        for id in plan.pending.iter().chain(&plan.retries) {
            sending.insert(id.clone());
        }
    }

    /// Sends what the plan says, one report after the other.
    pub fn run(&self, state: &AppState, plan: &Plan) {
        for id in &plan.retries {
            self.send_one(state, id, true, true);
        }
        for id in &plan.pending {
            self.send_one(state, id, plan.once, false);
        }
    }

    /// Sends one report. The permission is read here, right before the request.
    pub fn send_one(&self, state: &AppState, id: &str, once: bool, is_retry: bool) {
        let result = self.try_send(state, id, once, is_retry);
        let _ = result;
        self.lock_sending().remove(id);
    }

    fn try_send(&self, state: &AppState, id: &str, once: bool, is_retry: bool) -> Option<()> {
        let extension = if is_retry { RETRY } else { PENDING };
        let path = self.recorder.dir.join(format!("{id}.{extension}"));
        let generation = self.generation.load(Ordering::SeqCst);
        let text = {
            let _guard = self.lock_files();
            fs::read_to_string(&path).ok()?
        };
        let report = Report::parse(&text);
        let permission = Self::permission(state);
        let allowed =
            permission == CrashReports::Always || (once && permission != CrashReports::Never);
        let endpoint = self.recorder.endpoint.as_deref();
        let (Ok(report), Some(endpoint), true) = (report, endpoint, allowed) else {
            // Bad file, no service or a «never»: nothing is sent, and what cannot ever go is
            // deleted. A pending report that was only not allowed yet stays.
            if permission == CrashReports::Never
                || endpoint.is_none()
                || Report::parse(&text).is_err()
            {
                let _guard = self.lock_files();
                if self.generation.load(Ordering::SeqCst) == generation {
                    let _ = fs::remove_file(&path);
                }
            }
            return None;
        };
        let body = report.payload().ok()?;
        // The last look before the request: a «never» or a deletion that just arrived wins.
        if Self::permission(state) != permission
            || self.generation.load(Ordering::SeqCst) != generation
        {
            return None;
        }
        let sent = self.transport.post(endpoint, &body);
        let _guard = self.lock_files();
        if self.generation.load(Ordering::SeqCst) != generation {
            return None;
        }
        if keeps_for_retry(sent) && !is_retry {
            let _ = fs::rename(&path, self.recorder.dir.join(format!("{id}.{RETRY}")));
        } else {
            let _ = fs::remove_file(&path);
        }
        Some(())
    }

    /// At start: what had a «once» and failed is tried one last time; with «never» (or without a
    /// service) everything goes; with «always» what is pending is sent.
    pub fn resume_at_start(&self, state: &AppState) -> Plan {
        if !self.recorder.available() || Self::permission(state) == CrashReports::Never {
            self.delete_all();
            return Plan::default();
        }
        let always = Self::permission(state) == CrashReports::Always;
        let plan = Plan {
            retries: self
                .recorder
                .files(RETRY)
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
            pending: if always {
                self.pending_ids()
            } else {
                Vec::new()
            },
            once: false,
        };
        self.mark_sending(&plan);
        plan
    }

    /// What to do with the reports written since the last call: nothing (`None`), or tell the
    /// interface and, with «always», send them now. What passes the limit of the session waits for
    /// the next start.
    pub fn take_new(&self, state: &AppState) -> Option<Plan> {
        if !self.recorder.fresh.swap(false, Ordering::SeqCst) {
            return None;
        }
        let mut plan = Plan::default();
        if Self::permission(state) == CrashReports::Always {
            let sending = self.lock_sending().clone();
            let room = MAX_REPORTS.saturating_sub(self.sent_alone.load(Ordering::SeqCst));
            plan.pending = self
                .pending_ids()
                .into_iter()
                .filter(|id| !sending.contains(id))
                .take(room)
                .collect();
            self.sent_alone
                .fetch_add(plan.pending.len(), Ordering::SeqCst);
            self.mark_sending(&plan);
        }
        Some(plan)
    }

    /// Ids of the pending reports.
    #[must_use]
    pub fn pending_ids(&self) -> Vec<String> {
        self.recorder
            .files(PENDING)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }
}

#[cfg(test)]
pub mod testing {
    use std::sync::Mutex;

    use super::{Sent, Transport};

    /// Answers with the statuses in order (then `NoNetwork`) and counts the calls.
    pub struct FakeTransport {
        pub answers: Mutex<Vec<Sent>>,
        pub calls: Mutex<Vec<(String, String)>>,
    }

    impl FakeTransport {
        pub fn new(answers: Vec<Sent>) -> Self {
            Self {
                answers: Mutex::new(answers),
                calls: Mutex::new(Vec::new()),
            }
        }

        pub fn count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl Transport for FakeTransport {
        fn post(&self, url: &str, body: &str) -> Sent {
            self.calls
                .lock()
                .unwrap()
                .push((url.to_owned(), body.to_owned()));
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() {
                Sent::NoNetwork
            } else {
                answers.remove(0)
            }
        }
    }
}
