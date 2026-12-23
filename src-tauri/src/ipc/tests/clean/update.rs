//! An update and the cleanups never run at the same time (REQ-029 of the 0.8.1 review).

use super::*;
use crate::state::RunKind;
use crate::updater::{UpdateError, UpdateOffer, Version};
use crate::updater_ipc::{Progress, UpdateBackend, install_impl};

/// An update server whose download runs a check of the test.
struct Server<'a> {
    during: &'a (dyn Fn() + Sync),
    downloads: AtomicU32,
}

impl<'a> Server<'a> {
    fn new(during: &'a (dyn Fn() + Sync)) -> Self {
        Self {
            during,
            downloads: AtomicU32::new(0),
        }
    }

    fn download(&self) -> Result<(), UpdateError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        (self.during)();
        Err(UpdateError::Network("cut".to_owned()))
    }
}

impl UpdateBackend for Server<'_> {
    async fn check(&self, _: &Version) -> Result<Option<UpdateOffer>, UpdateError> {
        Ok(Some(UpdateOffer {
            version: "9.9.9".to_owned(),
            notes: String::new(),
            package_url: "https://github.com/x/y/releases/download/v/app.exe".to_owned(),
            signature: "s".to_owned(),
        }))
    }

    async fn install(
        &self,
        _: &UpdateOffer,
        _: &Version,
        _: Progress<'_>,
    ) -> Result<(), UpdateError> {
        self.download()
    }

    async fn check_portable(
        &self,
        current: &Version,
    ) -> Result<Option<(UpdateOffer, bool)>, UpdateError> {
        Ok(self.check(current).await?.map(|offer| (offer, true)))
    }

    async fn stage_portable(
        &self,
        _: &UpdateOffer,
        _: &Version,
        _: Progress<'_>,
    ) -> Result<(), UpdateError> {
        self.download()
    }
}

fn update(cx: &Cx, portable: bool, server: &Server<'_>) -> ErrorCode {
    let current = Version::parse("0.1.0").unwrap();
    code(tauri::async_runtime::block_on(install_impl(
        true,
        portable,
        &current,
        server,
        &cx.state,
        &|_| {},
    )))
}

/// Whether another process could start a cleanup now.
fn mutex_is_free(cx: &Cx) -> bool {
    let name = cx.backend.lock_name.clone();
    thread::spawn(move || {
        let lock = CleanupLock::with_name(&name).unwrap();
        matches!(lock.try_acquire().unwrap(), TryAcquire::Acquired(_))
    })
    .join()
    .unwrap()
}

#[test]
fn an_update_is_refused_without_asking_while_a_cleanup_runs() {
    let cx = cx(vec![YES, YES]);
    let server = Server::new(&|| {});
    let cancel = spacewise_cleaner::engine::CancelToken::new();
    for kind in [RunKind::Cleanup, RunKind::Elevated] {
        let _slot = clean::RunSlot::take_as(&cx.state, kind, &cancel).expect("slot");
        assert_eq!(update(&cx, false, &server), ErrorCode::Busy, "{kind:?}");
    }
    // A cleanup of `spacewise-cli`: only the mutex says it.
    let (held_tx, held_rx) = channel();
    let (go_tx, go_rx) = channel::<()>();
    let name = cx.backend.lock_name.clone();
    let cli = thread::spawn(move || {
        let lock = CleanupLock::with_name(&name).unwrap();
        let _guard = lock.try_acquire().unwrap();
        held_tx.send(()).unwrap();
        let _ = go_rx.recv_timeout(WAIT);
    });
    held_rx.recv_timeout(WAIT).expect("held");
    assert_eq!(update(&cx, true, &server), ErrorCode::Busy);
    drop(go_tx);
    cli.join().unwrap();

    assert_eq!(cx.dialog.count(), 0, "nothing was asked");
    assert_eq!(server.downloads.load(Ordering::SeqCst), 0);
}

#[test]
fn no_cleanup_starts_while_an_update_downloads() {
    for portable in [false, true] {
        let cx = cx(vec![YES]);
        let scan_id = scan(&cx, "C");
        let p = preview(&cx, scan_id, &["crashdumps"]);
        let ids = all_ids(&p);
        let during = || {
            assert_eq!(
                code(clean::run_cleanup(&cx.state, &p.plan_id, &ids, &[])),
                ErrorCode::Busy
            );
            assert!(!mutex_is_free(&cx), "spacewise-cli could start one");
            let running = cx.state.lock_cleanup_run().as_ref().map(|r| r.kind);
            assert_eq!(running, Some(RunKind::Update));
        };
        let server = Server::new(&during);
        assert_eq!(update(&cx, portable, &server), ErrorCode::Failed);
        assert_eq!(server.downloads.load(Ordering::SeqCst), 1);
        assert!(cx.backend.file_calls().is_empty());

        // A download that failed leaves everything free.
        assert!(cx.state.lock_cleanup_run().is_none());
        assert!(mutex_is_free(&cx));
        clean::run_cleanup(&cx.state, &p.plan_id, &ids, &[]).expect("cleanup");
    }
}
