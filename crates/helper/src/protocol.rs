//! The messages between the app and the helper.
//!
//! Orders: `u32` length (little-endian, at most [`MAX_REQUEST`]) and a JSON [`Request`].
//! Answers: one byte of kind, `u32` length and the content: a JSON [`Reply`] or a run of encoded
//! [`DirListing`](spacewise_scanner::mft::DirListing)s.
//!
//! The set of orders is closed: an unknown order, an extra field, a rule that is not one of the
//! compiled elevated ones or a letter that is not a drive is refused, and the connection ends.

use std::io;

use serde::{Deserialize, Serialize};
use spacewise_rules::elevated;
use spacewise_scanner::usn::{Gap, JournalCursor};

/// Both binaries ship together; a mismatch means a half-done update.
pub const PROTOCOL: u32 = 1;
/// Longest order, in bytes.
pub const MAX_REQUEST: u32 = 4096;
/// Longest JSON answer, in bytes.
pub const MAX_REPLY: u32 = 64 * 1024;
/// Longest block of listings: one folder with a few million entries still fits.
pub const MAX_LISTINGS: u32 = 512 * 1024 * 1024;

/// Kind byte of a JSON answer.
pub const KIND_JSON: u8 = 1;
/// Kind byte of a block of listings.
pub const KIND_LISTINGS: u8 = 2;

/// Everything the helper can be told to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Request {
    /// Runs the compiled action of a rule with `requires_admin`.
    RunRule { rule_id: String },
    /// Lists every folder of a volume from its MFT.
    ScanMft { volume: char },
    /// Lists the folders of a volume that changed since a position of its journal.
    ReadUsn { volume: char, from: Position },
    /// Leaves.
    Quit,
}

/// A position in the USN journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub journal_id: u64,
    pub next_usn: i64,
}

impl From<JournalCursor> for Position {
    fn from(c: JournalCursor) -> Self {
        Self {
            journal_id: c.journal_id,
            next_usn: c.next_usn,
        }
    }
}

impl From<Position> for JournalCursor {
    fn from(p: Position) -> Self {
        Self {
            journal_id: p.journal_id,
            next_usn: p.next_usn,
        }
    }
}

/// Why an order is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Invalid {
    #[error("the order is too long")]
    TooLong,
    #[error("the order is not one of the protocol")]
    Unknown,
    #[error("the rule is not one that runs with admin")]
    Rule,
    #[error("not a drive letter")]
    Volume,
    #[error("not a journal position")]
    Position,
}

/// Parses and checks an order. The only way from bytes to a [`Request`].
///
/// # Errors
/// [`Invalid`].
pub fn parse_request(bytes: &[u8]) -> Result<Request, Invalid> {
    if bytes.len() > MAX_REQUEST as usize {
        return Err(Invalid::TooLong);
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| Invalid::Unknown)?;
    let drive = |v: char| {
        if v.is_ascii_uppercase() {
            Ok(())
        } else {
            Err(Invalid::Volume)
        }
    };
    match &request {
        Request::RunRule { rule_id } => {
            if elevated::action(rule_id).is_none() {
                return Err(Invalid::Rule);
            }
        }
        Request::ScanMft { volume } => drive(*volume)?,
        Request::ReadUsn { volume, from } => {
            drive(*volume)?;
            if from.next_usn < 0 {
                return Err(Invalid::Position);
            }
        }
        Request::Quit => {}
    }
    Ok(request)
}

/// What a session may be asked for. It is fixed in the command line of the helper, so it is part
/// of what the user accepted: whoever got hold of the pipe of a scan cannot clean with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    /// Drives that can be read.
    pub volumes: Vec<char>,
    /// Rules that can run, each of them once.
    pub rules: Vec<String>,
}

impl Scope {
    /// Only reads this drive.
    #[must_use]
    pub fn scan(volume: char) -> Self {
        Self {
            volumes: vec![volume],
            rules: Vec::new(),
        }
    }

    /// Only runs these rules.
    #[must_use]
    pub fn rules(ids: impl IntoIterator<Item = String>) -> Self {
        Self {
            volumes: Vec::new(),
            rules: ids.into_iter().collect(),
        }
    }

