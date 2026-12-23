//! The commands that go through the elevated helper, with the helper replaced by a double: no
//! UAC prompt, nothing with admin (REQ-092, REQ-093, REQ-094).

use std::collections::VecDeque;

use spacewise_helper::client::HelperError;
use spacewise_helper::protocol::{Outcome as RuleOutcome, RuleReport, Scope};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::ffi::volume::VolumeHandle;
use spacewise_scanner::mft::{self, DirListing};
use spacewise_scanner::usn::{Changes, Gap, JournalCursor};

use super::*;
use crate::helper_client::{ElevatedSession, Elevation};
use crate::ipc::elevated::{elevation_available, run_elevated_rules, start_scan_elevated};
use crate::ipc::scan::{FinishedEvent, Outcome};
use crate::native_confirm::testing::BUTTON_ONLY;
use crate::platform::SavedBase;

const WER: &str = r"ProgramData\Microsoft\Windows\WER\ReportArchive";
const VHDX: &str = r"Users\usuario\AppData\Local\Docker\wsl\disk\docker_data.vhdx";
const START: JournalCursor = JournalCursor {
    journal_id: 7,
    next_usn: 100,
};
const END: JournalCursor = JournalCursor {
    journal_id: 7,
    next_usn: 200,
};

/// What the double was asked, in order.
type Calls = Arc<Mutex<Vec<String>>>;

struct FakeHelper {
    installed: bool,
    declined: bool,
    reports: Mutex<VecDeque<Result<RuleReport, HelperError>>>,
    gap: Option<Gap>,
    /// The volume cannot be read: neither its journal nor its MFT.
    unreadable: bool,
    root: PathBuf,
    calls: Calls,
    /// File that somebody creates while Windows waits for the answer.
    created_on_open: Option<PathBuf>,
    /// File that somebody creates while the first rule runs.
    created_on_rule: Option<PathBuf>,
}

impl FakeHelper {
    fn new(cx: &Cx) -> Self {
        Self {
            installed: true,
            declined: false,
            reports: Mutex::default(),
            gap: None,
            unreadable: false,
            root: cx.tree.root().to_owned(),
            calls: Calls::default(),
            created_on_open: None,
            created_on_rule: None,
        }
    }
}

fn create(file: &Path) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, b"x").unwrap();
}

struct FakeSession {
    reports: VecDeque<Result<RuleReport, HelperError>>,
    gap: Option<Gap>,
    /// The volume cannot be read: neither its journal nor its MFT.
    unreadable: bool,
    root: PathBuf,
    calls: Calls,
    created_on_rule: Option<PathBuf>,
}

impl Elevation for FakeHelper {
    fn available(&self) -> bool {
        self.installed
    }

    fn open(&self, scope: &Scope) -> Result<Box<dyn ElevatedSession>, HelperError> {
        self.calls.lock().unwrap().push(format!("open {scope}"));
        if self.declined {
            return Err(HelperError::Declined);
        }
        if let Some(file) = &self.created_on_open {
            create(file);
        }
        Ok(Box::new(FakeSession {
            reports: std::mem::take(&mut self.reports.lock().unwrap()),
            gap: self.gap,
            unreadable: self.unreadable,
            root: self.root.clone(),
            calls: Arc::clone(&self.calls),
            created_on_rule: self.created_on_rule.clone(),
        }))
    }
}

impl FakeSession {
    /// The listings the helper would send for the whole tree, read by folder id.
    fn list(&self, each: &mut dyn FnMut(DirListing)) {
        let letter = self.root.to_string_lossy().chars().next().unwrap();
        let volume = VolumeHandle::open_root(letter).unwrap();
        let mut ids = vec![mft::folder_identity(&self.root).unwrap().1];
        while let Some(id) = ids.pop() {
            let listing = mft::list_folder(&volume, id);
            ids.extend(
                listing
                    .entries
                    .iter()
                    .filter(|e| e.is_dir())
                    .map(|e| u64::try_from(e.file_id()).unwrap()),
            );
            each(listing);
        }
    }
}

