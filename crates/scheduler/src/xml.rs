//! Task Scheduler 1.2 XML: rendering from a typed definition and reading it back.
//!
//! The XML is generated only from validated, typed values (never from free text), as REQ-067
//! allows. Reading back understands the shape this crate writes, as re-serialized by Windows.

use crate::definition::{
    InstancesPolicy, LogonType, RunLevel, Schedule, TaskDefinition, Weekday, task_arguments,
    validate_cli_path, validate_id,
};
use crate::error::{Result, SchedulerError};
use std::path::PathBuf;

const NAMESPACE: &str = "http://schemas.microsoft.com/windows/2004/02/mit/task";
const START_DATE: &str = "2020-01-01";

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn flag(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// Renders the definition as Task Scheduler XML.
pub fn render(def: &TaskDefinition) -> String {
    let (hour, minute, schedule_xml) = match &def.schedule {
        Schedule::Daily { hour, minute } => (
            *hour,
            *minute,
            "<ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>".to_owned(),
        ),
        Schedule::Weekly { days, hour, minute } => {
            let mut names = String::new();
            for day in Weekday::ALL {
                if days.contains(&day) {
                    names.push_str(&format!("<{}/>", day.xml_name()));
                }
            }
            (
                *hour,
                *minute,
                format!(
                    "<ScheduleByWeek><DaysOfWeek>{names}</DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek>"
                ),
            )
        }
    };
    let LogonType::InteractiveToken = def.logon_type;
    let RunLevel::LeastPrivilege = def.run_level;
    let InstancesPolicy::IgnoreNew = def.multiple_instances;
    format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>",
            "<Task version=\"1.2\" xmlns=\"{ns}\">",
            "<RegistrationInfo><Description>Spacewise scheduled cleanup</Description></RegistrationInfo>",
            "<Triggers><CalendarTrigger>",
            "<StartBoundary>{date}T{hour:02}:{minute:02}:00</StartBoundary>",
            "<Enabled>true</Enabled>{schedule}",
            "</CalendarTrigger></Triggers>",
            "<Principals><Principal id=\"Author\">",
            "<LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel>",
            "</Principal></Principals>",
            "<Settings>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            "<DisallowStartIfOnBatteries>{dsb}</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>{sgb}</StopIfGoingOnBatteries>",
            "<AllowHardTerminate>true</AllowHardTerminate>",
            "<StartWhenAvailable>{swa}</StartWhenAvailable>",
            "<RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>",
            "<AllowStartOnDemand>true</AllowStartOnDemand>",
            "<Enabled>true</Enabled>",
            "<Hidden>{hidden}</Hidden>",
            "<ExecutionTimeLimit>{limit}</ExecutionTimeLimit>",
            "<Priority>7</Priority>",
            "</Settings>",
            "<Actions Context=\"Author\"><Exec>",
            "<Command>{command}</Command><Arguments>{arguments}</Arguments>",
            "</Exec></Actions>",
            "</Task>"
        ),
        ns = NAMESPACE,
        date = START_DATE,
        hour = hour,
        minute = minute,
        schedule = schedule_xml,
        dsb = flag(def.disallow_start_if_on_batteries),
        sgb = flag(def.stop_if_going_on_batteries),
        swa = flag(def.start_when_available),
        hidden = flag(def.hidden),
        limit = escape(&def.execution_time_limit),
        command = escape(&def.command.to_string_lossy()),
        arguments = escape(&def.arguments),
    )
}

/// The XML as Windows stores it after registration for `user_sid`: the principal gains a
/// `<UserId>` with the SID. The double of the scheduler and the tests use it.
#[must_use]
pub fn as_registered(xml: &str, user_sid: &str) -> String {
    xml.replacen(
        "<Principal id=\"Author\">",
        &format!(
            "<Principal id=\"Author\"><UserId>{}</UserId>",
            escape(user_sid)
        ),
        1,
    )
}

/// Text of the first `<tag ...>text</tag>` in `xml` (whitespace trimmed).
fn tag_text<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{tag}>"))? + start;
    Some(xml[start..end].trim())
}

/// Boolean setting; Windows omits settings equal to their schema default when it re-serializes.
fn tag_bool(xml: &str, tag: &str, default: bool) -> Result<bool> {
    match tag_text(xml, tag) {
        None => Ok(default),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        other => Err(SchedulerError::Unreadable(format!(
            "`{tag}` is {other:?}, expected true or false"
        ))),
    }
}

fn required<'a>(xml: &'a str, tag: &str) -> Result<&'a str> {
    tag_text(xml, tag).ok_or_else(|| SchedulerError::Unreadable(format!("missing `{tag}`")))
}

