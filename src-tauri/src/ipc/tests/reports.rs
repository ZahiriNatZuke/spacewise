//! Crash reports and appearance (REQ-009, REQ-012, REQ-013, REQ-015, REQ-017): the shop is the
//! recorder and the transport double, so nothing leaves the machine.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, OnceLock};

use spacewise_cleaner::language::Language;

use super::super::{about, app, crash};
use super::{Fixture, TestPlatform, fixture, state_over};
use crate::appearance::testing::FakeFacts;
use crate::reports::model::{Install, Kind, Report, UiKind};
use crate::reports::service::{
    Answer, Recorder, Reports, Sent, Transport, endpoint_from, testing::FakeTransport,
};
use crate::settings::{CrashReports, Settings};
use crate::shell_open::testing::RecordingShell;

const URL: &str = "https://reports.example/v1/reports";

fn wire(f: &mut Fixture, endpoint: Option<&str>, answers: Vec<Sent>) -> Arc<FakeTransport> {
    let recorder = Arc::new(Recorder::new(
        f.state.data_dir.root().join("reports"),
        Install::Installed,
        26200,
        endpoint.map(str::to_owned),
        Language::Es,
        CrashReports::Ask,
    ));
    let transport = Arc::new(FakeTransport::new(answers));
    f.state.reports = Arc::new(Reports::new(recorder, Arc::clone(&transport) as _));
    transport
}

fn files(f: &Fixture, ext: &str) -> Vec<std::path::PathBuf> {
    let dir = f.state.data_dir.root().join("reports");
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect()
}

fn panic_here(f: &Fixture) -> Option<String> {
    f.state
        .reports
        .recorder
        .record_panic(&"fixed text", Some(("src-tauri/src/main.rs", 10)))
}

fn set(f: &Fixture, p: CrashReports) {
    f.state.reports.set_permission(&f.state, p);
}

#[test]
fn without_a_compiled_address_nothing_is_stored_or_shown() {
    let mut f = fixture();
    wire(&mut f, None, vec![]);
    assert_eq!(panic_here(&f), None);
    assert_eq!(f.state.reports.recorder.record_ui(UiKind::Render), None);
    let dto = crash::get_crash_reports(&f.state);
    assert!(!dto.available && dto.reports.is_empty());
    assert!(files(&f, "json").is_empty());
}

#[test]
fn the_address_is_https_only_and_gets_its_path() {
    assert_eq!(
        endpoint_from(Some("https://r.example")).as_deref(),
        Some("https://r.example/v1/reports")
    );
    assert_eq!(
        endpoint_from(Some("https://r.example/v1/reports")).as_deref(),
        Some("https://r.example/v1/reports")
    );
    for bad in [
        "http://r.example",
        "https://u:p@r.example",
        "https://r.example/?a=1",
        "ftp://r.example",
        "nope",
        "",
    ] {
        assert_eq!(endpoint_from(Some(bad)), None, "{bad}");
    }
    assert_eq!(endpoint_from(None), None);
}

#[test]
fn a_panic_leaves_one_valid_report_with_the_shown_payload() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let id = panic_here(&f).expect("report");
    let dto = crash::get_crash_reports(&f.state);
    assert!(dto.available);
    assert_eq!(dto.reports.len(), 1);
    let shown = &dto.reports[0];
    assert_eq!((shown.id.as_str(), shown.kind), (id.as_str(), Kind::Panic));
    let report = Report::parse(&shown.payload).expect("valid");
    assert_eq!(report.place, "src-tauri/src/main.rs:10");
    assert_eq!(report.message, "fixed text");
    assert!(shown.payload.contains("\n  "), "indented");
}

