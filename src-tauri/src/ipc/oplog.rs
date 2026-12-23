//! `get_oplog`: the operations log, one entry per cleanup (REQ-034; REQ-025 of 0.4).
//!
//! Every line of 0.4 carries the id of its run. Older lines have none, so they are grouped by
//! local day. Pages hold whole cleanups: a figure of the history never covers half of one.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;
use spacewise_cleaner::oplog::{MAX_FILES, local_day};
use spacewise_rules::load::load_embedded;

use super::clean::{read_log_file, with_mutex};
use super::cleaned::letter_of;
use super::elevated::RULE_STARTED;
use super::error::IpcResult;
use super::validate;
use crate::state::AppState;

/// A page stops growing once it holds these lines, whatever the limit. A cleanup is never cut.
const PAGE_RECORDS: usize = 2000;
/// Most lines and bytes of one entry: a cleanup never has so many, but the file is read back as
/// untrusted input and a crowded day of 0.3 could. The rest is counted, not sent.
const MAX_RUN_RECORDS: usize = 20_000;
const MAX_RUN_BYTES: usize = 8 * 1024 * 1024;
/// Longest accepted run id: the file is read back as untrusted input.
const MAX_RUN_ID_CHARS: usize = 64;

/// One cleanup, or the cleanups of one day before 0.4.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OplogRun {
    /// Id of the run; for a day, its local date (`YYYY-MM-DD`), empty when the time is not valid.
    pub id: String,
    /// It is a day of lines without a run id.
    pub day: bool,
    /// The JSON Lines records as written, newest first.
    pub records: Vec<Value>,
    /// Lines of this entry that were left out because it is too big. Absent when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub omitted: Option<u32>,
}

/// One page of the operations log, newest first (REQ-034). It counts cleanups, not lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OplogPage {
    pub total: u64,
    pub offset: u32,
    /// Offset of the next page. `None` in the last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<u32>,
    pub runs: Vec<OplogRun>,
    /// Names of the rules in `runs`: the history reads well with no scan in memory.
    pub rules: Vec<RuleNameDto>,
}

/// Name of a rule in both languages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleNameDto {
    pub rule_id: String,
    pub name_es: String,
    pub name_en: String,
}

/// The names this version has for the rules of these runs.
fn names_of(runs: &[OplogRun]) -> Vec<RuleNameDto> {
    let used: HashSet<&str> = runs
        .iter()
        .flat_map(|run| &run.records)
        .filter_map(|record| text(record, "rule"))
        .collect();
    let Ok(rules) = load_embedded() else {
        return Vec::new();
    };
    rules
        .active()
        .filter(|rule| used.contains(rule.id.as_str()))
        .map(|rule| RuleNameDto {
            rule_id: rule.id.clone(),
            name_es: rule.name_es.clone(),
            name_en: rule.name_en.clone(),
        })
        .collect()
}

fn text<'a>(record: &'a Value, name: &str) -> Option<&'a str> {
    record.get(name).and_then(Value::as_str)
}

/// Run of a line and whether it is a day.
fn group_of(record: &Value) -> (String, bool) {
    match text(record, "run_id") {
        Some(id) if !id.is_empty() && id.chars().count() <= MAX_RUN_ID_CHARS => {
            (id.to_owned(), false)
        }
        _ => (
            text(record, "time").and_then(local_day).unwrap_or_default(),
            true,
        ),
    }
}

/// Collects the groups of the lines it is given and keeps those of the page.
struct Pager {
    letter: Option<char>,
    from: u64,
    limit: usize,
    total: u64,
    kept: usize,
    runs: Vec<OplogRun>,
    current: Option<OplogRun>,
    /// The current group has something of the drive.
    here: bool,
    /// Bytes of the lines kept in the current group.
    bytes: usize,
}

impl Pager {
    fn line(&mut self, record: Value, bytes: usize) {
        let (id, day) = group_of(&record);
        if self
            .current
            .as_ref()
            .is_none_or(|run| run.id != id || run.day != day)
        {
            self.close();
            self.current = Some(OplogRun {
                id,
                day,
                records: Vec::new(),
                omitted: None,
            });
            self.bytes = 0;
        }
        let of = text(&record, "path").and_then(letter_of);
        // Before 0.4 the Recycle Bin was emptied on every drive at once, without a path.
        let everywhere = of.is_none() && text(&record, "action") == Some("empty_recycle_bin");
        let here = self.letter.is_none() || of == self.letter || everywhere;
        self.here |= here;
        if (here || of.is_none())
            && let Some(run) = &mut self.current
        {
            self.bytes += bytes;
            if run.records.len() < MAX_RUN_RECORDS && self.bytes <= MAX_RUN_BYTES {
                run.records.push(record);
            } else {
                run.omitted = Some(run.omitted.unwrap_or(0).saturating_add(1));
            }
        }
    }

    fn close(&mut self) {
        let here = std::mem::take(&mut self.here);
        let Some(run) = self.current.take().filter(|_| here) else {
            return;
        };
        // The runs of a page are consecutive: once it is full it takes no more.
        let index = self.from + self.runs.len() as u64;
        if self.total == index && self.runs.len() < self.limit && self.kept < PAGE_RECORDS {
            self.kept += run.records.len();
            self.runs.push(run);
        }
        self.total += 1;
    }
}

/// `get_oplog(letter?, offset, limit)`: a page of cleanups, newest first; with `letter`, those
/// that touched that drive, without the lines of the others. Reads under the cleanup mutex
/// (REQ-078).
///
/// # Errors
/// `InvalidArgument` (letter or page bounds), `Busy`, `Failed`.
pub fn get_oplog(
    state: &AppState,
    letter: Option<&str>,
    offset: u32,
    limit: u32,
) -> IpcResult<OplogPage> {
    let letter = letter.map(validate::drive_letter).transpose()?;
    let limit = validate::in_range("limit", limit, 1, validate::MAX_OPLOG_LIMIT)?;
    let offset = validate::in_range("offset", offset, 0, validate::MAX_PAGE_OFFSET)?;
    with_mutex(state, |_guard| {
        let log = state.backend.oplog();
        let mut pager = Pager {
            letter,
            from: u64::from(offset),
            limit: limit as usize,
            total: 0,
            kept: 0,
            runs: Vec::new(),
            current: None,
            here: false,
            bytes: 0,
        };
        for n in 0..MAX_FILES {
            let Some(lines) = read_log_file(&log.file_path(n)) else {
                continue;
            };
            for line in lines.lines().rev() {
                if let Ok(record) = serde_json::from_str::<Value>(line)
                    // The trace of an admin rule that began: nothing was cleaned yet.
                    && text(&record, "result") != Some(RULE_STARTED)
                {
                    pager.line(record, line.len());
                }
            }
        }
        pager.close();
        let end = u64::from(offset) + pager.runs.len() as u64;
        Ok(OplogPage {
            total: pager.total,
            offset,
            next: (end < pager.total && !pager.runs.is_empty())
                .then(|| u32::try_from(end).ok())
                .flatten(),
            rules: names_of(&pager.runs),
            runs: pager.runs,
        })
    })
}
