#![allow(unsafe_code)]
//! FFI boundary: the only place in this crate where `unsafe` is allowed.
//! Every `unsafe` block needs a `SAFETY` comment.

pub mod acl;
pub mod cfapi;
pub mod cng;
pub mod data_dir;
pub mod dispose;
pub mod file_info;
pub mod final_path;
pub mod known_folder;
pub mod local_time;
pub mod locale;
pub mod mutex;
pub mod process;
pub mod recycle_probe;
pub mod registry;
pub mod shell_recycle;
pub mod trust;