// A formatted message that is not a known template is never kept: a name, a path with spaces,
// a UNC path, a `\\?\` path or an `expect` with a name inside.
#[test]
fn a_formatted_message_is_kept_only_as_a_known_template() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let from_expect = std::panic::catch_unwind(|| {
        let nothing: Option<u8> = std::hint::black_box(None);
        nothing.expect("Cuentas de Maria")
    })
    .expect_err("panics");
    let loose = String::from("Maria");
    let spaced = String::from(r"C:\Users\user name\Documents");
    let unc = String::from(r"\\servidor\recurso\x");
    let verbatim = String::from(r"\\?\C:\Users\user");
    let known = String::from("index out of bounds: the len is 3 but the index is 7");
    let mut messages = Vec::new();
    for payload in [&*from_expect, &loose, &spaced, &unc, &verbatim, &known] {
        let id = f
            .state
            .reports
            .recorder
            .record_panic(payload, None)
            .expect("report");
        let text = std::fs::read_to_string(
            f.state
                .data_dir
                .root()
                .join("reports")
                .join(format!("{id}.json")),
        )
        .unwrap();
        messages.push(Report::parse(&text).unwrap().message);
        if messages.len() == 5 {
            // Keep room under the limit of five for the last one.
            for path in files(&f, "json") {
                std::fs::remove_file(path).unwrap();
            }
        }
    }
    assert_eq!(&messages[..5], ["message omitted"; 5]);
    assert_eq!(
        messages[5],
        "index out of bounds: the len is 3 but the index is 7"
    );
}

#[test]
fn a_panic_in_a_dependency_names_the_crate_and_never_a_path() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let at = r"C:\Users\user\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\serde_json-1.0.140\src\de.rs";
    let id = f
        .state
        .reports
        .recorder
        .record_panic(&"boom", Some((at, 4)))
        .unwrap();
    let text = std::fs::read_to_string(
        f.state
            .data_dir
            .root()
            .join("reports")
            .join(format!("{id}.json")),
    )
    .unwrap();
    assert_eq!(Report::parse(&text).unwrap().place, "dep:serde_json");
    assert!(!text.contains("user"));
}

// The warning of a panic takes no lock of the app: with the settings lock held it still writes.
#[test]
fn a_panic_with_the_settings_lock_held_still_writes_its_report() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let _held = f.state.lock_settings();
    assert!(panic_here(&f).is_some());
}

#[test]
fn at_most_five_reports_are_kept() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let made: Vec<_> = (0..8).map(|_| panic_here(&f)).collect();
    assert_eq!(made.iter().flatten().count(), 5);
    assert_eq!(files(&f, "json").len(), 5);
}

#[test]
fn the_interface_only_chooses_a_kind_from_the_closed_list() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    for kind in [UiKind::Render, UiKind::Error, UiKind::Rejection] {
        crash::record_ui_crash(&f.state, kind).unwrap();
    }
    let dto = crash::get_crash_reports(&f.state);
    let mut places: Vec<String> = dto
        .reports
        .iter()
        .map(|r| Report::parse(&r.payload).unwrap())
        .map(|r| {
            assert_eq!((r.kind, r.message.as_str()), (Kind::Ui, "message omitted"));
            r.place
        })
        .collect();
    places.sort();
    assert_eq!(places, ["ui:error", "ui:rejection", "ui:render"]);
    for bad in ["\"crash\"", "\"Render\"", "\"render \\\\x\"", "\"\""] {
        assert!(serde_json::from_str::<UiKind>(bad).is_err(), "{bad}");
    }
}

// With «never» nothing is stored and no connection is ever made.
#[test]
fn never_deletes_what_is_pending_and_opens_no_connection() {
    let mut f = fixture();
    let transport = wire(&mut f, Some(URL), vec![]);
    let id = panic_here(&f).unwrap();
    let (plan, dto) =
        crash::answer_crash_reports(&f.state, Answer::Never, std::slice::from_ref(&id));
    assert!(plan.is_empty());
    assert_eq!(dto.permission, CrashReports::Never);
    assert!(files(&f, "json").is_empty());
    assert_eq!(panic_here(&f), None);
    assert!(f.state.reports.resume_at_start(&f.state).is_empty());
    let (plan, _) = crash::answer_crash_reports(&f.state, Answer::Once, &[id]);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(transport.count(), 0);
}

