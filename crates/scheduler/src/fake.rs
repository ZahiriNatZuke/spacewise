//! In-memory double of [`TaskScheduler`] for tests of this crate and of its callers (CLI, app).
//!
//! It models several Task Scheduler folders (keyed by path without the leading backslash) so
//! tests can prove that tasks outside the user's folder `Spacewise\<SID>` are never touched, and
//! it can be told to fail on chosen tasks.

use crate::definition::{TaskDefinition, validate_id};
use crate::error::{Result, SchedulerError};
use crate::scheduler::{RemoveReport, SPACEWISE_FOLDER, TaskEntry, TaskScheduler};
use crate::xml;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

type Folders = BTreeMap<String, BTreeMap<String, String>>;

/// SID of the user the double runs as.
pub const FAKE_USER_SID: &str = "S-1-5-21-1000-2000-3000-1001";
/// SID of another account of the same machine.
pub const OTHER_USER_SID: &str = "S-1-5-21-1000-2000-3000-1002";
/// The double's own folder: `Spacewise\<FAKE_USER_SID>`.
pub const OWN_FOLDER: &str = "Spacewise\\S-1-5-21-1000-2000-3000-1001";

#[derive(Debug, Default)]
struct State {
    folders: Folders,
    failing: BTreeSet<String>,
    next_runs: std::collections::BTreeMap<String, String>,
}

/// Fake scheduler; stores the XML per folder as Windows would (with the principal's `UserId`) so
/// reads go through the real parser.
#[derive(Debug)]
pub struct FakeScheduler {
    folder: String,
    user_sid: String,
    state: Mutex<State>,
}

impl Default for FakeScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeScheduler {
    /// A fake running as [`FAKE_USER_SID`], whose own folder is [`OWN_FOLDER`].
    pub fn new() -> Self {
        Self {
            folder: OWN_FOLDER.to_owned(),
            user_sid: FAKE_USER_SID.to_owned(),
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sets what `next_run` answers for a task of the double's own folder.
    pub fn set_next_run(&self, id: &str, local_iso: &str) {
        self.lock()
            .next_runs
            .insert(id.to_owned(), local_iso.to_owned());
    }

    /// The double's own folder.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Plants a task (raw XML) in any folder, own or foreign, to set up a scenario.
    pub fn plant_raw(&self, folder: &str, name: &str, xml_text: &str) {
        self.lock()
            .folders
            .entry(folder.to_owned())
            .or_default()
            .insert(name.to_owned(), xml_text.to_owned());
    }

    /// Plants a task from a typed definition in any folder, as registered by the fake's user.
    pub fn plant(&self, folder: &str, definition: &TaskDefinition) {
        self.plant_as(folder, definition, FAKE_USER_SID);
    }

    /// Plants a task from a typed definition in any folder, as registered by `user_sid`.
    pub fn plant_as(&self, folder: &str, definition: &TaskDefinition, user_sid: &str) {
        let text = xml::as_registered(&xml::render(definition), user_sid);
        self.plant_raw(folder, &definition.id, &text);
    }

    /// From now on, writing or deleting task `id` fails.
    pub fn fail_on(&self, id: &str) {
        self.lock().failing.insert(id.to_owned());
    }

    /// Raw XML of a task in any folder, if present.
    pub fn raw(&self, folder: &str, name: &str) -> Option<String> {
        self.lock().folders.get(folder)?.get(name).cloned()
    }

    /// Names of the tasks in a folder (empty if the folder does not exist).
    pub fn names(&self, folder: &str) -> Vec<String> {
        self.lock()
            .folders
            .get(folder)
            .map(|f| f.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Whether a folder exists.
    pub fn has_folder(&self, folder: &str) -> bool {
        self.lock().folders.contains_key(folder)
    }

    fn injected(id: &str) -> SchedulerError {
        SchedulerError::Com {
            op: "fake",
            code: 0x8007_0005,
            message: format!("injected failure on {id}"),
        }
    }
}

impl TaskScheduler for FakeScheduler {
    fn upsert(&self, definition: &TaskDefinition) -> Result<()> {
        validate_id(&definition.id)?;
        if self.lock().failing.contains(&definition.id) {
            return Err(Self::injected(&definition.id));
        }
        self.plant_as(&self.folder, definition, &self.user_sid);
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<TaskDefinition>> {
        validate_id(id)?;
        self.raw(&self.folder, id)
            .map(|text| xml::parse(id, &text, &self.user_sid))
            .transpose()
    }

    fn list(&self) -> Result<Vec<TaskEntry>> {
        let guard = self.lock();
        let Some(folder) = guard.folders.get(&self.folder) else {
            return Ok(Vec::new());
        };
        Ok(folder
            .iter()
            .map(|(name, text)| TaskEntry {
                id: name.clone(),
                definition: xml::parse(name, text, &self.user_sid).map_err(|e| e.to_string()),
            })
            .collect())
    }

    fn delete(&self, id: &str) -> Result<bool> {
        validate_id(id)?;
        let mut guard = self.lock();
        if guard.failing.contains(id) {
            return Err(Self::injected(id));
        }
        Ok(guard
            .folders
            .get_mut(&self.folder)
            .and_then(|f| f.remove(id))
            .is_some())
    }

    fn next_run(&self, id: &str) -> Result<Option<String>> {
        validate_id(id)?;
        if self.raw(&self.folder, id).is_none() {
            return Ok(None);
        }
        Ok(self.lock().next_runs.get(id).cloned())
    }

    fn remove_all(&self) -> Result<RemoveReport> {
        let mut guard = self.lock();
        let mut report = RemoveReport::default();
        let failing = guard.failing.clone();
        if let Some(own) = guard.folders.get_mut(&self.folder) {
            let names: Vec<String> = own.keys().cloned().collect();
            for name in names {
                if failing.contains(&name) {
                    report
                        .failed
                        .push((name.clone(), Self::injected(&name).to_string()));
                } else if own.remove(&name).is_some() {
                    report.deleted += 1;
                }
            }
            if own.is_empty() {
                guard.folders.remove(&self.folder);
            } else {
                report.failed.push((
                    format!("\\{}", self.folder),
                    "the folder could not be deleted: NotEmpty".to_owned(),
                ));
            }
        }
        let prefix = format!("{SPACEWISE_FOLDER}\\");
        let shared_in_use = guard
            .folders
            .keys()
            .any(|k| k == SPACEWISE_FOLDER || k.starts_with(&prefix));
        if shared_in_use {
            report.warnings.push(format!(
                "`\\{SPACEWISE_FOLDER}` stays: other users' folders are still in it"
            ));
        }
        Ok(report)
    }
}
