//! One item to the Recycle Bin with `IFileOperation`, never deleted for good (REQ-028; T15).
//!
//! With `FOFX_RECYCLEONDELETE` Windows deletes for good, without asking, an item that does not
//! fit in the Recycle Bin quota of its volume (or a volume whose Recycle Bin is off). The
//! progress sink registered here sees `PreDeleteItem` before that happens: when its flags lack
//! `TSF_DELETE_RECYCLE_IF_POSSIBLE` the item is about to be deleted for good, and the sink
//! answers `E_ABORT`, which cancels it. The sink is a minimal hand-written COM object: the
//! `#[implement]` macro of the `windows` crate needs `windows-core` as a direct dependency.

#![cfg(windows)]

use std::ffi::c_void;
use std::io;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU32, Ordering, fence};
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::{E_ABORT, E_NOINTERFACE, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Vtbl, IShellItem,
    SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR};

/// `TSF_DELETE_RECYCLE_IF_POSSIBLE` as the sink receives it.
pub const RECYCLE_IF_POSSIBLE: u32 = TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned();

/// A single-threaded COM apartment entered on the current thread; left on drop. Not `Send`:
/// it must be dropped on the thread that entered it.
#[derive(Debug)]
pub struct ComApartment {
    _not_send: PhantomData<*const ()>,
}

impl ComApartment {
    /// Enters a single-threaded apartment on the current thread.
    ///
    /// # Errors
    /// COM cannot be initialized (for example the thread is already multithreaded).
    pub fn enter_sta() -> io::Result<Self> {
        // SAFETY: no reserved pointer is passed; the matching `CoUninitialize` runs in `Drop`,
        // on this same thread because the type is not `Send`.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if hr.is_err() {
            return Err(io::Error::other(format!(
                "CoInitializeEx failed: {:#010x}",
                hr.0
            )));
        }
        Ok(Self {
            _not_send: PhantomData,
        })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: balances the successful `CoInitializeEx` of `enter_sta`, on the same thread.
        unsafe { CoUninitialize() };
    }
}

/// What the progress sink saw.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SinkReport {
    /// Flags of the last `PreDeleteItem`.
    pub pre_delete_flags: Option<u32>,
    /// `PreDeleteItem` came without `TSF_DELETE_RECYCLE_IF_POSSIBLE`: the item would have been
    /// deleted for good, and the sink cancelled it.
    pub blocked_permanent: bool,
    /// `HRESULT` of `PostDeleteItem`.
    pub post_delete_hr: Option<i32>,
    /// `PostDeleteItem` reported a newly created item (the entry in the Recycle Bin).
    pub post_delete_recycled: bool,
}

/// What the shell reported for one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellReport {
    /// `HRESULT` of `PerformOperations` (`0` on success).
    pub perform_hr: i32,
    /// `GetAnyOperationsAborted`; `true` when it could not be read.
    pub any_aborted: bool,
    pub sink: SinkReport,
}