#[test]
fn once_sends_what_was_shown_and_a_definitive_answer_deletes_it() {
    for (answer, gone) in [
        (Sent::Status(202), true),
        (Sent::Status(400), true),
        (Sent::Status(404), true),
        (Sent::Status(410), true),
        (Sent::Status(302), true),
        (Sent::Status(429), false),
        (Sent::Status(503), false),
        (Sent::NoNetwork, false),
    ] {
        let mut f = fixture();
        let transport = wire(&mut f, Some(URL), vec![answer]);
        let id = panic_here(&f).unwrap();
        let (plan, _) =
            crash::answer_crash_reports(&f.state, Answer::Once, std::slice::from_ref(&id));
        f.state.reports.run(&f.state, &plan);
        assert_eq!(transport.count(), 1);
        let (url, body) = transport.calls.lock().unwrap()[0].clone();
        assert_eq!(url, URL);
        assert!(Report::parse(&body).is_ok());
        assert_eq!(files(&f, "json").len(), 0, "{answer:?}");
        assert_eq!(files(&f, "retry").len(), usize::from(!gone), "{answer:?}");
        // Permission stays «ask»: «once» never turns into «always».
        assert_eq!(
            crash::get_crash_reports(&f.state).permission,
            CrashReports::Ask
        );
    }
}

#[test]
fn a_failed_send_is_retried_once_at_the_next_start_and_then_dropped() {
    let mut f = fixture();
    let transport = wire(&mut f, Some(URL), vec![Sent::NoNetwork, Sent::Status(503)]);
    let id = panic_here(&f).unwrap();
    let (plan, _) = crash::answer_crash_reports(&f.state, Answer::Once, &[id]);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(files(&f, "retry").len(), 1);
    let plan = f.state.reports.resume_at_start(&f.state);
    assert_eq!(plan.retries.len(), 1);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(transport.count(), 2);
    assert!(files(&f, "retry").is_empty() && files(&f, "json").is_empty());
    assert!(f.state.reports.resume_at_start(&f.state).is_empty());
    assert_eq!(transport.count(), 2);
}

// The permission is read again right before each send.
#[test]
fn a_never_said_after_the_answer_stops_the_send() {
    let mut f = fixture();
    let transport = wire(&mut f, Some(URL), vec![Sent::Status(202)]);
    let id = panic_here(&f).unwrap();
    let (plan, _) = crash::answer_crash_reports(&f.state, Answer::Once, &[id]);
    set(&f, CrashReports::Never);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(transport.count(), 0);
    assert!(files(&f, "json").is_empty());
}

#[test]
fn always_sends_what_is_pending_and_what_comes_at_the_next_start() {
    let mut f = fixture();
    let transport = wire(
        &mut f,
        Some(URL),
        vec![Sent::Status(202), Sent::Status(202)],
    );
    panic_here(&f).unwrap();
    let (plan, dto) = crash::answer_crash_reports(&f.state, Answer::Always, &[]);
    assert_eq!(dto.permission, CrashReports::Always);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(transport.count(), 1);
    panic_here(&f).unwrap();
    let plan = f.state.reports.resume_at_start(&f.state);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(transport.count(), 2);
    assert!(files(&f, "json").is_empty());
}

// A transport that deletes the local data while its request is in flight.
struct DeletingTransport {
    reports: OnceLock<Arc<Reports>>,
}

impl Transport for DeletingTransport {
    fn post(&self, _url: &str, _body: &str) -> Sent {
        self.reports.get().unwrap().data_deleted();
        Sent::NoNetwork
    }
}

