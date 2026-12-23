//! Spacewise scheduler crate: Windows Task Scheduler (`ITaskService`) without Tauri.
//!
//! Tasks run `spacewise-cli.exe clean --task <id>` as the current user (REQ-067, REQ-070) from
//! the user's own folder `\Spacewise\<SID>\` (T23 B3); nothing stays resident (REQ-072). The
//! `TaskScheduler` trait has a real COM implementation ([`ComTaskScheduler`]) and an in-memory
//! double ([`fake::FakeScheduler`]).

pub mod definition;
pub mod error;
pub mod fake;
pub mod ffi;
pub mod portable;
pub mod real;
pub mod scheduler;
pub mod security;
pub mod xml;

pub use definition::{
    CLI_FILE_NAME, EXECUTION_TIME_LIMIT, InstancesPolicy, LogonType, RunLevel, Schedule,
    TaskDefinition, Weekday, task_arguments, validate_cli_path, validate_id,
};
pub use error::{Result, SchedulerError};
pub use portable::{cli_is_missing, validate_portable_cli_path};
pub use real::{ComTaskScheduler, TEST_FOLDER_PREFIX};
pub use scheduler::{
    PathCorrection, RemoveReport, SPACEWISE_FOLDER, TaskEntry, TaskScheduler, correct_cli_paths,
    paths_equal, remove_own,
};
