//! Security review of 0.8.1: closing the window asks also while a cloud folder is freed up or the
//! Recycle Bin is emptied, because both hold the slot of the work that is running.

use std::ffi::OsString;

use spacewise_cleaner::dehydrate::{
    Candidate, EntryState, Listed, PlaceholderFs, STATE_IN_SYNC, STATE_PLACEHOLDER,
};
use spacewise_cleaner::syncroots::DriveFsCache;
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::syncroots::{Provider, SyncRoot, Usage};

use super::super::super::cloud::{get_free_up, run_free_up};
use super::*;
use crate::cloud::CloudSource;
use crate::state::RunKind;

const FOLDER: &str = r"Users\usuario\OneDrive\Fotos";

/// One sync root with three files; the first one that is freed waits for the test.
struct FakeCloud {
    root: String,
    hook: Arc<Mutex<Option<Hook>>>,
    freed: Arc<AtomicU32>,
}

struct FakeFiles {
    hook: Arc<Mutex<Option<Hook>>>,
    freed: Arc<AtomicU32>,
}

impl CloudSource for FakeCloud {
    fn sync_roots(&self) -> Vec<SyncRoot> {
        vec![SyncRoot {
            id: "OneDrive!test".to_owned(),
            provider: Provider::OneDrive,
            display_name: "OneDrive".to_owned(),
            path: self.root.clone(),
        }]
    }

    fn measure(&self, _root: &SyncRoot, _cancel: &CancelToken) -> Option<Usage> {
        None
    }

    fn drivefs(&self, _cancel: &CancelToken) -> Option<DriveFsCache> {
        None
    }

    fn candidates(&self, root: &SyncRoot, _cancel: &CancelToken) -> Result<Vec<Candidate>, String> {
        let folder = format!(r"{}\Fotos", root.path);
        Ok((0..3)
            .map(|n| Candidate {
                path: format!(r"{folder}\{n}.jpg"),
                folder: folder.clone(),
                bytes: 100,
            })
            .collect())
    }

    fn placeholders(&self) -> Box<dyn PlaceholderFs + Send> {
        Box::new(FakeFiles {
            hook: Arc::clone(&self.hook),
            freed: Arc::clone(&self.freed),
        })
    }
}

impl PlaceholderFs for FakeFiles {
    fn entry(&self, path: &Path) -> io::Result<Option<EntryState>> {
        let file = path.extension().is_some();
        Ok(Some(EntryState {
            attributes: if file { 0x20 } else { 0x10 },
            reparse_tag: 0,
        }))
    }

    fn list(&self, _folder: &Path) -> io::Result<Vec<(OsString, Listed)>> {
        Ok(Vec::new())
    }

    fn placeholder_state(&self, _attributes: u32, _reparse_tag: u32) -> u32 {
        STATE_PLACEHOLDER | STATE_IN_SYNC
    }

    fn dehydrates(&self, _path: &Path) -> bool {
        true
    }

    fn set_attributes(&self, _path: &Path, _attributes: u32) -> io::Result<()> {
        self.freed.fetch_add(1, Ordering::SeqCst);
        if let Some(hook) = self.hook.lock().unwrap().take() {
            hook.started.send(()).unwrap();
            let _ = hook.go.lock().unwrap().recv_timeout(WAIT);
        }
        Ok(())
    }
}

fn hook() -> (Hook, Receiver<()>, Sender<()>) {
    let (started, started_rx) = channel();
    let (go_tx, go) = channel();
    let hook = Hook {
        started,
        go: Mutex::new(go),
    };
    (hook, started_rx, go_tx)
}

fn running(cx: &Cx) -> Option<RunKind> {
    cx.state.lock_cleanup_run().as_ref().map(|r| r.kind)
}

#[test]
fn freeing_up_the_cloud_holds_the_slot_and_stops_between_files() {
    let mut cx = cx(vec![YES]);
    cx.tree
        .file(&format!(r"{FOLDER}\0.jpg"), b"x")
        .expect("file");
    let (waiting, started, go) = hook();
    let freed = Arc::new(AtomicU32::new(0));
    let root = cx.tree.root().join(FOLDER);
    Arc::get_mut(&mut cx.state).expect("unshared").cloud = Arc::new(FakeCloud {
        root: root.parent().unwrap().to_string_lossy().into_owned(),
        hook: Arc::new(Mutex::new(Some(waiting))),
        freed: Arc::clone(&freed),
    });
    let scan_id = scan(&cx, "C");
    let list = get_free_up(&cx.state, scan_id).expect("list");
    assert_eq!((list.groups.len(), list.total_files), (1, 3));
    let report = thread::scope(|s| {
        let run = s.spawn(|| run_free_up(&cx.state, scan_id, &[0]));
        started.recv_timeout(WAIT).expect("the first file");
        let kind = running(&cx);
        let cancelled = clean::cancel_cleanup(&cx.state);
        go.send(()).unwrap();
        let report = run.join().expect("thread").expect("report");
        assert_eq!(kind, Some(RunKind::Cleanup));
        assert!(cancelled.is_ok());
        report
    });
    assert_eq!((report.requested, freed.load(Ordering::SeqCst)), (1, 1));
    assert_eq!(running(&cx), None);
}

#[test]
fn emptying_the_recycle_bin_holds_the_slot() {
    let cx = cx(vec![YES]);
    let (waiting, started, go) = hook();
    *cx.backend.bin.hook.lock().unwrap() = Some(waiting);
    thread::scope(|s| {
        let run = s.spawn(|| clean::empty_recycle_bin(&cx.state, "C"));
        started.recv_timeout(WAIT).expect("emptying");
        let kind = running(&cx);
        go.send(()).unwrap();
        run.join().expect("thread").expect("emptied");
        assert_eq!(kind, Some(RunKind::Cleanup));
    });
    assert_eq!(running(&cx), None);
}
