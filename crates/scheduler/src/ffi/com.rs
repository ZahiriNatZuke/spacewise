//! COM calls to the Windows Task Scheduler (`ITaskService`). Never `schtasks.exe`.
//!
//! Tasks live in a per-user folder `\<base>\<SID>\` (T23 B3): it is created with a protected DACL
//! for the user, SYSTEM and Administrators, and an existing one is used only when its owner is
//! one of them.

use crate::error::{Result, SchedulerError};
use crate::security::{owner_is_trusted, sddl_owner, user_folder_sddl, validate_sid};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::BSTR;

const ERROR_FILE_NOT_FOUND: u32 = 0x8007_0002;
const ERROR_PATH_NOT_FOUND: u32 = 0x8007_0003;
const ERROR_ACCESS_DENIED: u32 = 0x8007_0005;
const ERROR_DIR_NOT_EMPTY: u32 = 0x8007_0091;
const ERROR_ALREADY_EXISTS: u32 = 0x8007_00B7;
/// `OWNER_SECURITY_INFORMATION`.
const OWNER_SECURITY_INFORMATION: i32 = 1;

fn code_of(e: &windows::core::Error) -> u32 {
    #[allow(clippy::cast_sign_loss)]
    let code = e.code().0 as u32;
    code
}

fn com_err(op: &'static str, e: &windows::core::Error) -> SchedulerError {
    SchedulerError::Com {
        op,
        code: code_of(e),
        message: e.message(),
    }
}

fn is_not_found(e: &windows::core::Error) -> bool {
    let code = code_of(e);
    code == ERROR_FILE_NOT_FOUND || code == ERROR_PATH_NOT_FOUND
}

/// Result of deleting a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderRemoval {
    /// Deleted.
    Removed,
    /// It did not exist.
    Missing,
    /// It still holds subfolders or tasks (other users' folders, for `\Spacewise\`).
    NotEmpty,
    /// The current user may not delete it (another user created it).
    Denied,
}

/// Balances a successful `CoInitializeEx` on drop.
struct ComGuard {
    uninit: bool,
}

impl ComGuard {
    fn new() -> Result<Self> {
        // SAFETY: plain COM initialization for the current thread; no pointers involved.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            return Ok(Self { uninit: true });
        }
        if hr == RPC_E_CHANGED_MODE {
            // The thread already runs COM in another apartment model; it is usable as is and
            // must not be uninitialized by us.
            return Ok(Self { uninit: false });
        }
        Err(com_err("CoInitializeEx", &windows::core::Error::from(hr)))
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.uninit {
            // SAFETY: balances the successful `CoInitializeEx` made in `ComGuard::new` on this
            // same thread (the guard is not `Send`).
            unsafe { CoUninitialize() };
        }
    }
}

/// A connected Task Scheduler service. Not `Send`: it must stay on its thread.
pub struct TaskService {
    // Field order matters: the service is released before COM is uninitialized.
    service: ITaskService,
    _com: ComGuard,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl TaskService {
    /// Connects to the local Task Scheduler as the current user.
    pub fn connect() -> Result<Self> {
        let com = ComGuard::new()?;
        // SAFETY: COM is initialized on this thread (`com` is alive); the CLSID and the
        // out-pointer are handled by the `windows` crate.
        let service: ITaskService =
            unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| com_err("CoCreateInstance(TaskScheduler)", &e))?;
        let empty = VARIANT::default();
        // SAFETY: `service` is a valid interface and the four VARIANTs are valid empty values
        // (empty = local machine, current user).
        unsafe { service.Connect(&empty, &empty, &empty, &empty) }
            .map_err(|e| com_err("ITaskService::Connect", &e))?;
        Ok(Self {
            service,
            _com: com,
            _not_send: std::marker::PhantomData,
        })
    }

    fn root(&self) -> Result<ITaskFolder> {
        // SAFETY: `service` is a connected valid interface; the BSTR lives for the call.
        unsafe { self.service.GetFolder(&BSTR::from("\\")) }
            .map_err(|e| com_err("ITaskService::GetFolder(root)", &e))
    }

    /// The folder `\path`, or `None` when it does not exist. No ownership check.
    fn any_folder(&self, path: &str) -> Result<Option<ITaskFolder>> {
        let path = BSTR::from(format!("\\{path}"));
        // SAFETY: valid connected interface; the BSTR lives for the call.
        match unsafe { self.service.GetFolder(&path) } {
            Ok(f) => Ok(Some(f)),
            Err(e) if is_not_found(&e) => Ok(None),
            Err(e) => Err(com_err("ITaskService::GetFolder", &e)),
        }
    }

