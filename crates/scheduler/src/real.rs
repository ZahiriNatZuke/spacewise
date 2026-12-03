//! [`TaskScheduler`] over the real Windows Task Scheduler (COM `ITaskService`).
//!
//! Every operation works in the current user's folder `\<base>\<SID>\` (T23 B3): `\Spacewise\`
//! in production, `\Spacewise-test-<suffix>\` in the integration tests.

use crate::definition::TaskDefinition;
#[cfg(windows)]
use crate::definition::validate_id;
use crate::error::{Result, SchedulerError};
#[cfg(windows)]
use crate::ffi::{FolderRemoval, TaskService, current_user_sid};
use crate::scheduler::{RemoveReport, SPACEWISE_FOLDER, TaskEntry, TaskScheduler};
#[cfg(windows)]
use crate::xml;

/// Prefix every test folder must carry; test folders are the only ones besides `\Spacewise\`
/// this type will ever work in.
pub const TEST_FOLDER_PREFIX: &str = "Spacewise-test-";

/// Scheduler bound to the current user's folder inside one shared Task Scheduler folder:
/// `\Spacewise\<SID>\` in production.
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
    /// The production scheduler, working in `\Spacewise\<SID>\`.
    pub fn new() -> Self {
        Self {
            folder: SPACEWISE_FOLDER.to_owned(),
        }
    }

    /// A scheduler working in `\Spacewise-test-<suffix>\<SID>\`, for integration tests. `suffix`
    /// must be 8 to 64 ASCII letters, digits or `-`, so a test can never address the real folder.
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

    /// Shared folder this scheduler works under (without the leading backslash); the tasks live
    /// in its subfolder named after the user's SID.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// SID of the current user: the name of the user's subfolder.
    ///
    /// # Errors
    /// The token cannot be read.
    #[cfg(windows)]
    pub fn user_sid(&self) -> Result<String> {
        current_user_sid()
    }

    /// Raw XML of a task as Windows stores it, for tests and diagnostics.
    #[cfg(windows)]
    pub fn raw_xml(&self, id: &str) -> Result<Option<String>> {
        validate_id(id)?;
        TaskService::connect()?.task_xml(&self.folder, &current_user_sid()?, id)
    }

    /// Owner and DACL of the user's folder as SDDL, or `None` when it does not exist.
    #[cfg(windows)]
    pub fn user_folder_sddl(&self) -> Result<Option<String>> {
        TaskService::connect()?.user_folder_sddl(&self.folder, &current_user_sid()?)
    }

    /// Registers raw XML as task `id` in the user's folder, for integration tests that need a
    /// task this crate would never write (a second action, another shape).
    #[cfg(windows)]
    #[doc(hidden)]
    pub fn register_raw_for_test(&self, id: &str, xml_text: &str) -> Result<()> {
        if !self.folder.starts_with(TEST_FOLDER_PREFIX) {
            return Err(SchedulerError::invalid(
                "folder",
                "raw registration is only allowed in a test folder",
            ));
        }
        validate_id(id)?;
        TaskService::connect()?.register(&self.folder, &current_user_sid()?, id, xml_text)
    }
}

#[cfg(windows)]
impl TaskScheduler for ComTaskScheduler {
    fn upsert(&self, definition: &TaskDefinition) -> Result<()> {
        validate_id(&definition.id)?;
        TaskService::connect()?.register(
            &self.folder,
            &current_user_sid()?,
            &definition.id,
            &xml::render(definition),
        )
    }

    fn get(&self, id: &str) -> Result<Option<TaskDefinition>> {
        validate_id(id)?;
        let sid = current_user_sid()?;
        TaskService::connect()?
            .task_xml(&self.folder, &sid, id)?
            .map(|text| xml::parse(id, &text, &sid))
            .transpose()
    }

    fn list(&self) -> Result<Vec<TaskEntry>> {
        let sid = current_user_sid()?;
        let tasks = TaskService::connect()?.list_tasks(&self.folder, &sid)?;
        Ok(tasks
            .into_iter()
            .map(|(name, text)| TaskEntry {
                definition: xml::parse(&name, &text, &sid).map_err(|e| e.to_string()),
                id: name,
            })
            .collect())
    }

    fn delete(&self, id: &str) -> Result<bool> {
        validate_id(id)?;
        TaskService::connect()?.delete_task(&self.folder, &current_user_sid()?, id)
    }

    fn next_run(&self, id: &str) -> Result<Option<String>> {
        validate_id(id)?;
        let sid = current_user_sid()?;
        Ok(TaskService::connect()?
            .task_next_run(&self.folder, &sid, id)?
            .and_then(crate::scheduler::ole_date_to_local_iso))
    }

    fn remove_all(&self) -> Result<RemoveReport> {
        let sid = current_user_sid()?;
        let service = TaskService::connect()?;
        let mut report = RemoveReport::default();
        for (name, _) in service.list_tasks(&self.folder, &sid)? {
            match service.delete_task(&self.folder, &sid, &name) {
                Ok(true) => report.deleted += 1,
                Ok(false) => {}
                Err(error) => report.failed.push((name, error.to_string())),
            }
        }
        let user_folder = format!("\\{}\\{sid}", self.folder);
        match service.delete_user_folder(&self.folder, &sid) {
            Ok(FolderRemoval::Removed | FolderRemoval::Missing) => {}
            Ok(other) => report.failed.push((
                user_folder,
                format!("the folder could not be deleted: {other:?}"),
            )),
            Err(error) => report.failed.push((user_folder, error.to_string())),
        }
        // The shared folder holds the other users' folders: still in use is only a warning.
        match service.delete_shared_folder(&self.folder) {
            Ok(FolderRemoval::Removed | FolderRemoval::Missing) => {}
            Ok(FolderRemoval::NotEmpty | FolderRemoval::Denied) => report.warnings.push(format!(
                "`\\{}` stays: other users' folders are still in it",
                self.folder
            )),
            Err(error) => report
                .warnings
                .push(format!("`\\{}` could not be deleted: {error}", self.folder)),
        }
        Ok(report)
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
    fn remove_all(&self) -> Result<RemoveReport> {
        Err(SchedulerError::Unsupported)
    }
}