/// Sends `path` (NUL-terminated, without `\\?\`) to the Recycle Bin with no UI at all, on the
/// apartment `_apartment` of the calling thread.
///
/// # Errors
/// The `HRESULT` of the step that failed before the operation ran (create the operation, set
/// its flags, parse the path, register the sink, queue the delete). Nothing was touched then.
pub fn recycle_path(_apartment: &ComApartment, path: &[u16]) -> Result<ShellReport, i32> {
    if path.last() != Some(&0) {
        return Err(E_ABORT.0);
    }
    // SAFETY: plain COM activation of an in-process class on an initialized apartment.
    let op: IFileOperation =
        unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER) }.map_err(hr_of)?;
    // `FOF_NO_UI` answers every question with its default and shows no dialog, so the only
    // guard against a silent permanent delete is the sink below. `FOF_WANTNUKEWARNING` is not
    // used: it would show a dialog on a thread that has no window to show it on.
    let flags = FOF_NO_UI | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE;
    // SAFETY: `op` is a live `IFileOperation`.
    unsafe { op.SetOperationFlags(flags) }.map_err(hr_of)?;
    // SAFETY: `path` is a NUL-terminated UTF-16 buffer that outlives the call.
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None) }.map_err(hr_of)?;
    let (sink, report) = Sink::create();
    // SAFETY: `op` and `sink` are live interfaces; the cookie is used to unadvise below.
    let cookie = unsafe { op.Advise(&sink) }.map_err(hr_of)?;
    // SAFETY: `op` and `item` are live interfaces; no per-item sink is passed.
    let queued = unsafe { op.DeleteItem(&item, None::<&IFileOperationProgressSink>) };
    let perform_hr = match queued {
        // SAFETY: `op` is live and has exactly one queued operation.
        Ok(()) => match unsafe { op.PerformOperations() } {
            Ok(()) => 0,
            Err(e) => e.code().0,
        },
        Err(e) => {
            // SAFETY: `cookie` came from `Advise` on this same `op`.
            let _ = unsafe { op.Unadvise(cookie) };
            return Err(e.code().0);
        }
    };
    // SAFETY: `op` is live; the call only reads its state.
    let any_aborted = unsafe { op.GetAnyOperationsAborted() }.map_or(true, |b| b.as_bool());
    // SAFETY: `cookie` came from `Advise` on this same `op`.
    let _ = unsafe { op.Unadvise(cookie) };
    Ok(ShellReport {
        perform_hr,
        any_aborted,
        sink: report.snapshot(),
    })
}

fn hr_of(e: windows::core::Error) -> i32 {
    e.code().0
}

/// Drives the real sink with a simulated `PreDeleteItem`, without the shell: what the sink
/// answers (`true` = let it go on) and what it recorded. Lets a test feed it the notification
/// Windows sends for an item too big for the Recycle Bin (flags without
/// [`RECYCLE_IF_POSSIBLE`]), which cannot be produced on purpose without admin rights.
#[must_use]
pub fn probe_pre_delete(flags: u32) -> (bool, SinkReport) {
    let (sink, report) = Sink::create();
    // SAFETY: `sink` is a live interface whose vtable is `VTABLE`; `PreDeleteItem` accepts a
    // null item (the sink never reads it).
    let hr = unsafe { (sink.vtable().PreDeleteItem)(sink.as_raw(), flags, std::ptr::null_mut()) };
    (hr.is_ok(), report.snapshot())
}

#[derive(Debug, Default)]
struct Shared(Mutex<SinkReport>);