    /// The user folder `\base\<user_sid>`, or `None` when it does not exist. An existing folder
    /// whose owner is not the user, SYSTEM or Administrators is refused.
    fn user_folder(&self, base: &str, user_sid: &str) -> Result<Option<ITaskFolder>> {
        validate_sid(user_sid)?;
        let path = format!("{base}\\{user_sid}");
        let Some(folder) = self.any_folder(&path)? else {
            return Ok(None);
        };
        // SAFETY: `folder` is a valid interface just returned by `GetFolder`.
        let sddl = unsafe { folder.GetSecurityDescriptor(OWNER_SECURITY_INFORMATION) }
            .map_err(|e| com_err("ITaskFolder::GetSecurityDescriptor", &e))?;
        let sddl = String::from_utf16_lossy(&sddl);
        match sddl_owner(&sddl) {
            Some(owner) if owner_is_trusted(owner, user_sid) => Ok(Some(folder)),
            other => Err(SchedulerError::UntrustedFolder {
                folder: path,
                owner: other.unwrap_or("(none)").to_owned(),
            }),
        }
    }

    /// Creates `\name` inside `parent` with the given SDDL (empty = default), or opens it when
    /// another process created it first.
    fn create_folder(&self, parent: &ITaskFolder, name: &str, sddl: &VARIANT) -> Result<()> {
        // SAFETY: valid interface; the BSTR and the VARIANT outlive the call.
        match unsafe { parent.CreateFolder(&BSTR::from(name), sddl) } {
            Ok(_) => Ok(()),
            Err(e) if code_of(&e) == ERROR_ALREADY_EXISTS => Ok(()),
            Err(e) => Err(com_err("ITaskFolder::CreateFolder", &e)),
        }
    }

    /// The user folder `\base\<user_sid>`, created when missing: `\base` with the default
    /// security descriptor (it is shared by every user) and the user folder with a protected DACL
    /// for the user, SYSTEM and Administrators only.
    fn ensure_user_folder(&self, base: &str, user_sid: &str) -> Result<ITaskFolder> {
        if let Some(folder) = self.user_folder(base, user_sid)? {
            return Ok(folder);
        }
        let shared = match self.any_folder(base)? {
            Some(f) => f,
            None => {
                self.create_folder(&self.root()?, base, &VARIANT::default())?;
                self.any_folder(base)?.ok_or_else(|| SchedulerError::Com {
                    op: "ITaskFolder::CreateFolder",
                    code: ERROR_PATH_NOT_FOUND,
                    message: format!("`\\{base}` is missing right after it was created"),
                })?
            }
        };
        let sddl = VARIANT::from(user_folder_sddl(user_sid).as_str());
        self.create_folder(&shared, user_sid, &sddl)?;
        // Read back through the ownership check: a folder planted between the two calls is
        // refused here.
        self.user_folder(base, user_sid)?
            .ok_or_else(|| SchedulerError::Com {
                op: "ITaskFolder::CreateFolder",
                code: ERROR_PATH_NOT_FOUND,
                message: format!("`\\{base}\\{user_sid}` is missing right after it was created"),
            })
    }

    /// Registers (create or update) `xml` as task `name` in `\base\<user_sid>`, creating the
    /// folder if needed. The principal is the current user with the interactive token.
    pub fn register(&self, base: &str, user_sid: &str, name: &str, xml: &str) -> Result<()> {
        let target = self.ensure_user_folder(base, user_sid)?;
        let empty = VARIANT::default();
        // SAFETY: valid interface; every BSTR/VARIANT argument outlives the call. The empty user
        // id with the interactive token means the current user, with no stored password.
        unsafe {
            target.RegisterTask(
                &BSTR::from(name),
                &BSTR::from(xml),
                TASK_CREATE_OR_UPDATE.0,
                &empty,
                &empty,
                TASK_LOGON_INTERACTIVE_TOKEN,
                &empty,
            )
        }
        .map(|_| ())
        .map_err(|e| com_err("ITaskFolder::RegisterTask", &e))
    }

    /// XML of task `name` in `\base\<user_sid>`, or `None` if the task or the folder does not
    /// exist.
    pub fn task_xml(&self, base: &str, user_sid: &str, name: &str) -> Result<Option<String>> {
        let Some(target) = self.user_folder(base, user_sid)? else {
            return Ok(None);
        };
        // SAFETY: valid interface; the BSTR lives for the call.
        match unsafe { target.GetTask(&BSTR::from(name)) } {
            Ok(task) => {
                // SAFETY: `task` was just returned as a valid interface.
                let xml = unsafe { task.Xml() }.map_err(|e| com_err("IRegisteredTask::Xml", &e))?;
                Ok(Some(String::from_utf16_lossy(&xml)))
            }
            Err(e) if is_not_found(&e) => Ok(None),
            Err(e) => Err(com_err("ITaskFolder::GetTask", &e)),
        }
    }