#[test]
fn deleting_the_local_data_with_a_send_in_flight_leaves_no_report_behind() {
    let mut f = fixture();
    let recorder = Arc::new(Recorder::new(
        f.state.data_dir.root().join("reports"),
        Install::Installed,
        26200,
        Some(URL.to_owned()),
        Language::Es,
        CrashReports::Ask,
    ));
    let transport = Arc::new(DeletingTransport {
        reports: OnceLock::new(),
    });
    f.state.reports = Arc::new(Reports::new(recorder, Arc::clone(&transport) as _));
    transport.reports.set(Arc::clone(&f.state.reports)).ok();
    let id = panic_here(&f).unwrap();
    let (plan, _) = crash::answer_crash_reports(&f.state, Answer::Once, &[id]);
    f.state.reports.run(&f.state, &plan);
    assert!(files(&f, "json").is_empty() && files(&f, "retry").is_empty());
}

#[test]
fn deleting_the_local_data_removes_the_reports_and_resets_the_permission() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    set(&f, CrashReports::Always);
    panic_here(&f).unwrap();
    app::delete_local_data(&f.state).expect("deleted");
    assert!(files(&f, "json").is_empty());
    assert_eq!(
        app::get_settings(&f.state).settings.crash_reports,
        CrashReports::Ask
    );
}

// The engine fails and the app stays alive: the mark of the hook is what tells the interface.
#[test]
fn a_panic_with_the_app_alive_is_told_once() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    assert!(f.state.reports.take_new(&f.state).is_none());
    panic_here(&f).unwrap();
    let plan = f.state.reports.take_new(&f.state).expect("something new");
    assert!(plan.is_empty(), "with «ask» nothing is sent");
    assert_eq!(f.state.reports.dto(&f.state).reports.len(), 1);
    assert!(f.state.reports.take_new(&f.state).is_none());
}

#[test]
fn with_always_a_new_report_is_sent_at_once_but_never_without_end() {
    let mut f = fixture();
    let transport = wire(&mut f, Some(URL), vec![Sent::Status(202); 20]);
    set(&f, CrashReports::Always);
    for _ in 0..8 {
        let _ = panic_here(&f);
        if let Some(plan) = f.state.reports.take_new(&f.state) {
            f.state.reports.run(&f.state, &plan);
        }
    }
    assert_eq!(transport.count(), 5);
    assert_eq!(files(&f, "json").len(), 3);
}

#[test]
fn deleting_the_data_forgets_that_a_choice_was_not_saved() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let file = f.state.data_dir.settings_file();
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    assert!(!crash::set_crash_permission(&f.state, CrashReports::Never).saved);
    f.state.reports.data_deleted();
    assert!(crash::get_crash_reports(&f.state).saved);
}

// With the settings rejected or read-only the choice is for the session and the file is not
// rewritten.
#[test]
fn the_choice_is_for_the_session_when_the_settings_cannot_be_rewritten() {
    for body in [
        br#"{"version":99,"markers":{}}"#.as_slice(),
        b"{ not json".as_slice(),
    ] {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join("settings.json"), body).unwrap();
        let platform = TestPlatform::new(data.path());
        let mut state = state_over(data.path(), &platform);
        let transport = Arc::new(FakeTransport::new(vec![]));
        state.reports = Arc::new(Reports::new(
            Arc::new(Recorder::new(
                data.path().join("reports"),
                Install::Installed,
                26200,
                Some(URL.to_owned()),
                Language::Es,
                CrashReports::Ask,
            )),
            transport as _,
        ));
        let held = state.lock_settings().clone();
        assert!(held.read_only || held.rejected.is_some());
        let dto = crash::set_crash_permission(&state, CrashReports::Never);
        assert_eq!(dto.permission, CrashReports::Never);
        assert!(!dto.saved);
        assert_eq!(
            std::fs::read(data.path().join("settings.json")).unwrap(),
            body
        );
    }
}