impl ElevatedSession for FakeSession {
    fn run_rule(&mut self, rule_id: &str) -> Result<RuleReport, HelperError> {
        self.calls.lock().unwrap().push(format!("rule {rule_id}"));
        if let Some(file) = self.created_on_rule.take() {
            create(&file);
        }
        self.reports.pop_front().expect("a scripted report")
    }

    fn scan_mft(
        &mut self,
        volume: char,
        _cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<(), HelperError> {
        self.calls.lock().unwrap().push(format!("mft {volume}"));
        if self.unreadable {
            return Err(HelperError::Failed(Some(1)));
        }
        self.list(each);
        Ok(())
    }

    fn read_usn(
        &mut self,
        volume: char,
        from: JournalCursor,
        _cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<Changes, HelperError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("usn {volume} {}", from.next_usn));
        if self.unreadable {
            return Err(HelperError::Failed(Some(1)));
        }
        if let Some(gap) = self.gap {
            return Ok(Changes::Gap(gap));
        }
        self.list(each);
        Ok(Changes::Done(END))
    }
}

fn with_helper(mut cx: Cx, change: impl FnOnce(&mut FakeHelper)) -> (Cx, Calls) {
    for (rel, len) in [
        (format!(r"{WER}\r.wer"), 40_000_usize),
        (VHDX.to_owned(), 90_000),
    ] {
        cx.tree.file(&rel, &vec![7u8; len]).expect("file");
    }
    let mut helper = FakeHelper::new(&cx);
    change(&mut helper);
    let calls = Arc::clone(&helper.calls);
    Arc::get_mut(&mut cx.state).expect("unshared").elevation = Arc::new(helper);
    (cx, calls)
}

fn report(outcome: RuleOutcome, freed: u64) -> RuleReport {
    RuleReport {
        freed_bytes: freed,
        deleted: 1,
        ..RuleReport::new(outcome)
    }
}

fn asked(calls: &Calls) -> Vec<String> {
    calls.lock().unwrap().clone()
}

fn scan_elevated(cx: &Cx) -> (u64, FinishedEvent) {
    let (sink, rx) = recorder();
    let started = start_scan_elevated(&cx.state, Arc::clone(&sink) as _, "c").expect("scan");
    (started.scan_id, sink.wait_done(&rx))
}

fn total(cx: &Cx, scan_id: u64) -> u64 {
    read::get_node(&cx.state, scan_id, 0, None)
        .expect("root")
        .root
        .logical
}

#[test]
fn req093_an_admin_rule_runs_after_the_dialog_and_is_logged() {
    let (cx, calls) = with_helper(cx(vec![YES]), |h| {
        h.reports = Mutex::new(VecDeque::from([Ok(report(RuleOutcome::Done, 40_960))]));
    });
    let scan_id = scan(&cx, "C");
    let page = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    let wer = page
        .items
        .iter()
        .find(|c| c.rule_id == "wer-reports")
        .expect("wer");
    assert_eq!(wer.actionability.kind, "elevated");
    assert!(!wer.preselected && !wer.permanent_delete_allowed && !wer.protected);
    // It can never enter the plan of a normal cleanup.
    assert_eq!(
        clean::build_preview(&cx.state, scan_id, &[wer.id])
            .expect_err("no plan")
            .code,
        ErrorCode::Rejected
    );

    let done = run_elevated_rules(&cx.state, scan_id, &[wer.id], &|_| ()).expect("run");
    assert_eq!(asked(&calls), ["open wer-reports", "rule wer-reports"]);
    assert_eq!(done.freed_bytes, 40_960);
    assert_eq!(done.items.len(), 1);
    assert_eq!(done.items[0].result, "done");
    let shown = cx.dialog.shown.lock().unwrap();
    assert!(shown[0].content.contains("no pasa por la Papelera"));
    assert!(shown[0].checkbox.is_none());
    let mut log = oplog_lines(&cx);
    assert_eq!(log.len(), 2, "its start and its end");
    let start = log.remove(0);
    assert_eq!(start["result"], "elevated_rule_started");
    assert_eq!(log[0]["rule"], "wer-reports");
    let since = cleaned::get_cleaned_since(&cx.state, scan_id).expect("since");
    assert_eq!((since.ids, since.bytes), (vec![wer.id], 40_960));
    let freed: u64 = since.freed_by_category.iter().sum();
    assert!(freed > 0 && freed <= 40_960, "{freed}");
    assert_eq!(log[0]["action"], "permanent_delete");
    assert_eq!(log[0]["result"], "done");
}