/// How many times an element `<tag>` or `<tag ...>` opens in `xml`.
fn count_open(xml: &str, tag: &str) -> usize {
    xml.matches(&format!("<{tag}>")).count() + xml.matches(&format!("<{tag} ")).count()
}

/// Reads a definition back. `id` is the task name; it must match the `clean --task <id>`
/// argument shape this crate writes. `user_sid` is the current user: a task whose principal is
/// someone else is not ours and is reported unreadable (T23 B3).
pub fn parse(id: &str, xml: &str, user_sid: &str) -> Result<TaskDefinition> {
    validate_id(id).map_err(|e| SchedulerError::Unreadable(e.to_string()))?;
    let unreadable = |e: SchedulerError| SchedulerError::Unreadable(e.to_string());
    // Windows writes the principal as the SID of the user the task was registered for.
    match tag_text(xml, "UserId") {
        Some(user) if user.eq_ignore_ascii_case(user_sid) => {}
        Some(_) => {
            return Err(SchedulerError::Unreadable(
                "the task belongs to another user".into(),
            ));
        }
        None => return Err(SchedulerError::Unreadable("missing `UserId`".into())),
    }
    // Exactly one action, and it is an `Exec`: a second one would run unseen (T23 B6).
    if count_open(xml, "Exec") != 1
        || ["ComHandler", "SendEmail", "ShowMessage"]
            .iter()
            .any(|tag| count_open(xml, tag) > 0)
    {
        return Err(SchedulerError::Unreadable(
            "the task must have exactly one `Exec` action".into(),
        ));
    }
    if count_open(xml, "Principal") != 1 {
        return Err(SchedulerError::Unreadable(
            "the task must have exactly one principal".into(),
        ));
    }
    if required(xml, "LogonType")? != "InteractiveToken" {
        return Err(SchedulerError::Unreadable("unsupported LogonType".into()));
    }
    // `LeastPrivilege` is the schema default, so Windows may omit it.
    if tag_text(xml, "RunLevel").unwrap_or("LeastPrivilege") != "LeastPrivilege" {
        return Err(SchedulerError::Unreadable("unsupported RunLevel".into()));
    }
    // `IgnoreNew` is the schema default, so Windows may omit it.
    if tag_text(xml, "MultipleInstancesPolicy").unwrap_or("IgnoreNew") != "IgnoreNew" {
        return Err(SchedulerError::Unreadable(
            "unsupported MultipleInstancesPolicy".into(),
        ));
    }
    let boundary = required(xml, "StartBoundary")?;
    let time = boundary
        .split_once('T')
        .map(|(_, t)| t)
        .ok_or_else(|| SchedulerError::Unreadable("bad StartBoundary".into()))?;
    let mut parts = time.split(':');
    let hour: u8 = parts
        .next()
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| SchedulerError::Unreadable("bad StartBoundary hour".into()))?;
    let minute: u8 = parts
        .next()
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| SchedulerError::Unreadable("bad StartBoundary minute".into()))?;
    let schedule = if xml.contains("<ScheduleByDay>") {
        Schedule::Daily { hour, minute }
    } else if let Some(week) = tag_text(xml, "DaysOfWeek") {
        let days: Vec<Weekday> = Weekday::ALL
            .into_iter()
            .filter(|d| week.contains(&format!("<{}", d.xml_name())))
            .collect();
        Schedule::Weekly { days, hour, minute }
    } else {
        return Err(SchedulerError::Unreadable("unsupported trigger".into()));
    };
    schedule.validate().map_err(unreadable)?;
    let command = PathBuf::from(unescape(required(xml, "Command")?));
    validate_cli_path(&command).map_err(unreadable)?;
    let arguments = unescape(required(xml, "Arguments")?);
    if arguments != task_arguments(id) {
        return Err(SchedulerError::Unreadable(
            "arguments are not `clean --task <id>`".into(),
        ));
    }
    Ok(TaskDefinition {
        id: id.to_owned(),
        command,
        arguments,
        schedule,
        logon_type: LogonType::InteractiveToken,
        run_level: RunLevel::LeastPrivilege,
        start_when_available: tag_bool(xml, "StartWhenAvailable", false)?,
        multiple_instances: InstancesPolicy::IgnoreNew,
        execution_time_limit: unescape(required(xml, "ExecutionTimeLimit")?),
        disallow_start_if_on_batteries: tag_bool(xml, "DisallowStartIfOnBatteries", true)?,
        stop_if_going_on_batteries: tag_bool(xml, "StopIfGoingOnBatteries", true)?,
        hidden: tag_bool(xml, "Hidden", false)?,
    })
}