#[test]
fn a_saved_choice_reaches_the_file_and_the_recorder() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    let _ = crash::set_crash_permission(&f.state, CrashReports::Never);
    let text = std::fs::read_to_string(f.state.data_dir.settings_file()).unwrap();
    assert!(text.contains("\"crash_reports\": \"never\""));
    assert_eq!(panic_here(&f), None);
    // A screen that still holds an older permission saves another setting: «never» stays.
    let settings = Settings {
        crash_reports: CrashReports::Always,
        ..Settings::default()
    };
    let dto = app::set_settings(&f.state, &settings).unwrap();
    assert_eq!(dto.settings.crash_reports, CrashReports::Never);
    let text = std::fs::read_to_string(f.state.data_dir.settings_file()).unwrap();
    assert!(text.contains("\"crash_reports\": \"never\""));
    assert_eq!(panic_here(&f), None);
}

// «Always» failed to send, then «ask»: the retry is shown again instead of leaving by itself.
#[test]
fn going_back_to_ask_never_sends_a_waiting_retry_by_itself() {
    let mut f = fixture();
    let transport = wire(&mut f, Some(URL), vec![Sent::NoNetwork, Sent::Status(202)]);
    panic_here(&f).unwrap();
    let (plan, _) = crash::answer_crash_reports(&f.state, Answer::Always, &[]);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(files(&f, "retry").len(), 1);
    let dto = crash::set_crash_permission(&f.state, CrashReports::Ask);
    assert_eq!(dto.reports.len(), 1);
    let plan = f.state.reports.resume_at_start(&f.state);
    f.state.reports.run(&f.state, &plan);
    assert_eq!(transport.count(), 1);
}

// The file cannot be written: the choice holds for the session and the interface is told.
#[test]
fn a_choice_that_cannot_be_written_says_so() {
    let mut f = fixture();
    wire(&mut f, Some(URL), vec![]);
    assert!(crash::set_crash_permission(&f.state, CrashReports::Always).saved);
    let file = f.state.data_dir.settings_file();
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    let dto = crash::set_crash_permission(&f.state, CrashReports::Never);
    assert!(!dto.saved);
    assert_eq!(dto.permission, CrashReports::Never);
}

// REQ-015: a 0.4.2 file is read by the CLI side too (it only looks at markers and language).
#[test]
fn the_cli_reads_a_format_six_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        br#"{"version":6,"markers":{},"language":"en","accent":"windows","crash_reports":"never","material":"mica"}"#,
    )
    .unwrap();
    assert!(spacewise_rules::resolve::MarkerSettings::read_from_settings(&path).is_ok());
    assert_eq!(Language::read_from_settings(&path), Some(Language::En));
}

#[test]
fn about_tells_version_install_and_build_and_links_come_from_a_closed_list() {
    let mut f = fixture();
    f.state.facts = Arc::new(FakeFacts {
        build: 22631,
        ..FakeFacts::default()
    });
    let shell = Arc::new(RecordingShell::default());
    f.state.shell = Arc::clone(&shell) as _;
    let dto = about::get_about(&f.state);
    assert_eq!(
        (dto.version.as_str(), dto.install, dto.windows_build),
        (env!("CARGO_PKG_VERSION"), "installed", 22631)
    );
    about::open_link(&f.state, crate::shell_open::Link::Bug).unwrap();
    let opened = shell.calls();
    assert!(opened[0].starts_with(
        "https://github.com/ZahiriNatZuke/spacewise/issues/new?template=bug.yml&version="
    ));
    assert!(opened[0].ends_with("&windows=22631"));
}

#[test]
fn the_appearance_follows_the_saved_material_and_what_windows_allows() {
    let mut f = fixture();
    let settings = Settings {
        material: crate::settings::Material::Mica,
        ..Settings::default()
    };
    app::set_settings(&f.state, &settings).unwrap();
    f.state.facts = Arc::new(FakeFacts::default());
    assert_eq!(
        about::get_appearance(&f.state).material,
        crate::settings::Material::Mica
    );
    f.state.facts = Arc::new(FakeFacts {
        contrast: true,
        ..FakeFacts::default()
    });
    let dto = about::get_appearance(&f.state);
    assert_eq!(
        (dto.material, dto.blocked),
        (
            crate::settings::Material::Solid,
            Some(crate::appearance::Blocked::Contrast)
        )
    );
}