#[test]
fn req092_nothing_starts_without_the_dialog_or_the_uac_answer() {
    let (cx, calls) = with_helper(cx(vec![]), |_| {});
    let scan_id = scan(&cx, "C");
    let id = candidate(&cx, scan_id, "wer-reports");
    let err = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect_err("cancelled");
    assert_eq!(err.code, ErrorCode::Cancelled);
    assert!(asked(&calls).is_empty(), "the helper was started");

    let (cx, calls) = with_helper(super::cx(vec![YES]), |h| h.declined = true);
    let scan_id = scan(&cx, "C");
    let id = candidate(&cx, scan_id, "wer-reports");
    let err = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect_err("declined");
    assert_eq!(err.code, ErrorCode::Cancelled);
    assert_eq!(asked(&calls), ["open wer-reports"]);
    assert!(oplog_lines(&cx).is_empty());
    let (sink, _rx) = recorder();
    let err = start_scan_elevated(&cx.state, sink, "C").expect_err("declined");
    assert_eq!(err.code, ErrorCode::Cancelled);
    assert!(!cx.state.hub.is_running());
}

#[test]
fn req092_only_admin_candidates_of_this_scan_are_accepted() {
    let (cx, calls) = with_helper(cx(vec![YES, YES]), |_| {});
    let scan_id = scan(&cx, "C");
    let normal = candidate(&cx, scan_id, "crashdumps");
    for (ids, expected) in [
        (vec![normal], ErrorCode::Rejected),
        (vec![9_999], ErrorCode::Rejected),
        (vec![], ErrorCode::InvalidArgument),
    ] {
        let err = run_elevated_rules(&cx.state, scan_id, &ids, &|_| ()).expect_err("refused");
        assert_eq!(err.code, expected, "{ids:?}");
    }
    assert!(run_elevated_rules(&cx.state, scan_id + 1, &[normal], &|_| ()).is_err());
    let id = candidate(&cx, scan_id, "wer-reports");
    let busy = while_mutex_is_held(&cx, || {
        run_elevated_rules(&cx.state, scan_id, &[id], &|_| ())
    });
    assert_eq!(busy.expect_err("busy").code, ErrorCode::Busy);
    assert_eq!(cx.dialog.count(), 0);
    assert!(asked(&calls).is_empty());
}

