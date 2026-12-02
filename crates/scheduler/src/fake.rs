//! In-memory double of [`TaskScheduler`] for tests of this crate and of its callers (CLI, app).
//!
//! It models several Task Scheduler folders so tests can prove that tasks outside the Spacewise
//! folder are never touched.

use crate::definition::{TaskDefinition, validate_id};
use crate::error::Result;
use crate::scheduler::{SPACEWISE_FOLDER, TaskEntry, TaskScheduler};
use crate::xml;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

type Folders = BTreeMap<String, BTreeMap<String, String>>;

/// Fake scheduler; stores the rendered XML per folder so reads go through the real parser.
#[derive(Debug)]
pub struct FakeScheduler {
    folder: String,
    state: Mutex<Folders>,
}

impl Default for FakeScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeScheduler {
    /// A fake whose own folder is `\Spacewise\`.
    pub fn new() -> Self {
        Self {
            folder: SPACEWISE_FOLDER.to_owned(),
            state: Mutex::new(Folders::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Folders> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Plants a task (raw XML) in any folder, own or foreign, to set up a scenario.
    pub fn plant_raw(&self, folder: &str, name: &str, xml_text: &str) {
        self.lock()
            .entry(folder.to_owned())
            .or_default()
            .insert(name.to_owned(), xml_text.to_owned());
    }

    /// Plants a task from a typed definition in any folder.
    pub fn plant(&self, folder: &str, definition: &TaskDefinition) {
        self.plant_raw(folder, &definition.id, &xml::render(definition));
    }

    /// Raw XML of a task in any folder, if present.
    pub fn raw(&self, folder: &str, name: &str) -> Option<String> {
        self.lock().get(folder)?.get(name).cloned()
    }

    /// Names of the tasks in a folder (empty if the folder does not exist).
    pub fn names(&self, folder: &str) -> Vec<String> {
        self.lock()
            .get(folder)
            .map(|f| f.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Whether a folder exists.
    pub fn has_folder(&self, folder: &str) -> bool {
        self.lock().contains_key(folder)
    }
}

impl TaskScheduler for FakeScheduler {
    fn upsert(&self, definition: &TaskDefinition) -> Result<()> {
        validate_id(&definition.id)?;
        self.plant(&self.folder, definition);
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<TaskDefinition>> {
        validate_id(id)?;
        self.raw(&self.folder, id)
            .map(|text| xml::parse(id, &text))
            .transpose()
    }

    fn list(&self) -> Result<Vec<TaskEntry>> {
        let guard = self.lock();
        let Some(folder) = guard.get(&self.folder) else {
            return Ok(Vec::new());
        };
        Ok(folder
            .iter()
            .map(|(name, text)| TaskEntry {
                id: name.clone(),
                definition: xml::parse(name, text).map_err(|e| e.to_string()),
            })
            .collect())
    }

    fn delete(&self, id: &str) -> Result<bool> {
        validate_id(id)?;
        Ok(self
            .lock()
            .get_mut(&self.folder)
            .and_then(|f| f.remove(id))
            .is_some())
    }

    fn remove_all(&self) -> Result<usize> {
        Ok(self.lock().remove(&self.folder).map_or(0, |f| f.len()))
    }
}
