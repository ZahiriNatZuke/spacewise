//! The side of the app: sends orders and reads the answers.

use std::io;
use std::sync::mpsc;
use std::time::Duration;

use spacewise_scanner::cancel::CancelToken;
use spacewise_scanner::mft::DirListing;
use spacewise_scanner::usn::{Changes, JournalCursor};

use crate::ffi::pipe::Pipe;
use crate::ffi::process::Process;
use crate::protocol::{self, KIND_LISTINGS, PROTOCOL, Reply, Request, RuleReport};

/// The helper is given up after this long without a message (it sends one every 5 seconds).
pub const SILENCE: Duration = Duration::from_secs(30);

/// Why an order did not get its answer.
#[derive(Debug, thiserror::Error)]
pub enum HelperError {
    /// The user said no to the UAC prompt.
    #[error("the user declined the elevation")]
    Declined,
    /// The order was cancelled; the helper leaves.
    #[error("cancelled")]
    Cancelled,
    /// Whoever answered is not the helper this process started, or speaks something else.
    #[error("unexpected helper: {0}")]
    Untrusted(&'static str),
    /// The helper could not do it (Win32 error when there is one).
    #[error("the helper failed (code {0:?})")]
    Failed(Option<i32>),
    /// The pipe broke or the helper stopped answering.
    #[error("no answer from the helper: {0}")]
    Io(#[from] io::Error),
}

/// A connected helper. Dropping it closes the pipe, which makes the helper leave.
#[derive(Debug)]
pub struct Session {
    pipe: Pipe,
    process: Option<Process>,
    silence: Duration,
}

enum Message {
    Reply(Reply),
    Listings(Vec<u8>),
}

impl Session {
    /// Waits for the greeting of the helper on a connected pipe. `process` is the helper when
    /// this process started it.
    ///
    /// # Errors
    /// No greeting, or one of another version.
    pub fn greet(
        pipe: Pipe,
        process: Option<Process>,
        silence: Duration,
    ) -> Result<Self, HelperError> {
        let s = Self {
            pipe,
            process,
            silence,
        };
        match s.next(&CancelToken::new())? {
            Message::Reply(Reply::Hello { protocol }) if protocol == PROTOCOL => Ok(s),
            _ => Err(HelperError::Untrusted("wrong greeting")),
        }
    }

    /// Runs a rule. It cannot be interrupted half-way.
    ///
    /// # Errors
    /// [`HelperError`].
    pub fn run_rule(&mut self, rule_id: &str) -> Result<RuleReport, HelperError> {
        let request = Request::RunRule {
            rule_id: rule_id.to_owned(),
        };
        match self.order(&request, &CancelToken::new(), &mut |_| {})? {
            Reply::RuleDone(report) => Ok(report),
            other => Err(unexpected(&other)),
        }
    }

    /// Lists every folder of `volume`, parents first.
    ///
    /// # Errors
    /// [`HelperError`].
    pub fn scan_mft(
        &mut self,
        volume: char,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<(), HelperError> {
        match self.order(&Request::ScanMft { volume }, cancel, each)? {
            Reply::ScanDone => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Lists the folders of `volume` that changed since `from`. Never returns
    /// [`Changes::Stopped`]: that is an error here.
    ///
    /// # Errors
    /// [`HelperError`].
    pub fn read_usn(
        &mut self,
        volume: char,
        from: JournalCursor,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<Changes, HelperError> {
        let request = Request::ReadUsn {
            volume,
            from: from.into(),
        };
        match self.order(&request, cancel, each)? {
            Reply::UsnDone { next } => Ok(Changes::Done(next.into())),
            Reply::Gap { reason } => Ok(Changes::Gap(reason.into())),
            other => Err(unexpected(&other)),
        }
    }

    /// `&mut self`: one order at a time. Another thread reads the pipe and decodes while `each`
    /// works here, so that the helper does not wait for it.
    fn order(
        &mut self,
        request: &Request,
        cancel: &CancelToken,
        each: &mut dyn FnMut(DirListing),
    ) -> Result<Reply, HelperError> {
        /// Messages decoded ahead: what the memory of the queue is worth.
        const AHEAD: usize = 8;
        self.pipe
            .write_all(&protocol::encode_request(request)?, self.silence)?;
        let this = &*self;
        std::thread::scope(|s| {
            let (send, receive) = mpsc::sync_channel::<Vec<DirListing>>(AHEAD);
            let reader = s.spawn(move || this.answer(cancel, &send));
            for listings in receive {
                listings.into_iter().for_each(&mut *each);
            }
            reader
                .join()
                .unwrap_or(Err(HelperError::Untrusted("the reader failed")))
        })
    }

    /// Reads up to the answer that ends an order.
    fn answer(
        &self,
        cancel: &CancelToken,
        listings: &mpsc::SyncSender<Vec<DirListing>>,
    ) -> Result<Reply, HelperError> {
        loop {
            match self.next(cancel)? {
                Message::Reply(Reply::Heartbeat) => {}
                Message::Reply(reply) => return Ok(reply),
                Message::Listings(bytes) => {
                    let mut left = bytes.as_slice();
                    let mut block = Vec::new();
                    while !left.is_empty() {
                        block.push(
                            DirListing::decode(&mut left)
                                .ok_or_else(|| protocol::invalid_data("damaged listing"))?,
                        );
                    }
                    // The other end lasts as long as this thread.
                    let _ = listings.send(block);
                }
            }
        }
    }

    fn next(&self, cancel: &CancelToken) -> Result<Message, HelperError> {
        /// Memory grows with what arrives, not with what the header says.
        const STEP: usize = 1 << 20;
        let go_on = || !cancel.is_cancelled();
        let read = |buf: &mut [u8]| {
            self.pipe
                .read_exact(buf, self.silence, &go_on)
                .map_err(|e| {
                    if e.kind() == io::ErrorKind::Interrupted {
                        HelperError::Cancelled
                    } else {
                        HelperError::Io(e)
                    }
                })
        };
        let mut header = [0u8; 5];
        read(&mut header)?;
        let (kind, len) = protocol::parse_reply_header(header)?;
        let len = len as usize;
        let mut body = Vec::new();
        while body.len() < len {
            let at = body.len();
            body.resize(len.min(at + STEP), 0);
            read(body.get_mut(at..).unwrap_or(&mut []))?;
        }
        if kind == KIND_LISTINGS {
            return Ok(Message::Listings(body));
        }
        serde_json::from_slice(&body)
            .map(Message::Reply)
            .map_err(|_| HelperError::Untrusted("unknown answer"))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Best effort: closing the pipe, right after, has the same effect.
        if let Ok(quit) = protocol::encode_request(&Request::Quit) {
            let _ = self.pipe.write_all(&quit, Duration::from_millis(200));
        }
        if let Some(p) = &self.process {
            // The handle of `runas` allows ending it: a helper that does not leave by itself
            // must not stay alive with admin (F9-4).
            if !p.wait(Duration::from_secs(2)) {
                p.terminate();
            }
        }
    }
}

fn unexpected(reply: &Reply) -> HelperError {
    match reply {
        Reply::Failed { code } => HelperError::Failed(*code),
        Reply::Refused => HelperError::Untrusted("the helper refused the order"),
        _ => HelperError::Untrusted("answer to another order"),
    }
}