/// REQ-003 and REQ-010 of 0.4: the helper cleans every folder of a rule, so an order that leaves
/// one out is refused; and what was won is measured on the drive.
#[test]
fn req003_an_admin_rule_goes_whole_and_its_gain_is_measured() {
    let cx = cx(vec![YES]);
    for rel in [
        r"ProgramData\Naughty Dog\Juego\psolibs\a.bin",
        r"ProgramData\Sony Interactive Entertainment Inc\PSPC_SDK\b.bin",
    ] {
        cx.tree.file(rel, &vec![7u8; 30_000]).expect("file");
    }
    let (cx, calls) = with_helper(cx, |h| {
        h.reports = Mutex::new(VecDeque::from([Ok(report(RuleOutcome::Done, 40_960))]));
    });
    let scan_id = scan(&cx, "C");
    let page = read::get_recommendations(&cx.state, scan_id, 0, 500).expect("page");
    let ids: Vec<u32> = page
        .items
        .iter()
        .filter(|c| c.rule_id == "game-pso-libs")
        .map(|c| c.id)
        .collect();
    assert_eq!(ids.len(), 2, "two folders of one rule");

    let err = run_elevated_rules(&cx.state, scan_id, &ids[..1], &|_| ()).expect_err("left out");
    assert_eq!(err.code, ErrorCode::Rejected);
    assert_eq!(cx.dialog.count(), 0);
    assert!(asked(&calls).is_empty());

    *cx.backend.platform.free.lock().unwrap() = [Some(1_000), Some(51_000)].into();
    let heard = Mutex::new(Vec::new());
    let done = run_elevated_rules(&cx.state, scan_id, &ids, &|event| {
        heard.lock().unwrap().push(event.clone());
    })
    .expect("run");
    assert_eq!((done.gain.kind, done.gain.bytes), ("measured", 50_000));
    let heard = heard.into_inner().unwrap();
    assert_eq!(heard.len(), 1);
    assert_eq!((heard[0].done, heard[0].total), (0, 1));
    assert_eq!(heard[0].plan_id, "admin");
}

