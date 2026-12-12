//! The loop of the helper: one order at a time, until `Quit`, a broken pipe, an order that is
//! not valid or [`IDLE`] without orders.

use std::io;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::mft::{self, DirListing};
use spacewise_scanner::usn::{self, Changes, JournalCursor};

use crate::ffi::pipe::Pipe;
use crate::protocol::{
    self, KIND_JSON, KIND_LISTINGS, MAX_REQUEST, PROTOCOL, Reply, Request, RuleReport, Scope,
};

/// The helper leaves after this long without orders.
pub const IDLE: Duration = Duration::from_secs(60);
/// Time between signs of life while an order runs.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// The app has this long to take an answer.
const WRITE: Duration = Duration::from_secs(30);
/// Listings are sent in blocks of about this size.
const BLOCK: usize = 1 << 20;

/// What the orders do. The real one is [`SystemWork`]; tests inject another.
pub trait Work: Sync {
    /// Runs the compiled action of a rule.
    fn run_rule(&self, rule_id: &str) -> RuleReport;

    /// Lists every folder of a volume; `false` when it stopped before the end.
    ///
    /// # Errors
    /// The volume cannot be read.
    fn scan(
        &self,
        volume: char,
        cancel: &CancelToken,
        emit: &mut dyn FnMut(DirListing) -> bool,
    ) -> io::Result<bool>;

    /// Lists the folders that changed.
    ///
    /// # Errors
    /// The volume cannot be read.
    fn changes(
        &self,
        volume: char,
        from: JournalCursor,
        cancel: &CancelToken,
        emit: &mut dyn FnMut(DirListing) -> bool,
    ) -> io::Result<Changes>;
}

/// The real thing.
#[derive(Debug, Default)]
pub struct SystemWork;

impl Work for SystemWork {
    fn run_rule(&self, rule_id: &str) -> RuleReport {
        crate::rules::run_on_system(rule_id)
    }

    fn scan(
        &self,
        volume: char,
        cancel: &CancelToken,
        emit: &mut dyn FnMut(DirListing) -> bool,
    ) -> io::Result<bool> {
        mft::produce(volume, cancel, emit)
    }

    fn changes(
        &self,
        volume: char,
        from: JournalCursor,
        cancel: &CancelToken,
        emit: &mut dyn FnMut(DirListing) -> bool,
    ) -> io::Result<Changes> {
        usn::changes(volume, from, cancel, emit)
    }
}

/// Why the loop ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Quit,
    /// No orders for the idle time.
    Idle,
    /// The app closed the pipe or stopped reading.
    Disconnected,
    /// An order that is not of the protocol.
    Refused,
}

/// Writes whole messages; shared by the order and the heartbeat.
struct Out<'a> {
    pipe: &'a Pipe,
    lock: Mutex<()>,
}

impl Out<'_> {
    fn send(&self, kind: u8, body: &[u8]) -> io::Result<()> {
        let len =
            u32::try_from(body.len()).map_err(|_| protocol::invalid_data("answer too long"))?;
        let header = protocol::reply_header(kind, len);
        protocol::parse_reply_header(header)?;
        let _whole = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.pipe.write_all(&header, WRITE)?;
        self.pipe.write_all(body, WRITE)
    }

    fn reply(&self, reply: &Reply) -> io::Result<()> {
        let body = serde_json::to_vec(reply).map_err(io::Error::other)?;
        self.send(KIND_JSON, &body)
    }
}

/// Serves the orders that arrive on `pipe`, only those within `scope`.
pub fn serve(pipe: &Pipe, work: &dyn Work, idle: Duration, mut scope: Scope) -> End {
    let out = Out {
        pipe,
        lock: Mutex::new(()),
    };
    if out.reply(&Reply::Hello { protocol: PROTOCOL }).is_err() {
        return End::Disconnected;
    }
    loop {
        let request = match read_request(pipe, idle) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::TimedOut => return End::Idle,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let _ = out.reply(&Reply::Refused);
                return End::Refused;
            }
            Err(_) => return End::Disconnected,
        };
        if !scope.take(&request) {
            let _ = out.reply(&Reply::Refused);
            return End::Refused;
        }
        if request == Request::Quit {
            return End::Quit;
        }
        let reply = with_heartbeat(&out, |cancel| run(&request, work, &out, cancel));
        if reply.and_then(|r| out.reply(&r)).is_err() {
            return End::Disconnected;
        }
    }
}

fn read_request(pipe: &Pipe, idle: Duration) -> io::Result<Request> {
    let mut len = [0u8; 4];
    pipe.read_exact(&mut len, idle, &|| true)?;
    let len = u32::from_le_bytes(len);
    if len > MAX_REQUEST {
        return Err(protocol::invalid_data("order too long"));
    }
    let mut body = vec![0u8; len as usize];
    pipe.read_exact(&mut body, idle, &|| true)?;
    protocol::parse_request(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Runs `f` while another thread tells the app that the helper is alive. When the app is gone,
/// the order is cancelled: nothing keeps running with admin for nobody.
fn with_heartbeat<T>(out: &Out<'_>, f: impl FnOnce(&CancelToken) -> T) -> T {
    let cancel = CancelToken::new();
    std::thread::scope(|s| {
        let (done, wait) = mpsc::channel::<()>();
        let beat = &cancel;
        s.spawn(move || {
            while wait.recv_timeout(HEARTBEAT) == Err(mpsc::RecvTimeoutError::Timeout) {
                if out.reply(&Reply::Heartbeat).is_err() {
                    beat.cancel();
                    break;
                }
            }
        });
        let result = f(&cancel);
        drop(done);
        result
    })
}

fn run(
    request: &Request,
    work: &dyn Work,
    out: &Out<'_>,
    cancel: &CancelToken,
) -> io::Result<Reply> {
    let mut block = Vec::new();
    let mut broken = None;
    let mut emit = |l: DirListing| {
        l.encode(&mut block);
        if block.len() >= BLOCK {
            if let Err(e) = out.send(KIND_LISTINGS, &block) {
                broken = Some(e);
                return false;
            }
            block.clear();
        }
        true
    };
    let failed = |e: &io::Error| Reply::Failed {
        code: e.raw_os_error(),
    };
    let reply = match request {
        Request::RunRule { rule_id } => Reply::RuleDone(work.run_rule(rule_id)),
        Request::ScanMft { volume } => match work.scan(*volume, cancel, &mut emit) {
            Ok(true) => Reply::ScanDone,
            Ok(false) => Reply::Failed { code: None },
            Err(e) => failed(&e),
        },
        Request::ReadUsn { volume, from } => {
            match work.changes(*volume, (*from).into(), cancel, &mut emit) {
                Ok(Changes::Done(next)) => Reply::UsnDone { next: next.into() },
                Ok(Changes::Gap(gap)) => Reply::Gap { reason: gap.into() },
                Ok(Changes::Stopped) => Reply::Failed { code: None },
                Err(e) => failed(&e),
            }
        }
        Request::Quit => Reply::Refused,
    };
    if let Some(e) = broken {
        return Err(e);
    }
    if !block.is_empty() {
        out.send(KIND_LISTINGS, &block)?;
    }
    Ok(reply)
}
