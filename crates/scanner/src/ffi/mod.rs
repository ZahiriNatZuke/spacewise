#![allow(unsafe_code)]
//! FFI boundary: the only place in this crate where `unsafe` is allowed.
//! Every `unsafe` block needs a `SAFETY` comment.

pub mod compress;
pub mod dir;
pub mod r#enum;
pub mod sha256;
pub mod size;
pub mod volume;
