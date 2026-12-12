//! REQ-092: the pipe (ACL, who is on each end) and the life of the helper, without admin: both
//! ends run in this process, with injected work.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use spacewise_cleaner::ffi::mutex::current_user_sid;
use spacewise_helper::client::{HelperError, Session};
use spacewise_helper::ffi::pipe::{self, Pipe};
use spacewise_helper::launch::{self, HelperArgs};
use spacewise_helper::protocol::{self, Outcome, RuleReport, Scope};
use spacewise_helper::serve::{self, End, Work};
use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::mft::DirListing;
use spacewise_scanner::usn::{Changes, Gap, JournalCursor};

const LONG: Duration = Duration::from_secs(20);

#[derive(Default)]
struct FakeWork {
    cancelled: AtomicBool,
}

impl Work for FakeWork {
    fn run_rule(&self, rule_id: &str) -> RuleReport {
        assert_eq!(rule_id, "windows-temp");
        RuleReport {
            freed_bytes: 123,
            deleted: 4,
            ..RuleReport::new(Outcome::Done)
        }
    }

    fn scan(
        &self,
        volume: char,
        cancel: &CancelToken,
        emit: &mut dyn FnMut(DirListing) -> bool,
    ) -> io::Result<bool> {
        match volume {
            // Enough folders for several blocks.
            'C' => Ok((0..60_000).all(|dir| {
                emit(DirListing {
                    dir,
                    names: vec![0; 8],
                    ..DirListing::default()
                })
            })),
            // Never ends by itself.
            'D' => {
                while !cancel.is_cancelled() && emit(DirListing::default()) {}
                self.cancelled.store(true, Ordering::SeqCst);
                Ok(false)
            }
            _ => Err(io::Error::from_raw_os_error(5)),
        }
    }

    fn changes(
        &self,
        _volume: char,
        from: JournalCursor,
        _cancel: &CancelToken,
        emit: &mut dyn FnMut(DirListing) -> bool,
    ) -> io::Result<Changes> {
        if from.journal_id != 7 {
            return Ok(Changes::Gap(Gap::JournalChanged));
        }
        emit(DirListing {
            dir: 5,
            fresh: true,
            ..DirListing::default()
        });
        Ok(Changes::Done(JournalCursor {
            next_usn: from.next_usn + 1,
            ..from
        }))
    }
}

fn scope() -> Scope {
    Scope::parse("C:,D:,E:,windows-temp").unwrap()
}

/// Both ends, connected: the server first.
fn connected() -> (Pipe, Pipe) {
    let (name, server) = launch::create_pipe().unwrap();
    let client = thread::spawn(move || pipe::open(&name).unwrap());
    server.accept(LONG, &|| true).unwrap();
    (server, client.join().unwrap())
}

/// Runs `f` with a session against a helper in another thread; returns how the helper ended.
fn session(work: &FakeWork, idle: Duration, f: impl FnOnce(Session)) -> End {
    let (server, client) = connected();
    thread::scope(|s| {
        let helper = s.spawn(move || serve::serve(&client, work, idle, scope()));
        f(Session::greet(server, None, LONG).unwrap());
        helper.join().unwrap()
    })
}

#[test]
fn several_orders_run_in_one_session_and_the_end_is_quiet() {
    let work = FakeWork::default();
    let end = session(&work, LONG, |mut s| {
        let report = s.run_rule("windows-temp").unwrap();
        assert_eq!((report.freed_bytes, report.deleted), (123, 4));

        let mut dirs = Vec::new();
        s.scan_mft('C', &CancelToken::new(), &mut |l| dirs.push(l.dir))
            .unwrap();
        assert_eq!(dirs, (0..60_000).collect::<Vec<_>>(), "in order, whole");

        let from = JournalCursor {
            journal_id: 7,
            next_usn: 41,
        };
        let mut fresh = Vec::new();
        let end = s
            .read_usn('C', from, &CancelToken::new(), &mut |l| fresh.push(l.fresh))
            .unwrap();
        let next = JournalCursor {
            next_usn: 42,
            ..from
        };
        assert_eq!((end, fresh), (Changes::Done(next), vec![true]));

        let other = JournalCursor {
            journal_id: 8,
            ..from
        };
        let end = s
            .read_usn('C', other, &CancelToken::new(), &mut |_| {})
            .unwrap();
        assert_eq!(end, Changes::Gap(Gap::JournalChanged));

        let error = s.scan_mft('E', &CancelToken::new(), &mut |_| {});
        assert!(matches!(error, Err(HelperError::Failed(Some(5)))));
    });
    assert_eq!(end, End::Quit);
}

#[test]
fn an_order_outside_the_protocol_ends_the_helper() {
    let work = FakeWork::default();
    let end = session(&work, LONG, |mut s| {
        let error = s.run_rule("user-temp");
        assert!(matches!(error, Err(HelperError::Untrusted(_))), "{error:?}");
    });
    assert_eq!(end, End::Refused);
}

#[test]
fn an_order_outside_the_scope_ends_the_helper() {
    type Order = fn(&mut Session) -> Result<(), HelperError>;
    let rule: Order = |s| s.run_rule("windows-temp").map(drop);
    let twice: Order = |s| {
        s.run_rule("windows-temp").expect("the first time");
        s.run_rule("windows-temp").map(drop)
    };
    let scan: Order = |s| s.scan_mft('C', &CancelToken::new(), &mut |_| {});
    for (allowed, order) in [
        ("C:", rule),
        ("hiberfil", rule),
        ("windows-temp", twice),
        ("windows-temp", scan),
        ("D:", scan),
    ] {
        let work = FakeWork::default();
        let (server, client) = connected();
        let end = thread::scope(|s| {
            let scope = Scope::parse(allowed).unwrap();
            let helper = s.spawn(|| serve::serve(&client, &work, LONG, scope));
            let mut session = Session::greet(server, None, LONG).unwrap();
            let error = order(&mut session);
            assert!(matches!(error, Err(HelperError::Untrusted(_))), "{error:?}");
            helper.join().unwrap()
        });
        assert_eq!(end, End::Refused, "{allowed}");
    }
}

