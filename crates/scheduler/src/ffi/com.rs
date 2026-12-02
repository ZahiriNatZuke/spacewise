//! COM calls to the Windows Task Scheduler (`ITaskService`). Never `schtasks.exe`.

use crate::error::{Result, SchedulerError};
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

fn com_err(op: &'static str, e: &windows::core::Error) -> SchedulerError {
    #[allow(clippy::cast_sign_loss)]
    let code = e.code().0 as u32;
    SchedulerError::Com {
        op,
        code,
        message: e.message(),
    }
}

fn is_not_found(e: &windows::core::Error) -> bool {
    #[allow(clippy::cast_sign_loss)]
    let code = e.code().0 as u32;
    code == ERROR_FILE_NOT_FOUND || code == ERROR_PATH_NOT_FOUND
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

    fn folder(&self, name: &str) -> Result<Option<ITaskFolder>> {
        let path = BSTR::from(format!("\\{name}"));
        // SAFETY: valid connected interface; the BSTR lives for the call.
        match unsafe { self.service.GetFolder(&path) } {
            Ok(f) => Ok(Some(f)),
            Err(e) if is_not_found(&e) => Ok(None),
            Err(e) => Err(com_err("ITaskService::GetFolder", &e)),
        }
    }

    /// Registers (create or update) `xml` as task `name` in folder `\folder`, creating the
    /// folder if needed. The principal is the current user with the interactive token.
    pub fn register(&self, folder: &str, name: &str, xml: &str) -> Result<()> {
        let target = match self.folder(folder)? {
            Some(f) => f,
            None => {
                let empty = VARIANT::default();
                let root = self.root()?;
                // SAFETY: valid interface; the BSTR and the empty VARIANT (default security
                // descriptor) outlive the call.
                unsafe { root.CreateFolder(&BSTR::from(folder), &empty) }
                    .map_err(|e| com_err("ITaskFolder::CreateFolder", &e))?
            }
        };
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

    /// XML of task `name` in `\folder`, or `None` if the task or the folder does not exist.
    pub fn task_xml(&self, folder: &str, name: &str) -> Result<Option<String>> {
        let Some(target) = self.folder(folder)? else {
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

    /// `(name, xml)` of every task directly inside `\folder` (empty if the folder is missing).
    pub fn list_tasks(&self, folder: &str) -> Result<Vec<(String, String)>> {
        let Some(target) = self.folder(folder)? else {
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

    /// Deletes task `name` in `\folder`. Returns whether it existed.
    pub fn delete_task(&self, folder: &str, name: &str) -> Result<bool> {
        let Some(target) = self.folder(folder)? else {
            return Ok(false);
        };
        // SAFETY: valid interface; the BSTR lives for the call.
        match unsafe { target.DeleteTask(&BSTR::from(name), 0) } {
            Ok(()) => Ok(true),
            Err(e) if is_not_found(&e) => Ok(false),
            Err(e) => Err(com_err("ITaskFolder::DeleteTask", &e)),
        }
    }

    /// Deletes the folder `\folder` (must be empty of subfolders). Missing folder is fine.
    pub fn delete_folder(&self, folder: &str) -> Result<()> {
        let root = self.root()?;
        // SAFETY: valid interface; the BSTR lives for the call.
        match unsafe { root.DeleteFolder(&BSTR::from(folder), 0) } {
            Ok(()) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => Err(com_err("ITaskFolder::DeleteFolder", &e)),
        }
    }
}