    /// `NextRunTime` of task `name` as an OLE date; `None` if the task or the folder is missing.
    pub fn task_next_run(&self, base: &str, user_sid: &str, name: &str) -> Result<Option<f64>> {
        let Some(target) = self.user_folder(base, user_sid)? else {
            return Ok(None);
        };
        // SAFETY: valid interface; the BSTR lives for the call.
        match unsafe { target.GetTask(&BSTR::from(name)) } {
            Ok(task) => {
                // SAFETY: `task` was just returned as a valid interface.
                let date = unsafe { task.NextRunTime() }
                    .map_err(|e| com_err("IRegisteredTask::NextRunTime", &e))?;
                Ok(Some(date))
            }
            Err(e) if is_not_found(&e) => Ok(None),
            Err(e) => Err(com_err("ITaskFolder::GetTask", &e)),
        }
    }

    /// `(name, xml)` of every task directly inside `\base\<user_sid>` (empty if the folder is
    /// missing).
    pub fn list_tasks(&self, base: &str, user_sid: &str) -> Result<Vec<(String, String)>> {
        let Some(target) = self.user_folder(base, user_sid)? else {
            return Ok(Vec::new());
        };
        // SAFETY: valid interface. Flag 1 (`TASK_ENUM_HIDDEN`) is needed because Spacewise
        // tasks are `Hidden` and would otherwise not be listed.
        let tasks =
            unsafe { target.GetTasks(1) }.map_err(|e| com_err("ITaskFolder::GetTasks", &e))?;
        // SAFETY: `tasks` is a valid collection interface.
        let count = unsafe { tasks.Count() }
            .map_err(|e| com_err("IRegisteredTaskCollection::Count", &e))?;
        let mut out = Vec::new();
        for index in 1..=count {
            let item = VARIANT::from(index);
            // SAFETY: valid collection; the VARIANT holds a 1-based in-range index.
            let task = unsafe { tasks.get_Item(&item) }
                .map_err(|e| com_err("IRegisteredTaskCollection::Item", &e))?;
            // SAFETY: `task` was just returned as a valid interface.
            let name = unsafe { task.Name() }.map_err(|e| com_err("IRegisteredTask::Name", &e))?;
            // SAFETY: same as above.
            let xml = unsafe { task.Xml() }.map_err(|e| com_err("IRegisteredTask::Xml", &e))?;
            out.push((
                String::from_utf16_lossy(&name),
                String::from_utf16_lossy(&xml),
            ));
        }
        Ok(out)
    }

    /// Deletes task `name` in `\base\<user_sid>`. Returns whether it existed.
    pub fn delete_task(&self, base: &str, user_sid: &str, name: &str) -> Result<bool> {
        let Some(target) = self.user_folder(base, user_sid)? else {
            return Ok(false);
        };
        // SAFETY: valid interface; the BSTR lives for the call.
        match unsafe { target.DeleteTask(&BSTR::from(name), 0) } {
            Ok(()) => Ok(true),
            Err(e) if is_not_found(&e) => Ok(false),
            Err(e) => Err(com_err("ITaskFolder::DeleteTask", &e)),
        }
    }

    /// Owner and DACL of the user folder as SDDL (for tests and diagnostics), or `None` when it
    /// does not exist.
    pub fn user_folder_sddl(&self, base: &str, user_sid: &str) -> Result<Option<String>> {
        let Some(folder) = self.user_folder(base, user_sid)? else {
            return Ok(None);
        };
        // SAFETY: valid interface; OWNER (1) | DACL (4) security information.
        let sddl = unsafe { folder.GetSecurityDescriptor(OWNER_SECURITY_INFORMATION | 4) }
            .map_err(|e| com_err("ITaskFolder::GetSecurityDescriptor", &e))?;
        Ok(Some(String::from_utf16_lossy(&sddl)))
    }

    /// Deletes the (empty) user folder `\base\<user_sid>`.
    pub fn delete_user_folder(&self, base: &str, user_sid: &str) -> Result<FolderRemoval> {
        validate_sid(user_sid)?;
        let Some(shared) = self.any_folder(base)? else {
            return Ok(FolderRemoval::Missing);
        };
        Self::delete_child(&shared, user_sid)
    }

    /// Deletes the shared folder `\base` when it is empty.
    pub fn delete_shared_folder(&self, base: &str) -> Result<FolderRemoval> {
        Self::delete_child(&self.root()?, base)
    }

    fn delete_child(parent: &ITaskFolder, name: &str) -> Result<FolderRemoval> {
        // SAFETY: valid interface; the BSTR lives for the call.
        match unsafe { parent.DeleteFolder(&BSTR::from(name), 0) } {
            Ok(()) => Ok(FolderRemoval::Removed),
            Err(e) if is_not_found(&e) => Ok(FolderRemoval::Missing),
            Err(e) if code_of(&e) == ERROR_DIR_NOT_EMPTY => Ok(FolderRemoval::NotEmpty),
            Err(e) if code_of(&e) == ERROR_ACCESS_DENIED => Ok(FolderRemoval::Denied),
            Err(e) => Err(com_err("ITaskFolder::DeleteFolder", &e)),
        }
    }
}
