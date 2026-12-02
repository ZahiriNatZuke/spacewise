//! [`TaskScheduler`] over the real Windows Task Scheduler (COM `ITaskService`).

use crate::definition::TaskDefinition;
#[cfg(windows)]
use crate::definition::validate_id;
use crate::error::{Result, SchedulerError};
#[cfg(windows)]
use crate::ffi::TaskService;
use crate::scheduler::{SPACEWISE_FOLDER, TaskEntry, TaskScheduler};
#[cfg(windows)]
use crate::xml;

/// Prefix every test folder must carry; test folders are the only ones besides `\Spacewise\`
/// this type will ever work in.
pub const TEST_FOLDER_PREFIX: &str = "Spacewise-test-";

/// Scheduler bound to one Task Scheduler folder: `\Spacewise\` in production.
#[derive(Debug, Clone)]
pub struct ComTaskScheduler {
    folder: String,
}

impl Default for ComTaskScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl ComTaskScheduler {
    /// The production scheduler, working in `\Spacewise\`.
    pub fn new() -> Self {
        Self {
            folder: SPACEWISE_FOLDER.to_owned(),
        }
    }

    /// A scheduler working in `\Spacewise-test-<suffix>\`, for integration tests. `suffix` must be
    /// 8 to 64 ASCII letters, digits or `-`, so a test can never address the real folder.
    pub fn for_test_folder(suffix: &str) -> Result<Self> {
        let ok = (8..=64).contains(&suffix.len())
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !ok {
            return Err(SchedulerError::invalid(
                "test folder suffix",
                "must be 8 to 64 ASCII letters, digits or `-`",
            ));
        }
        Ok(Self {
            folder: format!("{TEST_FOLDER_PREFIX}{suffix}"),
        })
    }

    /// Folder name this scheduler works in (without the leading backslash).
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Raw XML of a task as Windows stores it, for tests and diagnostics.
    #[cfg(windows)]
    pub fn raw_xml(&self, id: &str) -> Result<Option<String>> {
        validate_id(id)?;
        TaskService::connect()?.task_xml(&self.folder, id)
    }
}

#[cfg(windows)]
impl TaskScheduler for ComTaskScheduler {
    fn upsert(&self, definition: &TaskDefinition) -> Result<()> {
        validate_id(&definition.id)?;
        TaskService::connect()?.register(&self.folder, &definition.id, &xml::render(definition))
    }

    fn get(&self, id: &str) -> Result<Option<TaskDefinition>> {
        validate_id(id)?;
        TaskService::connect()?
            .task_xml(&self.folder, id)?
            .map(|text| xml::parse(id, &text))
            .transpose()
    }

    fn list(&self) -> Result<Vec<TaskEntry>> {
        let tasks = TaskService::connect()?.list_tasks(&self.folder)?;
        Ok(tasks
            .into_iter()
            .map(|(name, text)| TaskEntry {
                definition: xml::parse(&name, &text).map_err(|e| e.to_string()),
                id: name,
            })
            .collect())
    }

    fn delete(&self, id: &str) -> Result<bool> {
        validate_id(id)?;
        TaskService::connect()?.delete_task(&self.folder, id)
    }

    fn remove_all(&self) -> Result<usize> {
        let service = TaskService::connect()?;
        let mut deleted = 0;
        for (name, _) in service.list_tasks(&self.folder)? {
            if service.delete_task(&self.folder, &name)? {
                deleted += 1;
            }
        }
        service.delete_folder(&self.folder)?;
        Ok(deleted)
    }
}

#[cfg(not(windows))]
impl TaskScheduler for ComTaskScheduler {
    fn upsert(&self, _definition: &TaskDefinition) -> Result<()> {
        Err(SchedulerError::Unsupported)
    }
    fn get(&self, _id: &str) -> Result<Option<TaskDefinition>> {
        Err(SchedulerError::Unsupported)
    }
    fn list(&self) -> Result<Vec<TaskEntry>> {
        Err(SchedulerError::Unsupported)
    }
    fn delete(&self, _id: &str) -> Result<bool> {
        Err(SchedulerError::Unsupported)
    }
    fn remove_all(&self) -> Result<usize> {
        Err(SchedulerError::Unsupported)
    }
}