    /// Parses `C:,wer-reports`. `None` when it is empty or something in it is neither a drive
    /// nor an elevated rule.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut scope = Self::default();
        for item in text.split(',') {
            match item.as_bytes() {
                [letter, b':'] if letter.is_ascii_uppercase() => {
                    scope.volumes.push(char::from(*letter));
                }
                _ if elevated::action(item).is_some() => scope.rules.push(item.to_owned()),
                _ => return None,
            }
        }
        Some(scope)
    }

    /// Whether the order is within the scope. A rule is used up.
    pub fn take(&mut self, request: &Request) -> bool {
        match request {
            Request::RunRule { rule_id } => match self.rules.iter().position(|r| r == rule_id) {
                Some(i) => {
                    self.rules.remove(i);
                    true
                }
                None => false,
            },
            Request::ScanMft { volume } | Request::ReadUsn { volume, .. } => {
                self.volumes.contains(volume)
            }
            Request::Quit => true,
        }
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let drives = self.volumes.iter().map(|v| format!("{v}:"));
        let items: Vec<String> = drives.chain(self.rules.iter().cloned()).collect();
        f.write_str(&items.join(","))
    }
}

/// How a rule ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Everything the rule covers is gone (or the official tool finished well).
    Done,
    /// Something stays.
    Partial,
    /// There was nothing to clean.
    Nothing,
    /// In use: nothing could be freed now.
    InUse,
    /// It could not be done.
    Failed,
}

/// The result of one rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleReport {
    pub outcome: Outcome,
    /// Bytes on disk freed: measured on the folders, or on the free space of the drive when an
    /// official tool did the work.
    pub freed_bytes: u64,
    pub deleted: u64,
    pub kept: u64,
    pub failed: u64,
    /// Win32 error or exit code of the first failure.
    pub code: Option<i32>,
}

impl RuleReport {
    /// An empty report with this outcome.
    #[must_use]
    pub const fn new(outcome: Outcome) -> Self {
        Self {
            outcome,
            freed_bytes: 0,
            deleted: 0,
            kept: 0,
            failed: 0,
            code: None,
        }
    }

    /// A failure with the error code of `e`.
    #[must_use]
    pub fn failure(e: &io::Error) -> Self {
        Self {
            code: e.raw_os_error(),
            ..Self::new(Outcome::Failed)
        }
    }
}

/// Why the journal does not serve; see [`Gap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GapReason {
    NoJournal,
    JournalChanged,
    Overflowed,
    TooManyChanges,
}

impl From<Gap> for GapReason {
    fn from(g: Gap) -> Self {
        match g {
            Gap::NoJournal => Self::NoJournal,
            Gap::JournalChanged => Self::JournalChanged,
            Gap::Overflowed => Self::Overflowed,
            Gap::TooManyChanges => Self::TooManyChanges,
        }
    }
}

impl From<GapReason> for Gap {
    fn from(g: GapReason) -> Self {
        match g {
            GapReason::NoJournal => Self::NoJournal,
            GapReason::JournalChanged => Self::JournalChanged,
            GapReason::Overflowed => Self::Overflowed,
            GapReason::TooManyChanges => Self::TooManyChanges,
        }
    }
}

/// The JSON answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Reply {
    /// First message of the helper.
    Hello { protocol: u32 },
    /// The helper is alive and working.
    Heartbeat,
    /// End of `RunRule`.
    RuleDone(RuleReport),
    /// End of `ScanMft`: every folder was sent.
    ScanDone,
    /// End of `ReadUsn`: every changed folder was sent, up to this position.
    UsnDone { next: Position },
    /// `ReadUsn` cannot answer: the volume has to be scanned whole.
    Gap { reason: GapReason },
    /// The order was not valid; the helper leaves.
    Refused,
    /// The order could not be done (Win32 error when there is one).
    Failed { code: Option<i32> },
}

/// A framed order.
///
/// # Errors
/// The order does not fit in a message.
pub fn encode_request(request: &Request) -> io::Result<Vec<u8>> {
    let body = serde_json::to_vec(request).map_err(io::Error::other)?;
    let len = u32::try_from(body.len())
        .ok()
        .filter(|&l| l <= MAX_REQUEST)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut out = len.to_le_bytes().to_vec();
    out.extend(body);
    Ok(out)
}

/// Header of an answer.
#[must_use]
pub fn reply_header(kind: u8, len: u32) -> [u8; 5] {
    let l = len.to_le_bytes();
    [kind, l[0], l[1], l[2], l[3]]
}

/// Checks the header of an answer and returns its kind and length.
///
/// # Errors
/// Unknown kind or a length over the limit of its kind.
pub fn parse_reply_header(h: [u8; 5]) -> io::Result<(u8, u32)> {
    let len = u32::from_le_bytes([h[1], h[2], h[3], h[4]]);
    let max = match h[0] {
        KIND_JSON => MAX_REPLY,
        KIND_LISTINGS => MAX_LISTINGS,
        _ => return Err(invalid_data("unknown kind of answer")),
    };
    if len > max {
        return Err(invalid_data("answer too long"));
    }
    Ok((h[0], len))
}

pub(crate) fn invalid_data(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}
