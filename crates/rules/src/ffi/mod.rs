#![allow(unsafe_code)]
//! FFI boundary: the only place in this crate where `unsafe` is allowed.
//! Every `unsafe` block needs a `SAFETY` comment.

pub mod links;
#[cfg(windows)]
pub mod personal_folders;

#[cfg(windows)]
pub mod system;
