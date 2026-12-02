//! Typed task definition (REQ-067, REQ-070). The definition is fixed by this crate: callers only
//! choose the id, the CLI path and the schedule.

use crate::error::{Result, SchedulerError};
use std::path::{Path, PathBuf};

/// File name the task action must point at.
pub const CLI_FILE_NAME: &str = "spacewise-cli.exe";
/// Execution time limit (ISO 8601 duration), REQ-067.
pub const EXECUTION_TIME_LIMIT: &str = "PT2H";
const MAX_ID_LEN: usize = 64;

/// Day of the week for weekly schedules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weekday {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}

impl Weekday {
    pub(crate) const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    pub(crate) fn xml_name(self) -> &'static str {
        match self {
            Weekday::Monday => "Monday",
            Weekday::Tuesday => "Tuesday",
            Weekday::Wednesday => "Wednesday",
            Weekday::Thursday => "Thursday",
            Weekday::Friday => "Friday",
            Weekday::Saturday => "Saturday",
            Weekday::Sunday => "Sunday",
        }
    }
}

/// When the task runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    /// Every day at `hour:minute` local time.
    Daily {
        /// Hour, 0 to 23.
        hour: u8,
        /// Minute, 0 to 59.
        minute: u8,
    },
    /// On the given days of the week at `hour:minute` local time.
    Weekly {
        /// Days of the week (non empty).
        days: Vec<Weekday>,
        /// Hour, 0 to 23.
        hour: u8,
        /// Minute, 0 to 59.
        minute: u8,
    },
}

impl Schedule {
    pub(crate) fn validate(&self) -> Result<()> {
        let (hour, minute) = match self {
            Schedule::Daily { hour, minute } => (*hour, *minute),
            Schedule::Weekly { days, hour, minute } => {
                if days.is_empty() {
                    return Err(SchedulerError::invalid("schedule", "no days of the week"));
                }
                (*hour, *minute)
            }
        };
        if hour > 23 || minute > 59 {
            return Err(SchedulerError::invalid("schedule", "time out of range"));
        }
        Ok(())
    }
}

/// Logon type of the task principal. Only the interactive token is supported (REQ-067: no S4U,
/// no stored password).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogonType {
    /// `TASK_LOGON_INTERACTIVE_TOKEN`: runs only while the user is logged on.
    InteractiveToken,
}

/// Run level of the task principal. Only the least privilege level is supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunLevel {
    /// `TASK_RUNLEVEL_LUA` (`LeastPrivilege`).
    LeastPrivilege,
}

/// What happens when a new run is due while the previous one is still running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstancesPolicy {
    /// `TASK_INSTANCES_IGNORE_NEW`.
    IgnoreNew,
}

/// Complete definition of a Spacewise scheduled task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDefinition {
    /// Task id (also the task name inside the Spacewise folder).
    pub id: String,
    /// Absolute path of the installed `spacewise-cli.exe`.
    pub command: PathBuf,
    /// The only argument line: `clean --task <id>` (see [`task_arguments`]).
    pub arguments: String,
    /// When the task runs.
    pub schedule: Schedule,
    /// Principal logon type.
    pub logon_type: LogonType,
    /// Principal run level.
    pub run_level: RunLevel,
    /// Run as soon as possible when a run was missed.
    pub start_when_available: bool,
    /// Policy for overlapping runs.
    pub multiple_instances: InstancesPolicy,
    /// Execution time limit as an ISO 8601 duration.
    pub execution_time_limit: String,
    /// Do not start while on battery.
    pub disallow_start_if_on_batteries: bool,
    /// Stop when switching to battery.
    pub stop_if_going_on_batteries: bool,
    /// Hidden in the Task Scheduler UI.
    pub hidden: bool,
}

impl TaskDefinition {
    /// Builds the fixed definition for `id`, validating every caller value.
    pub fn new(id: &str, command: &Path, schedule: Schedule) -> Result<Self> {
        validate_id(id)?;
        validate_cli_path(command)?;
        schedule.validate()?;
        Ok(Self {
            id: id.to_owned(),
            command: command.to_path_buf(),
            arguments: task_arguments(id),
            schedule,
            logon_type: LogonType::InteractiveToken,
            run_level: RunLevel::LeastPrivilege,
            start_when_available: true,
            multiple_instances: InstancesPolicy::IgnoreNew,
            execution_time_limit: EXECUTION_TIME_LIMIT.to_owned(),
            disallow_start_if_on_batteries: true,
            stop_if_going_on_batteries: true,
            hidden: true,
        })
    }
}

/// The argument line of the task action: the `clean` subcommand of `spacewise-cli` with only the
/// task id (REQ-067). Rebuilt from the id, never copied from a registered task.
#[must_use]
pub fn task_arguments(id: &str) -> String {
    format!("clean --task {id}")
}

/// Task ids are 1 to 64 ASCII letters, digits, `-` or `_`.
pub fn validate_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(SchedulerError::invalid(
            "task id",
            "must be 1 to 64 ASCII letters, digits, `-` or `_`",
        ))
    }
}

/// The CLI path must be absolute, drive-letter based, and end in `spacewise-cli.exe`.
pub fn validate_cli_path(path: &Path) -> Result<()> {
    let text = path
        .to_str()
        .ok_or_else(|| SchedulerError::invalid("cli path", "not valid Unicode"))?;
    let bytes = text.as_bytes();
    let drive_absolute = bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    if !drive_absolute {
        return Err(SchedulerError::invalid(
            "cli path",
            "must be an absolute drive path",
        ));
    }
    if text
        .chars()
        .any(|c| c.is_control() || "\"<>|*?".contains(c))
    {
        return Err(SchedulerError::invalid("cli path", "forbidden character"));
    }
    if text.split(['\\', '/']).any(|part| part == "..") {
        return Err(SchedulerError::invalid("cli path", "contains `..`"));
    }
    let name_ok = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(CLI_FILE_NAME));
    if !name_ok {
        return Err(SchedulerError::invalid(
            "cli path",
            "file name must be spacewise-cli.exe",
        ));
    }
    Ok(())
}