#[test]
fn raw_rubbish_ends_the_helper() {
    let work = FakeWork::default();
    for rubbish in [
        u32::MAX.to_le_bytes().to_vec(),
        [2u32.to_le_bytes().as_slice(), b"{}"].concat(),
    ] {
        let (server, client) = connected();
        let end = thread::scope(|s| {
            let helper = s.spawn(|| serve::serve(&client, &work, LONG, scope()));
            server.write_all(&rubbish, LONG).unwrap();
            helper.join().unwrap()
        });
        assert_eq!(end, End::Refused);
    }
}

#[test]
fn the_helper_leaves_by_itself_without_orders() {
    assert_eq!(serve::IDLE, Duration::from_secs(60));
    let work = FakeWork::default();
    let (server, client) = connected();
    let begun = Instant::now();
    let end = serve::serve(&client, &work, Duration::from_millis(600), scope());
    assert_eq!(end, End::Idle);
    assert!(begun.elapsed() >= Duration::from_millis(600));
    drop(server);
}

#[test]
fn the_helper_leaves_when_the_app_is_gone() {
    let work = FakeWork::default();
    let (server, client) = connected();
    drop(server);
    assert_eq!(
        serve::serve(&client, &work, LONG, scope()),
        End::Disconnected
    );
}

#[test]
fn cancelling_stops_the_work_of_the_helper() {
    let work = FakeWork::default();
    let end = session(&work, LONG, |mut s| {
        let cancel = CancelToken::new();
        let error = s.scan_mft('D', &cancel, &mut |_| cancel.cancel());
        assert!(matches!(error, Err(HelperError::Cancelled)), "{error:?}");
    });
    assert_eq!(end, End::Disconnected);
    assert!(work.cancelled.load(Ordering::SeqCst));
}

#[test]
fn a_silent_helper_is_given_up() {
    let (server, client) = connected();
    let error = Session::greet(server, None, Duration::from_millis(500));
    assert!(matches!(error, Err(HelperError::Io(e)) if e.kind() == io::ErrorKind::TimedOut));
    drop(client);

    // A greeting of another version.
    let (server, client) = connected();
    let body = br#"{"Hello":{"protocol":999}}"#;
    let len = u32::try_from(body.len()).unwrap();
    client
        .write_all(&protocol::reply_header(protocol::KIND_JSON, len), LONG)
        .unwrap();
    client.write_all(body, LONG).unwrap();
    assert!(matches!(
        Session::greet(server, None, LONG),
        Err(HelperError::Untrusted(_))
    ));
}

#[test]
fn the_pipe_only_lets_its_user_in() {
    let sid = current_user_sid().unwrap();
    assert_eq!(pipe::sddl(&sid), format!("D:P(A;;GA;;;{sid})"));

    // The ACL of the real object: one entry, for this user, and nothing inherited.
    let (_, server) = launch::create_pipe().unwrap();
    let acl = spacewise_helper::ffi::pipe::dacl(&server).unwrap();
    // Windows writes the built-in administrator (the user of the CI runners) as an alias.
    let shown = if sid.ends_with("-500") { "LA" } else { &sid };
    assert_eq!(acl, format!("D:P(A;;FA;;;{shown})"));

    // With the ACL of somebody else (SYSTEM), this user is kept out.
    let name = format!("{}{:032x}", launch::PIPE_PREFIX, std::process::id());
    let foreign = pipe::create(&name, "S-1-5-18").unwrap();
    let error = pipe::open(&name).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    drop(foreign);
}

#[test]
fn a_pipe_has_one_server_one_client_and_a_new_name_each_time() {
    let (name, server) = launch::create_pipe().unwrap();
    let (other, _) = launch::create_pipe().unwrap();
    assert_ne!(name, other);
    let sid = current_user_sid().unwrap();
    assert!(pipe::create(&name, &sid).is_err(), "the name is taken");
    let first = pipe::open(&name).unwrap();
    assert!(pipe::open(&name).is_err(), "a second client is kept out");
    drop((first, server));
}

#[test]
fn both_ends_know_who_the_other_is() {
    let own = std::process::id();
    let (server, client) = connected();
    assert_eq!(server.client_pid().unwrap(), own);
    assert_eq!(client.server_pid().unwrap(), own);

    let (pipe, _server) = launch::create_pipe().unwrap();
    let args = HelperArgs {
        pipe,
        parent: own,
        scope: scope(),
    };
    // This test is not the app.
    let error = launch::connect(&args).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);

    let (pipe, _server) = launch::create_pipe().unwrap();
    let args = HelperArgs {
        pipe,
        parent: own,
        scope: scope(),
    };
    let me = std::env::current_exe().unwrap();
    assert!(launch::connect_to(&args, &|image| image == me).is_ok());
}

#[test]
fn a_pipe_of_another_process_is_refused() {
    let mut other = std::process::Command::new("cmd.exe")
        .args(["/c", "pause"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let (pipe, _server) = launch::create_pipe().unwrap();
    let args = HelperArgs {
        pipe,
        parent: other.id(),
        scope: scope(),
    };
    let error = launch::connect_to(&args, &|_| true).unwrap_err();
    other.kill().unwrap();
    other.wait().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}