#[test]
fn req092_a_lost_helper_is_asked_nothing_else() {
    let (cx, calls) = with_helper(cx(vec![YES]), |h| {
        h.reports = Mutex::new(VecDeque::from([Err(HelperError::Failed(Some(5)))]));
    });
    let scan_id = scan(&cx, "C");
    let ids = [
        candidate(&cx, scan_id, "wer-reports"),
        candidate(&cx, scan_id, "docker-vhdx"),
    ];
    let done = run_elevated_rules(&cx.state, scan_id, &ids, &|_| ()).expect("report");
    assert_eq!(asked(&calls).len(), 2, "open and one rule");
    assert!(done.items.iter().all(|i| i.result == "failed"));
    // It may have deleted something before it was lost: never "nothing was deleted".
    assert_ne!(done.gain.kind, "none");
    let lines: Vec<(String, String)> = oplog_lines(&cx)
        .iter()
        .map(|l| {
            (
                l["rule"].as_str().unwrap().to_owned(),
                l["result"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let line = |rule: &str, result: &str| (rule.to_owned(), result.to_owned());
    assert_eq!(
        lines,
        [
            line("wer-reports", "elevated_rule_started"),
            line("wer-reports", "failed"),
            line("docker-vhdx", "failed"),
        ]
    );
}

#[test]
fn req093_a_dangerous_rule_needs_the_box_ticked() {
    let item = crate::native_confirm::ElevatedItem {
        id: "hibernation".to_owned(),
        name_es: "Hibernación".to_owned(),
        name_en: "Hibernation".to_owned(),
        warning: Some(("Se pierde X".to_owned(), "X is lost".to_owned())),
        bytes: 1,
    };
    let language = spacewise_cleaner::language::Language::Es;
    for (answer, expected) in [(YES, true), (BUTTON_ONLY, false)] {
        let dialog = ScriptedDialog::new(vec![answer]);
        let got =
            crate::native_confirm::confirm_elevated(&dialog, language, std::slice::from_ref(&item));
        assert_eq!(got, expected);
        let shown = dialog.shown.lock().unwrap();
        assert!(shown[0].checkbox.is_some());
        assert!(shown[0].content.contains("Hibernación: Se pierde X"));
    }
}

#[test]
fn req094_the_elevated_scan_gives_the_tree_of_the_normal_one() {
    let (cx, calls) = with_helper(cx(vec![]), |_| {});
    assert!(elevation_available(&cx.state));
    let walked = scan(&cx, "C");
    assert!(!cx.state.hub.loaded(walked).expect("loaded").elevated);
    let want = total(&cx, walked);
    let (scan_id, finished) = scan_elevated(&cx);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert!(finished.elevated);
    assert_eq!(total(&cx, scan_id), want);
    assert_eq!(asked(&calls), ["open C:", "mft C"]);
}

#[test]
fn req094_a_rescan_reads_the_changes_and_falls_back_to_a_full_scan() {
    for gap in [None, Some(Gap::JournalChanged), Some(Gap::Overflowed)] {
        let (cx, calls) = with_helper(cx(vec![]), |h| h.gap = gap);
        let walked = scan(&cx, "C");
        let before = total(&cx, walked);
        let tree = spacewise_scanner::walk::scan(
            cx.tree.root(),
            &spacewise_scanner::walk::ScanConfig::default(),
            &CancelToken::new(),
            &spacewise_scanner::progress::NoProgress,
            &spacewise_scanner::progress::SystemClock::new(),
        )
        .map(spacewise_scanner::tree::Tree::from_scan)
        .expect("base");
        *cx.backend.platform.base.lock().unwrap() = Some(SavedBase {
            tree,
            journal: START,
        });
        cx.tree.file(r"nueva\n.bin", &[1; 3_000]).expect("new");

        let (scan_id, finished) = scan_elevated(&cx);
        assert_eq!(finished.outcome, Outcome::Completed);
        assert_eq!(total(&cx, scan_id), before + 3_000, "{gap:?}");
        let journal = cx.state.hub.loaded(scan_id).expect("loaded").journal;
        if gap.is_none() {
            assert_eq!(asked(&calls), ["open C:", "usn C 100"]);
            assert_eq!(journal, Some(END));
        } else {
            assert_eq!(asked(&calls), ["open C:", "usn C 100", "mft C"]);
            assert_eq!(journal, Some(START), "the position before the scan");
        }
    }
}

#[test]
fn req094_a_drive_without_a_readable_mft_gets_the_normal_scan() {
    let (cx, calls) = with_helper(cx(vec![]), |h| h.unreadable = true);
    let walked = scan(&cx, "C");
    let want = total(&cx, walked);
    let (scan_id, finished) = scan_elevated(&cx);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert!(finished.files > 0);
    assert!(!finished.elevated, "the normal scan stood in");
    assert_eq!(total(&cx, scan_id), want);
    assert_eq!(asked(&calls), ["open C:", "mft C"]);
}

#[test]
fn without_the_helper_installed_nothing_is_offered() {
    let (cx, calls) = with_helper(cx(vec![YES]), |h| h.installed = false);
    assert!(!elevation_available(&cx.state));
    let (sink, _rx) = recorder();
    assert_eq!(
        start_scan_elevated(&cx.state, sink, "C")
            .expect_err("no helper")
            .code,
        ErrorCode::NotFound
    );
    assert!(asked(&calls).is_empty());
}

#[test]
fn req084_admin_rules_are_rejected_on_a_saved_scan() {
    let (cx, calls) = with_helper(cx(vec![YES]), |_| {});
    // `R:` is saved, then `C:` (same folder) becomes the live scan: loading `R:` reads it from disk.
    scan(&cx, "R");
    let live = scan(&cx, "C");
    let id = candidate(&cx, live, "wer-reports");
    cx.state.hub.drop_parked();
    let loaded = crate::ipc::saved::load_saved_scan(&cx.state, "R").expect("load R");
    assert!(loaded.read_only);
    let err = run_elevated_rules(&cx.state, loaded.scan_id, &[id], &|_| ()).expect_err("saved");
    assert_eq!(err.code, ErrorCode::Rejected);
    assert_eq!(cx.dialog.count(), 0);
    assert!(asked(&calls).is_empty());
    assert!(oplog_lines(&cx).is_empty());
}

#[test]
fn req097_an_admin_rule_that_reaches_an_excluded_path_is_refused() {
    let (cx, calls) = with_helper(cx(vec![YES]), |h| {
        h.reports = Mutex::new(VecDeque::from([Ok(report(RuleOutcome::Done, 40_960))]));
    });
    let scan_id = scan(&cx, "C");
    let id = candidate(&cx, scan_id, "wer-reports");
    // An exclusion saved after the scan, on a file inside the folder the rule empties: the helper
    // cannot clean around it, so the rule does not run.
    let inside = cx.tree.root().join(WER).join("r.wer");
    cx.state.lock_settings().settings.exclusions = vec![inside.to_string_lossy().into_owned()];
    let err = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect_err("excluded");
    assert_eq!(err.code, ErrorCode::Rejected);
    assert_eq!(cx.dialog.count(), 0);
    assert!(asked(&calls).is_empty());

    // An exclusion elsewhere leaves the rule alone.
    let elsewhere = cx.tree.root().join(r"Users\usuario\Documents");
    cx.state.lock_settings().settings.exclusions = vec![elsewhere.to_string_lossy().into_owned()];
    let done = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect("run");
    assert_eq!(done.items[0].result, "done");
    assert_eq!(asked(&calls), ["open wer-reports", "rule wer-reports"]);
}

#[test]
fn req099_a_network_drive_is_never_scanned_with_admin() {
    let (cx, calls) = with_helper(cx(vec![]), |_| {});
    cx.backend.platform.network.store(true, Ordering::SeqCst);
    let (sink, _rx) = recorder();
    let err = start_scan_elevated(&cx.state, sink, "N").expect_err("network");
    assert_eq!(err.code, ErrorCode::Rejected);
    assert!(asked(&calls).is_empty(), "no UAC prompt");
    assert!(!cx.state.hub.is_running());
    // The normal scan still walks it.
    let walked = scan(&cx, "N");
    assert!(total(&cx, walked) > 0);
}

#[test]
fn req094_the_saved_elevated_scan_is_the_base_of_the_next_one() {
    use spacewise_scanner::persist;

    let (cx, calls) = with_helper(cx(vec![]), |_| {});
    let file = cx
        .state
        .data_dir
        .scans_dir()
        .join(persist::file_name(0x5EED_0000 + u64::from('C')));
    // A walked scan misses the folders the user cannot read: it keeps no journal position.
    scan(&cx, "C");
    let walked = persist::read_header(&file).expect("saved");
    assert_eq!(walked.meta.usn_journal_id, None);
    assert_eq!(walked.meta.last_usn, None);
    assert!(!walked.meta.elevated);

    let (first, finished) = scan_elevated(&cx);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(
        asked(&calls),
        ["open C:", "mft C"],
        "the walked scan is no base"
    );
    let before = total(&cx, first);
    let saved = persist::read_header(&file).expect("saved");
    assert_eq!(saved.meta.usn_journal_id, Some(START.journal_id));
    assert_eq!(saved.meta.last_usn, Some(START.next_usn));
    assert!(saved.meta.elevated);

    cx.tree.file(r"nueva\n.bin", &[1; 3_000]).expect("new");
    let (second, finished) = scan_elevated(&cx);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert_eq!(total(&cx, second), before + 3_000);
    assert_eq!(
        asked(&calls),
        ["open C:", "mft C", "open C:", "usn C 100"],
        "only the changes since the saved scan"
    );
    let saved = persist::read_header(&file).expect("saved");
    assert_eq!(saved.meta.last_usn, Some(END.next_usn));
}

/// Audit 0.8.1, REQ-019: the app may die while the helper goes on alone. What was started is in the
/// log before the helper is asked, and nobody takes that line for something cleaned.
#[test]
fn req019_a_rule_cut_half_way_leaves_its_start_and_counts_as_nothing() {
    let (cx, _calls) = with_helper(cx(vec![YES]), |_| {});
    let scan_id = scan(&cx, "C");
    let id = candidate(&cx, scan_id, "wer-reports");
    // The double has no answer scripted: it panics in the middle of the rule.
    let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_elevated_rules(&cx.state, scan_id, &[id], &|_| ())
    }));
    assert!(cut.is_err());
    let log = oplog_lines(&cx);
    assert_eq!(log.len(), 1);
    assert_eq!(log[0]["rule"], "wer-reports");
    assert_eq!(log[0]["result"], "elevated_rule_started");
    assert_eq!(log[0]["size"], 0);

    let since = cleaned::get_cleaned_since(&cx.state, scan_id).expect("since");
    assert!(since.ids.is_empty() && since.bytes == 0);
    assert_eq!(
        cleaned::since(&cx.state, &cx.state.platform.volumes(), 'C', 0),
        (0, 0)
    );
    let history = get_oplog(&cx.state, None, 0, 100).expect("page");
    assert_eq!((history.total, history.runs.len()), (0, 0));
}

/// Security review: the helper deletes for good, and the scan in memory does not know what was
/// created since. The folders of the rule are read again before asking for permission.
#[test]
fn req001_an_admin_rule_stops_for_an_excluded_folder_created_after_the_scan() {
    let (cx, calls) = with_helper(cx(vec![YES, YES]), |h| {
        h.reports = Mutex::new(VecDeque::from([Ok(report(RuleOutcome::Done, 40_960))]));
    });
    let scan_id = scan(&cx, "C");
    let id = candidate(&cx, scan_id, "wer-reports");
    let new = format!(r"{WER}\nuevo");
    cx.state.lock_settings().settings.exclusions =
        vec![cx.tree.root().join(&new).to_string_lossy().into_owned()];
    // Excluded but not there yet: nothing to keep. Then it is created.
    cx.tree
        .file(&format!(r"{new}\informe.wer"), b"x")
        .expect("file");
    let err = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect_err("excluded");
    assert_eq!(err.code, ErrorCode::Rejected);
    assert!(asked(&calls).is_empty(), "nobody was asked for permission");
    assert!(oplog_lines(&cx).is_empty());

    fs::remove_dir_all(cx.tree.root().join(&new)).expect("remove");
    let done = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect("run");
    assert_eq!(done.items[0].result, "done");
}

/// Security review: the prompt of Windows may wait for minutes, and each rule too. What was created
/// meanwhile is seen before the helper is asked to delete.
#[test]
fn req001_an_admin_rule_stops_for_an_excluded_folder_created_while_it_waited() {
    let two = |h: &mut FakeHelper| {
        let done = || Ok(report(RuleOutcome::Done, 40_960));
        h.reports = Mutex::new(VecDeque::from([done(), done()]));
    };
    let new = format!(r"{WER}\nuevo");
    let exclude = |cx: &Cx| {
        cx.state.lock_settings().settings.exclusions =
            vec![cx.tree.root().join(&new).to_string_lossy().into_owned()];
    };
    let file = |h: &FakeHelper| Some(h.root.join(&new).join("informe.wer"));

    let (cx, calls) = with_helper(cx(vec![YES]), |h| {
        two(h);
        h.created_on_open = file(h);
    });
    let scan_id = scan(&cx, "C");
    let id = candidate(&cx, scan_id, "wer-reports");
    exclude(&cx);
    let err = run_elevated_rules(&cx.state, scan_id, &[id], &|_| ()).expect_err("excluded");
    assert_eq!(err.code, ErrorCode::Rejected);
    assert_eq!(
        asked(&calls).len(),
        1,
        "only the prompt: {:?}",
        asked(&calls)
    );

    let (cx, calls) = with_helper(super::cx(vec![YES]), |h| {
        two(h);
        h.created_on_rule = file(h);
    });
    let scan_id = scan(&cx, "C");
    let ids = ["docker-vhdx", "wer-reports"].map(|rule| candidate(&cx, scan_id, rule));
    exclude(&cx);
    let done = run_elevated_rules(&cx.state, scan_id, &ids, &|_| ()).expect("run");
    let results: Vec<&str> = done.items.iter().map(|i| i.result).collect();
    assert_eq!(results, ["done", "failed"]);
    assert_eq!(asked(&calls).len(), 2, "{:?}", asked(&calls));
}