impl Shared {
    fn snapshot(&self) -> SinkReport {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, f: impl FnOnce(&mut SinkReport)) {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// The COM object: the vtable pointer must be the first field.
#[repr(C)]
struct Sink {
    vtable: *const IFileOperationProgressSink_Vtbl,
    refs: AtomicU32,
    report: Arc<Shared>,
}

impl Sink {
    fn create() -> (IFileOperationProgressSink, Arc<Shared>) {
        let report = Arc::new(Shared::default());
        let raw = Box::into_raw(Box::new(Self {
            vtable: &raw const VTABLE,
            refs: AtomicU32::new(1),
            report: Arc::clone(&report),
        }));
        // SAFETY: `raw` points to a `Sink` whose first field is a valid
        // `IFileOperationProgressSink` vtable; the interface takes the one reference it was
        // created with, released (and the box freed) by `release` when the count hits zero.
        let sink = unsafe { IFileOperationProgressSink::from_raw(raw.cast()) };
        (sink, report)
    }
}

/// # Safety
/// `this` must point to a live `Sink`.
unsafe fn sink<'a>(this: *mut c_void) -> &'a Sink {
    // SAFETY: guaranteed by the caller.
    unsafe { &*this.cast::<Sink>() }
}

unsafe extern "system" fn query_interface(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() {
        return E_NOINTERFACE;
    }
    // SAFETY: COM passes a valid IID pointer or null.
    let wanted = unsafe { iid.as_ref() };
    let known = wanted.is_some_and(|g| {
        *g == <IUnknown as Interface>::IID || *g == <IFileOperationProgressSink as Interface>::IID
    });
    if known {
        // SAFETY: `this` is a live `Sink` (COM calls through its own vtable); `out` is non-null.
        unsafe {
            sink(this).refs.fetch_add(1, Ordering::Relaxed);
            *out = this;
        }
        S_OK
    } else {
        // SAFETY: `out` is non-null.
        unsafe { *out = std::ptr::null_mut() };
        E_NOINTERFACE
    }
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: `this` is a live `Sink`.
    unsafe { sink(this) }.refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: `this` is a live `Sink`.
    let previous = unsafe { sink(this) }.refs.fetch_sub(1, Ordering::Release);
    if previous == 1 {
        fence(Ordering::Acquire);
        // SAFETY: the last reference is gone; the box was created by `Sink::create` and is
        // freed exactly once, here.
        drop(unsafe { Box::from_raw(this.cast::<Sink>()) });
    }
    previous.saturating_sub(1)
}

unsafe extern "system" fn pre_delete_item(
    this: *mut c_void,
    flags: u32,
    _item: *mut c_void,
) -> HRESULT {
    let blocked = flags & RECYCLE_IF_POSSIBLE == 0;
    // SAFETY: `this` is a live `Sink`.
    unsafe { sink(this) }.report.update(|r| {
        r.pre_delete_flags = Some(flags);
        r.blocked_permanent |= blocked;
    });
    if blocked { E_ABORT } else { S_OK }
}

unsafe extern "system" fn post_delete_item(
    this: *mut c_void,
    _flags: u32,
    _item: *mut c_void,
    hr: HRESULT,
    newly_created: *mut c_void,
) -> HRESULT {
    // SAFETY: `this` is a live `Sink`.
    unsafe { sink(this) }.report.update(|r| {
        r.post_delete_hr = Some(hr.0);
        r.post_delete_recycled = !newly_created.is_null();
    });
    S_OK
}

unsafe extern "system" fn ok_0(_this: *mut c_void) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_hr(_this: *mut c_void, _hr: HRESULT) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_rename(
    _this: *mut c_void,
    _flags: u32,
    _item: *mut c_void,
    _name: PCWSTR,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_post_rename(
    _this: *mut c_void,
    _flags: u32,
    _item: *mut c_void,
    _name: PCWSTR,
    _hr: HRESULT,
    _new: *mut c_void,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_move(
    _this: *mut c_void,
    _flags: u32,
    _item: *mut c_void,
    _folder: *mut c_void,
    _name: PCWSTR,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_post_move(
    _this: *mut c_void,
    _flags: u32,
    _item: *mut c_void,
    _folder: *mut c_void,
    _name: PCWSTR,
    _hr: HRESULT,
    _new: *mut c_void,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_post_new(
    _this: *mut c_void,
    _flags: u32,
    _folder: *mut c_void,
    _name: PCWSTR,
    _template: PCWSTR,
    _attributes: u32,
    _hr: HRESULT,
    _new: *mut c_void,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn ok_progress(_this: *mut c_void, _total: u32, _done: u32) -> HRESULT {
    S_OK
}

static VTABLE: IFileOperationProgressSink_Vtbl = IFileOperationProgressSink_Vtbl {
    base__: IUnknown_Vtbl {
        QueryInterface: query_interface,
        AddRef: add_ref,
        Release: release,
    },
    StartOperations: ok_0,
    FinishOperations: ok_hr,
    PreRenameItem: ok_rename,
    PostRenameItem: ok_post_rename,
    PreMoveItem: ok_move,
    PostMoveItem: ok_post_move,
    PreCopyItem: ok_move,
    PostCopyItem: ok_post_move,
    PreDeleteItem: pre_delete_item,
    PostDeleteItem: post_delete_item,
    PreNewItem: ok_rename,
    PostNewItem: ok_post_new,
    UpdateProgress: ok_progress,
    ResetTimer: ok_0,
    PauseTimer: ok_0,
    ResumeTimer: ok_0,
};
