#![allow(unsafe_code)]
//! FFI boundary: the only place in this crate where `unsafe` is allowed.
//! Every `unsafe` block needs a `SAFETY` comment.
//!
//! Safe wrapper over the COM `ITaskService` family. It deals in folder paths, task names and XML
//! text only; validation of what those contain happens in the callers.

#[cfg(windows)]
mod com;

#[cfg(windows)]
pub use com::TaskService;
